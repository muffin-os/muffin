use std::process::Command;
use std::{io, thread};

use raw_client::RawWindow;
use test_guest::exit_on_error;

fn run() -> io::Result<()> {
    let mut window = ColorWindow::show("lower", scene_colors::lower(), |width, height| {
        (width / 2, height / 2)
    })?;
    let mut upper = Command::new("/bin/scene-upper").spawn()?;
    // The window keeps its first buffer, which also has pixels at the place of the upper
    // window. The compositor must not show these pixels.
    window.wait_for_new_place()?;
    window.print_place();
    let status = upper.wait()?;
    window.wait_for_new_place()?;
    window.print_place();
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
