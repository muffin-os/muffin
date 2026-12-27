//! The test kernel runs the probe when the disk holds the `/virtio-share`
//! marker. QEMU can use a wrong frame without an error message, so the probe
//! takes the place of the device and reports which bytes each side finds.

use test_support::{KernelTest, host_env};

#[test]
fn share_gives_the_device_contiguous_frames_for_the_full_buffer() {
    let report = KernelTest::new("virtio_share", host_env!()).run();

    for outcome in [
        "inside-page in_place=true frame_count=1 device_found=driver driver_found=device",
        "last-byte-of-page in_place=true frame_count=1 device_found=driver driver_found=device",
        "end-of-page in_place=true frame_count=1 device_found=driver driver_found=device",
        "contiguous-frames in_place=true frame_count=2 device_found=driver driver_found=device",
        "two-full-pages in_place=true frame_count=2 device_found=driver driver_found=device",
        "non-contiguous-frames in_place=false frame_count=1 device_found=driver driver_found=device",
        "non-contiguous-two-bytes in_place=false frame_count=1 device_found=driver driver_found=device",
        "non-contiguous-full-page in_place=false frame_count=1 device_found=driver driver_found=device",
        "non-contiguous-to-device in_place=false frame_count=1 device_found=driver driver_found=driver",
        "non-contiguous-to-driver in_place=false frame_count=1 device_found=zeros driver_found=device",
    ] {
        report.assert_line_contains(&format!("virtio share {outcome}"));
    }
    report.assert_line_contains("virtio share released each bounce buffer");
    report.assert_exit_code(0, 42);
}
