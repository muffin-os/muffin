use std::io;
use std::process::{Command, exit};
use std::thread::sleep;
use std::time::Duration;

/// Long enough for the demo to print at least one frame-rate report.
const DEMO_RUN_TIME: Duration = Duration::from_secs(3);
// The guest stops when this program ends. Before that, the compositor needs this time to remove the
// window of the demo and to print the pixel below it.
const WINDOW_CLOSE_TIME: Duration = Duration::from_millis(500);

fn main() {
    if let Err(e) = run() {
        println!("compositor-smoke: FAIL {e}");
        exit(1);
    }
}

fn run() -> io::Result<()> {
    Command::new("/bin/compositor").arg("--probe").spawn()?;
    let mut demo = Command::new("/bin/compositor-demo").spawn()?;
    sleep(DEMO_RUN_TIME);
    demo.kill()?;
    let status = demo.wait()?;
    println!("compositor-smoke: demo killed, {status}");
    sleep(WINDOW_CLOSE_TIME);
    Ok(())
}
