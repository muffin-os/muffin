use test_support::host_env;
use test_support::ui::UiRun;

#[test]
fn an_event_that_arrived_during_a_request_ends_the_wait() {
    UiRun::new("wait_for_layers", host_env!())
        .run(|ui| ui.wait_for("early-event: has_frame=true width=200"))
        .unwrap_or_else(|e| panic!("{e}"));
}
