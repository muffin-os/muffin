use muffin_theme::{Base, Length, Role};
use test_look::{Look, check_shot};
use test_support::host_env;
use test_support::ui::{DEFAULT_SCREEN, UiRun};
use wm_steps::{ONE, only_tile, tile_line};

#[test]
fn the_first_desktop_has_the_color_of_the_theme_in_the_settings_file() {
    UiRun::new("stored_theme", host_env!())
        .run(|ui| {
            ui.wait_for_lines(0, &[tile_line(ONE, only_tile())])?;
            ui.park_pointer()?;
            let dark = Look::built_in(Base::Dark);
            check_shot(ui, "wm-stored-theme", &dark, [], |screen, []| {
                let top_gap = DEFAULT_SCREEN.rows(0..dark.length(Length::GapWindow));
                screen.check_fill(top_gap, Role::Desktop)
            })
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
