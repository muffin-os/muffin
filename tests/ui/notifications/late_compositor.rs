//! This program is the service `compositor` of the test in the dark theme. It stores new
//! settings before it starts the compositor.
//!
//! The notifications client reads the settings at its start and then waits for the compositor.
//! The settings change in this time, and no event tells the client about it.

use std::process::{Command, exit};
use std::thread::sleep;
use std::time::Duration;
use std::{fs, io};

use muffin_settings::SETTINGS_PATH;
use test_guest::exit_on_error;

/// The client starts and reads the settings in this time. A client tries to connect to the
/// compositor for about five seconds, so the time must be much shorter than that.
const DELAY: Duration = Duration::from_secs(1);

fn run() -> io::Result<()> {
    // The system clients read the old settings in this time and then wait for the compositor. No
    // event tells them about the new settings. A client waits for about 5 seconds, so this time
    // must be much shorter.
    sleep(Duration::from_secs(1));
    fs::write(SETTINGS_PATH, fs::read(LATE_SETTINGS_PATH)?)?;
    let status = Command::new("/bin/compositor").spawn()?.wait()?;
    Err(io::Error::other(format!("the compositor ended: {status}")))
}

fn main() {
    exit_on_error("late-compositor", run());
}
