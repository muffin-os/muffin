//! This client shows the lower window and then starts the client of the upper
//! window. After the end of that client, a key press makes it destroy its own
//! window. The client then keeps its connection to the compositor.

use std::process::{Command, exit};
use std::{io, thread};

use raw_client::RawWindow;
use test_guest::exit_on_error;

fn run() -> io::Result<()> {
    let window = ColorWindow::show("lower", scene_colors::lower(), |width, height| Rect {
        x: width / 8,
        y: height / 8,
        width: width / 2,
        height: height / 2,
    })?;
    let status = Command::new("/bin/scene-upper").spawn()?.wait()?;
    let key_presses = KeyPresses::listen()?;
    println!("scene-lower: the upper client ended with {status}");
    window.wait_for_key_press()?;
    let _connection = window.destroy()?;
    println!("scene-lower: destroyed the window");
    loop {
        thread::park();
    }
}

fn main() {
    exit_on_error("scene-lower", run());
}
