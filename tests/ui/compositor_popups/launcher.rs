use std::time::Duration;

use egui::{Vec2, pos2};
use egui_muffin::{Anchor, Bounds, KeyboardMode, Layer, LayerOptions, LayerRole, Placement};
use muffin_theme::{Length, Role};
use popup_client::{Control, ControlSurface};
use test_guest::{exit_on_error, light_length};

fn controls(_surface_size: Vec2) -> Vec<Control> {
    vec![Control::new("kind", pos2(0.0, 0.0))]
}

fn main() {
    let options = LayerOptions {
        role: LayerRole::Launcher,
        layer: Layer::Overlay,
        placement: Placement {
            bounds: Bounds::WorkArea,
            horizontal: Anchor::Center {
                length: light_length(Length::SizeLauncherWidth),
            },
            vertical: Anchor::Center {
                length: light_length(Length::SizeRowInput),
            },
        },
        keyboard_mode: KeyboardMode::Exclusive,
        fade_time: Duration::ZERO,
    };
    let launcher = ControlSurface::new("launcher", Role::SurfaceRaised, controls);
    exit_on_error("launcher", launcher.run_in_layer(options));
}
