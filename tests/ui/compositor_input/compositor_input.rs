//! This test has two windows side by side. The second window is newer, so it has the
//! focus at the start. The test types text and presses mouse buttons. The lines of the
//! windows show which window gets each event, and the screenshots show which window has
//! the focus.

use muffin_theme::{Base, Focus, Rgb, Role, Theme};
use test_support::host_env;
use test_support::screen::{Rect, ScreenProbe};
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

/// The pointer is outside the two windows for the screenshots.
const PARKED_POINTER: (i32, i32) = (
    DEFAULT_SCREEN_SIZE.0 as i32 - 1,
    DEFAULT_SCREEN_SIZE.1 as i32 - 1,
);
/// Each window has a square with this side in its top-left corner that has no text.
const FREE_CORNER_SIDE_PIXELS: u32 = 16;
/// The test drags the pointer this far out of the second window into the first window.
const DRAG_DISTANCE_PIXELS: i32 = 30;
const PRESS_IN_FIRST: Point = (20, 40);

struct Places {
    // The first window becomes narrower when the second one opens at its right. Its corner stays
    // at its place.
    first_top_left: Point,
    second: Rect,
}

/// This function returns the line that the first window prints for its one press.
fn first_press_line() -> String {
    let (x, y) = FIRST_PRESS_PIXELS;
    format!("input-first: press={x},{y}")
}

/// This function checks that only one window has the accent color.
fn check_colors(
    ui: &mut UiSession,
    shot: &str,
    top_left_of_focused: Point,
    top_left_of_unfocused: Point,
) -> Result<(), String> {
    ui.park_pointer()?;
    let image = ui.shot(shot)?;
    let probe = ScreenProbe::new(&image);
    for ((x, y), focus) in [
        (top_left_of_focused, Focus::Focused),
        (top_left_of_unfocused, Focus::Unfocused),
    ] {
        let corner = Rect {
            x,
            y,
            width: TEXT_FREE_CORNER_SIDE_PIXELS,
            height: TEXT_FREE_CORNER_SIDE_PIXELS,
        };
        let accent = Look::built_in(Base::Light)
            .with_focus(focus)
            .color(Role::Accent);
        probe
            .fill(corner, accent)
            .map_err(|e| format!("{shot}: {focus:?}: {e}"))?;
    }
    Ok(())
}

// A window prints its full text after each key. Thus each printed text is a beginning of
// `expected` if the window got only the keys of `expected`.
fn check_typed_text(ui: &mut UiSession, window: &str, expected: &str) -> Result<(), String> {
    let texts = ui.values_after(0, &format!("{window}: text="));
    if texts.is_empty() {
        return Err(format!("{window} got no text"));
    }
    match texts.iter().find(|text| !expected.starts_with(*text)) {
        Some(text) => Err(format!("{window} got {text:?}")),
        None => Ok(()),
    }
}

fn wait_for_both_windows(ui: &mut UiSession) -> Result<Places, String> {
    ui.wait_for_lines(
        0,
        &[
            format!("{SECOND}: widget"),
            format!("{SECOND}: focus=true"),
            format!("{FIRST}: focus=false"),
        ],
    )?;
    Ok(Places {
        first_top_left: ui.widget(FIRST)?.top_left(),
        second: ui.widget(SECOND)?,
    })
}

fn focus_first_window_with_press(ui: &mut UiSession, (left, top): Point) -> Result<(), String> {
    let (x, y) = PRESS_IN_FIRST;
    ui.move_to((first.x + x, first.y + y))?;
    ui.act_and_wait(
        |ui| ui.click(MouseButton::Left),
        &[
            format!("{FIRST}: focus=true"),
            format!("{FIRST}: press={x},{y}"),
        ],
    )?;
    Ok(())
}

fn type_and_wait(
    ui: &mut UiSession,
    window: &str,
    earlier_text: &str,
    text: &str,
) -> Result<(), String> {
    ui.type_text(text)?;
    ui.wait_for(&format!("{window}: text={earlier_text}{text}"))
}

fn drag_out_of_second_window(ui: &mut UiSession, second: Rect) -> Result<(), String> {
    let (left, top) = second.top_left();
    let (x, y) = second.center();
    let (local_x, local_y) = (x - left, y - top);
    ui.move_to((x, y))?;
    ui.wait_for(&format!("{SECOND}: pointer={local_x},{local_y}"))?;
    ui.press(MouseButton::Left)?;
    ui.wait_for(&format!("{SECOND}: focus=true"))?;
    ui.wait_for(&format!("{SECOND}: press={local_x},{local_y}"))?;

    ui.move_to((left - DRAG_DISTANCE_PIXELS, top))?;
    ui.wait_for(&format!("{SECOND}: pointer=-{DRAG_DISTANCE_PIXELS},0"))?;
    ui.release(MouseButton::Left)?;
    ui.wait_for(&format!("{SECOND}: release=-{DRAG_DISTANCE_PIXELS},0"))?;
    ui.wait_for(&format!("{SECOND}: pointer left"))
}

fn type_into_second_window_around_super_chord(ui: &mut UiSession) -> Result<(), String> {
    ui.type_text("tw")?;
    // No window gets a key with Super.
    ui.chord(&["meta_l", "x"])?;
    type_and_wait(ui, SECOND, "tw", "o")
}

fn change_settings(ui: &mut UiSession) -> Result<(), String> {
    let changed = [FIRST, SECOND].map(|window| format!("{window}: config changed"));
    ui.act_and_wait(|ui| ui.key("f5"), &changed).map(drop)
}

fn close_second_window(ui: &mut UiSession) -> Result<(), String> {
    ui.key("esc")?;
    ui.wait_for(&format!("{SECOND}: closing"))?;
    ui.wait_for(&format!("{FIRST}: focus=true"))
}

#[test]
fn input_goes_to_one_window() {
    UiRun::new("compositor_input", host_env!())
        .run(|ui| {
            let Places {
                first_top_left,
                second,
            } = wait_for_both_windows(ui)?;
            focus_first_window_with_press(ui, first_top_left)?;
            type_and_wait(ui, FIRST, "", "one")?;
            check_accents(ui, "input-focus-first", first_top_left, second.top_left())?;

            drag_out_of_second_window(ui, second)?;
            type_into_second_window_around_super_chord(ui)?;
            check_accents(ui, "input-focus-second", second.top_left(), first_top_left)?;

            change_settings(ui)?;
            close_second_window(ui)?;
            type_and_wait(ui, FIRST, "one", "!")?;

            // The second window has the focus and announces the change.
            ui.key("f5")?;
            ui.wait_for("input-first: config changed")?;

            ui.key("esc")?;
            ui.wait_for("input-first: focus=true")?;
            ui.type_text("!")?;
            ui.wait_for("input-first: text=one!")?;

            let transcript = ui.transcript();
            check_text(transcript, "first", "one!")?;
            check_text(transcript, "second", "two")?;
            for marker in [
                "input-first: focus=false",
                "input-second: config changed",
                "input-second: closing",
            ] {
                if !transcript.iter().any(|line| line.contains(marker)) {
                    return Err(format!("no line with {marker:?}"));
                }
            }
            // The presses in the second window do not go to the first window.
            let first_press = first_press_line();
            let is_unexpected = |line: &&String| {
                line.contains("FAIL")
                    || (line.contains("input-first: press") && !line.contains(&first_press))
            };
            match transcript.iter().find(is_unexpected) {
                Some(line) => Err(format!("unexpected line {line:?}")),
                None => Ok(()),
            }
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
