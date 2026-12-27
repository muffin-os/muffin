//! This end-to-end test checks the compositor socket protocol and the mouse
//! cursor on a virgl GPU. The host injects mouse events through QMP while
//! the guest runs.

use std::thread;

use test_support::probe_line::{BACKGROUND_MARKER, first_text_after};
use test_support::screen::Rect;
use test_support::{KernelTest, host_env, qmp};

/// A demo frame uses a `Damage` request and a `Finish` request.
const REQUESTS_PER_FRAME: u32 = 2;
const SCREEN_WIDTH: u32 = 800;
const SCREEN_HEIGHT: u32 = 600;
const SCREEN: Rect = Rect::of_size((SCREEN_WIDTH, SCREEN_HEIGHT));
// The window of the demo fills the screen without the gaps at the edges. A click inside it gives
// the demo events between its requests, although the demo does not use them. The guest can lose
// the first of the two moves, and the pointer starts in the center of the screen. With this
// position, the pointer then still covers no part of the first pixel of the window.
const CLICK_POSITION: (i32, i32) = (SCREEN_WIDTH as i32 * 3 / 4, SCREEN_HEIGHT as i32 * 3 / 4);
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
    let (click_x, click_y) = CLICK_POSITION;
    let injector = {
        let socket = socket.clone();
        let (last_x, last_y) = SCREEN.last_pixel();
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
    let window_size = first_text_after(&report.transcript, "compositor: new window ")
        .expect("the compositor prints the size of the window");
    report.assert_markers_in_order(&[
        "compositor: gpu scanout 800x600",
        "compositor: frame drawn 800x600",
        &format!("{BACKGROUND_MARKER}0x"),
        "compositor: input /dev/input/event0",
        "compositor-demo: connected",
        "compositor: new window ",
        "compositor: window \"Compositor demo\" app=compositor-demo icon=window",
        "compositor-demo: window created",
        &format!("compositor: blit {window_size} first=0xff2060c0"),
        "frames in the last",
        "compositor-smoke: demo killed",
    ]);
    // The smoke program kills the demo, so the demo cannot ask the compositor to remove its window.
    let background = first_text_after(&report.transcript, BACKGROUND_MARKER)
        .expect("the compositor prints its background");
    report.assert_line_contains(&format!(
        "compositor: closed {window_size} first={background}"
    ));
    report.assert_line_contains(&format!("compositor: cursor ({click_x},{click_y}) left=1"));
    for buttons in [
        "left=1 right=0 middle=0",
        "left=0 right=1 middle=0",
        "left=0 right=0 middle=1",
        "left=0 right=0 middle=0",
    ] {
        report.assert_line_contains(&format!("{buttons} shape=arrow pixels=ok"));
    }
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
