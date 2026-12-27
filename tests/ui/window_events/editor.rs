use std::process::Command;
use std::time::Duration;
use std::{io, thread};

use egui::{CentralPanel, Event, FontId, Frame, Key, TextEdit, Ui};
use egui_muffin::{App, WindowCommand, WindowOptions};
use muffin_theme::{Focus, Role};
use muffin_ui::probe;
use test_guest::{exit_on_error, light_color};

const TEXT_SIZE: f32 = 48.0;
const MARGIN: i8 = 24;
const HANG_KEY: Key = Key::F9;
// This time must be longer than the time between two `Ping` events and the time limit for the
// answer together. If it is not, the compositor does not see that the client hangs.
const HANG_TIME: Duration = Duration::from_secs(5);

pub struct Editor {
    pub name: &'static str,
    pub background: Role,
    pub program_after_first_frame: Option<&'static str>,
}

impl Editor {
    pub fn run(&self) {
        exit_on_error(self.name, self.show_window());
    }

    fn show_window(&self) -> io::Result<()> {
        let name = self.name;
        let mut app = App::open_with(WindowOptions {
            title: name.to_owned(),
            app_id: "editor".to_owned(),
            icon: "window".to_owned(),
        })?;
        app.set_commands(vec![WindowCommand {
            id: "save".to_owned(),
            label: "Save".to_owned(),
            other_names: vec!["Write".to_owned()],
            shortcut: Some("Ctrl+S".to_owned()),
            disabled_reason: None,
        }])?;

        let mut text = String::new();
        app.next_frame(|ui| self.show_text_field(ui, &mut text))?;
        probe::print_widget(name, name, app.window_rect());
        if let Some(program) = self.program_after_first_frame {
            Command::new(program).spawn()?;
        }
        loop {
            let previous_text = text.clone();
            app.next_frame(|ui| self.show_text_field(ui, &mut text))?;
            if text != previous_text {
                println!("{name}: text={text}");
            }
            app.set_title(name, !text.is_empty())?;
            let (has_copied, should_hang) = app.context().input(|input| {
                (
                    input.events.contains(&Event::Copy),
                    input.key_pressed(HANG_KEY),
                )
            });
            if has_copied {
                println!("{name}: copied");
            }
            if should_hang {
                println!("{name}: hangs");
                thread::sleep(HANG_TIME);
            }
        }
    }

    fn show_text_field(&self, ui: &mut Ui, text: &mut String) {
        let background = light_color(self.background, Focus::Focused);
        CentralPanel::default()
            .frame(Frame::NONE.fill(background).inner_margin(MARGIN))
            .show(ui, |ui| {
                ui.add(
                    TextEdit::singleline(text)
                        .font(FontId::proportional(TEXT_SIZE))
                        .text_color(light_color(Role::Text, Focus::Focused))
                        .frame(Frame::NONE)
                        .desired_width(f32::INFINITY),
                )
                .request_focus();
            });
    }
}
