use popup_steps::{menu_below, open_menu, type_text};
use test_support::host_env;
use test_support::screen::Rect;
use test_support::ui::{MouseButton, UiRun, UiSession};

fn check_press_in_menu_hides_nothing(ui: &mut UiSession, menu: Rect) -> Result<(), String> {
    ui.move_to(menu.center())?;
    let first_line_index = ui.act_and_wait(
        |ui| ui.click(MouseButton::Left),
        &["menu: press", "menu: release"],
    )?;
    ui.check_no_line(first_line_index, "layer launcher hidden")
}

fn check_press_in_launcher_closes_only_the_menu(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = ui.act_and_wait(
        |ui| ui.click_widget("launcher"),
        &["menu: closed by the compositor"],
    )?;
    type_text(ui, "launcher", "a", "c")?;
    ui.check_no_line(first_line_index, "launcher: press")?;
    ui.check_no_line(first_line_index, "layer launcher hidden")
}

fn check_press_in_window_hides_menu_and_launcher(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = ui.act_and_wait(
        |ui| ui.click_widget("title"),
        &[
            "menu: closed by the compositor",
            "compositor: layer launcher hidden",
        ],
    )?;
    type_text(ui, "window", "", "d")?;
    ui.check_no_line(first_line_index, "window: press")
}

#[test]
fn a_menu_is_a_part_of_the_launcher() {
    UiRun::new("on_launcher", host_env!())
        .run(|ui| {
            ui.wait_for_lines(0, &["widget kind", "widget title"])?;
            type_text(ui, "launcher", "", "a")?;
            let menu = menu_below(ui.widget("kind")?);
            open_menu(ui, "launcher", "kind", menu)?;
            type_text(ui, "menu", "", "b")?;
            check_press_in_menu_hides_nothing(ui, menu)?;
            check_press_in_launcher_closes_only_the_menu(ui)?;
            open_menu(ui, "launcher", "kind", menu)?;
            check_press_in_window_hides_menu_and_launcher(ui)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
