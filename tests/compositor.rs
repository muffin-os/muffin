//! This end-to-end test checks the compositor socket protocol and the mouse
//! cursor on a virgl GPU. The host injects mouse events through QMP while
//! the guest runs.

use std::thread;

use test_support::{KernelTest, host_env, qmp};

/// A demo frame uses a `Damage` request and a `Finish` request.
const REQUESTS_PER_FRAME: u32 = 2;
const SCREEN_WIDTH: u32 = 800;
const SCREEN_HEIGHT: u32 = 600;
/// The window of the demo is in the center of the screen, so this point is
/// inside the window.
const CLICK_POSITION: (i32, i32) = (SCREEN_WIDTH as i32 / 2, SCREEN_HEIGHT as i32 / 2);
/// This is the frame rate of a compositor that serves one request for each
/// client only when a mouse event wakes it.
const MOUSE_WOKEN_FRAMES_PER_SECOND: u32 =
    1000 / qmp::INJECT_INTERVAL.as_millis() as u32 / REQUESTS_PER_FRAME;
/// This is the minimum number of frames in one report of one second. It is
/// two times the rate of a compositor that only a mouse event wakes. Thus
/// the test shows that clients wake the loop. The demo gets near 100 frames
/// on a KVM host.
const MIN_FRAMES_PER_REPORT: u32 = 2 * MOUSE_WOKEN_FRAMES_PER_SECOND;

#[test]
fn compositor() {
    let socket = qmp::socket_path("compositor");
    let injector = {
        let socket = socket.clone();
        let commands = [
            // The guest stops the pointer at the edge of the screen, so a move by the full size of
            // the screen ends in the last pixel.
            qmp::mouse_move(SCREEN_WIDTH as i32, SCREEN_HEIGHT as i32),
            qmp::mouse_move(click_x - last_x, click_y - last_y),
            qmp::mouse_button("left", true),
            qmp::mouse_button("left", false),
            qmp::mouse_button("right", true),
            qmp::mouse_button("right", false),
            qmp::mouse_button("middle", true),
            qmp::mouse_button("middle", false),
        ];
        thread::spawn(move || qmp::inject_until_exit(&socket, &commands))
    };
    let report = KernelTest::new("compositor", host_env!())
        .virgl_gpu(SCREEN_WIDTH, SCREEN_HEIGHT)
        .qemu_args(["-device".to_owned(), "virtio-mouse-pci".to_owned()])
        .qemu_args(qmp::qemu_args(&socket))
        .run();
    injector.join().expect("qmp injector thread");
    report.assert_no_line_contains("FAIL");
    // The demo can connect and print before the compositor's own print lands.
    report.assert_line_contains("compositor: listening on /var/run/compositor.sock");
    report.assert_markers_in_order(&[
        "compositor: gpu scanout 800x600",
        "compositor: frame drawn 800x600",
        "compositor: background 0xff000000",
        "compositor: input /dev/input/event0",
        "compositor-demo: connected",
        "compositor: new window 256x128",
        "compositor: window \"Compositor demo\" app=compositor-demo icon=window",
        "compositor-demo: window created",
        "compositor: blit 256x128 first=0xff2060c0",
        "frames in the last",
        "compositor-smoke: demo killed",
    ]);
    // The demo dies without a request to the compositor. The place of its
    // window then shows the background again.
    report.assert_line_contains("compositor: closed 256x128 first=0xff000000");
    let (x, y) = CLICK_POSITION;
    report.assert_line_contains(&format!("compositor: cursor ({x},{y}) left=1"));
    // Each button paints the cursor, and the scanout shows the paint.
    report.assert_line_contains("left=1 right=0 middle=0 fill=primary outline=idle pixels=ok");
    report.assert_line_contains("left=0 right=1 middle=0 fill=secondary outline=idle pixels=ok");
    report.assert_line_contains("left=0 right=0 middle=1 fill=idle outline=middle pixels=ok");
    report.assert_line_contains("left=0 right=0 middle=0 fill=idle outline=idle pixels=ok");
    let frames: u32 = report
        .transcript
        .iter()
        .filter_map(|line| line.strip_prefix("compositor-demo: "))
        .filter_map(|line| line.split_once(" frames in the last"))
        .map(|(frames, _)| frames.parse().expect("frame count"))
        .max()
        .expect("a frame-rate report");
    assert!(
        frames >= MIN_FRAMES_PER_REPORT,
        "only {frames} frames in one report"
    );
    report.assert_exit_code(0, 0);
}
