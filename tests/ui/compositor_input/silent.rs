use std::{io, thread};

use raw_client::RawWindow;
use test_guest::exit_on_error;

fn run() -> io::Result<()> {
    let _window = RawWindow::open("input-silent")?;
    loop {
        thread::park();
    }
}

fn main() {
    exit_on_error("input-silent", run());
}
