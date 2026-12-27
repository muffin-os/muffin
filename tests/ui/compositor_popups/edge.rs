use popup_size::menu_size;
use popup_steps::{
    check_menu, menu_at, menu_left_of, open_menu, popup_line, type_a_into_ready_window,
};
use test_support::host_env;
use test_support::ui::{DEFAULT_SCREEN, UiRun};

#[test]
fn a_menu_at_the_screen_edge_moves_onto_the_screen() {
    UiRun::new("edge", host_env!())
        .run(|ui| {
            type_a_into_ready_window(ui)?;
            let corner = ui.widget("corner")?;
            let (width, height) = menu_size();
            let above_corner = menu_at((
                DEFAULT_SCREEN.x_end() - width as i32,
                corner.y - height as i32,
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
