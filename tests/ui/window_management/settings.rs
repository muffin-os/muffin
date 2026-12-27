use muffin_theme::{Base, Length, Role, Scale};
use test_look::{Look, check_shot};
use test_support::host_env;
use test_support::screen::{DEFAULT_TOLERANCE, Rect};
use test_support::ui::{DEFAULT_SCREEN, UiRun, UiSession};
use wm_steps::{
    ONE, PARKED_POINTER, SCREEN, SIZE_STEP, TWO, color, focus_line, gap, key, length, place_line,
    shortcut, split, wait_for_all, window_in,
};

// These keys of a US keyboard type the letters `o`, `f`, and `r` with the layout `Dvorak`.
const KEY_O: &str = "s";
const KEY_F: &str = "y";
const KEY_R: &str = "o";

fn look_of_changed_settings() -> Look {
    Look::built_in(Base::Dark).with_scale(Scale::Percent150)
}

fn tile_line_of_changed_settings(window: &str, tile: Rect) -> String {
    surface_line(window, look_of_changed_settings().window_content(tile))
}

/// Returns the marker of the line that a window prints when it fills the new tile `place`.
fn scaled_place_line(window: &str, place: Rect) -> String {
    content_line(window, content(place, SCALE_PERCENT))
}

        let (x, y) = POINT_INSIDE_A_WINDOW;
        let cursor_size = look.length(Length::SizeCursor);
        let below_pointer = Rect {
            x,
            y,
            width: cursor_size,
            height: cursor_size,
        };
        let cursor = screen.find_ink(below_pointer, Role::CursorFill, DEFAULT_TOLERANCE)?;
        if cursor.height <= light().length(Length::SizeCursor) {
            return Err(format!("the cursor is not larger than before: {cursor}"));
        }
        Ok(())
    })
}

#[test]
fn a_change_of_the_settings_changes_the_open_windows_and_the_keys() {
    UiRun::new("settings", host_env!())
        .run(|ui| {
            wait_for_all(ui, 0, &[focus_line(ONE, true)])?;
            let [_, right] = split(window_in(SCREEN, gap()));
            key(ui, "f5", &[place_line(TWO, right), focus_line(TWO, true)])?;

            let [left, right] = places(0);
            key(
                ui,
                "f12",
                &[scaled_place_line(ONE, left), scaled_place_line(TWO, right)],
            )?;

            key(ui, KEY_O, &[format!("{TWO}: text=o")])?;
            let filled = window_in(SCREEN, scaled(gap()));
            shortcut(ui, &[KEY_F], &[place_line(TWO, filled)])?;
            shortcut(ui, &[KEY_F], &[place_line(TWO, right)])?;
            shortcut(ui, &[KEY_R], &[])?;
            let [left, right] = places(scaled(SIZE_STEP));
            key(
                ui,
                "left",
                &[scaled_place_line(ONE, left), scaled_place_line(TWO, right)],
            )?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
