//! This client asks for a window that is larger than the screen. It fills the
//! window with one color. After a key press it gets a second buffer and fills it
//! with a different color. After the next key press it shows the second buffer.

use std::io;

use muffin_theme::Role;
use raw_client::RawWindow;
use test_guest::exit_on_error;

fn run() -> io::Result<()> {
    let mut window = RawWindow::open("large")?;
    let first = window.paint_buffer(scene_colors::color(Role::Accent))?;
    window.check_size(&first)?;
    window.show(&first)?;
    window.print_place();

    window.wait_for_key_press()?;
    let second = window.paint_buffer(scene_colors::color(Role::InfoFill))?;
    println!("large: second buffer drawn");
    window.wait_for_key_press()?;
    window.show(&second)?;
    println!("large: second buffer shown");
    loop {
        window.wait_for_key_press()?;
    }
}

fn main() {
    exit_on_error("large", run());
}
