use std::os::unix::net::UnixStream;
use std::time::Duration;
use std::{io, thread};

use compositor_protocol::write_message;
use egui::{Key, Ui};
use egui_muffin::App;
use muffin_notify::{
    Cause, Event, Notification, NotificationKind, Notifier, Request, SOCKET_PATH, Source,
};
use test_guest::{
    FocusReport, change_settings, exit_on_error, pressed_keys, program_name, report_error,
};

fn message() -> Notification {
    Notification {
        title: "Sam Rivera".to_owned(),
        text: "Do you have the muffin recipe?".to_owned(),
        source: Source {
            app_id: "notify-mail".to_owned(),
            name: "Mail".to_owned(),
        },
        kind: NotificationKind::MessageFromPerson,
        is_critical: false,
        action_label: Some("Reply".to_owned()),
        cause: Cause::BackgroundEvent,
    }
}

fn critical_message() -> Notification {
    Notification {
        is_critical: true,
        ..message()
    }
}

fn success() -> Notification {
    Notification {
        title: "The note is in the bin".to_owned(),
        text: "Shopping list".to_owned(),
        source: Source {
            app_id: "notify-notes".to_owned(),
            name: "Notes".to_owned(),
        },
        kind: NotificationKind::Success,
        is_critical: false,
        action_label: Some("Undo".to_owned()),
        cause: Cause::UserCommand,
    }
}

fn info() -> Notification {
    Notification {
        title: "The export is complete".to_owned(),
        kind: NotificationKind::Info,
        action_label: None,
        cause: Cause::BackgroundEvent,
        ..success()
    }
}

fn critical() -> Notification {
    Notification {
        title: "The battery is at 5 %".to_owned(),
        text: "Connect the charger now.".to_owned(),
        source: Source {
            app_id: "power".to_owned(),
            name: "Power".to_owned(),
        },
        kind: NotificationKind::Danger,
        is_critical: true,
        action_label: None,
        cause: Cause::BackgroundEvent,
    }
}

fn send(program: &str, notification: Notification) -> io::Result<Notifier> {
    let mut notifier = Notifier::open()?;
    let id = notifier.show(notification)?;
    println!("{program}: sent {}", id.0);
    Ok(notifier)
}

fn send_and_disconnect(program: &str, notification: Notification) -> io::Result<()> {
    send(program, notification).map(drop)
}

fn send_and_wait_for_action(program: &str, notification: Notification) -> io::Result<()> {
    let Event::ActionActivated(id) = send(program, notification)?.next_event()?;
    println!("{program}: action {}", id.0);
    Ok(())
}

fn send_after_the_list_is_open(program: &str, notification: Notification) -> io::Result<()> {
    // The test opens the list in this time.
    thread::sleep(Duration::from_millis(2500));
    send_and_disconnect(program, notification)
}

fn send_until_the_client_disconnects(program: &str) -> io::Result<()> {
    let stream = UnixStream::connect(SOCKET_PATH)?;
    while write_message(&mut &stream, &Request::Show(info())).is_ok() {}
    println!("{program}: the client ended the connection");
    Ok(())
}

fn store_settings(program: &str, yaml: &str) -> io::Result<()> {
    change_settings(yaml)?;
    println!("{program}: stored the settings");
    Ok(())
}

fn do_action(program: &str, key: Key) -> io::Result<()> {
    match key {
        Key::Num1 => send_and_disconnect(program, critical()),
        Key::Num2 => send_and_wait_for_action(program, success()),
        Key::Num3 => send_and_wait_for_action(program, message()),
        Key::Num4 => send_and_disconnect(program, info()),
        Key::Num5 => send_after_the_list_is_open(program, info()),
        Key::Num6 => send_and_disconnect(program, success()),
        Key::Num7 => send_and_wait_for_action(program, critical_message()),
        Key::Num8 => send_until_the_client_disconnects(program),
        Key::T => store_settings(program, "notification.time: 3\n"),
        Key::Q => store_settings(
            program,
            "notification.time: 30\nnotification.quiet-mode: true\n",
        ),
        Key::L => store_settings(program, "notification.time: 30\nnotification.limit: 1\n"),
        Key::S => store_settings(
            program,
            "theme: dark\nscale: 150\nmotion.reduce: true\nnotification.time: 30\n\
             notification.corner: top-right\n",
        ),
        Key::X => {
            println!("{program}: key X");
            Ok(())
        }
        _ => Ok(()),
    }
}

fn run(program: &'static str) -> io::Result<()> {
    if program == "notify-mail" {
        // The test presses a key before this window opens.
        thread::sleep(Duration::from_millis(500));
    }
    let mut app = App::open()?;
    let mut focus = FocusReport::new(program);
    loop {
        app.next_frame(|ui: &mut Ui| {
            focus.update(ui);
            for key in pressed_keys(ui) {
                // An action can wait for the notifications client, and the window must draw its
                // frames in this time.
                thread::spawn(move || report_error(program, do_action(program, key)));
            }
        })?;
    }
}

fn main() {
    let program = program_name();
    exit_on_error(program, run(program));
}
