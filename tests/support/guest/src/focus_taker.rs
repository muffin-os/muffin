//! This program opens an empty window, which takes the focus because it is new. `Esc` closes it.

use std::process::exit;

use egui::{Key, Ui};
use muffin_ui::{probe, runtime};
use test_guest::exit_on_error;

const NAME: &str = "focus-taker";

fn show(ui: &mut Ui) {
    probe::widget(ui.ctx(), "window", ui.ctx().content_rect());
    if ui.input(|input| input.key_pressed(Key::Escape)) {
        exit(0);
    }
}

fn main() {
    exit_on_error(NAME, runtime::run(NAME, show));
}
