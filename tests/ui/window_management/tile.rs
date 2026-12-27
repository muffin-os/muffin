use std::{io, thread};

use egui::{Event, Key, PointerButton};
use egui_muffin::{InputSerial, LayerRole};
use test_clients::{TestWindow, start_program};
use test_guest::{change_settings, exit_on_error, program_name, report_error};

const DARK_SCALED_DVORAK: &str = "theme: dark\nscale: 150\nkeyboard.layout: Dvorak\n";

struct Tile {
    window: TestWindow,
    cause_of_late_window: Option<InputSerial>,
}

impl Tile {
    fn answer(&mut self, event: &Event) -> io::Result<()> {
        match event {
            Event::Key {
                key, pressed: true, ..
            } => self.answer_key(*key),
            Event::PointerButton {
                button,
                pressed: true,
                ..
            } => {
                println!("{}: press", self.window.name());
                if *button == PointerButton::Secondary {
                    self.window.open_menu();
                }
                Ok(())
            }
            Event::MouseWheel { .. } => {
                if let Some(input) = self.cause_of_late_window.take() {
                    self.open_second_window("late", Some(input));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn answer_key(&mut self, key: Key) -> io::Result<()> {
        match key {
            Key::F4 => self.cause_of_late_window = self.window.app.last_input_serial(),
            Key::F5 => self.start_next_program()?,
            Key::F6 => self.open_second_window("extra", None),
            Key::F7 => self.open_second_window("answer", self.window.app.last_input_serial()),
            Key::F8 => self.window.toggle_full_screen()?,
            Key::F9 => self.window.open_menu(),
            Key::F10 => self.window.activate_role(LayerRole::Launcher, None)?,
            Key::F11 => self.window.activate_role(LayerRole::Bar, None)?,
            Key::F12 => change_settings(DARK_SCALED_DVORAK)?,
            _ => {}
        }
        Ok(())
    }

    fn start_next_program(&self) -> io::Result<()> {
        start_program(match self.window.name() {
            "wm-one" => "wm-two",
            _ => "wm-three",
        })
    }

    fn open_second_window(&self, suffix: &str, cause: Option<InputSerial>) {
        let name = format!("{}-{suffix}", self.window.name());
        thread::spawn(move || report_error(&name, run(&name, cause)));
    }
}

fn run(name: &str, cause: Option<InputSerial>) -> io::Result<()> {
    let mut tile = Tile {
        window: TestWindow::open(name, cause)?,
        cause_of_late_window: None,
    };
    while let Some(events) = tile.window.next_frame()? {
        for event in &events {
            tile.answer(event)?;
        }
    }
    Ok(())
}

fn main() {
    let name = program_name();
    exit_on_error(name, run(name, None));
}
