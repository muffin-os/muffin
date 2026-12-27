//! This test shows two windows. The buffer of the lower window also has the pixels below
//! the upper window, because the lower window filled the screen before. The client of the
//! upper window ends, and the client of the lower window destroys its window. After each
//! step, the test examines each pixel of the screen.

use std::time::Duration;

use muffin_theme::{Rgb, Role};
use test_support::host_env;
use test_support::probe_line::WidgetLine;
use test_support::screen::{Rect, Rgb};
use test_support::ui::{DEFAULT_SCREEN, UiRun};
use test_support::vnc::Image;

#[derive(Clone, Copy)]
struct Window {
    rect: Rect,
    color: Rgb,
}

impl Window {
    fn contains(self, (x, y): (i32, i32)) -> bool {
        (self.rect.x..self.rect.x_end()).contains(&x)
            && (self.rect.y..self.rect.y_end()).contains(&y)
    }
}

/// This function waits until the lower window printed its place beside the upper window.
fn wait_for_two_windows(ui: &mut UiSession) -> Result<(), String> {
    ui.wait_for("scene-upper: widget")?;
    let is_place_of_lower = |line: &&String| line.contains("scene-lower: widget");
    while ui.transcript().iter().filter(is_place_of_lower).count() < 2 {
        ui.sleep(LINE_POLL_INTERVAL)?;
    }
    Ok(())
}

/// This function checks each pixel except the one below the pointer.
fn check_screen(image: &Image, windows: &[Window]) -> Result<(), String> {
    let background = scene_colors::color(Role::Desktop);
    let probe = ScreenProbe::new(image);
    let screen = probe.full_screen();
    for point in (0..screen.y_end()).flat_map(|y| (0..screen.x_end()).map(move |x| (x, y))) {
        if point == POINTER {
            continue;
        }
        let expected = windows
            .iter()
            .find(|window| window.contains(point))
            .map_or(background, |window| window.color);
        probe.pixel(point, [expected.red, expected.green, expected.blue])?;
    }
    Ok(())
}

#[test]
fn a_window_that_closes_leaves_no_pixels() {
    UiRun::new("compositor_scene", host_env!())
        .run(|ui| {
            let look = Look::built_in(Base::Light);
            let content_line = |program, tile| {
                WidgetLine::of_surface(program, look.window_content(tile)).to_string()
            };
            let two = const { NonZeroU32::new(2).unwrap() };
            let tiles = look.equally_wide_tiles(DEFAULT_SCREEN, two);
            let [left_tile, right_tile] = tiles[..] else {
                return Err(format!("not two tiles: {tiles:?}"));
            };
            ui.wait_for_lines(
                0,
                &[
                    content_line(LOWER, left_tile),
                    content_line(UPPER, right_tile),
                ],
            )?;
            let lower = Window {
                rect: ui.widget("lower")?,
                color: scene_colors::lower(),
            };
            let upper = Window {
                rect: ui.widget("upper")?,
                color: scene_colors::upper(),
            };
            ui.park_pointer()?;
            let image = ui.shot("scene-two-windows")?;
            check_screen(&image, &look, &[lower, upper])
                .map_err(|e| format!("two windows: {e}"))?;

            let only_tile = look.only_tile(DEFAULT_SCREEN);
            ui.act_and_wait(
                |ui| ui.key("ret"),
                &[
                    content_line(LOWER, only_tile),
                    format!("{LOWER}: the upper client ended"),
                ],
            )?;
            let lower = Window {
                content: ui.widget("scene-lower")?,
                focus: Focus::Focused,
                ..lower
            };
            if !lower.content.contains((upper.content.x, upper.content.y)) {
                return Err(format!(
                    "the lower window does not cover the place of the upper window: {:?}",
                    lower.content
                ));
            }
            let image = ui.shot("scene-after-close")?;
            check_screen(&image, &look, &[lower]).map_err(|e| format!("after the close: {e}"))?;

            ui.key("ret")?;
            ui.wait_for(&format!("{LOWER}: destroyed the window"))?;
            let image = ui.shot("scene-after-destroy")?;
            check_screen(&image, &look, &[]).map_err(|e| format!("after the destroy: {e}"))
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
