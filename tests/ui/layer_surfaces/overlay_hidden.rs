use layer_steps::wait_for_clients;
use muffin_theme::{Base, Role};
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::ui::{MouseButton, UiRun, UiSession};

fn check_esc_hides_launcher(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.key("f5"),
        &[
            "window: focus=false",
            "launcher: focus=true",
            "launcher: widget",
        ],
    )?;
    let launcher = ui.widget("launcher")?;
    let first_line_index = ui.act_and_wait(
        |ui| ui.key("esc"),
        &["compositor: layer launcher hidden", "window: focus=true"],
    )?;
    ui.type_text("muffin")?;
    ui.wait_for("window: text=muffin")?;
    ui.check_no_line(first_line_index, "launcher: text=")?;
    let image = ui.shot("layers-overlay-hidden")?;
    Screen::new(&image, &Look::built_in(Base::Light)).check_fill(launcher, Role::Accent)
}

fn check_outside_press_hides_launcher(ui: &mut UiSession) -> Result<(), String> {
    let window = ui.widget("window")?;
    ui.move_to(window.top_left())?;
    ui.act_and_wait(
        |ui| ui.key("f5"),
        &["window: focus=false", "launcher: focus=true"],
    )?;
    let first_line_index = ui.act_and_wait(
        |ui| ui.click(MouseButton::Left),
        &["launcher: hidden by the compositor", "window: focus=true"],
    )?;
    // The window gets its input in sequence, so a press that it got has its line before the line
    // of this text.
    ui.type_text("!")?;
    ui.wait_for("window: text=muffin!")?;
    ui.check_no_line(first_line_index, "window: press")?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("window: press")
}

#[test]
fn the_window_has_the_focus_again_after_the_overlay_hides() {
    UiRun::new("overlay_hidden", host_env!())
        .run(|ui| {
            wait_for_clients(ui, &["launcher"])?;
            ui.move_to(PARKED_POINTER)?;
            press_key(ui, "f5", &["launcher: focus=true", "launcher: widget"])?;
            let launcher = ui.widget("launcher")?;

            let line_count = press_key(
                ui,
                "esc",
                &["compositor: layer launcher hidden", "window: focus=true"],
            )?;
            ui.type_text("muffin")?;
            ui.wait_for("window: text=muffin")?;
            check_absent(ui, line_count, "launcher: text=")?;
            let image = ui.shot("layers-overlay-hidden")?;
            ScreenProbe::new(&image).fill(launcher, color(Role::Accent, Focus::Focused))?;

            // The pointer is in the window and outside the launcher.
            let window = ui.widget("window")?;
            ui.move_to((window.x, window.y))?;
            press_key(ui, "f5", &["launcher: focus=true"])?;
            let line_count = ui.transcript().len();
            ui.click(MouseButton::Left)?;
            wait_for_all(
                ui,
                line_count,
                &["launcher: hidden by the compositor", "window: focus=true"],
            )?;
            // The window gets the text after the press. Thus, when the window prints the
            // text, it already printed the line of a press that it got.
            ui.type_text("!")?;
            ui.wait_for("window: text=muffin!")?;
            check_absent(ui, line_count, "window: press")?;
            ui.click(MouseButton::Left)?;
            ui.wait_for("window: press")
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
