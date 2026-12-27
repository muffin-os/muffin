use std::io;
use std::process::exit;
use std::time::Duration;

use egui_muffin::{
    Anchor, Bounds, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole, Placement,
};
use muffin_ui::theme_source::ThemeSource;
use muffin_ui::{audit, probe, runtime, style};
use shortcut_sheet::{Sheet, expect_keyboard, install_expected_keyboard};

const NAME: &str = "shortcut-sheet";

const WORK_AREA_OVERLAY: LayerOptions = LayerOptions {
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

fn run() -> io::Result<()> {
    let source = ThemeSource::system();
    let mut app = LayerApp::open(WORK_AREA_OVERLAY)?;
    let shell = app.subscribe_to_shell()?;
    let ctx = app.context().clone();
    install_expected_keyboard(&ctx);
    style::apply(&ctx, appearance);
    runtime::prepare_input(&ctx);
    probe::install(&ctx, NAME);
    audit::install(&ctx);

    loop {
        app.next_frame(|ui| {
            let state = shell.state();
            let window = state.snapshot.focused_window.as_ref();
            let commands = window.map_or(&[][..], |window| &window.commands);
            sheet.show(ui, commands);
        })?;
        probe::frame_shown(&ctx, app.surface_rect());

        if is_closed {
            app.hide()?;
        }
        if app.take_activation().is_some() {
            if app.is_visible() {
                app.hide()?;
            } else {
                should_show = true;
            }
        }
        if was_visible && !app.is_visible() {
            sheet.reset(&ctx);
        }
        if should_show && sheet.is_ready() {
            should_show = false;
            expect_keyboard(&ctx);
            app.show();
        }
        if app.take_config_changed() {
            style::apply(&ctx, source.load());
        }
    }
}

fn main() {
    if let Err(error) = run() {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
