//! This program is a notes application with all areas of an application window.
//!
//! The frame of the toolkit gives the probe the position of each area. The program
//! prints a line for each of these events:
//!
//! - The size of the window changes.
//! - The theme changes between light and dark.
//! - The user starts a command of the application.
//! - The application ends without an error.
//! - An error occurs.
//!
//! F5 selects the dark theme in the settings file. F6 starts `app-frame-strip`, which
//! makes the window smaller. Each use of F6 selects the next size of [`SIZES`], and
//! after the last one, the window is large again. The first use changes the size only
//! one time, because no earlier strip ends. F7 prints the names of the toolbar
//! controls and of the primary buttons, the messages, and the titles of the menus that
//! the audit gets. F8 adds a menu with a title that the design does not permit, and the
//! frame then prints an error.

use std::process::{Child, Command as Process, exit};
use std::{fs, io, mem};

use egui::{Align, Id, Key, Layout, Rect, Ui, UiBuilder, Vec2};
use muffin_settings::{Key as ShortcutKey, KeyCharacter, Modifier, Modifiers, Shortcut};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::app::{
    AppFrame, Content, Menus, SidebarOutcome, Toolbar, ToolbarButton, empty_view, paragraph,
    take_shortcut,
};
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::button::Button;
use muffin_ui::controls::list::{List, ListState, Row};
use muffin_ui::controls::menu::{Command, Entry, Menu, Submenu};
use muffin_ui::controls::toggle::Toggle;
use muffin_ui::icons::Icon;
use muffin_ui::writing::TextKind;
use muffin_ui::{probe, runtime, style, text};
use test_guest::{WindowReport, exit_on_error, report_error, select_dark_theme};

const NAME: &str = "app-frame";

const NEW: Shortcut = Shortcut {
    modifiers: Modifiers::one(Modifier::Ctrl),
    key: ShortcutKey::Character(KeyCharacter::new('N').unwrap()),
};

#[derive(Clone, Copy)]
enum Extent {
    Full,
    Pixels(f32),
}

impl Extent {
    fn strip_depth_px(self, full_px: f32) -> Option<f32> {
        match self {
            Self::Full => None,
            Self::Pixels(pixels) => Some(full_px - pixels),
        }
    }
}

#[derive(Clone, Copy)]
struct WindowSize {
    width: Extent,
    height: Extent,
}

impl WindowSize {
    const SEQUENCE: [Self; 6] = [
        Self::with_width(400.0),
        Self::with_width(1000.0),
        Self::with_width(600.0),
        Self::with_width(240.0),
        Self {
            width: Extent::Pixels(100.0),
            height: Extent::Pixels(60.0),
        },
        Self {
            width: Extent::Full,
            height: Extent::Full,
        },
    ];

    const fn with_width(pixels: f32) -> Self {
        Self {
            width: Extent::Pixels(pixels),
            height: Extent::Full,
        }
    }

    fn start_strips(self, full_size_px: Vec2) -> io::Result<Vec<Child>> {
        let depths_px = [
            ("right", self.width.strip_depth_px(full_size_px.x)),
            ("bottom", self.height.strip_depth_px(full_size_px.y)),
        ];
        depths_px
            .into_iter()
            .filter_map(|(edge, depth_px)| Some(start_strip(edge, depth_px?)))
            .collect()
    }
}

const NOTES: [&str; 5] = [
    "Shopping list",
    "Meeting on 21 Dec",
    "Ideas for the garden",
    "Books to read",
    "Recipe for muffins",
];

struct MeasuredSizes {
    full_px: Vec2,
    printed_px: Vec2,
}

impl MeasuredSizes {
    fn print_first(size_px: Vec2) -> Self {
        print_size(size_px);
        Self {
            full_px: size_px,
            printed_px: size_px,
        }
    }

    fn print_change(&mut self, size_px: Vec2) {
        if self.printed_px != size_px {
            self.printed_px = size_px;
            print_size(size_px);
        }
    }
}

struct Demo {
    notes: ListState<&'static str>,
    query: String,
    shows_dates: bool,
    is_all_selected: bool,
    has_delete_dialog: bool,
    /// The text at the start of the status line.
    status: String,
    window: WindowReport,
    measured_sizes: Option<MeasuredSizes>,
    next_size_index: usize,
    strips: Vec<Child>,
}

impl Demo {
    fn new() -> Self {
        let mut notes = ListState::new();
        notes.select(NOTES[0]);
        Self {
            notes,
            query: String::new(),
            shows_dates: true,
            is_all_selected: false,
            has_delete_dialog: false,
            status: String::new(),
            window: WindowReport::new(NAME),
            measured_sizes: None,
            next_size_index: 0,
            strips: Vec::new(),
        }
    }

    fn opened_note(&self) -> &'static str {
        let opened = NOTES.iter().find(|note| self.notes.is_selected(note));
        opened.unwrap_or(&NOTES[0])
    }

    fn menus(&self) -> Menus {
        let command = |id: &'static str, label: &str| Command::new(id, label);
        let sort_by = Submenu::new(
            "Sort by",
            [
                command("sort-name", "Name").switch(true).into(),
                command("sort-date", "Date").switch(false).into(),
            ],
        );
        let menus = Menus::new("Notes")
            .document(Menu::new(
                "Note",
                [
                    command("new", "New").shortcut(NEW).into(),
                    command("rename", "Rename").into(),
                    command("restore", "Restore a version…")
                        .disabled("This note has no older version.")
                        .into(),
                ],
            ))
            .selection([command("select-all", "Select all").into()])
            .window(
                [
                    command("zoom-in", "Zoom in").into(),
                    command("zoom-out", "Zoom out").into(),
                    Entry::Separator,
                ],
                [sort_by.into()],
            );
        if self.has_forbidden_menu {
            menus.other(Menu::new("Tools", [command("count", "Count").into()]))
        } else {
            menus
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        self.window.update(ui);
        self.update_status();
        let size_px = ui.ctx().content_rect().size() * ui.ctx().pixels_per_point();
        let sizes = self
            .measured_sizes
            .get_or_insert_with(|| MeasuredSizes::print_first(size_px));
        sizes.print_change(size_px);
        let full_size_px = sizes.full_px;
        let output = AppFrame::new(self.menus(), Content::text(Self::show_note))
            .title(self.opened_note(), false)
            .toolbar(Self::show_toolbar)
            .tab_strip(Self::show_tab_strip)
            .sidebar(Self::show_sidebar)
            .status_line(format!("{} notes", NOTES.len()), "Saved")
            .settings(Self::show_settings)
            .show(ui, self);
        if let Some(command) = &output.command {
            println!("{NAME}: command {}", command.as_str());
        }
        if take_shortcut(ui, NEW) {
            println!("{NAME}: command new");
        }
        if self.has_delete_dialog {
            self.show_delete_dialog(ui, output.content_area);
        }
        self.use_function_keys(ui, full_size_px);
    }

    fn show_delete_dialog(&mut self, ui: &Ui, content_area: Rect) {
        let answer = Dialog::danger("Delete the note permanently?", "Delete the note")
            .text("You cannot undo this action.")
            .show(ui, content_area, |_| {})
            .answer;
        if answer == Some(Answer::Confirm) {
            dialog::close(ui.ctx());
        }
        if answer.is_some() {
            self.has_delete_dialog = false;
            println!("{NAME}: dialog closed");
        }
    }

    fn update_status(&mut self) {
        let status = self.current_status();
        if self.status != status {
            println!("{NAME}: status {status}");
            self.status = status;
        }
    }

    fn show_toolbar(&mut self, mut toolbar: Toolbar<'_>) {
        let new = ToolbarButton::new(Icon::Plus, "New").shortcut(NEW);
        let button = toolbar.button(new);
        probe::widget(&button.response.ctx, "new", button.response.rect);
        if button.is_activated {
            println!("{NAME}: command new");
        }
        let search = toolbar.search("Search the notes", &mut self.query);
        probe::widget(&search.response.ctx, "search", search.rect);
    }

    fn show_tab_strip(&mut self, ui: &mut Ui) {
        let place = ui.max_rect();
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(place)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.add_space(style::appearance(ui.ctx()).length(Length::Space12));
                ui.label(text::job(ui.ctx(), "Text", TextStyle::Body, Role::Text));
            },
        );
    }

    fn show_sidebar(&mut self, ui: &mut Ui) -> SidebarOutcome {
        let rows = NOTES.map(|note| Row::new(note, note));
        let list = List::new(Id::unique("notes"), &rows, "There are no notes.").single_selection();
        let opened = list.show(ui, &mut self.notes).opened;
        if let Some((_, row)) = self.notes.visible_rows().first() {
            probe::widget(ui.ctx(), "first-note", *row);
        }
        if opened.is_some() {
            SidebarOutcome::ItemOpened
        } else {
            SidebarOutcome::NothingOpened
        }
    }

    fn show_note(&mut self, ui: &mut Ui) {
        let note = self.opened_note();
        let heading = ui.label(text::job(ui.ctx(), note, TextStyle::Heading, Role::Text));
        probe::widget(ui.ctx(), "heading", heading.rect);
        if note != NOTES[0] {
            empty_view(ui, "This note is empty. Select a different note.");
            return;
        }
        if self.shows_dates {
            let date = "Edited today at 14:30";
            ui.label(text::job(
                ui.ctx(),
                date,
                TextStyle::Caption,
                Role::TextMuted,
            ));
        }
        paragraph(
            ui,
            "The market closes at 18:00 on Saturday. Ask Sam for the blueberry recipe, and \
             buy flour, butter, and baking powder before the weekend.",
        );
        let print = Button::primary("Print").show(ui);
        probe::widget(ui.ctx(), "print", print.response.rect);
        if print.is_activated {
            println!("{NAME}: command print");
        }
    }

    fn show_settings(&mut self, ui: &mut Ui) {
        Toggle::new("Show the date").show(ui, &mut self.shows_dates);
    }

    fn use_function_keys(&mut self, ui: &Ui, full_size_px: Vec2) {
        let is_pressed = |key| ui.input(|input| input.key_pressed(key));
        if is_pressed(Key::F5) {
            report_error(NAME, select_dark_theme());
        }
        // If the size changed on the press, the release would be an event after the new size.
        // The test must see the frame that egui draws without such an event.
        if ui.input(|input| input.key_released(Key::F6)) {
            report_error(NAME, self.select_next_size(full_size_px));
        }
        if is_pressed(Key::F7) {
            print_records(audit::take_records(ui.ctx()));
        }
        if is_pressed(Key::F8) {
            self.has_forbidden_menu = true;
        }
    }

    fn select_next_size(&mut self, full_size_px: Vec2) -> io::Result<()> {
        let sizes = WindowSize::SEQUENCE;
        let size = sizes[self.next_size_index];
        self.next_size_index = (self.next_size_index + 1) % sizes.len();
        let old_strips = mem::take(&mut self.strips);
        self.strips = size.start_strips(full_size_px)?;
        stop_strips(old_strips)
    }
}

fn print_size(size_px: Vec2) {
    println!("{NAME}: size w={} h={}", size_px.x, size_px.y);
}

fn start_strip(edge: &str, depth_px: f32) -> io::Result<Child> {
    Process::new("/bin/app-frame-strip")
        .args([edge, &depth_px.to_string()])
        .spawn()
}

fn stop_strips(strips: Vec<Child>) -> io::Result<()> {
    for mut strip in strips {
        strip.kill()?;
        strip.wait()?;
    }
    Ok(())
}

fn print_records(records: Vec<Record>) {
    for record in records {
        match record {
            Record::ToolbarControl { name } => println!("{NAME}: toolbar control {name}"),
            Record::Label {
                kind: TextKind::Message,
                text,
            } => println!("{NAME}: message {text}"),
            Record::PrimaryButton { label, .. } => println!("{NAME}: primary button {label}"),
            Record::Menus(menus) => {
                let titles: Vec<_> = menus.iter().map(|menu| &menu.title).collect();
                println!("{NAME}: menus {titles:?}");
            }
            _ => {}
        }
    }
    println!("{NAME}: end of records");
}

fn main() {
    let mut demo = Demo::new();
    let result = runtime::run_application(NAME, Icon::Note, |ui| demo.show(ui));
    exit_on_error(NAME, result);
    report_error(NAME, stop_strips(demo.strips));
    println!("{NAME}: quit");
}
