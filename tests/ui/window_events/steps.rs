use test_support::ui::{MouseButton, UiSession};

pub fn focus_source_after_both_windows_open(ui: &mut UiSession) -> Result<(), String> {
    ui.wait_for("target: widget")?;
    // `source` prints its place before `target` opens at the right and takes a part of it. The
    // top-left corner still belongs to `source`.
    let source = ui.widget("source")?;
    ui.move_to(source.top_left())?;
    ui.click(MouseButton::Left)
}
