use event_steps::focus_source_after_both_windows_open;
use test_support::host_env;
use test_support::ui::{MouseButton, UiRun};

#[test]
fn a_copied_text_is_in_the_other_window_after_a_paste() {
    UiRun::new("paste", host_env!())
        .run(|ui| {
            ui.wait_for("compositor: window \"source\" app=editor icon=window unsaved=false")?;
            ui.wait_for("compositor: window \"source\" commands=[\"save\"]")?;
            focus_source_after_both_windows_open(ui)?;
            ui.type_text("muffin")?;
            ui.wait_for("source: text=muffin")?;
            ui.chord(&["ctrl", "a"])?;
            ui.chord(&["ctrl", "c"])?;
            ui.wait_for("source: copied")?;

            let target = ui.widget("target")?;
            ui.move_to(target.center())?;
            ui.click(MouseButton::Left)?;
            ui.chord(&["ctrl", "v"])?;
            ui.wait_for("target: text=muffin")?;
            ui.shot("window-events-paste")?;

            ui.wait_for_lines(
                0,
                &["compositor: window \"source\" app=editor icon=window unsaved=true"],
            )
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
