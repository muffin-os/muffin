use std::process::Command;
use std::{fs, io, thread};

use egui_muffin::ShellClient;
use notifications_core::source::{LaunchCommand, application_file};

pub fn focus_or_start_application(app_id: &str) -> io::Result<()> {
    let (state, mut subscription) = ShellClient::open()?.subscribe()?;
    if let Some(window) = state.snapshot.nearest_window(app_id) {
        return subscription.client().focus_window(window);
    }
    let no_command = || io::Error::other(format!("no application has the id {app_id:?}"));
    let file = application_file(app_id).ok_or_else(no_command)?;
    let LaunchCommand { program, arguments } =
        LaunchCommand::from_application_file(&fs::read_to_string(file)?).ok_or_else(no_command)?;
    // `spawn` gives no error for a program that does not exist.
    if !program.is_file() {
        let program = program.display();
        return Err(io::Error::other(format!("{program} does not exist")));
    }
    subscription.client().expect_window()?;
    let mut child = Command::new(program).args(arguments).spawn()?;
    // The kernel keeps a program that ended until its parent waits for it.
    thread::spawn(move || child.wait());
    Ok(())
}
