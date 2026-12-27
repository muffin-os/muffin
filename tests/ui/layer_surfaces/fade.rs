use layer_steps::wait_for_clients;
use muffin_settings::Corner;
use muffin_theme::{Base, Role, Theme};
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::probe_line::WidgetLine;
use test_support::ui::{DEFAULT_SCREEN, UiRun, UiSession};

const NOTIFICATION_GETS_KEYBOARD: [&str; 2] = ["window: focus=false", "notification: focus=true"];

fn check_fade_time(ui: &mut UiSession, first_line_index: usize) -> Result<(), String> {
    let fade_millis = Theme::built_in(Base::Light).times().fade.as_millis();
    ui.wait_for(&format!(
        "compositor: layer notification fade starts for {fade_millis}ms"
    ))?;
    ui.wait_for("compositor: layer notification fade ends after ")?;
    let elapsed_millis = ui
        .transcript()
        .iter()
        .skip(first_line_index)
        .find_map(|line| line.split_once("fade ends after ")?.1.strip_suffix("ms"))
        .and_then(|millis| millis.parse::<u128>().ok())
        .ok_or("the line about the end of the fade has no time")?;
    if elapsed_millis < fade_millis {
        return Err(format!("the fade took only {elapsed_millis} ms"));
    }
    Ok(())
}

#[test]
fn a_notification_fades_in_and_does_not_take_the_keyboard() {
    UiRun::new("fade", host_env!())
        .run(|ui| {
            wait_for_clients(ui, &["notification"])?;
            let look = Look::built_in(Base::Light);
            let notification = look.notification_place(DEFAULT_SCREEN, Corner::BottomLeft, 0);
            let first_line_index = ui.act_and_wait(
                |ui| ui.key("f9"),
                &[
                    "compositor: layer notification fade ends",
                    &WidgetLine::of_surface("notification", notification).to_string(),
                ],
            )?;
            check_fade_time(ui, first_line_index)?;
            let image = ui.shot("layers-fade-complete")?;
            Screen::new(&image, &look).check_fill(notification, Role::SurfaceRaised)?;

            ui.type_text("a")?;
            ui.wait_for("window: text=a")?;
            ui.check_no_line(first_line_index, "notification: focus=true")?;
            ui.act_and_wait(|ui| ui.key("f10"), &NOTIFICATION_GETS_KEYBOARD)?;
            ui.act_and_wait(
                |ui| ui.key("esc"),
                &["window: focus=true", "notification: focus=false"],
            )?;

            ui.act_and_wait(|ui| ui.key("f10"), &NOTIFICATION_GETS_KEYBOARD)?;
            let first_line_index = ui.act_and_wait(
                |ui| ui.key("f12"),
                &[
                    "compositor: layer notification hidden",
                    "window: focus=true",
                    "compositor: layer notification shown",
                ],
            )?;
            ui.type_text("b")?;
            ui.wait_for("window: text=ab")?;
            ui.check_no_line(first_line_index, "notification: focus=true")
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
