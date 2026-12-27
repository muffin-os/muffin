use std::io;
use std::thread::{self, Scope};

use egui::{Event, Key};
use egui_muffin::{InputSerial, LayerRole, WindowCommand};
use shell_common::{TWO, command_id, launcher_action, notification_action};
use test_clients::{TestWindow, start_program};
use test_guest::{exit_on_error, program_name, report_error};

fn commands() -> Vec<WindowCommand> {
    let labelled_with_id = |id: &str, disabled_reason: Option<&str>| WindowCommand {
        id: id.to_owned(),
        label: id.to_owned(),
        other_names: Vec::new(),
        shortcut: None,
        disabled_reason: disabled_reason.map(str::to_owned),
    };
    vec![
        labelled_with_id(command_id::NEW_WINDOW, None),
        labelled_with_id(command_id::DISABLED_EXPORT, Some("The window is empty")),
    ]
}

fn answer_key(window: &mut TestWindow, key: Key) -> io::Result<()> {
    match key {
        Key::F5 => start_program(TWO)?,
        Key::F7 => window.activate_role(LayerRole::Notification, Some(notification_action::ADD))?,
        Key::F8 => window.toggle_full_screen()?,
        Key::F9 => window.open_menu(),
        Key::F10 => window.activate_role(LayerRole::Launcher, Some(launcher_action::IGNORE))?,
        Key::F11 => window.activate_role(LayerRole::Launcher, Some(launcher_action::REFUSE))?,
        _ => {}
    }
    Ok(())
}

fn run_window<'scope>(
    scope: &'scope Scope<'scope, '_>,
    name: &str,
    cause: Option<InputSerial>,
) -> io::Result<()> {
    let mut window = TestWindow::open(name, cause)?;
    window.app.set_commands(commands())?;
    let mut title = name.to_owned();
    while let Some(events) = window.next_frame()? {
        for event in events {
            match event {
                Event::Key {
                    key, pressed: true, ..
                } => answer_key(&mut window, key)?,
                Event::MouseWheel { .. } => {
                    title.push('+');
                    window.app.set_title(&title, false)?;
                }
                _ => {}
            }
        }
        while let Some(id) = window.app.take_requested_command_id() {
            println!("{name}: command {id}");
            if id == command_id::NEW_WINDOW {
                let new_name = format!("{name}-new");
                let cause = window.app.last_input_serial();
                scope.spawn(move || {
                    report_error(&new_name, run_window(scope, &new_name, cause));
                });
            }
        }
    }
    Ok(())
}

fn main() {
    let name = program_name();
    thread::scope(|scope| exit_on_error(name, run_window(scope, name, None)));
}
