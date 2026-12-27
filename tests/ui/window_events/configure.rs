use muffin_theme::{Base, Role};
use test_look::{Look, check_shot};
use test_support::ui::{DEFAULT_SCREEN, UiRun};
use test_support::{check_eq, host_env};

#[test]
fn the_only_window_gets_the_size_of_the_free_screen() {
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
