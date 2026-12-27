use layer_steps::wait_for_clients;
use muffin_theme::Base;
use test_look::Look;
use test_support::host_env;
use test_support::probe_line::WidgetLine;
use test_support::ui::{DEFAULT_SCREEN, UiRun};

#[test]
fn the_keyboard_goes_back_through_the_surfaces_below_an_overlay() {
    UiRun::new("overlays", host_env!())
        .run(|ui| {
            wait_for_clients(ui, &["bar", "launcher", "sheet"])?;
            let sheet = Look::built_in(Base::Light).work_area_below_bar(DEFAULT_SCREEN);
            ui.act_and_wait(
                |ui| ui.key("f7"),
                &["window: focus=false", "bar: focus=true"],
            )?;
            ui.act_and_wait(
                |ui| ui.key("f6"),
                &[
                    "bar: focus=false",
                    "sheet: focus=true",
                    &WidgetLine::of_surface("sheet", sheet).to_string(),
                ],
            )?;
            ui.shot("layers-sheet")?;
            let launcher_called_by_sheet = format!(
                "launcher: activated action=None anchor=Some(ScreenRect {{ x: {}, y: {},",
                sheet.x, sheet.y
            );
            ui.act_and_wait(
                |ui| ui.key("f5"),
                &[
                    "sheet: hidden by the compositor",
                    "sheet: focus=false",
                    "launcher: focus=true",
                    &launcher_called_by_sheet,
                ],
            )?;
            ui.shot("layers-launcher-replaces-sheet")?;
            ui.act_and_wait(
                |ui| ui.key("esc"),
                &["launcher: focus=false", "bar: focus=true"],
            )?;
            ui.act_and_wait(
                |ui| ui.key("esc"),
                &["bar: focus=false", "window: focus=true"],
            )?;
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
