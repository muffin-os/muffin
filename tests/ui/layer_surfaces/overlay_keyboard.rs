use layer_steps::wait_for_clients;
use muffin_theme::{Base, Focus, Length, Role};
use test_look::{Look, Screen};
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
            let border_width = look.length(Length::LineWindow);
            Screen::new(&image, &look).check_border(launcher, border_width, Role::AccentBorder)?;
            let content = look.window_content(look.only_tile(DEFAULT_SCREEN));
            let content_above_launcher = content.screen_rows(content.y..launcher.y);
            Screen::new(&image, &look.clone().with_focus(Focus::Unfocused))
                .check_fill(content_above_launcher, Role::Accent)?;

            ui.act_and_wait(
                |ui| ui.key("f11"),
                &[WidgetLine::of_surface("launcher", full_height).to_string()],
            )?;
            let image = ui.shot("layers-overlay-full-height")?;
            Screen::new(&image, &look).check_border(full_height, border_width, Role::AccentBorder)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
