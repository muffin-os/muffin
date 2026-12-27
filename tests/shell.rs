//! This test runs the compositor with `--probe` and the shell on a virgl GPU with a
//! virtio keyboard. When the shell is ready, the host presses a key together
//! with Super. The compositor must not send this key to the shell. Then the host
//! types all the commands in one batch through QMP. As a result, the shell gets
//! several command lines in one input batch. After the output of the last
//! command, the host captures the screen through VNC, because QMP `screendump`
//! has no surface with virgl. Then it types `poweroff`, which ends the run.
//!
//! The probe of the first blit shows that the GPU-drawn window reaches the
//! scanout at its centered position. The test writes the screen as
//! `shell.png` into the undeclared test outputs.

use std::{fs, thread};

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

/// Returns the color of the background that the compositor prints with `--probe`, as
/// `0xAARRGGBB`.
fn background(transcript: &[String]) -> u32 {
    let color = transcript
        .iter()
        .find_map(|line| line.split_once("compositor: background 0x"))
        .map(|(_, color)| color.trim())
        .expect("a line with the background");
    u32::from_str_radix(color, 16).expect("a color")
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
    let mut lines = transcript.iter();
    for marker in [
        "compositor: new window 480x360",
        "compositor: window \"Shell\" app=shell icon=terminal",
        "shell: window 480x360 at (160,120)",
        "compositor: blit 480x360 first=0xff1b1b1b",
        "shell: ready",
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
    let [_, red, green, blue] = background(&transcript).to_be_bytes();
    let outside = image.pixel(10, 10);
    assert_eq!(outside, Some([red, green, blue]), "outside the window");
    let colours = image.distinct_colours(160..640, 120..480);
    assert!(
        colours >= vnc::MIN_WINDOW_COLOURS,
        "the window has only {colours} colours"
    );
}
