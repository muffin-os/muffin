use std::time::Duration;
use std::{io, mem};

use egui::{Event, Key};
use egui_muffin::{
    Anchor, Bounds, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole, Placement, ShellClient,
    ShellView,
};
use muffin_theme::{Length, Role};
use muffin_ui::style;
use muffin_ui::theme_source::ThemeSource;
use test_guest::{exit_on_error, fill_surface, light_length};

const NAME: &str = "app-frame-launcher";

fn options_in_center_of_work_area() -> LayerOptions {
    let centered = |length| Anchor::Center {
        length: light_length(length),
    };
    LayerOptions {
        role: LayerRole::Launcher,
        layer: Layer::Overlay,
        placement: Placement {
            bounds: Bounds::WorkArea,
            horizontal: centered(Length::SizeLauncherWidth),
            vertical: centered(Length::SizeRowInput),
        },
        keyboard_mode: KeyboardMode::Exclusive,
        fade_time: Duration::ZERO,
    }
}

fn request_commands(view: &ShellView, client: &mut ShellClient, typed: &str) -> io::Result<()> {
    let state = view.state();
    let focused = state.snapshot.focused_window.as_ref();
    let focused = focused.ok_or_else(|| io::Error::other("no window has the focus"))?;
    for command in typed.split_whitespace() {
        println!("{NAME}: requests {command}");
        client.run_command(focused.id, command)?;
    }
    Ok(())
}

fn run() -> io::Result<()> {
    let mut app = LayerApp::open(options_in_center_of_work_area())?;
    style::apply(app.context(), ThemeSource::system().load());
    let view = app.subscribe_to_shell()?;
    let mut client = ShellClient::open()?;
    let mut typed = String::new();
    loop {
        let mut events = Vec::new();
        app.next_frame(|ui| {
            let color = style::color(ui.ctx(), Role::SurfaceRaised);
            fill_surface(ui, color);
            ui.input(|input| events.extend_from_slice(&input.events));
        })?;
        if app.take_activation().is_some() {
            app.show();
        }
        for event in events {
            match event {
                Event::Text(text) => typed.push_str(&text),
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    ..
                } => request_commands(&view, &mut client, &mem::take(&mut typed))?,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => app.hide()?,
                _ => {}
            }
        }
    }
}

fn main() {
    exit_on_error(NAME, run());
}
