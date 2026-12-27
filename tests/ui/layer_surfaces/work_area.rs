use layer_steps::wait_for_clients;
use muffin_theme::{Base, Length, Role};
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::probe_line::WidgetLine;
use test_support::ui::{DEFAULT_SCREEN, UiRun};

#[test]
fn a_window_fills_the_screen_without_the_exclusive_zone_of_the_bar() {
    UiRun::new("work_area", host_env!())
        .run(|ui| {
            wait_for_clients(ui, &["bar"])?;
            ui.park_pointer()?;
            let look = Look::built_in(Base::Light);
            let bar = DEFAULT_SCREEN.rows(0..look.length(Length::SizeRow));
            let work_area = look.work_area_below_bar(DEFAULT_SCREEN);
            let content_below_bar = look.window_content(look.only_tile(work_area));
            ui.act_and_wait(
                |ui| ui.key("f7"),
                &[
                    "bar: focus=true",
                    &WidgetLine::of_surface("bar", bar).to_string(),
                    &WidgetLine::of_surface("window", content_below_bar).to_string(),
                ],
            )?;
            // The activation gave the keyboard to the bar. The colors below are the colors of a
            // window with the focus.
            ui.act_and_wait(|ui| ui.key("esc"), &["window: focus=true"])?;

            let image = ui.shot("layers-work-area")?;
            let screen = Screen::new(&image, &look);
            screen.check_fill(bar, Role::SurfaceRaised)?;
            screen.check_fill(content_below_bar, Role::Accent)?;

            let full_content = look.window_content(look.only_tile(DEFAULT_SCREEN));
            ui.act_and_wait(
                |ui| ui.key("f8"),
                &[
                    "compositor: layer bar hidden",
                    &WidgetLine::of_surface("window", full_content).to_string(),
                ],
            )?;
            let image = ui.shot("layers-no-bar")?;
            Screen::new(&image, &look).check_fill(full_content, Role::Accent)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
