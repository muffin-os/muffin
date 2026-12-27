use muffin_theme::{Base, Focus, Role};
use popup_steps::{
    check_menu, close_with_esc, content_below, menu_below, open_menu, type_a_into_ready_window,
    type_text,
};
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::probe_line::WidgetLine;
use test_support::ui::{DEFAULT_SCREEN, UiRun};

#[test]
fn the_menu_of_a_bar_gives_the_keyboard_back_to_the_window() {
    UiRun::new("on_bar", host_env!())
        .run(|ui| {
            let look = Look::built_in(Base::Light);
            let work_area = look.work_area_below_bar(DEFAULT_SCREEN);
            let content_with_bar = look.window_content(look.only_tile(work_area));
            ui.wait_for_lines(
                0,
                &[
                    // The bar opens this tooltip while it is hidden.
                    "tooltip: closed by the compositor",
                    "bar: widget status",
                    &WidgetLine::of_surface("window", content_with_bar).to_string(),
                ],
            )?;
            type_a_into_ready_window(ui)?;

            // The bar moves the window down, and the menu of the window must move with it.
            let menu_of_window = menu_below(ui.widget("title")?);
            open_menu(ui, "window", "title", menu_of_window)?;
            close_with_esc(ui, "menu")?;

            let menu = menu_below(ui.widget("status")?);
            open_menu(ui, "bar", "status", menu)?;
            type_text(ui, "menu", "", "b")?;
            ui.move_to(DEFAULT_SCREEN.center())?;
            let image = ui.shot("popups-of-bar")?;
            check_menu(&image, menu)?;
            // Only the menu of a window keeps the focused look of that window.
            Screen::new(&image, &look.clone().with_focus(Focus::Unfocused))
                .check_fill(content_below(menu, content_with_bar), Role::Accent)?;
            close_with_esc(ui, "menu")?;
            type_text(ui, "window", "a", "c")?;

            open_menu(ui, "bar", "status", menu)?;
            ui.act_and_wait(|ui| ui.key("f3"), &["menu: closed by the compositor"])?;
            type_text(ui, "window", "ac", "d")?;

            open_menu(ui, "bar", "status", menu)?;
            let full_content = look.window_content(look.only_tile(DEFAULT_SCREEN));
            ui.act_and_wait(
                |ui| ui.key("f4"),
                &[WidgetLine::of_surface("window", full_content).to_string()],
            )?;
            type_text(ui, "window", "acd", "e")?;
            ui.move_to(DEFAULT_SCREEN.center())?;
            let image = ui.shot("popups-of-closed-bar")?;
            Screen::new(&image, &look).check_fill(content_below(menu, full_content), Role::Accent)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
