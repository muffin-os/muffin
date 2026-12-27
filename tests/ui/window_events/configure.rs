//! This test has a client that asks for a window that is larger than the screen.
//! `Configure` must give the size of the screen without the gaps at its edges. Then the
//! client gets a second buffer, which must not be visible before the client finishes it.

use muffin_theme::{Base, Focus, Length, Rgb, Role, Theme};
use test_support::host_env;
use test_support::screen::{Rect, ScreenProbe};
use test_support::ui::{DEFAULT_SCREEN_SIZE, UiRun, UiSession};

/// The pointer is in the gap at the edges of the screen.
const PARKED_POINTER: (i32, i32) = (
    DEFAULT_SCREEN_SIZE.0 as i32 - 1,
    DEFAULT_SCREEN_SIZE.1 as i32 - 1,
);

/// Returns the screen without the gaps at its edges.
fn free_screen() -> Rect {
    let gap = u32::from(Theme::built_in(Base::Light).length(Length::GapWindow));
    Rect {
        x: gap as i32,
        y: gap as i32,
        width: DEFAULT_SCREEN_SIZE.0 - 2 * gap,
        height: DEFAULT_SCREEN_SIZE.1 - 2 * gap,
    }
}

/// This function checks each pixel of the window.
fn check_window(ui: &mut UiSession, shot: &str, role: Role) -> Result<(), String> {
    let Rgb { red, green, blue } = Theme::built_in(Base::Light).color(role, Focus::Focused);
    let image = ui.shot(shot)?;
    ScreenProbe::new(&image)
        .fill(free_screen(), [red, green, blue])
        .map_err(|e| format!("{shot}: {e}"))
}

#[test]
fn a_window_larger_than_the_screen_gets_the_size_of_the_free_screen() {
    UiRun::new("configure", host_env!())
        .run(|ui| {
            let look = Look::built_in(Base::Light);
            let content = look.window_content(look.only_tile(DEFAULT_SCREEN));
            ui.wait_for("large: widget")?;
            check_eq("place in Configure", ui.widget("large")?, content)?;
            ui.park_pointer()?;
            check_shot(ui, "window-events-configure", &look, [], |screen, []| {
                screen.check_fill(content, Role::Accent)
            })?;

            ui.key("ret")?;
            ui.wait_for("large: second buffer drawn")?;
            check_shot(ui, "window-events-buffer-drawn", &look, [], |screen, []| {
                screen.check_fill(content, Role::Accent)
            })?;

            ui.key("ret")?;
            ui.wait_for("large: second buffer shown")?;
            check_shot(ui, "window-events-buffer-shown", &look, [], |screen, []| {
                screen.check_fill(content, Role::InfoFill)
            })
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
