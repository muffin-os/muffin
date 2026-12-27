use std::process::Command;
use std::thread::sleep;
use std::time::Duration;
use std::{fs, io};

use muffin_settings::SETTINGS_PATH;
use test_guest::exit_on_error;

const LATE_SETTINGS_PATH: &str = "/etc/muffin/late-settings.yaml";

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
