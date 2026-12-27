use egui::{Key, Ui};
use muffin_settings::Shortcut;
use muffin_ui::app::{AppFrame, Content, Menus, paragraph};
use muffin_ui::controls::menu::{Command, Menu};
use muffin_ui::icons::Icon;
use muffin_ui::runtime;
use test_guest::{FocusReport, change_settings, exit_on_error, report_error};

const NAME: &str = "sheet-notes";
const DARK_WITH_THREE_KEYS_FOR_CLOSE: &str = "theme: dark\nshortcut.close-window: Super+Ctrl+W\n";

struct Notes {
    focus: FocusReport,
}

impl Notes {
    fn show(&mut self, ui: &mut Ui) {
        self.focus.update(ui);
        AppFrame::new(menus(), Content::text(Self::show_note))
            .title("Shopping list", false)
            .show(ui, self);
        if ui.input(|input| input.key_pressed(Key::F5)) {
            report_error(NAME, change_settings(DARK_WITH_THREE_KEYS_FOR_CLOSE));
        }
    }

    fn show_note(&mut self, ui: &mut Ui) {
        paragraph(ui, "Buy flour, butter, and baking powder.");
    }
}

fn menus() -> Menus {
    let shortcut = |keys: &str| -> Shortcut { keys.parse().expect("the shortcut is valid") };
    Menus::new("Notes").document(Menu::new(
        "Note",
        [
            Command::new("new", "New")
                .shortcut(shortcut("Ctrl+N"))
                .into(),
            Command::new("rename", "Rename").into(),
            Command::new("print", "Print…")
                .shortcut(shortcut("Ctrl+Shift+P"))
                .into(),
        ],
    ))
}

fn main() {
    let mut notes = Notes {
        focus: FocusReport::new(NAME),
    };
    let result = runtime::run_application(NAME, Icon::Note, |ui| notes.show(ui));
    exit_on_error(NAME, result);
}
