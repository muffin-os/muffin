//! This program has a window beside the gallery and starts the gallery.
//!
//! After F5, it opens one more window when its window loses the focus. That window
//! is empty, and it belongs to a new process with the argument `empty`.

use std::env;
use std::process::Command;

use egui::{Key, Ui};
use muffin_theme::Role;
use muffin_ui::{runtime, style};
use test_guest::{FocusReport, exit_on_error, report_error, show_color_square};

const NAME: &str = "tile";
const EMPTY_WINDOW_ARGUMENT: &str = "empty";

enum PendingStart {
    None,
    GalleryInFirstFrame,
    EmptyWindowAtFocusLoss,
}

struct Tile {
    focus: FocusReport,
    pending_start: PendingStart,
}

impl Tile {
    fn show(&mut self, ui: &mut Ui) {
        let surface = style::color(ui.ctx(), Role::Surface);
        show_color_square(ui, "tile-surface", surface);

        if matches!(self.pending_start, PendingStart::GalleryInFirstFrame) {
            self.pending_start = PendingStart::None;
            report_error(NAME, Command::new("/bin/gallery").spawn().map(drop));
        }
        if ui.input(|input| input.key_pressed(Key::F5)) {
            self.pending_start = PendingStart::EmptyWindowAtFocusLoss;
            println!("{NAME}: waits for the loss of the focus");
        }
        self.focus.update(ui);
        if !self.focus.has_focus()
            && matches!(self.pending_start, PendingStart::EmptyWindowAtFocusLoss)
        {
            self.pending_start = PendingStart::None;
            let mut program = Command::new("/bin/gallery-tile");
            report_error(NAME, program.arg(EMPTY_WINDOW_ARGUMENT).spawn().map(drop));
        }
    }
}

fn main() {
    let is_empty_window = env::args().nth(1).as_deref() == Some(EMPTY_WINDOW_ARGUMENT);
    let result = if is_empty_window {
        runtime::run(NAME, |_| {})
    } else {
        let mut tile = Tile {
            focus: FocusReport::new(NAME),
            pending_start: PendingStart::GalleryInFirstFrame,
        };
        runtime::run(NAME, |ui| tile.show(ui))
    };
    exit_on_error(NAME, result);
}
