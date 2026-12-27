use std::time::Duration;
use std::{env, io};

use egui_muffin::{
    Anchor, Bounds, Edge, ExclusiveZone, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole,
    Placement,
};
use muffin_theme::Role;
use muffin_ui::style;
use muffin_ui::theme_source::ThemeSource;
use test_guest::{exit_on_error, fill_surface};

const NAME: &str = "app-frame-strip";

fn run() -> io::Result<()> {
    let usage_error = || io::Error::other("usage: app-frame-strip right|bottom <depth in pixels>");
    let mut arguments = env::args().skip(1);
    let edge = arguments.next().ok_or_else(usage_error)?;
    let depth_px = arguments
        .next()
        .and_then(|depth_px| depth_px.parse().ok())
        .ok_or_else(usage_error)?;
    let at_strip_edge = Anchor::End {
        margin: 0,
        length: depth_px,
    };
    let (edge, horizontal, vertical) = match edge.as_str() {
        "right" => (Edge::Right, at_strip_edge, Anchor::Fill),
        "bottom" => (Edge::Bottom, Anchor::Fill, at_strip_edge),
        _ => return Err(usage_error()),
    };
    let mut app = LayerApp::open(LayerOptions {
        role: LayerRole::Desktop,
        layer: Layer::Bar,
        placement: Placement {
            bounds: Bounds::Screen {
                exclusive_zone: Some(ExclusiveZone {
                    edge,
                    depth: depth_px,
                }),
            },
            horizontal,
            vertical,
        },
        keyboard_mode: KeyboardMode::Never,
        fade_time: Duration::ZERO,
    })?;
    style::apply(app.context(), ThemeSource::system().load());
    app.show();
    loop {
        app.next_frame(|ui| {
            let color = style::color(ui.ctx(), Role::Desktop);
            fill_surface(ui, color);
        })?;
    }
}

fn main() {
    exit_on_error(NAME, run());
}
