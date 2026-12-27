use std::io;

use raw_client::RawWindow;
use test_guest::exit_on_error;

fn run() -> io::Result<()> {
    let mut window = RawWindow::open("scene-upper")?;
    window.show_color(scene_colors::upper())?;
    window.print_place();
    window.wait_for_key_press()
}

fn main() {
    exit_on_error("scene-upper", run());
}
