mod commands;
mod document;
#[cfg(test)]
mod tests;
mod view;

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use commands::MenuCommand;
use document::Document;
use egui::{Context, Ui};
use muffin_ui::app::{AppFrame, Content, Menus, go_back_to_document, take_shortcut};
use muffin_ui::controls::menu::{Entry, Menu, context_menu};
use muffin_ui::controls::progress_bar::Work;
use muffin_ui::style;
use shell_core::session::{Line, Session};
use view::{ScrollTarget, View};

// A frame lasts 16 ms at 60 Hz. The commands get only half of it, so that the window still
// draws and answers while a long command runs.
const COMMAND_TIME_PER_FRAME: Duration = Duration::from_millis(8);

pub struct System {
    pub read_clipboard: Box<dyn FnMut() -> io::Result<String>>,
    pub power_off: Box<dyn FnMut()>,
    pub now: Box<dyn Fn() -> Instant>,
}

#[derive(Clone, Copy)]
enum Activity {
    Idle,
    Working(Work),
    PoweringOff { answer_frame: u64 },
}

impl Activity {
    const fn work(&self) -> Option<&Work> {
        match self {
            Self::Working(work) => Some(work),
            Self::Idle | Self::PoweringOff { .. } => None,
        }
    }

    fn updated(self, session: &Session, ctx: &Context) -> Self {
        match self {
            Self::PoweringOff { .. } => self,
            Self::Idle | Self::Working(_) if session.is_powering_off() => Self::PoweringOff {
                answer_frame: ctx.cumulative_frame_nr(),
            },
            Self::Working(_) if session.has_pending_work() => self,
            Self::Idle if session.has_pending_work() => Self::Working(Work::start(ctx)),
            Self::Idle | Self::Working(_) => Self::Idle,
        }
    }
}

pub struct TerminalApp {
    session: Session,
    document: Document,
    view: View,
    system: System,
    command_deadline: Instant,
    activity: Activity,
}

impl TerminalApp {
    #[must_use]
    pub fn new(cwd: &Path, system: System) -> Self {
        let session = Session::new(cwd);
        Self {
            document: Document::new(session.prompt()),
            session,
            view: View::new(),
            command_deadline: (system.now)(),
            system,
            activity: Activity::Idle,
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Activity::PoweringOff { answer_frame } = self.activity
            && ctx.cumulative_frame_nr() > answer_frame
        {
            (self.system.power_off)();
        }
        self.command_deadline = (self.system.now)() + COMMAND_TIME_PER_FRAME;
        self.run_command_lines(&ctx);

        let menus = self.menus(&ctx);
        let output = AppFrame::new(menus, Content::without_padding(Self::show_view))
            .title(self.session.cwd().display().to_string(), false)
            .settings_disabled_reason("The terminal has no settings of its own.")
            .show(ui, self);
        if let Some(command) = output.command.as_ref().and_then(MenuCommand::from_id) {
            self.run_menu_command(&ctx, command);
        }
        let appearance = style::appearance(&ctx);
        for command in MenuCommand::all() {
            if self.disabled_reason(command).is_none()
                && let Some(shortcut) = command.shortcut(&appearance.settings)
                && take_shortcut(ui, shortcut)
            {
                go_back_to_document(&ctx);
                self.run_menu_command(&ctx, command);
            }
        }
    }

    fn show_view(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(line) = self
            .view
            .apply_keys_and_take_entered_line(ui, &mut self.document)
        {
            self.session.queue_command_line(line);
            // A test compares these numbers to find the frames that an idle terminal draws.
            println!("shell: frame {}", ctx.cumulative_frame_nr());
            self.run_command_lines(&ctx);
        }
        let work = self.activity.work();
        let response = self.view.show(ui, &mut self.document, work);
        let command = context_menu(ui, &response, || {
            self.entries(&ctx, &MenuCommand::CONTEXT_MENU).collect()
        });
        if let Some(command) = command.as_ref().and_then(MenuCommand::from_id) {
            self.run_menu_command(&ctx, command);
        }
    }

    fn run_command_lines(&mut self, ctx: &Context) {
        // egui can run a second pass for a frame, to scroll to the new end of the text. New
        // output in that pass moves the end again, and the view then misses it.
        if self.session.has_pending_work() && ctx.current_pass_index() == 0 {
            let document = &mut self.document;
            self.session.run(
                || (self.system.now)() < self.command_deadline,
                |line| show_and_log(document, line),
            );
            self.document.set_prompt(self.session.prompt());
        }
        self.activity = self.activity.updated(&self.session, ctx);
        if !matches!(self.activity, Activity::Idle) {
            ctx.request_repaint();
        }
    }

    fn menus(&self, ctx: &Context) -> Menus {
        Menus::new("Terminal")
            .document(Menu::new(
                "Session",
                self.entries(ctx, &MenuCommand::SESSION),
            ))
            .selection(self.entries(ctx, &MenuCommand::SELECTION))
            .window(self.entries(ctx, &MenuCommand::WINDOW), [])
    }

    fn entries(&self, ctx: &Context, commands: &[MenuCommand]) -> impl Iterator<Item = Entry> {
        let appearance = style::appearance(ctx);
        commands.iter().map(move |&command| {
            command
                .item(&appearance.settings, self.disabled_reason(command))
                .into()
        })
    }

    fn disabled_reason(&self, command: MenuCommand) -> Option<&'static str> {
        let (is_possible, reason) = match command {
            MenuCommand::Stop => (self.session.has_running_command(), "No command is running."),
            MenuCommand::ClearOutput => {
                (!self.document.output().is_empty(), "The output is empty.")
            }
            MenuCommand::Cut => (
                self.document.has_selected_input(),
                "Select text in the command line first.",
            ),
            MenuCommand::Copy => (
                self.document.selected_range().is_some(),
                "Select text first.",
            ),
            Command::SelectWord => (
                !self
                    .document
                    .word_at(self.document.selection_head())
                    .is_empty(),
                "No word is at the caret or at the end of the selection.",
            ),
            Command::SelectLine => (
                !self
                    .document
                    .line_columns(self.document.selection_head().line)
                    .is_empty(),
                "The line at the end of the selection is empty.",
            ),
            MenuCommand::Paste
            | MenuCommand::SelectAll
            | MenuCommand::GoToStart
            | MenuCommand::GoToEnd => {
                return None;
            }
        };
        (!is_possible).then_some(reason)
    }

    fn run_menu_command(&mut self, ctx: &Context, command: MenuCommand) {
        match command {
            MenuCommand::Stop => self
                .session
                .stop_running_command(|line| show_and_log(&mut self.document, line)),
            MenuCommand::ClearOutput => self.document.clear_output(),
            MenuCommand::Cut => {
                if let Some(text) = self.document.cut() {
                    ctx.copy_text(text);
                    self.view.scroll_to(ScrollTarget::Caret);
                }
            }
            MenuCommand::Copy => {
                if let Some(text) = self.document.selected_text() {
                    ctx.copy_text(text);
                }
            }
            MenuCommand::Paste => match (self.system.read_clipboard)() {
                Ok(text) => {
                    self.document.insert(&text);
                    self.view.scroll_to(ScrollTarget::Caret);
                }
                Err(error) => {
                    println!("shell: no text from the clipboard: {error}");
                    let text = "The clipboard is not available. Try again.";
                    show_and_log(&mut self.document, Line::output(text));
                }
            },
            MenuCommand::SelectAll => self.document.select_all(),
            MenuCommand::SelectWord => {
                self.document.select_word();
                self.view.scroll_to(ScrollTarget::SelectionHead);
            }
            MenuCommand::SelectLine => {
                self.document.select_line();
                self.view.scroll_to(ScrollTarget::SelectionHead);
            }
            MenuCommand::GoToStart => self.view.scroll_to(ScrollTarget::Start),
            MenuCommand::GoToEnd => self.view.scroll_to(ScrollTarget::End),
        }
    }
}

// The tests of the full system read the output of the terminal from the console.
fn show_and_log(document: &mut Document, line: Line) {
    println!("shell: {line}");
    document.push_output(line);
}
