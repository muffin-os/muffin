use std::{io, thread};

use egui::Key;
use egui_muffin::{KeyboardMode, Layer, LayerRole, ShellClient};
use shell_common::{NOTIFICATION_COUNT_STATUS_KEY, TWO, TYPING_TIME, notification_action};
use test_clients::{TestLayer, centered_row, start_program};
use test_guest::{exit_on_error, program_name};

fn run(name: &'static str) -> io::Result<()> {
    let options = centered_row(
        LayerRole::Notification,
        Layer::Notification,
        KeyboardMode::OnActivation,
    );
    let mut layer = TestLayer::open(name, options)?;
    let mut client = ShellClient::open()?;
    let mut notification_count = 0;
    loop {
        let input = layer.next_frame(|_| {})?;
        if let Some(activation) = input.activation {
            match activation.action.as_deref() {
                None if notification_count == 0 => layer.app.release_keyboard()?,
                None => layer.app.show(),
                Some(notification_action::ADD) => {
                    notification_count += 1;
                    client.set_status(
                        NOTIFICATION_COUNT_STATUS_KEY,
                        Some(&notification_count.to_string()),
                    )?;
                    layer.app.release_keyboard()?;
                    layer.app.show();
                }
                Some(notification_action::QUIT) => return Ok(()),
                Some(notification_action::SHOW_LATE) => {
                    expect_window_during_typing(&mut client)?;
                    layer.app.show();
                }
                Some(notification_action::SHOW_BEFORE_NEW_WINDOW) => {
                    expect_window_during_typing(&mut client)?;
                    layer.app.release_keyboard()?;
                    layer.app.show();
                    // The surface appears with the next frame, and it must appear before the new
                    // window opens.
                    layer.next_frame(|_| {})?;
                    start_program(TWO)?;
                }
                Some(unknown) => {
                    return Err(io::Error::other(format!("unknown action {unknown:?}")));
                }
            }
        }
        if input.pressed_keys.contains(&Key::Escape) {
            layer.app.hide()?;
        }
    }
}

fn expect_window_during_typing(client: &mut ShellClient) -> io::Result<()> {
    // The activation ended the wait for a new window that the launcher started.
    client.expect_window()?;
    thread::sleep(TYPING_TIME);
    Ok(())
}

fn main() {
    let name = program_name();
    exit_on_error(name, run(name));
}
