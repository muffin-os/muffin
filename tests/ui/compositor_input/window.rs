use std::io;
use std::process::Command;

use egui::{Align, CentralPanel, Event, Frame, Key, Layout, Pos2, RichText, Ui};
use egui_muffin::App;
use muffin_theme::Role;
use muffin_ui::{probe, style};
use test_guest::{FocusReport, TextReport, change_settings, exit_on_error, light_color};

const TEXT_SIZE: f32 = 48.0;
// The test examines the color of a corner of the window, so the text is not at the edge.
const TEXT_MARGIN: i8 = 32;

const CHANGE_SETTINGS_KEY: Key = Key::F5;

struct InputWindow {
    name: &'static str,
    focus_report: FocusReport,
    text_report: TextReport,
}

impl InputWindow {
    fn ui(&mut self, ui: &mut Ui) {
        self.focus_report.update(ui);
        ui.input(|input| {
            for event in &input.events {
                self.report_event(event);
            }
        });
        let focus = style::window_focus(ui.ctx());
        CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(light_color(Role::Accent, focus))
                    .inner_margin(TEXT_MARGIN),
            )
            .show(ui, |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(
                        RichText::new(self.text_report.text())
                            .size(TEXT_SIZE)
                            .color(light_color(Role::OnAccent, focus)),
                    );
                });
            });
    }

    fn report_event(&mut self, event: &Event) {
        self.text_report.record(event);
        let name = self.name;
        match event {
            Event::PointerMoved(Pos2 { x, y }) => println!("{name}: pointer={x},{y}"),
            Event::PointerButton {
                pos: Pos2 { x, y },
                pressed,
                ..
            } => {
                let action = if *pressed { "press" } else { "release" };
                println!("{name}: {action}={x},{y}");
            }
            Event::PointerGone => println!("{name}: pointer left"),
            _ => {}
        }
    }
}

/// Shows the window until the user presses `Esc`. Starts `program_at_first_focus` one time, after
/// a frame with the focus is on the screen.
pub fn run(name: &'static str, program_at_first_focus: Option<&'static str>) {
    exit_on_error(name, show_window(name, program_at_first_focus));
}

fn show_window(
    name: &'static str,
    mut program_at_first_focus: Option<&'static str>,
) -> io::Result<()> {
    let mut app = App::open()?;
    let mut window = InputWindow {
        name,
        focus_report: FocusReport::new(name),
        text_report: TextReport::new(name),
    };
    app.next_frame(|ui| window.ui(ui))?;
    probe::print_widget(name, name, app.window_rect());
    loop {
        if app.context().input(|input| input.key_pressed(Key::Escape)) {
            println!("{name}: closing");
            return Ok(());
        }
        if app.take_config_changed() {
            println!("{name}: config changed");
        }
        if window.focus_report.has_focus()
            && let Some(program) = program_at_first_focus.take()
        {
            Command::new(program).spawn()?;
        }
        if app
            .context()
            .input(|input| input.key_pressed(CHANGE_SETTINGS_KEY))
        {
            change_settings("theme: light\n")?;
        }
        app.next_frame(|ui| window.ui(ui))?;
    }
}
