use std::io;
use std::process::exit;
use std::time::Duration;

use egui_muffin::{
    Anchor, Bounds, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole, Placement,
    wait_for_layers,
};

fn placement(side: u32) -> Placement {
    let anchor = Anchor::Start {
        margin: 0,
        length: side,
    };
    Placement {
        bounds: Bounds::Screen {
            exclusive_zone: None,
        },
        horizontal: anchor,
        vertical: anchor,
    }
}

fn run() -> io::Result<()> {
    let mut app = LayerApp::open(LayerOptions {
        role: LayerRole::Notification,
        layer: Layer::Notification,
        placement: placement(100),
        keyboard_mode: KeyboardMode::OnActivation,
        fade_time: Duration::ZERO,
    })?;
    while app.next_frame_if_ready(|_| {})?.is_some() {}

    // The event about the new size arrives before this function returns, so the descriptor of
    // the connection is not readable after it.
    app.set_placement(placement(200))?;
    wait_for_layers([&mut app], &[])?;

    let has_frame = app.next_frame_if_ready(|_| {})?.is_some();
    println!(
        "early-event: has_frame={has_frame} width={}",
        app.surface_rect().width
    );
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        println!("early-event: FAIL {e}");
        exit(1);
    }
}
