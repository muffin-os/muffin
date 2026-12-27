use std::io;
use std::process::exit;
use std::time::Duration;

use egui_muffin::{
    Anchor, Bounds, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole, Placement,
};
use muffin_ui::theme_source::ThemeSource;
use muffin_ui::{probe, style};

const NAME: &str = "desktop";

const FULL_SCREEN_BACKGROUND: LayerOptions = LayerOptions {
    role: LayerRole::Desktop,
    layer: Layer::Background,
    placement: Placement {
        bounds: Bounds::Screen {
            exclusive_zone: None,
        },
        horizontal: Anchor::Fill,
        vertical: Anchor::Fill,
    },
    keyboard_mode: KeyboardMode::Never,
    fade_time: Duration::ZERO,
};

fn run() -> io::Result<()> {
    let source = ThemeSource::system();
    let mut app = LayerApp::open(FULL_SCREEN_BACKGROUND)?;
    style::apply(app.context(), source.load());
    probe::install(app.context(), NAME);
    let shell = app.subscribe_to_shell()?;
    app.show();
    loop {
        app.next_frame(|ui| desktop_view::show(ui, &shell.state().snapshot))?;
        probe::frame_shown(app.context(), app.surface_rect());
        if app.take_config_changed() {
            style::apply(app.context(), source.load());
        }
    }
}

fn main() {
    if let Err(error) = run() {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
