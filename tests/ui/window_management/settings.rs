use muffin_theme::{Base, Length, Role, Scale};
use test_look::{Look, check_shot};
use test_support::host_env;
use test_support::screen::{DEFAULT_TOLERANCE, Rect};
use test_support::ui::{DEFAULT_SCREEN, UiRun, UiSession};
use wm_steps::{
    ARROW_KEY_RESIZE_DESIGN_PIXELS, ONE, POINT_INSIDE_A_WINDOW, TWO, focus_line, key_and_wait,
    light, only_tile, shortcut_and_wait, split_left_right, split_longer_side, surface_line,
    text_line, tile_key, tile_line,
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

fn check_desktop_and_cursor(ui: &mut UiSession, [left, right]: [Rect; 2]) -> Result<(), String> {
    ui.move_to(POINT_INSIDE_A_WINDOW)?;
    let look = look_of_changed_settings();
    check_shot(ui, "wm-dark-scaled", &look, [], |screen, []| {
        let gap = DEFAULT_SCREEN.screen_columns(left.x_end()..right.x);
        screen.check_fill(gap, Role::Desktop)?;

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
            ui.wait_for_lines(0, &[focus_line(ONE, true)])?;
            let [_, right] = split_longer_side(&light(), only_tile());
            key_and_wait(
                ui,
                tile_key::START_NEXT_PROGRAM,
                &[tile_line(TWO, right), focus_line(TWO, true)],
            )?;

            let look = look_of_changed_settings();
            let filled = look.only_tile(DEFAULT_SCREEN);
            let [left, right] = split_longer_side(&look, filled);
            key_and_wait(
                ui,
                tile_key::CHANGE_SETTINGS,
                &[
                    tile_line_of_changed_settings(ONE, left),
                    tile_line_of_changed_settings(TWO, right),
                ],
            )?;
            check_desktop_and_cursor(ui, [left, right])?;

            key_and_wait(ui, KEY_O, &[text_line(TWO, "o")])?;
            shortcut_and_wait(ui, &[KEY_F], &[tile_line_of_changed_settings(TWO, filled)])?;
            shortcut_and_wait(ui, &[KEY_F], &[tile_line_of_changed_settings(TWO, right)])?;
            shortcut_and_wait(ui, &[KEY_R], &[])?;
            let left_width = left.width - look.pixels(ARROW_KEY_RESIZE_DESIGN_PIXELS);
            let [left, right] = split_left_right(&look, filled, left_width);
            key_and_wait(
                ui,
                "left",
                &[
                    tile_line_of_changed_settings(ONE, left),
                    tile_line_of_changed_settings(TWO, right),
                ],
            )?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
