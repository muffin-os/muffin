use egui::{Align2, Id, Key, Rect, Sense, Ui, UiBuilder, Vec2, vec2};
use muffin_settings::{Key as ShortcutKey, KeyCharacter, Modifier, Modifiers, NamedKey, Shortcut};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{self, Availability, ControlRecord, Record};
use muffin_ui::controls::menu::{Command, CommandId, Entry, Menu, MenuRow, Submenu, context_menu};
use muffin_ui::states::Control;
use muffin_ui::{focus_ring, probe, runtime, style};
use test_guest::{WindowReport, exit_on_error, report_error, select_dark_theme};

const NAME: &str = "menu-demo";
const PART_SIZE: Vec2 = vec2(240.0, 28.0);

// Only the first two titles and the `more` icon fit into this width.
const NARROW_ROW_WIDTH: f32 = 160.0;

// All titles fit into this width. When a row with this width is at the right edge of the
// screen, the submenu of the menu `Note` does not fit at the right of its menu.
const ROW_WIDTH_AT_RIGHT_EDGE: f32 = 260.0;

const SETTINGS: Shortcut = ctrl(KeyCharacter::new(',').unwrap());
const QUIT: Shortcut = ctrl(KeyCharacter::new('Q').unwrap());
const NEW: Shortcut = ctrl(KeyCharacter::new('N').unwrap());
const OPEN: Shortcut = ctrl(KeyCharacter::new('O').unwrap());
const DUPLICATE: Shortcut = ctrl(KeyCharacter::new('D').unwrap());
const EXPORT: Shortcut = ctrl(KeyCharacter::new('E').unwrap());
const COPY: Shortcut = ctrl(KeyCharacter::new('C').unwrap());
const RENAME: Shortcut = without_modifiers(NamedKey::F2);
const DELETE: Shortcut = without_modifiers(NamedKey::Delete);

const fn ctrl(key: KeyCharacter) -> Shortcut {
    Shortcut {
        modifiers: Modifiers::one(Modifier::Ctrl),
        key: ShortcutKey::Character(key),
    }
}

const fn without_modifiers(key: NamedKey) -> Shortcut {
    Shortcut {
        modifiers: Modifiers::NONE,
        key: ShortcutKey::Named(key),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arrangement {
    Normal,
    NarrowRow,
    AtRightEdge,
}

impl Arrangement {
    fn toggled(self, other: Self) -> Self {
        if self == other { Self::Normal } else { other }
    }

    fn row_area(self, window: Rect) -> Rect {
        match self {
            Self::Normal => window,
            Self::NarrowRow => window.with_max_x(window.left() + NARROW_ROW_WIDTH),
            Self::AtRightEdge => window.with_min_x(window.right() - ROW_WIDTH_AT_RIGHT_EDGE),
        }
    }
}

enum RecordLog {
    Off,
    On { printed: Vec<Record> },
}

impl RecordLog {
    fn toggle(&mut self) {
        *self = match self {
            Self::Off => Self::On {
                printed: Vec::new(),
            },
            Self::On { .. } => Self::Off,
        };
    }

    fn print_changed_records(&mut self, ui: &Ui) {
        if let Self::On { printed } = self {
            let records = audit::take_records(ui.ctx());
            if *printed != records {
                print_records(&records);
                *printed = records;
            }
        }
    }
}

struct Demo {
    arrangement: Arrangement,
    is_pinned: bool,
    is_selection_menu_enabled: bool,
    has_note_focus: bool,
    window: WindowReport,
    record_log: RecordLog,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.window.update(ui);
        self.use_function_keys(ui);

        let row_area = self.arrangement.row_area(ui.max_rect());
        let mut row_ui = ui.new_child(UiBuilder::new().max_rect(row_area));
        let row = MenuRow::new(&self.menus()).show(&mut row_ui);
        self.run(row.selected_command);
        self.record_log.print_changed_records(ui);

        let gap = style::appearance(ui.ctx()).length(Length::Space24);
        let note = Rect::from_min_size(
            egui::pos2(
                ui.max_rect().right() - PART_SIZE.x - gap,
                row.rect.bottom() + gap,
            ),
            PART_SIZE,
        );
        self.show_note(ui, note);
        let picture = match self.arrangement {
            Arrangement::Normal | Arrangement::NarrowRow => {
                note.translate(vec2(0.0, PART_SIZE.y + gap))
            }
            Arrangement::AtRightEdge => {
                Align2::RIGHT_BOTTOM.align_size_within_rect(PART_SIZE, ui.max_rect())
            }
        };
        self.show_picture(ui, picture);
    }

    fn use_function_keys(&mut self, ui: &Ui) {
        let is_pressed = |key| ui.input(|input| input.key_pressed(key));
        if is_pressed(Key::F5) {
            report_error(NAME, select_dark_theme());
        }
        if is_pressed(Key::F6) {
            self.arrangement = self.arrangement.toggled(Arrangement::NarrowRow);
        }
        if is_pressed(Key::F7) {
            self.record_log.toggle();
        }
        if is_pressed(Key::F8) {
            self.is_selection_menu_enabled = !self.is_selection_menu_enabled;
        }
        if is_pressed(Key::F9) {
            self.arrangement = self.arrangement.toggled(Arrangement::AtRightEdge);
        }
    }

    fn menus(&self) -> [Menu; 4] {
        let folders = Submenu::new(
            "Move to",
            [
                Command::new("move-garden", "Garden").into(),
                Command::new("move-kitchen", "Kitchen").into(),
            ],
        );
        let mut selection = Menu::new("Selection", [Command::new("cut", "Cut").into()]);
        if !self.is_selection_menu_enabled {
            selection = selection.disabled("You did not select a text.");
        }
        [
            Menu::new(
                "Notes",
                [
                    Command::new("settings", "Settings")
                        .view()
                        .shortcut(SETTINGS)
                        .into(),
                    Command::new("quit", "Quit").shortcut(QUIT).into(),
                ],
            ),
            Menu::new(
                "Note",
                [
                    Command::new("new", "New").shortcut(NEW).into(),
                    Command::new("open", "Open…").shortcut(OPEN).into(),
                    Entry::Separator,
                    Command::new("rename", "Rename").shortcut(RENAME).into(),
                    Command::new("duplicate", "Duplicate")
                        .shortcut(DUPLICATE)
                        .into(),
                    folders.into(),
                    Entry::Separator,
                    Command::new("pin", "Pin to the top")
                        .switch(self.is_pinned)
                        .into(),
                    Command::new("restore", "Restore a version…")
                        .disabled("This note has no older version.")
                        .into(),
                    Entry::Separator,
                    Command::new("export", "Export…").shortcut(EXPORT).into(),
                    Command::new("delete", "Delete").shortcut(DELETE).into(),
                ],
            ),
            selection,
            Menu::new("Window", [Command::new("zoom-in", "Zoom in").into()]),
        ]
    }

    fn run(&mut self, command: Option<CommandId>) {
        let Some(command) = command else {
            return;
        };
        println!("{NAME}: command {}", command.as_str());
        if command.as_str() == "pin" {
            self.is_pinned = !self.is_pinned;
        }
    }

    fn show_note(&mut self, ui: &Ui, rect: Rect) {
        let note = Control::new(Id::unique("note"), rect).act_on_release(ui);
        paint_text(ui, rect, "The note that you write");
        if note.has_focus {
            focus_ring::outside(ui.painter(), rect);
        }
        if self.has_note_focus != note.has_focus {
            self.has_note_focus = note.has_focus;
            println!("{NAME}: note focus={}", note.has_focus);
        }
        probe::widget(ui.ctx(), "note", rect);
    }

    fn show_picture(&mut self, ui: &Ui, rect: Rect) {
        let picture = ui.interact(rect, Id::unique("picture"), Sense::hover());
        paint_text(ui, rect, "A picture with a context menu");
        let command = context_menu(ui, &picture, || {
            vec![
                Command::new("copy-picture", "Copy").shortcut(COPY).into(),
                Command::new("delete-picture", "Delete the picture").into(),
            ]
        });
        self.run(command);
        probe::widget(ui.ctx(), "picture", rect);
    }
}

fn paint_text(ui: &Ui, area: Rect, content: &str) {
    test_guest::paint_text(
        ui,
        area,
        Align2::LEFT_TOP,
        content,
        TextStyle::Body,
        Role::Text,
    );
}

fn print_records(records: &[Record]) {
    for record in records {
        match record {
            Record::Label { text, .. } => println!("{NAME}: label {text}"),
            Record::Menus(menus) => {
                let titles: Vec<&str> = menus.iter().map(|menu| menu.title.as_str()).collect();
                println!("{NAME}: menus {titles:?}");
            }
            Record::Control(ControlRecord {
                name,
                availability:
                    Availability::Disabled {
                        reason: Some(reason),
                    },
                ..
            }) => println!("{NAME}: disabled {name}: {reason}"),
            _ => {}
        }
    }
}

fn main() {
    let mut demo = Demo {
        arrangement: Arrangement::Normal,
        is_pinned: true,
        is_selection_menu_enabled: true,
        has_note_focus: false,
        window: WindowReport::new(NAME),
        record_log: RecordLog::Off,
    };
    if let Err(error) = runtime::run(NAME, WINDOW, |ui| demo.show(ui)) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
