use std::time::Duration;
use std::{env, fs, io, thread};

use egui::{Event, Key, Ui};
use egui_muffin::{App, WindowCommand, WindowOptions};
use muffin_theme::{Focus, Role};
use muffin_ui::probe;
use test_guest::{
    FocusReport, InputReport, change_settings, exit_on_error, fill_surface, light_color,
    program_name, report_error, select_dark_theme,
};

const RECENT_ITEMS_FILE: &str = "/var/lib/muffin/launcher-recent";
const NEW_APPLICATION_FILE: &str = "/usr/share/applications/planner.yaml";
const NEW_APPLICATION: &str = "name: Calendar\nexec: /bin/songs\nicon: note\n";

fn commands() -> Vec<WindowCommand> {
    let command = |id: &str, label: &str| WindowCommand {
        id: id.to_owned(),
        label: label.to_owned(),
        other_names: Vec::new(),
        shortcut: None,
        disabled_reason: None,
    };
    vec![
        WindowCommand {
            shortcut: Some("Ctrl+M".to_owned()),
            ..command("mute-sound", "Mute the sound")
        },
        WindowCommand {
            disabled_reason: Some("The list is empty.".to_owned()),
            ..command("mute-list", "Mute the list")
        },
    ]
}

struct Window {
    name: &'static str,
    focus: FocusReport,
    input: InputReport,
}

impl Window {
    fn show(&mut self, ui: &mut Ui) {
        fill_surface(ui, light_color(Role::Surface, Focus::Focused));
        probe::widget(ui.ctx(), self.name, ui.max_rect());
        self.focus.update(ui);
        self.input.update(ui);
        for event in ui.input(|input| input.events.clone()) {
            match event {
                Event::Paste(text) => println!("{}: paste={text}", self.name),
                Event::Key {
                    key, pressed: true, ..
                } => report_error(self.name, self.do_action(key)),
                _ => {}
            }
        }
    }

    fn do_action(&self, key: Key) -> io::Result<()> {
        match key {
            Key::F5 => select_dark_theme(),
            Key::F6 => change_settings("theme: dark\nscale: 150\n"),
            Key::F7 => self.print_recent_items(),
            Key::F8 => {
                fs::write(NEW_APPLICATION_FILE, NEW_APPLICATION)?;
                println!("{}: new application", self.name);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn print_recent_items(&self) -> io::Result<()> {
        for line in fs::read_to_string(RECENT_ITEMS_FILE)?.lines() {
            println!("{}: recent {}", self.name, line.replace('\t', " "));
        }
        println!("{}: end of the recent items", self.name);
        Ok(())
    }
}

fn title_of(program: &str) -> io::Result<&'static str> {
    match program {
        "notes" => Ok("Shopping list"),
        "songs" => Ok("Music"),
        "settings" => Ok("Settings"),
        _ => Err(io::Error::other(format!("{program} has no title"))),
    }
}

fn run(name: &'static str) -> io::Result<()> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    println!("{name}: arguments={arguments:?}");
    if name == "songs" {
        // The test types some text before this window opens.
        thread::sleep(Duration::from_millis(500));
    }
    let mut app = App::open_with(WindowOptions {
        title: title_of(name)?.to_owned(),
        ..WindowOptions::default()
    })?;
    app.set_commands(commands())?;
    probe::install(app.context(), name);
    let mut window = Window {
        name,
        focus: FocusReport::new(name),
        input: InputReport::new(name),
    };
    while !app.close_requested() {
        app.next_frame(|ui| window.show(ui))?;
        probe::frame_shown(app.context(), app.window_rect());
        while let Some(command) = app.take_requested_command_id() {
            println!("{name}: command {command}");
        }
    }
    println!("{name}: closes");
    Ok(())
}

fn main() {
    let name = program_name();
    exit_on_error(name, run(name));
}
