use test_support::host_env;
use test_support::ui::UiRun;

#[test]
fn an_app_draws_the_next_frame_in_the_new_size() {
    UiRun::new("resize", host_env!())
        .run(|ui| {
            ui.wait_for("resize-probe: ")?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
