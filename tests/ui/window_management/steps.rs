//! The crate `test_clients` prints the lines. A function with a name `any_*_line` gives the part
//! that all lines of one kind have for one client, and [`any_client`] has the part for all clients.
//! A function with a name `*_and_wait` takes markers and returns a line index as
//! [`UiSession::act_and_wait`] does.

use muffin_theme::{Base, Focus, Length, Role};
use test_look::{Look, Screen, check_shot};
use test_support::probe_line::WidgetLine;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiSession};

pub const ONE: &str = "wm-one";
pub const TWO: &str = "wm-two";
pub const THREE: &str = "wm-three";

pub mod tile_key {
    pub const OPEN_WINDOW_AFTER_WHEEL_TURN: &str = "f4";
    pub const START_NEXT_PROGRAM: &str = "f5";
    pub const OPEN_WINDOW_WITHOUT_CAUSE: &str = "f6";
    pub const OPEN_WINDOW_AS_ANSWER: &str = "f7";
    pub const TOGGLE_FULL_SCREEN: &str = "f8";
    pub const OPEN_MENU: &str = "f9";
    pub const CALL_LAUNCHER: &str = "f10";
    pub const CALL_BAR: &str = "f11";
    pub const CHANGE_SETTINGS: &str = "f12";
}

/// The keys of the default shortcuts of the compositor. [`press_shortcut`] adds `Super`.
pub mod shortcut {
    pub const CLOSE_WINDOW: &str = "q";
    pub const FILL_WORKSPACE: &str = "f";
    pub const RESIZE_WINDOW: &str = "r";
    pub const GO_TO_PREVIOUS_WORKSPACE: &str = "tab";
    pub const OPEN_LAUNCHER: &str = "spc";
    pub const SHOW_SHORTCUT_SHEET: &str = "slash";
    pub const FOCUS_MENU_BAR: &str = "b";
    pub const FOCUS_NOTIFICATION: &str = "n";
}

pub mod any_client {
    pub const FOCUS_LINE: &str = ": focus=";
    pub const WIDGET_LINE: &str = ": widget ";
    pub const CLOSED_LINE: &str = ": closes";
    pub const PRESS_LINE: &str = ": press";
}

/// The value is from `docs/design/behaviors/tiling.md`.
pub const ARROW_KEY_RESIZE_DESIGN_PIXELS: u16 = 16;

// The text of a window is in its center, so it does not reach these rows and columns.
pub const TEXT_FREE_EDGE: u32 = 16;

pub const POINT_INSIDE_A_WINDOW: (i32, i32) = (300, 600);

#[must_use]
pub fn light() -> Look {
    Look::built_in(Base::Light)
}

#[must_use]
pub fn only_tile() -> Rect {
    light().only_tile(DEFAULT_SCREEN)
}

#[must_use]
pub fn only_tile_below_bar() -> Rect {
    let look = light();
    look.only_tile(look.work_area_below_bar(DEFAULT_SCREEN))
}

/// Divides `tile` as the dwindle layout does for a new window.
#[must_use]
pub fn split_longer_side(look: &Look, tile: Rect) -> [Rect; 2] {
    let half = |side: u32| side.saturating_sub(look.length(Length::GapWindow)) / 2;
    if tile.width > tile.height {
        split_left_right(look, tile, half(tile.width))
    } else {
        split_top_bottom(look, tile, half(tile.height))
    }
}

#[must_use]
pub fn split_left_right(look: &Look, tile: Rect, left_width: u32) -> [Rect; 2] {
    let right_begin = left_width + look.length(Length::GapWindow);
    [
        tile.columns(0..left_width),
        tile.columns(right_begin..tile.width),
    ]
}

#[must_use]
pub fn split_top_bottom(look: &Look, tile: Rect, top_height: u32) -> [Rect; 2] {
    let bottom_begin = top_height + look.length(Length::GapWindow);
    [
        tile.rows(0..top_height),
        tile.rows(bottom_begin..tile.height),
    ]
}

/// Returns the marker of the line that a window prints at a new place.
pub fn place_line(window: &str, place: Rect) -> String {
    format!(
        "{window}: widget {window} x={} y={} w={} h={}",
        place.x, place.y, place.width, place.height
    )
}

/// Returns the marker of the line that a window prints when it fills the new tile `place` at
/// a scale of 100 %.
pub fn place_line(window: &str, place: Rect) -> String {
    content_line(window, content(place, 100))
}

#[must_use]
pub fn focus_line(client: &str, has_focus: bool) -> String {
    format!("{}{has_focus}", any_focus_line(client))
}

#[must_use]
pub fn any_focus_line(client: &str) -> String {
    format!("{client}{}", any_client::FOCUS_LINE)
}

#[must_use]
pub fn focus_moves(from: &str, to: &str) -> [String; 2] {
    [focus_line(from, false), focus_line(to, true)]
}

/// `text` is all text that the client got from its start.
#[must_use]
pub fn text_line(client: &str, text: &str) -> String {
    format!("{client}: text={text}")
}

#[must_use]
pub fn any_text_line(client: &str) -> String {
    text_line(client, "")
}

#[must_use]
pub fn ready_line(client: &str) -> String {
    format!("{client}: ready")
}

#[must_use]
pub fn hidden_line(client: &str) -> String {
    format!("{client}: hidden by the compositor")
}

#[must_use]
pub fn closed_line(window: &str) -> String {
    format!("{window}{}", any_client::CLOSED_LINE)
}

#[must_use]
pub fn menu_open_lines(window: &str) -> [String; 2] {
    [
        format!("{window}: menu opens"),
        "compositor: popup menu".to_owned(),
    ]
}

#[must_use]
pub fn menu_closed_line(window: &str) -> String {
    format!("{window}: menu closed by the compositor")
}

/// `action` is `None` for the main function of the surface.
#[must_use]
pub fn activated_line(client: &str, action: Option<&str>) -> String {
    format!("{client}: activated action={action:?}")
}

pub fn press_shortcut(ui: &mut UiSession, qcodes: &[&str]) -> Result<(), String> {
    ui.chord(&[&["meta_l"][..], qcodes].concat())
}

pub fn shortcut_and_wait(
    ui: &mut UiSession,
    qcodes: &[&str],
    markers: &[String],
) -> Result<usize, String> {
    ui.act_and_wait(|ui| press_shortcut(ui, qcodes), markers)
        .map_err(|e| format!("Super+{qcodes:?}: {e}"))
}

pub fn key_and_wait(ui: &mut UiSession, qcode: &str, markers: &[String]) -> Result<usize, String> {
    ui.act_and_wait(|ui| ui.key(qcode), markers)
        .map_err(|e| format!("{qcode}: {e}"))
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

/// Takes a screenshot. The strip at each edge of a window must have the color of its focus,
/// and the gap around the window must have the color of the desktop.
pub fn check_windows(
    ui: &mut UiSession,
    shot: &str,
    focused_tile: Rect,
    unfocused_tiles: &[Rect],
) -> Result<(), String> {
    ui.move_to(PARKED_POINTER)?;
    let image = ui.shot(shot)?;
    let probe = ScreenProbe::new(&image);
    let check = |&(window, focus): &(Rect, Focus)| -> Result<(), String> {
        let role = match focus {
            Focus::Focused => Role::Accent,
            Focus::Unfocused => Role::SurfaceRaised,
        };
        for strip in edges(window, STRIP_PIXELS) {
            probe.fill(strip, color(Base::Light, role, Focus::Focused))?;
        }
        let around = Rect {
            x: window.x - gap() as i32,
            y: window.y - gap() as i32,
            width: window.width + 2 * gap(),
            height: window.height + 2 * gap(),
        };
        for strip in edges(around, gap()) {
            probe.fill(strip, color(Base::Light, Role::Desktop, Focus::Focused))?;
        }
        Ok(())
    };
    windows
        .iter()
        .try_for_each(check)
        .map_err(|e| format!("{shot}: {e}"))
}

fn check_window(screen: &Screen, tile: Rect, focus: Focus) -> Result<(), String> {
    let look = screen.look;
    let border = look.clone().with_focus(focus).window_border();
    screen.check_border(tile, look.length(Length::LineWindow), border)?;
    let content = look.window_content(tile);
    screen.check_border(content, TEXT_FREE_EDGE, window_fill(focus))?;
    let gap = look.length(Length::GapWindow);
    screen.check_border(tile.expand(gap), gap, Role::Desktop)
}
