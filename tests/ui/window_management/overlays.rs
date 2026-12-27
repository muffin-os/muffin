use muffin_theme::{Focus, Length, Role};
use test_look::check_shot;
use test_support::host_env;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use wm_steps::{
    ONE, PARKED_POINTER, SCREEN, TWO, after, beside, check_absent, check_windows, color,
    focus_line, gap, key, length, place_line, shortcut, split, wait_for_all, window_in,
};

const BAR: &str = "wm-bar";
const LAUNCHER: &str = "wm-launcher";
const LATE: &str = "wm-one-late";
const BAR_FILL: Role = Role::SurfaceRaised;

fn left_and_right() -> [Rect; 2] {
    split_longer_side(&light(), only_tile_below_bar())
}

fn open_two_windows(ui: &mut UiSession) -> Result<(), String> {
    ui.wait_for_lines(
        0,
        &[
            ready_line(BAR),
            ready_line(LAUNCHER),
            tile_line(ONE, only_tile_below_bar()),
            focus_line(ONE, true),
        ],
    )?;
    let [left, right] = left_and_right();
    let [lost, got] = focus_moves(ONE, TWO);
    key_and_wait(
        ui,
        "f5",
        &[
            place_line(ONE, left),
            place_line(TWO, right),
            focus_line(TWO, true),
        ],
    )?;
    Ok(())
}

fn a_focus_shortcut_hides_the_launcher(ui: &mut UiSession) -> Result<(), String> {
    key_and_wait(ui, tile_key::CALL_LAUNCHER, &focus_moves(TWO, LAUNCHER))?;
    let line_index = shortcut_and_wait(
        ui,
        &["left"],
        &[hidden_line(LAUNCHER), focus_line(ONE, true)],
    )?;
    ui.check_no_line(line_index, &focus_line(TWO, true))
}

fn a_focus_shortcut_closes_the_menu(ui: &mut UiSession) -> Result<(), String> {
    open_menu(ui, ONE)?;
    shortcut_and_wait(
        ui,
        &["right"],
        &[menu_closed_line(ONE), focus_line(TWO, true)],
    )?;
    Ok(())
}

fn the_fill_shortcut_closes_the_menu_and_keeps_the_focus(ui: &mut UiSession) -> Result<(), String> {
    open_menu(ui, TWO)?;
    shortcut_and_wait(
        ui,
        &[shortcut::FILL_WORKSPACE],
        &[menu_closed_line(TWO), tile_line(TWO, only_tile_below_bar())],
    )?;
    ui.act_and_wait(|ui| ui.type_text("a"), &[text_line(TWO, "a")])?;
    let [_, right] = left_and_right();
    shortcut_and_wait(ui, &[shortcut::FILL_WORKSPACE], &[tile_line(TWO, right)])?;
    Ok(())
}

fn a_focus_shortcut_takes_the_keyboard_from_the_bar(ui: &mut UiSession) -> Result<(), String> {
    key_and_wait(ui, tile_key::CALL_BAR, &focus_moves(TWO, BAR))?;
    shortcut_and_wait(ui, &["left"], &focus_moves(BAR, ONE))?;
    shortcut_and_wait(ui, &["right"], &[focus_line(TWO, true)])?;
    Ok(())
}

fn open_menu(ui: &mut UiSession, window: &str) -> Result<(), String> {
    key_and_wait(ui, tile_key::OPEN_MENU, &menu_open_lines(window)).map(drop)
}

fn a_press_outside_the_menu_only_closes_it(ui: &mut UiSession) -> Result<(), String> {
    let [left, _] = left_and_right();
    let (x, y) = point_in_gap_right_of(left);
    open_menu(ui, TWO)?;
    ui.move_to((x, y))?;
    let line_index = ui.act_and_wait(|ui| ui.press(MouseButton::Left), &[menu_closed_line(TWO)])?;
    ui.move_to((x + 100, y))?;
    ui.release(MouseButton::Left)?;
    ui.type_text("b")?;
    ui.wait_for_lines(line_index, &[text_line(TWO, "ab")])?;
    ui.check_no_line(line_index, any_client::WIDGET_LINE)
}

fn a_press_after_the_menu_starts_a_drag(ui: &mut UiSession) -> Result<(), String> {
    let [left, _] = left_and_right();
    let (x, y) = point_in_gap_right_of(left);
    ui.move_to((x, y))?;
    ui.press(MouseButton::Left)?;
    for distance in [100, 0] {
        let [left, right] = split_left_right(
            &light(),
            only_tile_below_bar(),
            left.width.saturating_add_signed(distance),
        );
        ui.act_and_wait(
            |ui| ui.move_to((x + distance, y)),
            &[tile_line(ONE, left), tile_line(TWO, right)],
        )?;
    }
    end_drag(ui)
}

fn a_menu_ends_the_resize_mode_of_the_arrow_keys(ui: &mut UiSession) -> Result<(), String> {
    shortcut_and_wait(ui, &[shortcut::RESIZE_WINDOW], &[])?;
    move_above(ui, ONE)?;
    ui.act_and_wait(|ui| ui.click(MouseButton::Right), &menu_open_lines(ONE))?;
    let line_index = ui.act_and_wait(|ui| ui.click(MouseButton::Left), &[menu_closed_line(ONE)])?;
    ui.key("left")?;
    ui.type_text("z")?;
    ui.wait_for_lines(line_index, &[text_line(ONE, "z")])?;
    ui.check_no_line(line_index, any_client::WIDGET_LINE)
}

fn turn_the_wheel_above(
    ui: &mut UiSession,
    window: &str,
    markers: &[String],
) -> Result<usize, String> {
    move_above(ui, window)?;
    ui.act_and_wait(|ui| ui.wheel_down(1), markers)
}

fn a_window_for_the_user_takes_the_keyboard_from_the_bar(ui: &mut UiSession) -> Result<(), String> {
    ui.key(tile_key::OPEN_WINDOW_AFTER_WHEEL_TURN)?;
    key_and_wait(ui, tile_key::CALL_BAR, &[focus_line(BAR, true)])?;
    turn_the_wheel_above(ui, ONE, &focus_moves(BAR, LATE))?;
    shortcut_and_wait(
        ui,
        &[shortcut::CLOSE_WINDOW],
        &[closed_line(LATE), focus_line(ONE, true)],
    )?;
    Ok(())
}

fn a_window_for_the_user_closes_the_menu(ui: &mut UiSession) -> Result<(), String> {
    ui.key(tile_key::OPEN_WINDOW_AFTER_WHEEL_TURN)?;
    open_menu(ui, ONE)?;
    let line_index =
        turn_the_wheel_above(ui, ONE, &[menu_closed_line(ONE), focus_line(LATE, true)])?;
    ui.type_text("y")?;
    ui.wait_for_lines(line_index, &[text_line(LATE, "y")])
}

fn check_rows_of_the_bar(ui: &mut UiSession, shot: &str, fill: Role) -> Result<(), String> {
    let look = light();
    let bar = DEFAULT_SCREEN.rows(0..look.length(Length::SizeRow));
    check_shot(ui, shot, &look, [], |screen, []| {
        screen.check_fill(bar, fill)
    })
}

fn cover_the_full_screen(ui: &mut UiSession) -> Result<(), String> {
    let [left, right] = split(work_area());
    key(ui, "f8", &[place_line(TWO, SCREEN)])?;
    check_bar(ui, "wm-full-screen", Role::Accent)?;
    // The bar does not get the keyboard while the window covers it.
    let covered = "compositor: a window covers the layer surface bar".to_owned();
    let line_count = key(ui, "f11", &[covered])?;
    ui.type_text("c")?;
    wait_for_all(ui, line_count, &[format!("{TWO}: text=abc")])?;
    check_absent(ui, line_count, &focus_line(BAR, true))?;

    shortcut(ui, &["f"], &[place_line(TWO, right)])?;
    check_bar(ui, "wm-after-full-screen", Role::SurfaceRaised)?;

    // The client thinks that its window still covers the screen, so the first press ends
    // a full screen that does not exist.
    ui.key("f8")?;
    key(ui, "f8", &[place_line(TWO, SCREEN)])?;
    // The full screen ends when a different window gets the focus.
    shortcut(
        ui,
        &["left"],
        &[place_line(TWO, right), focus_line(ONE, true)],
    )?;
    check_rows_of_the_bar(ui, "wm-full-screen", window_fill(Focus::Focused))?;
    let covered = "compositor: a window covers the layer surface bar".to_owned();
    let line_index = key_and_wait(ui, tile_key::CALL_BAR, &[covered])?;
    ui.type_text("c")?;
    ui.wait_for_lines(line_index, &[text_line(TWO, "abc")])?;
    ui.check_no_line(line_index, &focus_line(BAR, true))
}

fn the_fill_shortcut_ends_the_full_screen(ui: &mut UiSession) -> Result<(), String> {
    let [_, right] = left_and_right();
    shortcut_and_wait(ui, &[shortcut::FILL_WORKSPACE], &[tile_line(TWO, right)])?;
    check_rows_of_the_bar(ui, "wm-after-full-screen", BAR_FILL)
}

fn a_focus_shortcut_ends_the_full_screen(ui: &mut UiSession) -> Result<(), String> {
    // The client does not know that the shortcut ended its full screen, so its first request ends
    // a full screen that does not exist.
    ui.key(tile_key::TOGGLE_FULL_SCREEN)?;
    key_and_wait(
        ui,
        tile_key::TOGGLE_FULL_SCREEN,
        &[surface_line(TWO, DEFAULT_SCREEN)],
    )?;
    let [left, right] = left_and_right();
    let [lost, got] = focus_moves(TWO, ONE);
    shortcut_and_wait(ui, &["left"], &[tile_line(TWO, right), lost, got])?;
    check_windows(ui, "wm-below-bar", left, &[right])?;
    check_rows_of_the_bar(ui, "wm-bar", BAR_FILL)
}

#[test]
fn an_action_with_the_windows_ends_each_overlay() {
    UiRun::new("overlays", host_env!())
        .run(|ui| {
            open_two_windows(ui)?;
            a_focus_shortcut_hides_the_launcher(ui)?;
            a_focus_shortcut_closes_the_menu(ui)?;
            the_fill_shortcut_closes_the_menu_and_keeps_the_focus(ui)?;
            a_focus_shortcut_takes_the_keyboard_from_the_bar(ui)?;
            a_press_outside_the_menu_only_closes_it(ui)?;
            a_press_after_the_menu_starts_a_drag(ui)?;
            a_full_screen_window_covers_the_bar(ui)?;
            the_fill_shortcut_ends_the_full_screen(ui)?;
            a_focus_shortcut_ends_the_full_screen(ui)?;
            a_menu_ends_the_resize_mode_of_the_arrow_keys(ui)?;
            a_window_for_the_user_takes_the_keyboard_from_the_bar(ui)?;
            a_window_for_the_user_closes_the_menu(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
