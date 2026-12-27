use std::time::Duration;

use egui_muffin::{Anchor, Bounds, KeyboardMode, Layer, LayerOptions, LayerRole, Placement};
use layer_client::{Panel, run_layer};
use muffin_theme::Role;
use test_guest::exit_on_error;

fn main() {
    let options = LayerOptions {
        role: LayerRole::ShortcutSheet,
        layer: Layer::Overlay,
        placement: Placement {
            bounds: Bounds::WorkArea,
            horizontal: Anchor::Fill,
            vertical: Anchor::Fill,
        },
        keyboard_mode: KeyboardMode::Exclusive,
        fade_time: Duration::ZERO,
    };
    let panel = Panel::new("sheet", Role::SurfaceRaised, Some(Role::AccentBorder));
    exit_on_error("sheet", run_layer(panel, options));
}
