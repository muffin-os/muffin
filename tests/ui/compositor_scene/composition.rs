use test_support::host_env;
use test_support::ui::UiRun;

#[test]
fn the_scene_draws_layers_and_opacity() {
    UiRun::new("composition", host_env!())
        .run(|ui| {
            ui.wait_for("composition-probe: ")?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
