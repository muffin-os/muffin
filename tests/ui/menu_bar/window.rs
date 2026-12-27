use std::process::Command;
use std::{io, thread};

use egui::{Key, Ui};
use egui_muffin::{App, WindowOptions};
use muffin_theme::{Focus, Role};
use test_guest::{
    FocusReport, InputReport, change_settings, exit_on_error, fill_surface, light_color,
    pressed_keys, program_name,
};

// The label `Dvorak` has a different width than the label of the default layout. Thus the bar
// prints a new place for it, and the test waits for that line.
const DARK_DVORAK: &str = "theme: dark\nkeyboard.layout: Dvorak\n";
const LARGE_BAR_WITH_MOVED_ITEMS: &str = "scale: 200\n\
                                          menu-bar.start: [clock, workspaces]\n\
                                          menu-bar.center: []\n\
                                          menu-bar.end: [launcher]\n";

fn window_options(program: &str) -> io::Result<WindowOptions> {
    let (title, icon) = match program {
        "notes" => ("Shopping list", "note"),
        "files" => ("Pictures", "folder"),
        _ => return Err(io::Error::other(format!("{program} has no window"))),
    };
    Ok(WindowOptions {
        title: title.to_owned(),
        icon: icon.to_owned(),
        ..WindowOptions::default()
    })
}

fn do_action(program: &'static str, key: Key) -> io::Result<()> {
    match key {
        Key::F5 => Command::new("/bin/files").spawn().map(drop),
        Key::F6 => {
            thread::spawn(move || exit_on_error(program, show_window(program)));
            Ok(())
        }
        Key::F7 => change_settings(DARK_DVORAK),
        Key::F8 => change_settings(LARGE_BAR_WITH_MOVED_ITEMS),
        _ => Ok(()),
    }
}

fn show_window(program: &'static str) -> io::Result<()> {
    let mut app = App::open_with(window_options(program)?)?;
    let mut focus = FocusReport::new(program);
    let mut input = InputReport::new(program);
    while !app.close_requested() {
        let mut keys = Vec::new();
        app.next_frame(|ui: &mut Ui| {
            fill_surface(ui, light_color(Role::Surface, Focus::Focused));
            focus.update(ui);
            input.update(ui);
            keys = pressed_keys(ui);
        })?;
        for key in keys {
            do_action(program, key)?;
        }
    }
    Ok(())
}

fn main() {
    let program = program_name();
    exit_on_error(program, show_window(program));
}
