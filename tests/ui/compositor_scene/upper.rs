use std::io;

use raw_client::RawWindow;
use test_guest::exit_on_error;

fn run() -> io::Result<()> {
    // The host presses the key after it reads the line of the window.
    let key_presses = KeyPresses::listen()?;
    let _window = ColorWindow::show("upper", scene_colors::upper(), |width, height| {
        (width / 4, height / 4)
    })?;
    key_presses.wait();
    Ok(())
}

fn main() {
    exit_on_error("scene-upper", run());
}
