use muffin_theme::{Base, Focus, Length, Role};
use popup_size::tooltip_size;
use popup_steps::{popup_line, type_a_into_ready_window, type_text};
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun};

#[test]
fn a_tooltip_takes_no_input() {
    UiRun::new("tooltip", host_env!())
        .run(|ui| {
            type_a_into_ready_window(ui)?;
            let title = ui.widget("title")?;
            let look = Look::built_in(Base::Light).with_focus(Focus::Unfocused);
            let gap = look.length(Length::Space4);
            let tooltip = Rect {
                x: title.x,
                y: title.y_end() + gap as i32,
                ..Rect::of_size(tooltip_size())
            };
            ui.move_to(DEFAULT_SCREEN.center())?;
            ui.act_and_wait(
                |ui| ui.key("f1"),
                &[popup_line("window", "tooltip", tooltip)],
            )?;
            let image = ui.shot("popups-tooltip")?;
            Screen::new(&image, &look).check_outline(tooltip, Role::BorderStrong)?;

            type_text(ui, "window", "a", "b")?;
            ui.move_to(tooltip.center())?;
            let first_line_index = ui.act_and_wait(
                |ui| ui.click(MouseButton::Left),
                &["window: press", "window: release"],
            )?;
            ui.check_no_line(first_line_index, "tooltip: ")
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
