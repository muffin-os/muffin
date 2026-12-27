use event_steps::focus_source_after_both_windows_open;
use test_support::host_env;
use test_support::ui::UiRun;

#[test]
fn the_compositor_finds_a_client_that_does_not_answer() {
    UiRun::new("no_answer", host_env!())
        .run(|ui| {
            focus_source_after_both_windows_open(ui)?;
            ui.key("f9")?;
            ui.wait_for("source: hangs")?;
            ui.wait_for("compositor: window \"source\" gives no answer")?;
            ui.wait_for("compositor: window \"source\" answers again")?;
            ui.check_no_line(0, "window \"target\" gives no answer")
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
