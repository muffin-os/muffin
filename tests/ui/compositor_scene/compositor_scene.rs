use std::num::NonZeroU32;

use muffin_theme::{Base, Focus, Role};
use test_look::{Look, Screen, rgb};
use test_support::host_env;
use test_support::probe_line::WidgetLine;
use test_support::screen::{Rect, Rgb};
use test_support::ui::{DEFAULT_SCREEN, UiRun};
use test_support::vnc::Image;

const LOWER: &str = "scene-lower";
const UPPER: &str = "scene-upper";

#[derive(Clone, Copy)]
struct Window {
    tile: Rect,
    color: Rgb,
    focus: Focus,
}

impl Window {
    fn check_pixel(self, screen: &Screen, point: (i32, i32)) -> Result<(), String> {
        let look = screen.look;
        if look.window_content(self.tile).contains(point) {
            screen.probe.pixel(point, self.color)
        } else if look.title_bar(self.tile).contains(point) {
            // The title bar has a text and icons, so it has no single color.
            Ok(())
        } else {
            let window_look = look.clone().with_focus(self.focus);
            let border = window_look.color(window_look.window_border());
            screen.probe.pixel(point, border)
        }
    }
}

fn check_screen(image: &Image, look: &Look, windows: &[Window]) -> Result<(), String> {
    let screen = Screen::new(image, look);
    let area = screen.probe.full_screen();
    for point in area.points_by_row() {
        // `UiSession::park_pointer` leaves the tip of the pointer at the last pixel.
        if point == area.last_pixel() {
            continue;
        }
        match windows.iter().find(|window| window.tile.contains(point)) {
            Some(window) => window.check_pixel(&screen, point)?,
            None => screen.check_pixel(point, Role::Desktop)?,
        }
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
                tile: left_tile,
                color: rgb(scene_colors::lower()),
                focus: Focus::Unfocused,
            };
            let upper = Window {
                tile: right_tile,
                color: rgb(scene_colors::upper()),
                focus: Focus::Focused,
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
                tile: only_tile,
                focus: Focus::Focused,
                ..lower
            };
            let image = ui.shot("scene-after-close")?;
            check_screen(&image, &look, &[lower]).map_err(|e| format!("after the close: {e}"))?;

            ui.key("ret")?;
            ui.wait_for(&format!("{LOWER}: destroyed the window"))?;
            let image = ui.shot("scene-after-destroy")?;
            check_screen(&image, &look, &[]).map_err(|e| format!("after the destroy: {e}"))
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
