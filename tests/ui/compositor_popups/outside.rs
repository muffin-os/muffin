use muffin_theme::{Base, Role};
use popup_steps::{
    SCREEN, below, check_absent, check_menu, color, menu_at, open_menu, place_line, press_key,
    type_text, wait_for_all, wait_for_window, window_in,
};
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun};

#[test]
fn a_press_outside_closes_the_menu_and_has_no_other_effect() {
    UiRun::new("outside", host_env!())
        .run(|ui| {
            type_a_into_ready_window(ui)?;
            let menu = menu_below(ui.widget("title")?);
            open_menu(ui, "window", "title", menu)?;
            type_text(ui, "menu", "", "b")?;
            ui.move_to(DEFAULT_SCREEN.center())?;
            let image = ui.shot("popups-open")?;
            let probe = ScreenProbe::new(&image);
            check_menu(&probe, menu)?;
            // The window keeps its focused look below its own menu.
            let below_menu = below(menu, window_in(SCREEN));
            probe.fill(below_menu, color(Role::Accent, Focus::Focused))?;

            let moved_menu = menu_right_of(menu);
            ui.act_and_wait(
                |ui| ui.key("f2"),
                &[popup_line("window", "menu", moved_menu)],
            )?;
            type_text(ui, "menu", "b", "c")?;

            let first_line_index = ui.act_and_wait(
                |ui| ui.click(MouseButton::Left),
                &["menu: closed by the compositor"],
            )?;
            // The window gets its input in sequence, so a click that it got has its lines before
            // the line of this text.
            type_text(ui, "window", "a", "d")?;
            ui.check_no_line(first_line_index, "window: press")?;
            ui.check_no_line(first_line_index, "window: release")?;
            let image = ui.shot("popups-closed")?;
            Screen::new(&image, &look).check_fill(moved_menu, Role::Accent)?;

            ui.act_and_wait(
                |ui| ui.click(MouseButton::Left),
                &["window: press", "window: release"],
            )?;
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
