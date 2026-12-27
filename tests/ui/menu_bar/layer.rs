use std::io;
use std::time::Duration;

use egui::{Key, Ui};
use egui_muffin::{
    ActivateEvent, Anchor, Bounds, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole,
    Placement, ShellClient,
};
use muffin_theme::{Focus, Length, Role};
use test_guest::{
    FocusReport, exit_on_error, fill_surface, light_color, light_length, pressed_keys, program_name,
};

const NOTIFICATION_COUNT: &str = "2";

fn options(program: &str) -> io::Result<LayerOptions> {
    let (role, layer, keyboard_mode) = match program {
        "test-launcher" => (LayerRole::Launcher, Layer::Overlay, KeyboardMode::Exclusive),
        "test-notifications" => (
            LayerRole::Notification,
            Layer::Notification,
            KeyboardMode::OnActivation,
        ),
        _ => return Err(io::Error::other(format!("{program} has no layer surface"))),
    };
    Ok(LayerOptions {
        role,
        layer,
        placement: Placement {
            bounds: Bounds::WorkArea,
            horizontal: Anchor::Center {
                length: light_length(Length::SizeNotificationWidth),
            },
            vertical: Anchor::Center {
                length: light_length(Length::SizeNotificationHeight),
            },
        },
        keyboard_mode,
        fade_time: Duration::ZERO,
    })
}

fn print_activation(program: &str, activation: &ActivateEvent) {
    let ActivateEvent { action, anchor } = activation;
    match anchor {
        Some(place) => println!(
            "{program}: activated at x={} y={} w={} h={} action={action:?}",
            place.x, place.y, place.width, place.height
        ),
        None => println!("{program}: activated without an anchor action={action:?}"),
    }
}

fn run(program: &str) -> io::Result<()> {
    let options = options(program)?;
    let mut app = LayerApp::open(options)?;
    let mut client = ShellClient::open()?;
    if options.role == LayerRole::Notification {
        client.set_status("notifications.count", Some(NOTIFICATION_COUNT))?;
    }
    let mut focus = FocusReport::new(program);
    let mut show = |ui: &mut Ui| {
        fill_surface(ui, light_color(Role::SurfaceRaised, Focus::Focused));
        focus.update(ui);
        pressed_keys(ui)
    };
    app.next_frame(|ui| drop(show(ui)))?;
    println!("{program}: ready");
    loop {
        let mut keys = Vec::new();
        app.next_frame(|ui| keys = show(ui))?;
        if let Some(activation) = app.take_activation() {
            print_activation(program, &activation);
            app.show();
        }
        if keys.contains(&Key::Escape) {
            app.hide()?;
            println!("{program}: hidden");
        }
    }
}

fn main() {
    let program = program_name();
    exit_on_error(program, run(program));
}
