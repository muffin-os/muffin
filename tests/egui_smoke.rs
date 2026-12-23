//! This end-to-end test runs one headless egui frame on muffin and
//! tessellates it.

use test_support::{KernelTest, host_env};

#[test]
fn egui_smoke() {
    let report = KernelTest::new("egui_smoke", host_env!()).run();

    report.assert_markers_in_order(&[
        "egui-smoke: frame ok",
        "egui-smoke: meshes=",
        "egui-smoke: texture",
        "egui-smoke: textures set=",
        "egui-smoke: done",
    ]);
    report.assert_exit_code(0, 0);
}
