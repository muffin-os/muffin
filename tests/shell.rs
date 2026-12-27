//! This test runs the compositor with `--probe` and the shell on a virgl GPU with a
//! virtio keyboard. When the shell is ready, the host presses a key together
//! with Super. The compositor must not send this key to the shell. Then the host
//! types all the commands in one batch through QMP. As a result, the shell gets
//! several command lines in one input batch. After the output of the last
//! command, the host captures the screen through VNC, because QMP `screendump`
//! has no surface with virgl. Then it types `poweroff`, which ends the run.
//!
//! The test writes the screen as
//! `shell.png` into the undeclared test outputs.

use std::{fs, thread};

use test_support::probe_line::{BACKGROUND_MARKER, first_color_after, first_window_place};
use test_support::screen::ScreenProbe;
use test_support::{KernelTest, host_env, qmp, vnc};

const SCREEN_WIDTH: u32 = 800;
const SCREEN_HEIGHT: u32 = 600;
const COMMANDS: [&str; 7] = [
    "echo hello world",
    "cd /bin",
    "ls",
    "cd shell",
    "cd ..",
    "foo",
    "tree /bin",
];
/// This is the last output line of the last command in `COMMANDS`.
const LAST_OUTPUT: &str = "shell: 1 directories, 4 files";

fn qcode(c: char) -> String {
    match c {
        ' ' => "spc".to_owned(),
        '/' => "slash".to_owned(),
        '.' => "dot".to_owned(),
        '\n' => "ret".to_owned(),
        c => c.to_string(),
    }
}

/// `type_commands` types each command of `commands` and Enter after it.
fn type_commands(qmp: &mut qmp::Qmp, commands: &[&str]) -> Result<(), String> {
    let strokes = commands
        .iter()
        .flat_map(|command| command.chars().chain(['\n']))
        .map(|c| qmp::key_stroke(&qcode(c)));
    for stroke in strokes {
        qmp.execute(&stroke)?;
    }
    Ok(())
}

#[test]
fn shell() {
    let qmp_socket = qmp::socket_path("shell");
    let vnc_socket = vnc::socket_path("shell");
    let mut image = None;
    let mut connection = None;
    let transcript = KernelTest::new("shell", host_env!())
        .virgl_gpu(SCREEN_WIDTH, SCREEN_HEIGHT)
        .qemu_args(["-device".to_owned(), "virtio-keyboard-pci".to_owned()])
        .qemu_args(qmp::qemu_args(&qmp_socket))
        .qemu_args(vnc::qemu_args(&vnc_socket))
        .run_until_poweroff_observing(|line| {
            if line.contains("shell: ready") {
                let connection = connection.insert(qmp::Qmp::connect(&qmp_socket));
                // The compositor keeps each key that the user presses together with `Super`. If it
                // sends the `x` to the shell, the first command is wrong.
                connection.execute(&qmp::key_chord(&["meta_l", "x"]))?;
                type_commands(connection, &COMMANDS)?;
            } else if line.contains(LAST_OUTPUT) {
                thread::sleep(vnc::FRAME_SETTLE);
                image = Some(vnc::capture(&vnc_socket)?);
                let connection = connection
                    .as_mut()
                    .ok_or("the output came before the ready line")?;
                type_commands(connection, &["poweroff"])?;
            }
            Ok(())
        });
    let _ = fs::remove_file(&vnc_socket);

    assert!(
        !transcript.iter().any(|line| line.contains("FAIL")),
        "a line contains FAIL"
    );
    let window = first_window_place(&transcript, "shell").expect("the shell prints its place");
    let (window_width, window_height) = window.size();
    let window_size = format!("{window_width}x{window_height}");
    let first_blit_marker = format!("compositor: blit {window_size} first=");
    let mut lines = transcript.iter();
    for marker in [
        format!("compositor: new window {window_size}").as_str(),
        "compositor: window \"shell\" app=shell icon=terminal",
        "shell: window ",
        format!("{first_blit_marker}0xff").as_str(),
        "shell: ready",
        "compositor: window \"/\" app=shell icon=terminal",
        "shell: /> echo hello world",
        "shell: hello world",
        "shell: /> cd /bin",
        "shell: /bin> ls",
        "shell: compositor",
        "shell: init",
        "shell: shell",
        "shell: tests/",
        "shell: /bin> cd shell",
        "shell: cd: shell: not a directory",
        "shell: /bin> cd ..",
        "shell: /> foo",
        "shell: unknown command: foo",
        "shell: /> tree /bin",
        "shell: /bin",
        "shell: |-- compositor",
        "shell: |-- shell",
        "shell: `-- tests",
        "shell:     `-- shell-smoke",
        LAST_OUTPUT,
        "shell: /> poweroff",
        "shell: powering off",
    ] {
        assert!(
            lines.any(|line| line.contains(marker)),
            "marker {marker:?} not found after the previous marker"
        );
    }

    let image = image.expect("the run captured the screen");
    let path = image.save("shell.png").expect("write the screenshot");
    eprintln!("shell: screenshot {}", path.display());
    assert_eq!((image.width, image.height), (SCREEN_WIDTH, SCREEN_HEIGHT));
    let probe = ScreenProbe::new(&image).tolerance(0);
    let background = first_color_after(&transcript, BACKGROUND_MARKER)
        .expect("the compositor prints its background");
    probe
        .pixel((0, 0), background)
        .expect("the gap between the window and the edge of the screen shows the desktop");
    // The first pixel of the window is in the menu row, so it has the same color in each frame.
    let first_pixel = first_color_after(&transcript, &first_blit_marker)
        .expect("the compositor prints the first pixel");
    probe
        .pixel(window.top_left(), first_pixel)
        .expect("the window is at the place that the shell prints");
    let colours = probe.distinct_color_count(window);
    assert!(
        colours >= vnc::MIN_WINDOW_COLOURS,
        "the window has only {colours} colours"
    );
}
