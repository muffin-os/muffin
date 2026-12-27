use std::io;
use std::time::Duration;

use egui::Key;
use egui_muffin::{
    Anchor, Bounds, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole, Placement,
};
use muffin_theme::Length;
use test_guest::{FocusReport, exit_on_error, light_length, pressed_keys};

const NAME: &str = "frame-launcher";

fn options() -> LayerOptions {
    LayerOptions {
        role: LayerRole::Launcher,
        layer: Layer::Overlay,
        placement: Placement {
            bounds: Bounds::WorkArea,
            // The test examines the frames of two windows while this surface is visible. At the
            // left, it covers no part of a frame.
            horizontal: Anchor::Start {
                margin: light_length(Length::SizeSidebarMin),
                length: light_length(Length::SizeSidebarMax),
            },
            vertical: Anchor::Center {
                length: light_length(Length::SizeRowInput),
            },
        },
        keyboard_mode: KeyboardMode::Exclusive,
        fade_time: Duration::ZERO,
    }
}

fn run() -> io::Result<()> {
    let mut app = LayerApp::open(options())?;
    let mut focus_report = FocusReport::new(NAME);
    app.next_frame(|ui| focus_report.update(ui))?;
    println!("{NAME}: ready");
    loop {
        let mut keys = Vec::new();
        app.next_frame(|ui| {
            focus_report.update(ui);
            keys.extend(pressed_keys(ui));
        })?;
        if app.take_activation().is_some() {
            app.show();
        }
        if keys.contains(&Key::Escape) {
            app.hide()?;
        }
    }
}

fn main() {
    exit_on_error(NAME, run());
}
