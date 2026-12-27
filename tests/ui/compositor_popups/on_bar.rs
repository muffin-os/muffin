use muffin_theme::{Base, Focus, Role};
use popup_steps::{
    SCREEN, below, check_menu, color, length, menu_at, open_menu, place_line, press_key, type_text,
    wait_for_all, wait_for_window, window_in,
};
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::probe_line::WidgetLine;
use test_support::ui::{DEFAULT_SCREEN, UiRun};

#[test]
fn the_menu_of_a_bar_gives_the_keyboard_back_to_the_window() {
    UiRun::new("on_bar", host_env!())
        .run(|ui| {
            let row = length(Length::SizeRow);
            let window = window_in(Rect {
                y: row as i32,
                height: SCREEN.height - row,
                ..SCREEN
            });
            wait_for_all(
                ui,
                0,
                &[
                    // The bar opens this tooltip while it is hidden.
                    "tooltip: closed by the compositor",
                    "bar: widget status",
                    &place_line("window", window),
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
            let probe = ScreenProbe::new(&image);
            check_menu(&probe, menu)?;
            // The menu bar is a system overlay, so the window has the gray look.
            probe.fill(below(menu, window), color(Role::Accent, Focus::Unfocused))?;
            press_key(ui, "esc", &["menu: closed by Esc"])?;
            type_text(ui, "window", "a", "c")?;

            open_menu(ui, "bar", "status", menu)?;
            ui.act_and_wait(|ui| ui.key("f3"), &["menu: closed by the compositor"])?;
            type_text(ui, "window", "ac", "d")?;

            open_menu(ui, "bar", "status", menu)?;
            let full_content = look.window_content(look.only_tile(DEFAULT_SCREEN));
            ui.act_and_wait(|ui| ui.key("f4"), &[place_marker("window", full_content)])?;
            type_text(ui, "window", "acd", "e")?;
            ui.move_to(DEFAULT_SCREEN.center())?;
            let image = ui.shot("popups-of-closed-bar")?;
            ScreenProbe::new(&image).fill(below(menu, window), color(Role::Accent, Focus::Focused))
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
