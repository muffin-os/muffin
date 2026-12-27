use std::time::Duration;

pub const ONE: &str = "shell-one";
pub const TWO: &str = "shell-two";
pub const BAR: &str = "shell-bar";
pub const LAUNCHER: &str = "shell-launcher";
pub const NOTIFICATION: &str = "shell-notification";
pub const SHEET: &str = "shell-sheet";
pub const OBSERVER: &str = "shell-observer";

/// A program that opens a surface late waits for this time, in which the test types some
/// characters.
pub const TYPING_TIME: Duration = Duration::from_millis(500);

pub const NOTIFICATION_COUNT_STATUS_KEY: &str = "notifications.count";

pub mod command_id {
    pub const NEW_WINDOW: &str = "new-window";
    pub const DISABLED_EXPORT: &str = "export";
    pub const UNKNOWN: &str = "unknown";
}

pub mod launcher_action {
    pub const REFUSE: &str = "refuse";
    pub const IGNORE: &str = "ignore";
}

pub mod notification_action {
    pub const ADD: &str = "add";
    pub const QUIT: &str = "quit";
    pub const SHOW_LATE: &str = "show-late";
    pub const SHOW_BEFORE_NEW_WINDOW: &str = "show-before-new-window";
}
