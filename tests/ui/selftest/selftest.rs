//! This test proves the path that all UI tests use: a probe line, a click, and a
//! screenshot.

use test_support::host_env;
use test_support::screen::{Rect, ScreenProbe};
use test_support::ui::{DEFAULT_SCREEN_SIZE, UiRun};

const SPACE_BETWEEN_EDGE_AND_LABEL: u32 = 8;
const CORNER_RADIUS_AND_OUTLINE: u32 = 3;

#[test]
fn a_click_reaches_the_button_and_the_screenshot_shows_it_at_its_probe_rectangle() {
    let (button, image) = UiRun::new("selftest", host_env!())
        .run(|ui| {
            ui.wait_for("egui-demo: ready")?;
            let button = ui.widget("button")?;
            ui.click_widget("button")?;
            ui.wait_for("egui-demo: clicks=1")?;
            let image = ui.shot("selftest")?;
            Ok((button, image))
        })
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(image.size(), DEFAULT_SCREEN_SIZE);

    let padding = Rect {
        width: SPACE_BETWEEN_EDGE_AND_LABEL - 2 * CORNER_RADIUS_AND_OUTLINE,
        ..button.shrink(CORNER_RADIUS_AND_OUTLINE)
    };
    let probe = ScreenProbe::new(&image);
    let fill = probe
        .color_at(padding.top_left())
        .expect("the button is on the screen");
    probe
        .fill(padding, fill)
        .expect("the button has one fill color next to its label");
    let (_, middle) = button.center();
    probe
        .pixel((button.x - 1, middle), fill)
        .expect_err("the fill ends at the left edge of the probe rectangle");
    probe
        .pixel((button.x_end(), middle), fill)
        .expect_err("the fill ends at the right edge of the probe rectangle");
}
