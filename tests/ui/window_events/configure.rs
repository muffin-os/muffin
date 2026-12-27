//! This test has a client that asks for a window that is larger than the screen.
//! `Configure` must give the size of the screen. Then the client gets a second
//! buffer, which must not be visible before the client finishes it.

use muffin_theme::{Base, Focus, Rgb, Role, Theme};
use test_support::host_env;
use test_support::screen::{Rect, ScreenProbe};
use test_support::ui::{DEFAULT_SCREEN_SIZE, UiRun, UiSession};

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: DEFAULT_SCREEN_SIZE.0,
    height: DEFAULT_SCREEN_SIZE.1,
};

/// This function checks each pixel of the screen, except the last row. The tip of
/// the pointer is in that row.
fn check_screen(ui: &mut UiSession, shot: &str, role: Role) -> Result<(), String> {
    let Rgb { red, green, blue } = Theme::built_in(Base::Light).color(role, Focus::Focused);
    let image = ui.shot(shot)?;
    let above_pointer = Rect {
        height: SCREEN.height - 1,
        ..SCREEN
    };
    ScreenProbe::new(&image)
        .fill(above_pointer, [red, green, blue])
        .map_err(|e| format!("{shot}: {e}"))
}

#[test]
fn a_window_larger_than_the_screen_gets_the_screen_size() {
    UiRun::new("configure", host_env!())
        .run(|ui| {
            let look = Look::built_in(Base::Light);
            let content = look.window_content(look.only_tile(DEFAULT_SCREEN));
            ui.wait_for("large: widget")?;
            let window = ui.widget("large")?;
            if window != SCREEN {
                return Err(format!("Configure gave {window:?}"));
            }
            ui.move_to((SCREEN.x_end() - 1, SCREEN.y_end() - 1))?;
            check_screen(ui, "window-events-configure", Role::Accent)?;

            ui.key("ret")?;
            ui.wait_for("large: second buffer drawn")?;
            check_screen(ui, "window-events-buffer-drawn", Role::Accent)?;

            ui.key("ret")?;
            ui.wait_for("large: second buffer shown")?;
            check_screen(ui, "window-events-buffer-shown", Role::InfoFill)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
