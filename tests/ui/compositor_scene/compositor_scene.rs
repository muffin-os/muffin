//! This test shows two windows that overlap. The client of the upper window
//! ends, and the client of the lower window destroys its window. After each
//! step, the test examines each pixel of the screen.

use compositor_scene::BACKGROUND;
use muffin_theme::Rgb;
use test_support::host_env;
use test_support::screen::{Rect, ScreenProbe};
use test_support::ui::{DEFAULT_SCREEN_SIZE, UiRun};
use test_support::vnc::Image;

const LOWER: &str = "scene-lower";
const UPPER: &str = "scene-upper";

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

/// This function checks each pixel except the one below the pointer. The last
/// window of `windows` is on top.
fn check_screen(image: &Image, windows: &[Window]) -> Result<(), String> {
    let [_, red, green, blue] = BACKGROUND.to_be_bytes();
    let probe = ScreenProbe::new(image);
    let screen = probe.full_screen();
    for point in (0..screen.y_end()).flat_map(|y| (0..screen.x_end()).map(move |x| (x, y))) {
        if point == POINTER {
            continue;
        }
        let expected = windows
            .iter()
            .rfind(|window| window.contains(point))
            .map_or([red, green, blue], |window| {
                [window.color.red, window.color.green, window.color.blue]
            });
        probe.pixel(point, expected)?;
    }
    Ok(())
}

#[test]
fn a_window_that_closes_leaves_no_pixels() {
    UiRun::new("compositor_scene", host_env!())
        .run(|ui| {
            ui.wait_for("scene-upper: widget")?;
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
