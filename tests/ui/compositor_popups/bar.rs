use egui::{Vec2, pos2};
use egui_muffin::{KeyboardMode, LayerOptions};
use muffin_theme::{Length, Role};
use popup_client::{Control, ControlSurface};
use test_guest::{exit_on_error, light_length, top_bar};

fn controls(_surface_size: Vec2) -> Vec<Control> {
    vec![Control::new("status", pos2(0.0, 0.0))]
}

fn main() {
    let options = LayerOptions {
        keyboard_mode: KeyboardMode::Never,
        ..top_bar(light_length(Length::SizeRow))
    };
    let bar = ControlSurface::new("bar", Role::SurfaceRaised, controls);
    exit_on_error("bar", bar.run_in_layer(options));
}
