//! This client opens a window and never reads its events. The window gets the
//! focus, because it is the first one. Then the client starts the client of the
//! second window.

use std::process::{Command, exit};
use std::{io, thread};

use compositor_protocol::connect;
use compositor_protocol::window::{NewWindowRequest, WindowRequest, call};

fn run() -> io::Result<()> {
    let stream = connect()?;
    call(
        &stream,
        WindowRequest::NewWindow(NewWindowRequest {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        }),
    )?;
    Command::new("/bin/input-second").spawn()?;
    loop {
        thread::park();
    }
}

fn main() {
    exit_on_error("input-silent", run());
}
