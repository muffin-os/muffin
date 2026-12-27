use std::io;
use std::time::Duration;

use egui_muffin::{
    Anchor, Bounds, KeyboardMode, Layer, LayerOptions, LayerRole, Placement, screen_size_px,
};
use layer_client::{Panel, run_layer};
use muffin_theme::{Length, Role};
use test_guest::{exit_on_error, light_length};

fn run() -> io::Result<()> {
    let (_, screen_height) = screen_size_px()?;
    let options = LayerOptions {
        role: LayerRole::Launcher,
        layer: Layer::Overlay,
        placement: Placement {
            bounds: Bounds::Screen {
                exclusive_zone: None,
            },
            horizontal: Anchor::Center {
                length: light_length(Length::SizeLauncherWidth),
            },
            vertical: Anchor::Start {
                margin: screen_height / 5,
                length: light_length(Length::SizeRowInput),
            },
        },
        keyboard_mode: KeyboardMode::Exclusive,
        fade_time: Duration::ZERO,
    };
    let panel = Panel::new("launcher", Role::SurfaceRaised, Some(Role::AccentBorder));
    run_layer(panel, options)
}

fn main() {
    exit_on_error("launcher", run());
}
