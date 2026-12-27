//! This program has a window beside the settings application, and it starts that
//! application. F5 starts it one more time, at the shortcut that closes a window.
//!
//! The window shows two colors of the theme. The program prints the values that it
//! gets in its first frame and after each change of the settings or of the theme.

use std::process::Command;
use std::sync::Arc;

use egui::{Key, Ui};
use muffin_settings::{Action, Settings};
use muffin_theme::{Focus, Role};
use muffin_ui::style::Appearance;
use muffin_ui::{runtime, style};
use test_guest::{exit_on_error, report_error, show_color_square};

const NAME: &str = "neighbor";

#[derive(Default)]
struct Neighbor {
    printed_appearance: Option<Arc<Appearance>>,
}

impl Neighbor {
    fn show(&mut self, ui: &mut Ui) {
        let appearance = style::appearance(ui.ctx());
        for (name, role) in [
            ("neighbor-surface", Role::Surface),
            ("neighbor-accent", Role::AccentBorder),
        ] {
            // The user works in the other window, but the test needs the color of a
            // window with the focus.
            show_color_square(ui, name, appearance.color(role, Focus::Focused));
        }

        let is_first_frame = self.printed_appearance.is_none();
        if self.printed_appearance.as_ref() != Some(&appearance) {
            print_values(&appearance);
            self.printed_appearance = Some(appearance);
        }
        if is_first_frame {
            start_settings(&[]);
        }
        if ui.input(|input| input.key_pressed(Key::F5)) {
            start_settings(&["--setting", "shortcut.close-window"]);
        }
    }
}

fn print_values(appearance: &Appearance) {
    let Appearance { settings, theme } = appearance;
    println!(
        "{NAME}: theme={} scale={} close-window={} default={}",
        theme.name(),
        settings.scale.factor(),
        settings.shortcuts.get(Action::CloseWindow),
        *settings == Settings::default(),
    );
}

fn start_settings(arguments: &[&str]) {
    let application = Command::new("/bin/settings").args(arguments).spawn();
    report_error(NAME, application.map(drop));
}

fn main() {
    let mut neighbor = Neighbor::default();
    exit_on_error(NAME, runtime::run(NAME, |ui| neighbor.show(ui)));
}
