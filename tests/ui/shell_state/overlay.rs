use std::time::Duration;
use std::{io, thread};

use egui::Key;
use egui_muffin::{KeyboardMode, Layer, LayerRole, ShellClient, ShellView};
use shell_common::{LAUNCHER, SHEET, TWO, TYPING_TIME, launcher_action, notification_action};
use test_clients::{TestLayer, centered_row, start_program};
use test_guest::{exit_on_error, program_name};

struct Overlay {
    layer: TestLayer,
    view: ShellView,
    client: ShellClient,
}

impl Overlay {
    fn answer_key(&mut self, key: Key) -> io::Result<()> {
        match key {
            Key::Escape => self.layer.app.hide()?,
            Key::Enter => self.give_keyboard_to_focused_window()?,
            Key::F4 => {
                self.expect_window_and_hide()?;
                self.layer.activate_role(
                    LayerRole::Notification,
                    Some(notification_action::SHOW_BEFORE_NEW_WINDOW),
                )?;
            }
            Key::F5 => {
                self.expect_window_and_hide()?;
                thread::sleep(TYPING_TIME);
                start_program(TWO)?;
            }
            Key::F6 => self.expect_window_and_hide()?,
            Key::F7 => {
                self.expect_window_and_hide()?;
                self.give_keyboard_to_focused_window()?;
            }
            Key::F8 => {
                self.expect_window_and_hide()?;
                let active = self.view.state().snapshot.active_workspace;
                self.client.go_to_workspace(active)?;
            }
            Key::F9 => {
                self.expect_window_and_hide()?;
                self.layer.activate_role(LayerRole::Bar, None)?;
            }
            Key::F10 => {
                self.expect_window_and_hide()?;
                self.layer.app.show();
            }
            Key::F11 => {
                self.expect_window_and_hide()?;
                self.layer.activate_role(LayerRole::Launcher, None)?;
                self.client.expect_window()?;
            }
            Key::F12 => {
                self.expect_window_and_hide()?;
                self.layer.activate_role(
                    LayerRole::Notification,
                    Some(notification_action::SHOW_LATE),
                )?;
            }
            _ => {}
        }
        Ok(())
    }

    fn expect_window_and_hide(&mut self) -> io::Result<()> {
        self.client.expect_window()?;
        self.layer.app.hide()
    }

    fn give_keyboard_to_focused_window(&mut self) -> io::Result<()> {
        if let Some(focused) = &self.view.state().snapshot.focused_window {
            self.client.focus_window(focused.id)?;
        }
        Ok(())
    }
}

fn run(name: &'static str) -> io::Result<()> {
    let (role, time_until_visible) = match name {
        LAUNCHER => (LayerRole::Launcher, TYPING_TIME),
        SHEET => (LayerRole::ShortcutSheet, Duration::ZERO),
        _ => return Err(io::Error::other("no overlay has this name")),
    };
    let options = centered_row(role, Layer::Overlay, KeyboardMode::Exclusive);
    let mut layer = TestLayer::open(name, options)?;
    let mut overlay = Overlay {
        view: layer.app.subscribe_to_shell()?,
        client: ShellClient::open()?,
        layer,
    };
    loop {
        let input = overlay.layer.next_frame(|_| {})?;
        if let Some(activation) = input.activation {
            match activation.action.as_deref() {
                None => {
                    thread::sleep(time_until_visible);
                    overlay.layer.app.show();
                }
                Some(launcher_action::REFUSE) => overlay.layer.app.release_keyboard()?,
                Some(launcher_action::IGNORE) => {}
                Some(unknown) => {
                    return Err(io::Error::other(format!("unknown action {unknown:?}")));
                }
            }
        }
        for key in input.pressed_keys {
            overlay.answer_key(key)?;
        }
    }
}

fn main() {
    let name = program_name();
    exit_on_error(name, run(name));
}
