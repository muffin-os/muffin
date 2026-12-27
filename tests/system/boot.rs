//! This test boots the real ISO and the real main disk on a virgl GPU with a
//! virtio keyboard and a virtio mouse. After the compositor listens on its
//! socket, the host captures the screen through VNC and stops QEMU through QMP.
//!
//! The test writes the screen as `boot.png` into the undeclared test outputs.

use std::time::Duration;

use test_support::{KernelTest, host_env, qmp, vnc};

// We use the default size of `virtio-gpu-gl`, so the test sees the same screen
// as `bazel run //muffinos`.
const SCREEN_WIDTH: u32 = 1280;
const SCREEN_HEIGHT: u32 = 800;
/// This is the wait between the start of the compositor and the capture. In
/// this time, the service manager spawns the other services and the clients
/// draw their first frames.
const SESSION_SETTLE: Duration = Duration::from_secs(3);

fn parsed_service_count(line: &str) -> Option<usize> {
    let (_, rest) = line.split_once("services: parsed ")?;
    rest.split_once(' ')?.0.parse().ok()
}

// `Command::spawn` does not report a failed exec on muffin, so a service with an absent program
// also gets a `spawned` line. Only the exit status 127 of the child shows the failed exec.
fn service_with_failed_exec(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once("services: ")?;
    let (process, status) = rest.split_once(SERVICE_EXITED)?;
    let (name, _) = process.rsplit_once(" pid=")?;
    (status == "127").then_some(name)
}

#[test]
fn the_main_disk_boots_into_the_session() {
    let (width, height) = DEFAULT_SCREEN_SIZE;
    let qmp_socket = qmp::socket_path("boot");
    let vnc_socket = vnc::socket_path("boot");
    let mut parsed_services = None;
    let mut image = None;
    let transcript = KernelTest::new("boot", host_env!())
        .virgl_gpu(width, height)
        .qemu_args(["-device", "virtio-keyboard-pci"])
        .qemu_args(["-device", "virtio-mouse-pci"])
        .qemu_args(qmp::qemu_args(&qmp_socket))
        .qemu_args(vnc::qemu_args(&vnc_socket))
        .run_until_poweroff_observing(|line| {
            if line.contains("FAIL") {
                return Err(format!("a line contains FAIL: {line:?}"));
            }
            if let Some(name) = service_with_failed_exec(line) {
                return Err(format!(
                    "the service {name:?} cannot execute its program, probably because \
                     the program is absent from the main disk: {line:?}"
                ));
            }
            if let Some(count) = parsed_service_count(line) {
                parsed_services = Some(count);
            } else if line.contains("compositor: listening on /var/run/compositor.sock") {
                thread::sleep(SESSION_SETTLE);
                image = Some(vnc::capture(&vnc_socket)?);
                qmp::Qmp::connect(&qmp_socket).quit();
            }
            Ok(())
        });
    let _ = fs::remove_file(&vnc_socket);

    let image = image.expect("the run captured the screen");
    let path = image.save("boot.png").expect("write the screenshot");
    eprintln!("boot: screenshot {}", path.display());

    let parsed_services = parsed_services.expect("a `services: parsed` line");
    let spawned_services = transcript
        .iter()
        .filter(|line| line.contains("services: spawned "))
        .count();
    assert_eq!(
        spawned_services, parsed_services,
        "the service manager did not spawn each parsed service one time"
    );
    assert_eq!((image.width, image.height), (SCREEN_WIDTH, SCREEN_HEIGHT));
    let colours = image.distinct_colours(0..SCREEN_WIDTH, 0..SCREEN_HEIGHT);
    assert!(colours >= 2, "the screen has only {colours} colours");
}
