use std::fmt;

use muffin_theme::Role;
use test_look::{Screen, check_shot};
use test_support::host_env;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use wm_steps::{
    ARROW_KEY_RESIZE_DESIGN_PIXELS, ONE, THREE, TWO, any_client, check_windows, closed_line,
    end_drag, focus_line, focus_moves, key_and_wait, light, only_tile, point_in_gap_below,
    point_in_gap_right_of, shortcut, shortcut_and_wait, split_left_right, split_longer_side,
    split_top_bottom, text_line, tile_key, tile_line,
};

const EXTRA: &str = "wm-one-extra";
const ANSWER: &str = "wm-one-answer";
const FADES_IN: &str = "fades in";

#[derive(Clone, Copy)]
enum ResizeCursor {
    Horizontal,
    Vertical,
}

impl fmt::Display for ResizeCursor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        })
    }
}

impl ResizeCursor {
    fn movement(self, distance: i32) -> (i32, i32) {
        match self {
            Self::Horizontal => (distance, 0),
            Self::Vertical => (0, distance),
        }
    }

    fn colors_at_offsets_from_pointer(self) -> [((i32, i32), Role); 4] {
        let horizontal = [
            ((-5, -2), Role::CursorOutline),
            ((-6, -2), Role::CursorFill),
            ((0, -2), Role::CursorOutline),
            ((0, -1), Role::CursorFill),
        ];
        match self {
            Self::Horizontal => horizontal,
            Self::Vertical => horizontal.map(|((x, y), role)| ((y, x), role)),
        }
    }

    fn check(self, screen: &Screen, (pointer_x, pointer_y): (i32, i32)) -> Result<(), String> {
        self.colors_at_offsets_from_pointer()
            .into_iter()
            .try_for_each(|((x, y), role)| {
                let pixel = Rect {
                    x: pointer_x + x,
                    y: pointer_y + y,
                    width: 1,
                    height: 1,
                };
                screen.check_fill(pixel, role)
            })
    }
}

#[derive(Clone, Copy)]
struct ThreeTiles {
    left_width: u32,
    top_right_height: u32,
}

impl ThreeTiles {
    fn of_new_windows() -> Self {
        let [left, right] = split_longer_side(&light(), only_tile());
        let [top_right, _] = split_longer_side(&light(), right);
        Self {
            left_width: left.width,
            top_right_height: top_right.height,
        }
    }

    fn columns(self) -> [Rect; 2] {
        split_left_right(&light(), only_tile(), self.left_width)
    }

    fn tiles(self) -> [Rect; 3] {
        let [left, right] = self.columns();
        let [top_right, bottom_right] = split_top_bottom(&light(), right, self.top_right_height);
        [left, top_right, bottom_right]
    }

    fn with_moved_splits(self, right: i32, down: i32) -> Self {
        Self {
            left_width: self.left_width.saturating_add_signed(right),
            top_right_height: self.top_right_height.saturating_add_signed(down),
        }
    }

    fn lines_of_changes_after(self, old: Self) -> Vec<String> {
        [ONE, TWO, THREE]
            .into_iter()
            .zip(self.tiles())
            .zip(old.tiles())
            .filter(|((_, tile), old_tile)| tile != old_tile)
            .map(|((window, tile), _)| tile_line(window, tile))
            .collect()
    }

    fn move_splits(
        &mut self,
        ui: &mut UiSession,
        (right, down): (i32, i32),
        action: impl FnOnce(&mut UiSession) -> Result<(), String>,
    ) -> Result<(), String> {
        let resized = self.with_moved_splits(right, down);
        ui.act_and_wait(action, &resized.lines_of_changes_after(*self))?;
        *self = resized;
        Ok(())
    }
}

fn arrow_key_step() -> i32 {
    light().pixels(ARROW_KEY_RESIZE_DESIGN_PIXELS).cast_signed()
}

fn open_two_windows(ui: &mut UiSession) -> Result<(), String> {
    let [left, right] = ThreeTiles::of_new_windows().columns();
    ui.wait_for_lines(0, &[tile_line(ONE, only_tile()), focus_line(ONE, true)])?;
    let [lost, got] = focus_moves(ONE, TWO);
    key_and_wait(
        ui,
        tile_key::START_NEXT_PROGRAM,
        &[tile_line(ONE, left), tile_line(TWO, right), lost, got],
    )?;
    Ok(())
}

fn exchange_the_two_windows_and_back(ui: &mut UiSession) -> Result<(), String> {
    let [left, right] = ThreeTiles::of_new_windows().columns();
    shortcut_and_wait(
        ui,
        &["shift", "left"],
        &[tile_line(ONE, right), tile_line(TWO, left)],
    )?;
    shortcut_and_wait(
        ui,
        &["shift", "right"],
        &[tile_line(ONE, left), tile_line(TWO, right)],
    )?;
    Ok(())
}

fn open_the_third_window(ui: &mut UiSession) -> Result<(), String> {
    let [left, top_right, bottom_right] = ThreeTiles::of_new_windows().tiles();
    let [lost, got] = focus_moves(TWO, THREE);
    let line_index = key_and_wait(
        ui,
        tile_key::START_NEXT_PROGRAM,
        &[
            tile_line(TWO, top_right),
            tile_line(THREE, bottom_right),
            lost,
            got,
        ],
    )?;
    // A fade tells the user about a window that a program opens by itself.
    ui.check_no_line(line_index, FADES_IN)?;
    check_windows(ui, "wm-three-windows", bottom_right, &[left, top_right])
}

fn move_the_focus(ui: &mut UiSession) -> Result<(), String> {
    shortcut_and_wait(ui, &["up"], &focus_moves(THREE, TWO))?;
    shortcut_and_wait(ui, &["left"], &focus_moves(TWO, ONE))?;
    // The middle of the first window is next to the gap between the two windows of the right
    // column, so the design does not tell which of them gets the focus.
    shortcut_and_wait(ui, &["right"], &[focus_line(ONE, false)])?;
    ui.click_widget(TWO)?;
    shortcut_and_wait(ui, &["down"], &focus_moves(TWO, THREE))?;
    Ok(())
}

fn the_focused_window_moves_and_keeps_the_keyboard(ui: &mut UiSession) -> Result<(), String> {
    let [_, top_right, bottom_right] = ThreeTiles::of_new_windows().tiles();
    shortcut_and_wait(
        ui,
        &["shift", "up"],
        &[tile_line(THREE, top_right), tile_line(TWO, bottom_right)],
    )?;
    shortcut_and_wait(
        ui,
        &["shift", "down"],
        &[tile_line(THREE, bottom_right), tile_line(TWO, top_right)],
    )?;
    ui.act_and_wait(|ui| ui.type_text("m"), &[text_line(THREE, "m")])?;
    Ok(())
}

fn fill_the_workspace_with_the_third_window(ui: &mut UiSession) -> Result<(), String> {
    shortcut_and_wait(
        ui,
        &[shortcut::FILL_WORKSPACE],
        &[tile_line(THREE, only_tile())],
    )?;
    check_windows(ui, "wm-fill", only_tile(), &[])
}

fn the_window_that_gets_the_focus_fills_the_workspace(ui: &mut UiSession) -> Result<(), String> {
    let [left, _, _] = ThreeTiles::of_new_windows().tiles();
    // The first window comes after the last one.
    let [lost, got] = focus_moves(THREE, ONE);
    shortcut_and_wait(ui, &["right"], &[tile_line(ONE, only_tile()), lost, got])?;
    check_windows(ui, "wm-fill-next", only_tile(), &[])?;
    let [lost, got] = focus_moves(ONE, THREE);
    shortcut_and_wait(
        ui,
        &["left"],
        &[
            tile_line(ONE, left),
            tile_line(THREE, only_tile()),
            lost,
            got,
        ],
    )?;
    Ok(())
}

fn end_the_fill_of_the_third_window(ui: &mut UiSession) -> Result<(), String> {
    let [_, _, bottom_right] = ThreeTiles::of_new_windows().tiles();
    shortcut_and_wait(
        ui,
        &[shortcut::FILL_WORKSPACE],
        &[tile_line(THREE, bottom_right)],
    )?;
    Ok(())
}

fn resize_the_third_window_with_the_arrow_keys(
    ui: &mut UiSession,
    tiles: &mut ThreeTiles,
) -> Result<(), String> {
    let step = arrow_key_step();
    shortcut_and_wait(ui, &[shortcut::RESIZE_WINDOW], &[])?;
    // The right edge and the bottom edge of the third window are at the edges of the screen, so
    // the arrow keys move the opposite edges.
    tiles.move_splits(ui, (-step, 0), |ui| ui.key("left"))?;
    tiles.move_splits(ui, (0, -step), |ui| ui.key("up"))?;
    the_window_gets_text_only_after_the_resize_mode(ui, "esc", text_line(THREE, "me"))
}

fn resize_the_first_window_with_the_arrow_keys(
    ui: &mut UiSession,
    tiles: &mut ThreeTiles,
) -> Result<(), String> {
    shortcut_and_wait(ui, &["left"], &focus_moves(THREE, ONE))?;
    shortcut_and_wait(ui, &[shortcut::RESIZE_WINDOW], &[])?;
    for _ in 0..3 {
        tiles.move_splits(ui, (arrow_key_step(), 0), |ui| ui.key("right"))?;
    }
    the_window_gets_text_only_after_the_resize_mode(ui, "ret", text_line(ONE, "e"))
}

fn the_window_gets_text_only_after_the_resize_mode(
    ui: &mut UiSession,
    qcode_that_ends_the_mode: &str,
    line_without_ignored_text: String,
) -> Result<(), String> {
    ui.act_and_wait(
        |ui| {
            ui.type_text("x")?;
            ui.key(qcode_that_ends_the_mode)?;
            ui.type_text("e")
        },
        &[line_without_ignored_text],
    )?;
    Ok(())
}

fn check_resize_cursor(
    ui: &mut UiSession,
    cursor: ResizeCursor,
    pointer: (i32, i32),
) -> Result<(), String> {
    let shot = format!("wm-resize-{cursor}");
    check_shot(ui, &shot, &light(), [], |screen, []| {
        cursor.check(screen, pointer)
    })
}

fn drag_a_gap(
    ui: &mut UiSession,
    tiles: &mut ThreeTiles,
    cursor: ResizeCursor,
    point_in_gap: (i32, i32),
    distances: &[i32],
) -> Result<(), String> {
    ui.move_to(point_in_gap)?;
    check_resize_cursor(ui, cursor, point_in_gap)?;
    ui.press(MouseButton::Left)?;
    let (mut x, mut y) = point_in_gap;
    for &distance in distances {
        let (right, down) = cursor.movement(distance);
        x += right;
        y += down;
        tiles.move_splits(ui, (right, down), |ui| ui.move_to((x, y)))?;
    }
    end_drag(ui)
}

fn drag_the_gaps(ui: &mut UiSession, tiles: &mut ThreeTiles) -> Result<(), String> {
    let line_index = ui.transcript().len();
    let [left, _, _] = tiles.tiles();
    let right_of_left = point_in_gap_right_of(left);
    drag_a_gap(
        ui,
        tiles,
        ResizeCursor::Horizontal,
        right_of_left,
        &[120, -200],
    )?;
    let [_, top_right, _] = tiles.tiles();
    let below_top_right = point_in_gap_below(top_right);
    drag_a_gap(ui, tiles, ResizeCursor::Vertical, below_top_right, &[60])?;

    let [left, top_right, bottom_right] = tiles.tiles();
    check_windows(ui, "wm-after-resize", left, &[top_right, bottom_right])?;
    ui.check_no_line(line_index, any_client::PRESS_LINE)
}

fn show_an_empty_workspace(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.click_widget(THREE), &focus_moves(ONE, THREE))?;
    shortcut_and_wait(ui, &["2"], &[focus_line(THREE, false)])?;
    ui.park_pointer()?;
    check_shot(ui, "wm-empty-workspace", &light(), [], |screen, []| {
        let above_pointer = DEFAULT_SCREEN.rows(0..DEFAULT_SCREEN.height - 1);
        screen.check_fill(above_pointer, Role::Desktop)
    })
}

fn each_workspace_remembers_its_focused_window(ui: &mut UiSession) -> Result<(), String> {
    shortcut_and_wait(ui, &["1"], &[focus_line(THREE, true)])?;
    shortcut_and_wait(
        ui,
        &[shortcut::GO_TO_PREVIOUS_WORKSPACE],
        &[focus_line(THREE, false)],
    )?;
    shortcut_and_wait(
        ui,
        &[shortcut::GO_TO_PREVIOUS_WORKSPACE],
        &[focus_line(THREE, true)],
    )?;
    Ok(())
}

fn move_a_window_to_each_workspace_and_back(
    ui: &mut UiSession,
    tiles: ThreeTiles,
) -> Result<(), String> {
    let [left, right] = tiles.columns();
    // The third window splits the tile of the second window again at each return.
    let [top_right, bottom_right] = split_longer_side(&light(), right);
    for number in 2..=10 {
        let digit = (number % 10).to_string();
        let [lost, got] = focus_moves(THREE, TWO);
        shortcut_and_wait(
            ui,
            &["shift", &digit],
            &[
                tile_line(THREE, only_tile()),
                tile_line(TWO, right),
                lost,
                got,
            ],
        )?;
        shortcut_and_wait(ui, &[&digit], &focus_moves(TWO, THREE))?;
        shortcut_and_wait(
            ui,
            &["shift", "1"],
            &[
                tile_line(THREE, bottom_right),
                tile_line(TWO, top_right),
                focus_line(THREE, false),
            ],
        )?;
        shortcut_and_wait(ui, &["1"], &[focus_line(THREE, true)])?;
    }
    check_windows(ui, "wm-after-workspaces", bottom_right, &[left, top_right])
}

fn close_the_third_window(ui: &mut UiSession, right: Rect) -> Result<(), String> {
    shortcut_and_wait(
        ui,
        &[shortcut::CLOSE_WINDOW],
        &[
            closed_line(THREE),
            tile_line(TWO, right),
            focus_line(TWO, true),
        ],
    )?;
    Ok(())
}

fn a_window_without_a_cause_fades_in_without_the_focus(
    ui: &mut UiSession,
    [left, right]: [Rect; 2],
) -> Result<(), String> {
    shortcut_and_wait(ui, &["left"], &focus_moves(TWO, ONE))?;
    // Only a window that is not the largest one shows that the new window splits the tile of its
    // own program.
    if left.width >= right.width {
        return Err(format!("{left} is not smaller than {right}"));
    }
    let fade_millis = light().theme().times().fade.as_millis();
    let [top_left, bottom_left] = split_longer_side(&light(), left);
    let line_index = key_and_wait(
        ui,
        tile_key::OPEN_WINDOW_WITHOUT_CAUSE,
        &[
            tile_line(ONE, top_left),
            tile_line(EXTRA, bottom_left),
            format!("compositor: window {EXTRA:?} {FADES_IN} for {fade_millis}ms"),
            format!("compositor: window {EXTRA:?} fade ends"),
        ],
    )?;
    ui.type_text("n")?;
    ui.wait_for_lines(line_index, &[text_line(ONE, "en")])?;
    ui.check_no_line(line_index, &focus_line(EXTRA, true))
}

fn a_window_as_an_answer_gets_the_focus_without_a_fade(
    ui: &mut UiSession,
    [left, right]: [Rect; 2],
) -> Result<(), String> {
    let [top_left, bottom_left] = split_longer_side(&light(), left);
    let [first_half, second_half] = split_longer_side(&light(), top_left);
    let [lost, got] = focus_moves(ONE, ANSWER);
    let line_index = key_and_wait(
        ui,
        tile_key::OPEN_WINDOW_AS_ANSWER,
        &[
            tile_line(ONE, first_half),
            tile_line(ANSWER, second_half),
            lost,
            got,
        ],
    )?;
    ui.check_no_line(line_index, FADES_IN)?;
    check_windows(
        ui,
        "wm-second-windows",
        second_half,
        &[first_half, bottom_left, right],
    )?;
    shortcut_and_wait(
        ui,
        &[shortcut::CLOSE_WINDOW],
        &[
            closed_line(ANSWER),
            tile_line(ONE, top_left),
            focus_line(ONE, true),
        ],
    )?;
    Ok(())
}

fn close_the_window_without_a_cause(ui: &mut UiSession, left: Rect) -> Result<(), String> {
    shortcut_and_wait(ui, &["down"], &focus_moves(ONE, EXTRA))?;
    shortcut_and_wait(
        ui,
        &[shortcut::CLOSE_WINDOW],
        &[
            closed_line(EXTRA),
            tile_line(ONE, left),
            focus_line(ONE, true),
        ],
    )?;
    Ok(())
}

fn close_the_first_window_while_its_child_program_runs(ui: &mut UiSession) -> Result<(), String> {
    shortcut_and_wait(
        ui,
        &[shortcut::CLOSE_WINDOW],
        &[
            closed_line(ONE),
            tile_line(TWO, only_tile()),
            focus_line(TWO, true),
        ],
    )?;
    check_windows(ui, "wm-after-close", only_tile(), &[])
}

#[test]
fn the_shortcuts_and_the_mouse_arrange_the_windows() {
    UiRun::new("window_management", host_env!())
        .run(|ui| {
            open_two_windows(ui)?;
            exchange_the_two_windows_and_back(ui)?;
            open_the_third_window(ui)?;
            move_the_focus(ui)?;
            the_focused_window_moves_and_keeps_the_keyboard(ui)?;
            fill_the_workspace_with_the_third_window(ui)?;
            the_window_that_gets_the_focus_fills_the_workspace(ui)?;
            end_the_fill_of_the_third_window(ui)?;

            let mut tiles = ThreeTiles::of_new_windows();
            resize_the_third_window_with_the_arrow_keys(ui, &mut tiles)?;
            resize_the_first_window_with_the_arrow_keys(ui, &mut tiles)?;
            drag_the_gaps(ui, &mut tiles)?;
            show_an_empty_workspace(ui)?;
            each_workspace_remembers_its_focused_window(ui)?;
            move_a_window_to_each_workspace_and_back(ui, tiles)?;

            let columns = tiles.columns();
            let [left, right] = columns;
            close_the_third_window(ui, right)?;
            a_window_without_a_cause_fades_in_without_the_focus(ui, columns)?;
            a_window_as_an_answer_gets_the_focus_without_a_fade(ui, columns)?;
            close_the_window_without_a_cause(ui, left)?;
            close_the_first_window_while_its_child_program_runs(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
