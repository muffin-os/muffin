//! This client shows a wide window. It opens first, so its window has the focus.
//! Then it starts the client of the second window.

use std::process::exit;

use editor::Editor;
use muffin_theme::Role;

fn main() {
    Editor {
        name: "source",
        background: Role::Surface,
        program_after_first_frame: Some("/bin/events-target"),
    }
    .run();
}
