use event_steps::focus_source_after_both_windows_open;
use muffin_theme::{Base, Length, Role};
use test_look::{Look, Screen, check_shot};
use test_support::host_env;
use test_support::screen::{Rect, ScreenProbe};
use test_support::ui::{UiRun, UiSession};

/// This is the distance of the cursor from the bottom-left corner of the window.
/// The place has no text and is not below the other window.
const INSET_PIXELS: i32 = 40;

fn check_visible_cursor(screen: &Screen, cursor: Rect) -> Result<(), String> {
    for role in [Role::CursorFill, Role::CursorOutline] {
        if screen.pixel_count(cursor, role) == 0 {
            return Err(format!("no pixel of the cursor has {role:?}"));
        }
    }
    Ok(())
}

#[test]
fn a_typed_character_hides_the_cursor_until_the_mouse_moves() {
    UiRun::new("cursor_hidden", host_env!())
        .run(|ui| {
            focus_source_after_both_windows_open(ui)?;
            let window = ui.widget("source")?;
            let look = Look::built_in(Base::Light);
            let side = look.length(Length::SizeCursor);
            let cursor = Rect {
                x: window.x + CURSOR_INSET_FROM_BOTTOM_LEFT_PIXELS,
                y: window.y_end() - CURSOR_INSET_FROM_BOTTOM_LEFT_PIXELS,
                width: side,
                height: side,
            };
            ui.move_to(cursor.top_left())?;
            check_shot(
                ui,
                "window-events-cursor-before",
                &look,
                [],
                |screen, []| check_visible_cursor(screen, cursor),
            )?;

            ui.type_text("a")?;
            ui.wait_for("source: text=a")?;
            check_shot(
                ui,
                "window-events-cursor-hidden",
                &look,
                [],
                |screen, []| screen.check_fill(cursor, Role::Surface),
            )?;

            let moved = Rect {
                x: cursor.x + 1,
                ..cursor
            };
            ui.move_to(moved.top_left())?;
            check_shot(ui, "window-events-cursor-after", &look, [], |screen, []| {
                check_visible_cursor(screen, moved)
            })
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
