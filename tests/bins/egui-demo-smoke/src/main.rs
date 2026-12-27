//! This program starts the compositor and the egui demo. The host moves the mouse and
//! types through QMP, and then ends the run with a QMP `quit`. Because of this, the demo
//! must not end.

use std::io;
use std::process::{Command, exit};

fn main() {
    if let Err(e) = run() {
        println!("egui-demo-smoke: FAIL {e}");
        exit(1);
    }
}

fn run() -> io::Result<()> {
    Command::new("/bin/compositor").arg("--probe").spawn()?;
    let status = Command::new("/bin/egui-demo").spawn()?.wait()?;
    Err(io::Error::other(format!("the demo ended, {status}")))
}
