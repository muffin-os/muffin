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

pub fn open_the_second_window(ui: &mut UiSession) -> Result<(), String> {
    let [lost, got] = focus_moves(ONE, TWO);
    let markers = [lost, got, any_surface_line(ONE), any_surface_line(TWO)];
    key_and_wait(ui, window_key::START_SECOND_PROGRAM, &markers).map(drop)
}

/// Waits for the last focus line of the client, which can be older than the last step. A program
/// prints no line when it loses the focus and gets it back in one frame.
pub fn wait_for_focus_state(
    ui: &mut UiSession,
    client: &str,
    has_focus: bool,
) -> Result<(), String> {
    ui.wait_for_last_value(&any_focus_line(client), &has_focus.to_string())
}
