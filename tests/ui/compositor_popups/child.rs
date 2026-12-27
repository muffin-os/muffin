use muffin_theme::{Base, Role};
use popup_steps::{
    SCREEN, check_absent, check_menu, color, menu_at, open_menu, place_line, press_key, type_text,
    wait_for_all, wait_for_window,
};
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};

fn open_menu_and_child(ui: &mut UiSession, parent: Rect) -> Result<(), String> {
    open_menu(ui, "window", "title", parent)?;
    ui.act_and_wait(
        |ui| ui.key("right"),
        &[popup_line("window", "child", menu_right_of(parent))],
    )?;
    Ok(())
}

fn check_esc_closes_one_level(ui: &mut UiSession, parent: Rect) -> Result<(), String> {
    let child = menu_right_of(parent);
    type_text(ui, "child", "", "b")?;
    let image = ui.shot("popups-child")?;
    check_menu(&image, parent)?;
    check_menu(&image, child)?;

    let first_line_index = ui.transcript().len();
    close_with_esc(ui, "child")?;
    type_text(ui, "menu", "", "c")?;
    ui.check_no_line(first_line_index, "menu: closed")?;
    let image = ui.shot("popups-child-closed")?;
    check_menu(&image, parent)?;
    Screen::new(&image, &Look::built_in(Base::Light)).check_fill(child, Role::Accent)?;

    close_with_esc(ui, "menu")?;
    type_text(ui, "window", "a", "d")
}

fn check_press_in_parent_closes_no_menu(ui: &mut UiSession, parent: Rect) -> Result<(), String> {
    ui.move_to(parent.center())?;
    let first_line_index = ui.act_and_wait(|ui| ui.click(MouseButton::Left), &["menu: press"])?;
    type_text(ui, "child", "", "e")?;
    ui.check_no_line(first_line_index, "closed by")
}

fn check_press_outside_closes_both_menus(ui: &mut UiSession) -> Result<(), String> {
    ui.move_to(DEFAULT_SCREEN.center())?;
    // The menu and the child have their own connections, and the client reads one after the
    // other. If `Closed` arrives between the two reads, the client sees the end of the child one
    // frame before the end of the menu. Then the line of the child names the compositor, and in
    // all other cases it names the parent.
    let first_line_index = ui.act_and_wait(
        |ui| ui.click(MouseButton::Left),
        &["menu: closed by the compositor", "child: closed by "],
    )?;
    type_text(ui, "window", "ad", "f")?;
    ui.check_no_line(first_line_index, "window: press")
}

#[test]
fn esc_closes_one_level_of_the_menus_and_a_press_outside_closes_all() {
    UiRun::new("child", host_env!())
        .run(|ui| {
            type_a_into_ready_window(ui)?;
            let title = ui.widget("title")?;
            let menu = menu_at((title.x, title.y_end()));
            let child = menu_at((menu.x_end(), menu.y));
            open_menu(ui, "title", menu)?;
            press_key(ui, "right", &[&place_line("child", child)])?;
            type_text(ui, "child", "", "b")?;
            let image = ui.shot("popups-child")?;
            let probe = ScreenProbe::new(&image);
            check_menu(&probe, menu)?;
            check_menu(&probe, child)?;

            let line_count = ui.transcript().len();
            press_key(ui, "esc", &["child: closed by Esc"])?;
            type_text(ui, "menu", "", "c")?;
            check_absent(ui, line_count, "menu: closed")?;
            let image = ui.shot("popups-child-closed")?;
            let probe = ScreenProbe::new(&image);
            check_menu(&probe, menu)?;
            probe.fill(child, color(Role::Accent, Focus::Focused))?;

            press_key(ui, "esc", &["menu: closed by Esc"])?;
            type_text(ui, "window", "a", "d")?;

            open_menu(ui, "title", menu)?;
            press_key(ui, "right", &[&place_line("child", child)])?;
            // The parent menu gets the press, because the child is a part of it.
            let line_count = ui.transcript().len();
            ui.move_to(menu.center())?;
            ui.click(MouseButton::Left)?;
            wait_for_all(ui, line_count, &["menu: press"])?;
            type_text(ui, "child", "", "e")?;
            check_absent(ui, line_count, "closed by")?;

            ui.move_to(SCREEN.center())?;
            ui.click(MouseButton::Left)?;
            wait_for_all(
                ui,
                line_count,
                &[
                    "menu: closed by the compositor",
                    "child: closed by its parent",
                ],
            )?;
            type_text(ui, "window", "ad", "f")?;
            check_absent(ui, line_count, "window: press")
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
