use std::io::{self, Read};

use compositor_protocol::connect;
use compositor_protocol::window::{OpenWindowRequest, WindowCause, WindowRequest, call};
use test_guest::exit_on_error;

const NAME: &str = "frame-silent";

fn run() -> io::Result<()> {
    let mut stream = connect()?;
    call(
        &stream,
        WindowRequest::OpenWindow(OpenWindowRequest {
            title: "Silent".to_owned(),
            app_id: NAME.to_owned(),
            icon: "globe".to_owned(),
            cause: WindowCause::ProgramStart,
        }),
    )?;
    let mut unanswered_events = [0; 4096];
    while stream.read(&mut unanswered_events)? > 0 {}
    println!("{NAME}: the connection ended");
    Ok(())
}

fn main() {
    exit_on_error(NAME, run());
}
