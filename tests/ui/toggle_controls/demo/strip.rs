//! This program shows a thin window without content. It takes the focus from the
//! window of `toggle-controls`. `Esc` closes it.

use std::process::exit;

use egui::{Key, Ui, vec2};
use muffin_ui::{probe, runtime};

const NAME: &str = "toggle-controls-strip";

fn show(ui: &mut Ui) {
    probe::widget(ui.ctx(), "strip", ui.ctx().content_rect());
    if ui.input(|input| input.key_pressed(Key::Escape)) {
        exit(0);
    }
}

fn main() {
    // `toggle-controls` has no content in its vertical center. If the compositor
    // puts the strip there, the strip covers no control.
    if let Err(error) = runtime::run(NAME, vec2(240.0, 16.0), show) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
