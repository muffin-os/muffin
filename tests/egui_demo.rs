//! This test runs the compositor and the egui demo on a virgl GPU with a virtio mouse
//! and keyboard. When the demo is ready, the host sends input through QMP.
//! It clicks the button and the checkbox, and turns the wheel over the scroll
//! area. Then it types into the text field and presses Esc. Esc reaches egui,
//! which removes the focus from the text field. Then the host captures the screen through VNC
//! and ends the run with a QMP `quit`.
//!
//! The serial lines of the demo show that each input reaches the widget.
//! The test writes the screen as `egui-demo.png` into the undeclared test
//! outputs.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use std::{fs, thread};

use test_support::vnc::{self, Image};
use test_support::{KernelTest, host_env, qmp};

const SCREEN_WIDTH: u32 = 800;
const SCREEN_HEIGHT: u32 = 600;
/// One step of the injector waits this long for the demo to answer.
const STEP_TIMEOUT: Duration = Duration::from_secs(30);
/// The host types this text into the text field.
const TYPED: &str = "hi";
const WHEEL_STEPS: u32 = 3;

/// This is a widget rectangle on the screen. It comes from an
/// `egui-demo: widget` line.
#[derive(Debug, Clone, Copy)]
struct WidgetRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl WidgetRect {
    fn centre(self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }
}

/// `parse_widget` parses `egui-demo: widget <name> x=.. y=.. w=.. h=..`.
fn parse_widget(line: &str) -> Option<(String, WidgetRect)> {
    let rest = line.split_once("egui-demo: widget ")?.1;
    let mut words = rest.split_whitespace();
    let name = words.next()?.to_owned();
    let mut values = HashMap::new();
    for word in words {
        let (key, value) = word.split_once('=')?;
        values.insert(key, value.parse::<f32>().ok()? as i32);
    }
    Some((
        name,
        WidgetRect {
            x: *values.get("x")?,
            y: *values.get("y")?,
            width: *values.get("w")?,
            height: *values.get("h")?,
        },
    ))
}

/// `Lines` gives the serial lines to the injector thread in sequence.
struct Lines {
    lines: Receiver<String>,
    widgets: HashMap<String, WidgetRect>,
}

impl Lines {
    /// This function waits for a line that contains `marker`. It records the
    /// widget lines that it reads.
    fn wait_for(&mut self, marker: &str) -> Result<(), String> {
        let deadline = Instant::now() + STEP_TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = match self.lines.recv_timeout(left) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => return Err(format!("no line with {marker:?}")),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(format!("the run ended before {marker:?}"));
                }
            };
            if let Some((name, rect)) = parse_widget(&line) {
                self.widgets.insert(name, rect);
            }
            if line.contains(marker) {
                return Ok(());
            }
        }
    }

    fn widget(&self, name: &str) -> Result<WidgetRect, String> {
        self.widgets
            .get(name)
            .copied()
            .ok_or_else(|| format!("no rectangle for the widget {name}"))
    }
}

struct Injector {
    qmp: qmp::Qmp,
    /// This is the pointer position in the model of the compositor pointer. It
    /// is `None` until the first move puts the pointer at a known position.
    pointer: Option<(i32, i32)>,
}

impl Injector {
    fn send(&mut self, command: &str) -> Result<(), String> {
        self.qmp.execute(command)?;
        thread::sleep(qmp::INJECT_INTERVAL);
        Ok(())
    }

    /// This function moves the pointer to the screen point `(x, y)`. The guest
    /// clamps the pointer to the screen, so a large move to the top-left corner
    /// first makes the position known.
    fn move_to(&mut self, (x, y): (i32, i32)) -> Result<(), String> {
        let (from_x, from_y) = match self.pointer {
            Some(pointer) => pointer,
            None => {
                self.send(&qmp::mouse_motion('x', -(SCREEN_WIDTH as i32)))?;
                self.send(&qmp::mouse_motion('y', -(SCREEN_HEIGHT as i32)))?;
                (0, 0)
            }
        };
        self.send(&qmp::mouse_motion('x', x - from_x))?;
        self.send(&qmp::mouse_motion('y', y - from_y))?;
        self.pointer = Some((x, y));
        Ok(())
    }

    fn click(&mut self) -> Result<(), String> {
        self.send(&qmp::mouse_button("left", true))?;
        self.send(&qmp::mouse_button("left", false))
    }

    fn wheel_down(&mut self) -> Result<(), String> {
        self.send(&qmp::mouse_button("wheel-down", true))?;
        self.send(&qmp::mouse_button("wheel-down", false))
    }

    fn type_key(&mut self, qcode: &str) -> Result<(), String> {
        self.send(&qmp::key_event(qcode, true))?;
        self.send(&qmp::key_event(qcode, false))
    }
}

fn inject(injector: &mut Injector, lines: &mut Lines, vnc_socket: &Path) -> Result<Image, String> {
    lines.wait_for("egui-demo: ready")?;

    injector.move_to(lines.widget("button")?.centre())?;
    injector.click()?;
    lines.wait_for("egui-demo: clicks=1")?;

    injector.move_to(lines.widget("checkbox")?.centre())?;
    injector.click()?;
    lines.wait_for("egui-demo: checked=true")?;

    injector.move_to(lines.widget("scroll")?.centre())?;
    for _ in 0..WHEEL_STEPS {
        injector.wheel_down()?;
    }
    lines.wait_for("egui-demo: first_row=")?;

    injector.move_to(lines.widget("text")?.centre())?;
    lines.wait_for("shape=text pixels=ok")?;
    injector.click()?;
    lines.wait_for("egui-demo: text_focus=true")?;
    for c in TYPED.chars() {
        injector.type_key(&c.to_string())?;
    }
    lines.wait_for(&format!("egui-demo: text={TYPED}"))?;
    injector.move_to(lines.widget("button")?.centre())?;
    lines.wait_for("shape=arrow pixels=ok")?;

    injector.type_key("esc")?;
    lines.wait_for("egui-demo: text_focus=false")?;

    thread::sleep(vnc::FRAME_SETTLE);
    vnc::capture(vnc_socket)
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
fn egui_demo() {
    let qmp_socket = qmp::socket_path("egui_demo");
    let vnc_socket = vnc::socket_path("egui-demo");
    let (line_sender, lines) = mpsc::channel();
    let injector = {
        let (qmp_socket, vnc_socket) = (qmp_socket.clone(), vnc_socket.clone());
        thread::spawn(move || {
            let mut lines = Lines {
                lines,
                widgets: HashMap::new(),
            };
            let mut injector = Injector {
                qmp: qmp::Qmp::connect(&qmp_socket),
                pointer: None,
            };
            let image = inject(&mut injector, &mut lines, &vnc_socket);
            // A failed step also ends the run, so that the run does not
            // wait for the harness deadline.
            injector.qmp.quit();
            image
        })
    };
    let transcript = KernelTest::new("egui_demo", host_env!())
        .virgl_gpu(SCREEN_WIDTH, SCREEN_HEIGHT)
        .qemu_args([
            "-device",
            "virtio-mouse-pci",
            "-device",
            "virtio-keyboard-pci",
        ])
        .qemu_args(qmp::qemu_args(&qmp_socket))
        .qemu_args(vnc::qemu_args(&vnc_socket))
        .run_until_poweroff_observing(|line| {
            // The injector thread can end before the run.
            let _ = line_sender.send(line.to_owned());
            Ok(())
        });
    drop(line_sender);
    let _ = fs::remove_file(&vnc_socket);
    let image = injector
        .join()
        .expect("injector thread")
        .unwrap_or_else(|e| panic!("injector: {e}"));

    assert!(
        !transcript.iter().any(|line| line.contains("FAIL")),
        "a line contains FAIL"
    );
    assert!(
        transcript
            .iter()
            .any(|line| line.contains("egui-demo: window_focus=true")),
        "the window got no focus"
    );
    let mut lines = transcript.iter();
    for marker in [
        "egui-demo: window 640x480 at (80,60)",
        "egui-demo: widget button",
        "egui-demo: ready",
        "egui-demo: clicks=1",
        "egui-demo: checked=true",
        "egui-demo: first_row=",
        "egui-demo: text_focus=true",
        "egui-demo: text=h",
        "egui-demo: text=hi",
        "egui-demo: text_focus=false",
    ] {
        assert!(
            lines.any(|line| line.contains(marker)),
            "marker {marker:?} not found after the previous marker"
        );
    }

    let path = image.save("egui-demo.png").expect("write the screenshot");
    eprintln!("egui-demo: screenshot {}", path.display());
    assert_eq!((image.width, image.height), (SCREEN_WIDTH, SCREEN_HEIGHT));
    let [_, red, green, blue] = background(&transcript).to_be_bytes();
    let outside = image.pixel(10, 10);
    assert_eq!(outside, Some([red, green, blue]), "outside the window");
    let colours = image.distinct_colours(80..720, 60..540);
    assert!(
        colours >= vnc::MIN_WINDOW_COLOURS,
        "the window has only {colours} colours"
    );
}
