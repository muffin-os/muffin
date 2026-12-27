//! This client shows a high window. It covers the middle of the window of
//! `source.rs`, and its text field is above that window.

use std::process::exit;

use editor::Editor;
use muffin_theme::Role;

fn main() {
    Editor {
        name: "target",
        background: Role::Fill,
        program_after_first_frame: None,
    }
    .run();
}
