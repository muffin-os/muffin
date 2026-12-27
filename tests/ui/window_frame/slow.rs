use std::time::Duration;
use std::{io, thread};

use egui_muffin::{App, WindowOptions};
use test_guest::{InputReport, exit_on_error};

const NAME: &str = "frame-slow";

// The test takes a screenshot and types text before the first frame.
const TIME_BEFORE_FIRST_FRAME: Duration = Duration::from_secs(6);

fn run() -> io::Result<()> {
    let mut app = App::open_with(WindowOptions {
        title: "Slow".to_owned(),
        app_id: NAME.to_owned(),
        icon: "terminal".to_owned(),
    })?;
    thread::sleep(TIME_BEFORE_FIRST_FRAME);
    let mut input_report = InputReport::new(NAME);
    app.next_frame(|ui| input_report.update(ui))?;
    println!("{NAME}: first frame");
    while !app.close_requested() {
        app.next_frame(|ui| input_report.update(ui))?;
    }
    println!("{NAME}: closes");
    Ok(())
}

fn main() {
    exit_on_error(NAME, run());
}
