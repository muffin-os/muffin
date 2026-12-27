use std::time::Duration;

use muffin_theme::{Base, Length, Role};
use test_look::{Look, Screen};
use test_support::ui::{DEFAULT_SCREEN, DEFAULT_SCREEN_SIZE, FAILURE_MARKER, UiRun, UiSession};
use test_support::vnc::Image;
use test_support::{check_eq, host_env};

mod service_lines;

use service_lines::{SERVICE_EXITED, SERVICE_READY_LINES};

// The desktop and the menu bar print their ready lines after their first frame is on the screen,
// so this wait is only a margin for a busy host.
const SESSION_SETTLE: Duration = Duration::from_secs(3);

fn parsed_service_count(line: &str) -> Option<usize> {
    let (_, rest) = line.split_once("services: parsed ")?;
    rest.split_once(' ')?.0.parse().ok()
}

// `Command::spawn` does not report a failed exec on muffin, so a service with an absent program
// also gets a `spawned` line. Only the exit status 127 of the child shows the failed exec.
fn service_with_failed_exec(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once("services: ")?;
    let (process, status) = rest.split_once(SERVICE_EXITED)?;
    let (name, _) = process.rsplit_once(" pid=")?;
    (status == "127").then_some(name)
}

fn error_in_line(line: &str) -> Option<String> {
    if line.contains(FAILURE_MARKER) {
        return Some(format!("a line contains {FAILURE_MARKER}: {line:?}"));
    }
    service_with_failed_exec(line).map(|name| {
        format!(
            "the service {name:?} cannot execute its program, probably because \
             the program is absent from the main disk: {line:?}"
        )
    })
}

fn check_no_error_line(ui: &mut UiSession) -> Result<(), String> {
    match ui.transcript().iter().find_map(|line| error_in_line(line)) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn wait_for_each_service(ui: &mut UiSession) -> Result<(), String> {
    // A service that fails prints no ready line, so we also stop at the first error.
    ui.wait_until("each service is ready", |ui| {
        let transcript = ui.transcript();
        let has_line = |marker: &str| transcript.iter().any(|line| line.contains(marker));
        let has_error = transcript.iter().any(|line| error_in_line(line).is_some());
        has_error || SERVICE_READY_LINES.into_iter().all(has_line)
    })?;
    check_no_error_line(ui)
}

fn check_each_service_spawned_once(transcript: &[String]) -> Result<(), String> {
    let parsed_count = transcript
        .iter()
        .find_map(|line| parsed_service_count(line))
        .ok_or("no `services: parsed` line")?;
    let spawned_count = transcript
        .iter()
        .filter(|line| line.contains("services: spawned "))
        .count();
    check_eq("spawned services", spawned_count, parsed_count)
}

fn check_bar_and_desktop(image: &Image) -> Result<(), String> {
    let look = Look::built_in(Base::Light);
    let screen = Screen::new(image, &look);
    // The cell of the shown workspace has a different line at its bottom. The cell is in the left
    // half of the bar.
    let bar = look.menu_bar(DEFAULT_SCREEN);
    let right_half_of_bar = bar.last_columns(bar.width / 2);
    let bottom_line = right_half_of_bar.last_rows(look.length(Length::LineWidth));
    screen
        .check_fill(bottom_line, Role::Border)
        .map_err(|e| format!("the menu bar is not on the screen: {e}"))?;
    // The compositor paints no dots while the desktop is absent.
    let work_area = look.work_area_below_bar(DEFAULT_SCREEN);
    match screen.pixel_count(work_area, Role::DesktopPattern) {
        0 => Err("the desktop has no pattern".to_owned()),
        _ => Ok(()),
    }
}

#[test]
fn the_main_disk_boots_into_the_session() {
    UiRun::new("boot", host_env!())
        .run(|ui| {
            wait_for_each_service(ui)?;
            ui.sleep(SESSION_SETTLE)?;
            let image = ui.shot("boot")?;
            check_no_error_line(ui)?;
            check_each_service_spawned_once(ui.transcript())?;
            check_eq("size of the screenshot", image.size(), DEFAULT_SCREEN_SIZE)?;
            check_bar_and_desktop(&image)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
