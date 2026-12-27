//! This program shows a window with an empty menu row and a page. The page has a
//! button for each of two dialogs: a form that exports a note, and a question
//! before a permanent deletion.
//!
//! The program gives the probe the position of each part of the window that the
//! test examines. It also prints a line for each of these events:
//!
//! - The theme changes between light and dark.
//! - The window gets or loses the focus.
//! - The focus goes to a button or to the text input, and the last line about the
//!   focus names a different control. No line names a radio button or the checkbox.
//! - The user activates a button of the page.
//! - The user confirms or cancels a dialog.
//! - F8 changes the width of the content area.
//! - F9 ends the export.
//!
//! F5 selects the dark theme in the settings file. F6 starts `dialog-strip`, which
//! can take the focus from this window. F7 prints the audit records of the window.
//! F8 makes the content area narrow or wide. F9 ends the export if it runs.

use std::process::{Command, exit};
use std::{fs, io};

use egui::{Key, Rect, Ui, UiBuilder};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::controls::button::Button;
use muffin_ui::controls::checkbox::Checkbox;
use muffin_ui::controls::dialog::{self, Answer, Dialog, RunningCommand, ShownDialog};
use muffin_ui::controls::progress_bar::{Progress, Work};
use muffin_ui::controls::radio_button::{RadioGroup, RadioOption};
use muffin_ui::controls::text_input::TextInput;
use muffin_ui::states::Interaction;
use muffin_ui::{probe, runtime, style, text};
use test_guest::{
    WindowReport, exit_on_error, print_audit_records, report_error, select_dark_theme,
    start_focus_taker,
};

const NAME: &str = "dialog";
const WINDOW: Vec2 = vec2(640.0, 480.0);

// This width is less than `Length::SizeDialogWidth`, so a dialog must fill the content
// area.
const NARROW_CONTENT_WIDTH: f32 = 300.0;

const EXPORTED_FRACTION: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Format {
    Pdf,
    Text,
}

struct Export {
    note_name: String,
    format: Format,
    includes_completed_items: bool,
    running_work: Option<Work>,
}

struct FormParts {
    name: Rect,
    name_label: Option<Rect>,
    format: Rect,
    completed: Rect,
    has_name_focus: bool,
}

enum OpenDialog {
    Export(Export),
    Delete,
}

impl OpenDialog {
    fn is_closed_by(&self, answer: Option<Answer>) -> bool {
        match (self, answer) {
            (_, Some(Answer::Cancel)) | (Self::Delete, Some(Answer::Confirm)) => true,
            (Self::Export(_), Some(Answer::Confirm)) | (_, None) => false,
        }
    }
}

struct DialogFrame {
    answer: Option<Answer>,
    focused_examined_part: Option<&'static str>,
}

struct Demo {
    dialog: Option<OpenDialog>,
    window: WindowReport,
    is_narrow: bool,
    last_printed_focus: Option<&'static str>,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.window.update(ui);
        let content_area = self.show_menu_row(ui);
        self.show_page(ui, content_area);
        self.show_dialog(ui, content_area);
        self.use_function_keys(ui);
    }

    fn show_menu_row(&self, ui: &Ui) -> Rect {
        let ctx = ui.ctx();
        let window = ui.max_rect();
        let row_bottom = window.top() + style::appearance(ctx).length(Length::SizeRow);
        let color = style::color(ctx, Role::SurfaceRaised);
        ui.painter()
            .rect_filled(window.with_max_y(row_bottom), 0.0, color);
        let mut content_area = window.with_min_y(row_bottom);
        if self.is_narrow {
            content_area.max.x = content_area.left() + NARROW_CONTENT_WIDTH;
        }
        probe::widget(ctx, "content", content_area);
        content_area
    }

    fn show_page(&mut self, ui: &mut Ui, content_area: Rect) {
        let padding = style::appearance(ui.ctx()).length(Length::Space16);
        let page = content_area.shrink(padding);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(page));
        ui.horizontal(|ui| {
            let export = self.show_page_button(ui, "open-export", Button::standard("Export…"));
            if export.is_activated {
                self.dialog = Some(OpenDialog::Export(Export::new()));
            }
            let delete = self.show_page_button(ui, "open-delete", Button::standard("Delete…"));
            if delete.is_activated {
                self.dialog = Some(OpenDialog::Delete);
            }
            self.show_page_button(ui, "save", Button::primary("Save"));
        });
        // The dialog covers only a part of this text, so a screenshot shows a person that the
        // dialog is above the page.
        let line = "The market closes at 18:00 on Saturday. ";
        let page_text = text::job(ui.ctx(), line.repeat(16), TextStyle::Body, Role::Text);
        ui.label(page_text);
    }

    fn show_page_button(
        &mut self,
        ui: &mut Ui,
        name: &'static str,
        button: Button<'_>,
    ) -> Interaction {
        let button = button.show(ui);
        probe::widget(ui.ctx(), name, button.response.rect);
        if button.has_focus {
            self.print_new_focus(name);
        }
        if button.is_activated {
            println!("{NAME}: activated {name}");
        }
        button
    }

    fn show_dialog(&mut self, ui: &Ui, content_area: Rect) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let frame = match dialog {
            OpenDialog::Export(export) => export.show(ui, content_area),
            OpenDialog::Delete => show_delete(ui, content_area),
        };
        if dialog.is_closed_by(frame.answer) {
            self.dialog = None;
        }
        if let Some(name) = frame.focused_examined_part {
            self.print_new_focus(name);
        }
    }

    fn print_new_focus(&mut self, name: &'static str) {
        if self.last_printed_focus != Some(name) {
            self.last_printed_focus = Some(name);
            println!("{NAME}: focus {name}");
        }
    }

    fn use_function_keys(&mut self, ui: &Ui) {
        let is_pressed = |key| ui.input(|input| input.key_pressed(key));
        if is_pressed(Key::F5) {
            report_error(NAME, select_dark_theme());
        }
        if is_pressed(Key::F6) {
            report_error(NAME, start_focus_taker());
        }
        if is_pressed(Key::F7) {
            print_audit_records(NAME, ui.ctx());
        }
        if is_pressed(Key::F8) {
            self.is_narrow = !self.is_narrow;
            println!("{NAME}: narrow={}", self.is_narrow);
        }
        if is_pressed(Key::F9)
            && let Some(OpenDialog::Export(export)) = &self.dialog
            && export.running_work.is_some()
        {
            println!("{NAME}: exported {:?}", export.note_name);
            dialog::close(ui.ctx());
            self.dialog = None;
        }
    }
}

impl Export {
    fn new() -> Self {
        Self {
            note_name: "Shopping list".to_owned(),
            format: Format::Pdf,
            includes_completed_items: true,
            running_work: None,
        }
    }

    fn show(&mut self, ui: &Ui, content_area: Rect) -> DialogFrame {
        let running = self.running_work.map(|work| RunningCommand {
            work,
            progress: Progress::Known(EXPORTED_FRACTION),
            message: "The export runs.",
        });
        let reason = self.note_name.is_empty().then_some("Give the note a name.");
        let output = Dialog::primary("Export the note", "Export")
            .action_disabled_reason(reason)
            .running(running)
            .show(ui, content_area, |ui| self.show_form(ui));
        match output.answer() {
            Some(Answer::Confirm) => {
                println!("{NAME}: answer confirm");
                self.running_work = Some(Work::start(ui.ctx()));
            }
            Some(Answer::Cancel) => {
                println!(
                    "{NAME}: answer cancel, runs={}",
                    self.running_work.is_some()
                );
            }
            None => {}
        }
        let shown = output.shown();
        if let Some(shown) = shown {
            shown.body.inner.report_places(ui);
            report_dialog_places(ui, shown);
        }
        DialogFrame {
            answer: output.answer(),
            focused_examined_part: shown.and_then(|shown| {
                let form = &shown.body.inner;
                form.has_name_focus
                    .then_some("name")
                    .or(focused_button(shown))
            }),
        }
    }

    fn show_form(&mut self, ui: &mut Ui) -> FormParts {
        let name = TextInput::new("Name", &mut self.note_name).show(ui);
        let format = dialog::form_row(ui, "Format", |ui| {
            let options = [
                RadioOption::new(Format::Pdf, "PDF"),
                RadioOption::new(Format::Text, "Text"),
            ];
            RadioGroup::new(&options).show(ui, &mut self.format)
        });
        let completed = Checkbox::new("Include the completed items");
        let completed = completed.show(ui, &mut self.includes_completed_items);
        FormParts {
            name: name.rect,
            name_label: name.label,
            format: format.rect,
            completed: completed.rect,
            has_name_focus: name.has_focus(),
        }
    }
}

impl FormParts {
    fn report_places(&self, ui: &Ui) {
        report_places(
            ui,
            [
                ("name", Some(self.name)),
                ("name-label", self.name_label),
                ("format", Some(self.format)),
                ("completed", Some(self.completed)),
            ],
        );
    }
}

fn show_delete(ui: &Ui, content_area: Rect) -> DialogFrame {
    let output = Dialog::danger("Delete 3 notes permanently?", "Delete 3 notes")
        .text("You cannot undo this action.")
        .show(ui, content_area, |_| {});
    match output.answer() {
        Some(Answer::Confirm) => {
            println!("{NAME}: deleted");
            dialog::close(ui.ctx());
        }
        Some(Answer::Cancel) => println!("{NAME}: answer cancel, runs=false"),
        None => {}
    }
    let shown = output.shown();
    if let Some(shown) = shown {
        report_dialog_places(ui, shown);
    }
    DialogFrame {
        answer: output.answer(),
        focused_examined_part: shown.and_then(focused_button),
    }
}

fn report_dialog_places<R>(ui: &Ui, shown: &ShownDialog<R>) {
    report_places(
        ui,
        [
            ("title", Some(shown.body.title.text)),
            ("warning", shown.body.title.warning_icon),
            ("text", shown.body.text),
            ("progress", shown.status.progress_bar()),
            ("reason", shown.status.text()),
            ("action", Some(shown.buttons.action.response.rect)),
            ("cancel", Some(shown.buttons.cancel.response.rect)),
        ],
    );
}

fn focused_button<R>(shown: &ShownDialog<R>) -> Option<&'static str> {
    if shown.buttons.action.has_focus {
        Some("action")
    } else {
        shown.buttons.cancel.has_focus.then_some("cancel")
    }
}

fn report_places<const N: usize>(ui: &Ui, places: [(&str, Option<Rect>); N]) {
    for (name, place) in places {
        if let Some(place) = place {
            probe::widget(ui.ctx(), name, place);
        }
    }
}

fn main() {
    let mut demo = Demo::default();
    if let Err(error) = runtime::run(NAME, WINDOW, |ui| demo.show(ui)) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
