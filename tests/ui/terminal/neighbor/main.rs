//! This program has an empty window beside the terminal, and it starts the terminal.
//! F5 selects the dark theme for the system, and F6 also selects a scale of 150 %.
//! The program prints the theme and the scale in its first frame and after each
//! change of them.

use std::io;
use std::process::Command;

use egui::{Key, Ui};
use muffin_theme::Length;
use muffin_ui::{probe, runtime, style};
use test_guest::{change_settings, exit_on_error, report_error, select_dark_theme};

const NAME: &str = "neighbor";

#[derive(Default)]
struct Neighbor {
    printed_values: Option<String>,
}

impl Neighbor {
    fn show(&mut self, ui: &mut Ui) -> io::Result<()> {
        let appearance = style::appearance(ui.ctx());
        let area = ui.available_rect_before_wrap();
        let margin = appearance.length(Length::Space24);
        probe::widget(ui.ctx(), "neighbor-area", area.shrink(margin));

        let is_first_frame = self.printed_values.is_none();
        let values = format!(
            "theme={} scale={}",
            appearance.theme.name(),
            appearance.scale().factor()
        );
        if self.printed_values.as_ref() != Some(&values) {
            println!("{NAME}: {values}");
            self.printed_values = Some(values);
        }
        if is_first_frame {
            Command::new("/bin/shell").spawn()?;
        }
        if ui.input(|input| input.key_pressed(Key::F5)) {
            select_dark_theme()?;
        }
        if ui.input(|input| input.key_pressed(Key::F6)) {
            change_settings("theme: dark\nscale: 150\n")?;
        }
        Ok(())
    }
}

fn main() {
    let mut neighbor = Neighbor::default();
    let result = runtime::run(NAME, |ui| report_error(NAME, neighbor.show(ui)));
    exit_on_error(NAME, result);
}
