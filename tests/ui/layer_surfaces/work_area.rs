//! This test shows and hides a bar with an exclusive zone. The window that fills the
//! work area must get the new size each time.

use layer_steps::{
    PARKED_POINTER, SCREEN, color, length, place_line, press_key, wait_for_clients,
    work_area_below_bar,
};
use muffin_theme::{Focus, Length, Role};
use test_support::host_env;
use test_support::probe_line::WidgetLine;
use test_support::ui::{DEFAULT_SCREEN, UiRun};

#[test]
fn a_window_fills_the_screen_without_the_exclusive_zone_of_the_bar() {
    UiRun::new("work_area", host_env!())
        .run(|ui| {
            wait_for_clients(ui, &["bar"])?;
            ui.move_to(PARKED_POINTER)?;
            let bar = Rect {
                height: length(Length::SizeRow),
                ..SCREEN
            };
            let work_area = work_area_below_bar();
            press_key(
                ui,
                "f7",
                &[
                    &place_line("bar", bar),
                    &place_line("window", work_area),
                    "bar: focus=true",
                    &WidgetLine::of_surface("bar", bar).to_string(),
                    &WidgetLine::of_surface("window", content_below_bar).to_string(),
                ],
            )?;
            // The activation gave the keyboard to the bar. The colors below are the colors of a
            // window with the focus.
            ui.act_and_wait(|ui| ui.key("esc"), &["window: focus=true"])?;

            let image = ui.shot("layers-work-area")?;
            let probe = ScreenProbe::new(&image);
            probe.fill(bar, color(Role::SurfaceRaised, Focus::Focused))?;
            let above_pointer = Rect {
                height: work_area.height - 1,
                ..work_area
            };
            probe.fill(above_pointer, color(Role::Accent, Focus::Focused))?;

            let full_content = look.window_content(look.only_tile(DEFAULT_SCREEN));
            ui.act_and_wait(
                |ui| ui.key("f8"),
                &[
                    "compositor: layer bar hidden",
                    &place_line("window", SCREEN),
                ],
            )?;
            let image = ui.shot("layers-no-bar")?;
            ScreenProbe::new(&image).fill(bar, color(Role::Accent, Focus::Focused))
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
