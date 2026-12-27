use std::io;

use egui_muffin::{KeyboardMode, Layer, LayerRole};
use test_clients::{TestLayer, centered_row};
use test_guest::{exit_on_error, program_name};

fn run(name: &'static str) -> io::Result<()> {
    let options = centered_row(LayerRole::Launcher, Layer::Overlay, KeyboardMode::Exclusive);
    let mut launcher = TestLayer::open(name, options)?;
    loop {
        if launcher.next_frame(|_| {})?.activation.is_some() {
            launcher.app.show();
        }
    }
}

fn main() {
    let name = program_name();
    exit_on_error(name, run(name));
}
