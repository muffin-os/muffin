use shell_common::{BAR, ONE, TWO};
use test_support::screen::Rect;
use test_support::ui::UiSession;
use wm_steps::{
    any_focus_line, any_surface_line, focus_line, focus_moves, key_and_wait, light,
    only_tile_below_bar, ready_line, shortcut, shortcut_and_wait, surface_line,
};

#[derive(Clone, Copy)]
pub enum WorkspaceCell {
    First,
    Second,
}

impl WorkspaceCell {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::First => "cell-1",
            Self::Second => "cell-2",
        }
    }

    #[must_use]
    pub fn other(self) -> Self {
        match self {
            Self::First => Self::Second,
            Self::Second => Self::First,
        }
    }
}

pub mod window_key {
    pub const START_SECOND_PROGRAM: &str = "f5";
    pub const ADD_NOTIFICATION: &str = "f7";
    pub const TOGGLE_FULL_SCREEN: &str = "f8";
    pub const OPEN_MENU: &str = "f9";
    pub const CALL_LAUNCHER_THAT_IGNORES: &str = "f10";
    pub const CALL_LAUNCHER_THAT_REFUSES: &str = "f11";
}

pub mod bar_key {
    pub const GO_TO_FIRST_WORKSPACE: &str = "1";
    pub const GO_TO_SECOND_WORKSPACE: &str = "2";
    pub const CLOSE_VISIBLE_WINDOW_WITHOUT_FOCUS: &str = "f1";
    pub const FOCUS_WINDOW_ON_HIDDEN_WORKSPACE: &str = "f2";
    pub const RUN_NEW_WINDOW_COMMAND: &str = "f3";
    pub const SEND_COMMANDS_WITHOUT_EFFECT: &str = "f4";
    pub const CLOSE_WINDOW_ON_HIDDEN_WORKSPACE: &str = "f5";
    pub const ADD_NOTIFICATION: &str = "f6";
    pub const QUIT_NOTIFICATION: &str = "f7";
}

/// At each of these keys, the program first expects a new window and hides.
pub mod overlay_key {
    pub const SHOW_NOTIFICATION_BEFORE_NEW_WINDOW: &str = "f4";
    pub const START_PROGRAM_LATE: &str = "f5";
    pub const START_NOTHING: &str = "f6";
    pub const FOCUS_WINDOW: &str = "f7";
    pub const GO_TO_ACTIVE_WORKSPACE: &str = "f8";
    pub const CALL_BAR: &str = "f9";
    pub const SHOW_AGAIN: &str = "f10";
    pub const CALL_LAUNCHER: &str = "f11";
    pub const SHOW_NOTIFICATION_LATE: &str = "f12";
}

#[must_use]
pub fn only_window_content() -> Rect {
    light().window_content(only_tile_below_bar())
}

pub fn focus_the_bar(ui: &mut UiSession, focused_window: &str) -> Result<(), String> {
    shortcut_and_wait(
        ui,
        &[shortcut::FOCUS_MENU_BAR],
        &focus_moves(focused_window, BAR),
    )
    .map(drop)
}

pub fn move_focus_with_esc(ui: &mut UiSession, from: &str, to: &str) -> Result<(), String> {
    key_and_wait(ui, "esc", &focus_moves(from, to)).map(drop)
}

pub fn wait_for_first_window_and_layers(
    ui: &mut UiSession,
    layer_clients: &[&str],
) -> Result<(), String> {
    let mut markers = vec![
        focus_line(ONE, true),
        surface_line(ONE, only_window_content()),
    ];
    markers.extend(layer_clients.iter().map(|client| ready_line(client)));
    ui.wait_for_lines(0, &markers)
}

/// Does `action` and waits for a new line with each marker. The programs print their lines
/// in any sequence. Returns the number of lines before the action.
pub fn after(
    ui: &mut UiSession,
    action: impl FnOnce(&mut UiSession) -> Result<(), String>,
    markers: &[String],
) -> Result<usize, String> {
    let line_count = ui.transcript().len();
    action(ui)?;
    wait_for_all(ui, line_count, markers)?;
    Ok(line_count)
}

/// Presses the key together with `Super` and waits as [`after`].
pub fn shortcut(ui: &mut UiSession, keys: &[&str], markers: &[String]) -> Result<usize, String> {
    let chord: Vec<_> = ["meta_l"].iter().chain(keys).copied().collect();
    after(ui, |ui| ui.chord(&chord), markers).map_err(|e| format!("Super+{keys:?}: {e}"))
}

/// Presses the key and waits as [`after`].
pub fn key(ui: &mut UiSession, qcode: &str, markers: &[String]) -> Result<usize, String> {
    after(ui, |ui| ui.key(qcode), markers).map_err(|e| format!("{qcode}: {e}"))
}

/// Waits until the lines after the first `line_count` lines contain each marker.
pub fn wait_for_all(
    ui: &mut UiSession,
    line_count: usize,
    markers: &[String],
) -> Result<(), String> {
    loop {
        let lines = &ui.transcript()[line_count..];
        let missing = markers
            .iter()
            .find(|&marker| !lines.iter().any(|line| line.contains(marker)));
        let Some(missing) = missing else {
            return Ok(());
        };
        ui.sleep(LINE_POLL_INTERVAL)
            .map_err(|e| format!("no line with {missing:?}: {e}"))?;
    }
}

/// Returns an error when a line after the first `line_count` lines contains `marker`.
pub fn check_absent(ui: &mut UiSession, line_count: usize, marker: &str) -> Result<(), String> {
    match ui.transcript()[line_count..]
        .iter()
        .find(|line| line.contains(marker))
    {
        Some(line) => Err(format!("unexpected line {line:?}")),
        None => Ok(()),
    }
}
