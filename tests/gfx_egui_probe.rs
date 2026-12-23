//! This test runs `/bin/tests/gfx-egui-probe` on a virgl GPU. The probe reads its
//! render target back and prints one line for each checked pixel.

use test_support::{KernelTest, host_env};

#[test]
fn gfx_egui_probe() {
    let report = KernelTest::new("gfx_egui_probe", host_env!())
        .virgl_gpu(800, 600)
        .run();
    report.assert_no_line_contains("FAIL");
    report.assert_line_contains("gfx-egui-probe: ok");
    report.assert_exit_code(0, 0);
}
