use egui_muffin::{Anchor, Bounds, KeyboardMode, Layer, LayerOptions, LayerRole, Placement};
use layer_client::{Panel, run_layer};
use muffin_theme::{Base, Length, Role, Theme};
use test_guest::{exit_on_error, light_length};

fn main() {
    let margin = light_length(Length::Space12);
    let options = LayerOptions {
        role: LayerRole::Notification,
        layer: Layer::Notification,
        placement: Placement {
            bounds: Bounds::Screen {
                exclusive_zone: None,
            },
            horizontal: Anchor::Start {
                margin,
                length: light_length(Length::SizeNotificationWidth),
            },
            vertical: Anchor::End {
                margin,
                length: light_length(Length::SizeNotificationHeight),
            },
        },
        keyboard_mode: KeyboardMode::OnActivation,
        fade_time: Theme::built_in(Base::Light).times().fade,
    };
    let panel = Panel::new("notification", Role::SurfaceRaised, None);
    exit_on_error("notification", run_layer(panel, options));
}
