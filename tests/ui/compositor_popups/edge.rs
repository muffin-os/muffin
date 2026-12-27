//! This test opens a menu at a control in the bottom-right corner of the screen. There is
//! no space below the control, so the menu is above it, and it moves to the left. The
//! child menu has no space at the right, so it is at the left.

use muffin_theme::Length;
use popup_steps::{
    SCREEN, check_menu, length, menu_at, open_menu, place_line, press_key, wait_for_window,
};
use test_support::host_env;
use test_support::ui::{DEFAULT_SCREEN, UiRun};

#[test]
fn a_menu_at_the_screen_edge_moves_onto_the_screen() {
    UiRun::new("edge", host_env!())
        .run(|ui| {
            type_a_into_ready_window(ui)?;
            let corner = ui.widget("corner")?;
            let size = menu_at((0, 0));
            let menu = menu_at((
                SCREEN.x_end() - size.width as i32,
                SCREEN.y_end() - (length(Length::SizeRow) + size.height) as i32,
            ));
            open_menu(ui, "window", "corner", above_corner)?;
            let child_at_left = menu_left_of(above_corner);
            ui.act_and_wait(
                |ui| ui.key("right"),
                &[popup_line("window", "child", child_at_left)],
            )?;
            let image = ui.shot("popups-at-edge")?;
            check_menu(&image, above_corner)?;
            check_menu(&image, child_at_left)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
