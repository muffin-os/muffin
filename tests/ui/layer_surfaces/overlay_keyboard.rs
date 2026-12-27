//! This test types while an overlay with the exclusive keyboard is visible. Only the
//! overlay must get the text, and the window must have the look without the focus. Then
//! the overlay asks for a new size.

use layer_steps::{
    PARKED_POINTER, SCREEN, check_absent, color, length, place_line, press_key, wait_for_clients,
    window_in,
};
use muffin_theme::{Focus, Length, Role};
use test_support::host_env;
use test_support::probe_line::WidgetLine;
use test_support::ui::{DEFAULT_SCREEN, UiRun};

#[test]
fn an_overlay_takes_the_keyboard_from_the_window() {
    UiRun::new("overlay_keyboard", host_env!())
        .run(|ui| {
            wait_for_clients(ui, &["launcher"])?;
            ui.park_pointer()?;
            let look = Look::built_in(Base::Light);
            let width = look.length(Length::SizeLauncherWidth);
            let left = (DEFAULT_SCREEN.width - width) / 2;
            let top = DEFAULT_SCREEN.height / 5;
            let full_height = DEFAULT_SCREEN.columns(left..left + width);
            let launcher = full_height.rows(top..top + look.length(Length::SizeRowInput));
            let first_line_index = ui.act_and_wait(
                |ui| ui.key("f5"),
                &[
                    "window: focus=false",
                    "launcher: focus=true",
                    &WidgetLine::of_surface("launcher", launcher).to_string(),
                ],
            )?;
            ui.type_text("muffin")?;
            ui.wait_for("launcher: text=muffin")?;
            ui.check_no_line(first_line_index, "window: text=")?;

            let image = ui.shot("layers-overlay-keyboard")?;
            let probe = ScreenProbe::new(&image);
            let border_width = length(Length::LineWindow);
            let border_color = color(Role::AccentBorder, Focus::Focused);
            probe.border(launcher, border_width, border_color)?;
            let window = window_in(SCREEN);
            let above_launcher = Rect {
                height: (launcher.y - window.y) as u32,
                ..window
            };
            probe.fill(above_launcher, color(Role::Accent, Focus::Unfocused))?;

            ui.act_and_wait(
                |ui| ui.key("f11"),
                &[WidgetLine::of_surface("launcher", full_height).to_string()],
            )?;
            let image = ui.shot("layers-overlay-full-height")?;
            Screen::new(&image, &look).check_border(full_height, border_width, Role::AccentBorder)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
