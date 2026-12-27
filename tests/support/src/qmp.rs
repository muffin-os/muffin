//! This module is a client of the QEMU machine protocol. Tests use it to
//! inject input while the guest runs.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);
/// This is the time between two injected events.
pub const INJECT_INTERVAL: Duration = Duration::from_millis(50);

/// Returns a QMP socket path in `/tmp`. A unix socket path has a limit of
/// 107 bytes, and the bazel work directory is longer. Removes an old file at
/// the path.
pub fn socket_path(test: &str) -> PathBuf {
    let socket = Path::new("/tmp").join(format!("muffin-qmp-{test}-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&socket);
    socket
}

/// Returns the `-qmp` argument that makes QEMU serve `socket`.
pub fn qemu_args(socket: &Path) -> [String; 2] {
    [
        "-qmp".to_owned(),
        format!("unix:{},server,nowait", socket.display()),
    ]
}

pub struct Qmp {
    stream: UnixStream,
    reader: BufReader<UnixStream>,
}

impl Qmp {
    /// Connects after QEMU makes the socket, and then does the handshake.
    pub fn connect(socket: &Path) -> Self {
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        let stream = loop {
            match UnixStream::connect(socket) {
                Ok(stream) => break stream,
                Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(100)),
                Err(e) => panic!("qmp socket did not appear: {e}"),
            }
        };
        let reader = BufReader::new(stream.try_clone().expect("clone qmp stream"));
        let mut qmp = Self { stream, reader };
        let greeting = qmp.read_line().expect("qmp greeting");
        assert!(
            greeting.contains("QMP"),
            "unexpected qmp greeting: {greeting}"
        );
        qmp.execute("{\"execute\":\"qmp_capabilities\"}")
            .unwrap_or_else(|e| panic!("{e}"));
        qmp
    }

    /// This function sends one command line and returns the reply. It skips
    /// the event lines, because QEMU can send an event at any time, for example
    /// when a VNC client connects. It returns `None` after QEMU closes the
    /// socket.
    pub fn send(&mut self, command: &str) -> Option<String> {
        self.stream.write_all(command.as_bytes()).ok()?;
        self.stream.write_all(b"\n").ok()?;
        loop {
            let line = self.read_line()?;
            if !line.starts_with("{\"timestamp\"") {
                return Some(line);
            }
        }
    }

    /// This function makes QEMU exit with status 0, so a host-side test can end the run.
    /// QEMU can close the socket before the reply, so this function ignores the
    /// reply.
    pub fn quit(&mut self) {
        let _ = self.send("{\"execute\":\"quit\"}");
    }

    /// This function sends `command` and checks that QEMU accepts it. It
    /// returns an error when QEMU closes the socket before the reply, or when
    /// the reply has no `return` member.
    pub fn execute(&mut self, command: &str) -> Result<(), String> {
        let reply = self
            .send(command)
            .ok_or_else(|| format!("qmp closed before {command}"))?;
        if reply.contains("\"return\"") {
            Ok(())
        } else {
            Err(format!("qmp rejected {command}: {reply}"))
        }
    }

    fn read_line(&mut self) -> Option<String> {
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line),
        }
    }
}

/// Returns an `input-send-event` command for one event. An example is
/// `input_event(r#"{"type":"rel","data":{"axis":"x","value":5}}"#)`.
pub fn input_event(event: &str) -> String {
    format!("{{\"execute\":\"input-send-event\",\"arguments\":{{\"events\":[{event}]}}}}")
}

fn motion(axis: char, value: i32) -> String {
    format!("{{\"type\":\"rel\",\"data\":{{\"axis\":\"{axis}\",\"value\":{value}}}}}")
}

/// Returns a relative mouse movement on `axis`, which is `x` or `y`.
pub fn mouse_motion(axis: char, value: i32) -> String {
    input_event(&motion(axis, value))
}

pub fn mouse_move(dx: i32, dy: i32) -> String {
    input_event(&format!("{},{}", motion('x', dx), motion('y', dy)))
}

/// Returns a press or a release of `button`, which is `left`, `right` or
/// `middle`.
pub fn mouse_button(button: &str, is_down: bool) -> String {
    input_event(&format!(
        "{{\"type\":\"btn\",\"data\":{{\"down\":{is_down},\"button\":\"{button}\"}}}}"
    ))
}

fn key(qcode: &str, is_down: bool) -> String {
    format!(
        "{{\"type\":\"key\",\"data\":{{\"down\":{is_down},\"key\":{{\"type\":\"qcode\",\"data\":\"{qcode}\"}}}}}}"
    )
}

/// `key_event` returns a press or a release of the key with the QEMU code
/// `qcode`, for example `a`.
pub fn key_event(qcode: &str, is_down: bool) -> String {
    input_event(&key(qcode, is_down))
}

/// `key_stroke` returns a press and a release of the key with the QEMU code
/// `qcode` as one command.
pub fn key_stroke(qcode: &str) -> String {
    key_chord(&[qcode])
}

pub fn key_chord(qcodes: &[&str]) -> String {
    let presses = qcodes.iter().map(|qcode| key(qcode, true));
    let releases = qcodes.iter().rev().map(|qcode| key(qcode, false));
    input_event(&presses.chain(releases).collect::<Vec<_>>().join(","))
}

/// Sends `commands` in sequence again and again until QEMU closes the
/// socket. QEMU sends each event to the input handler that the guest
/// activated last. Thus the virtio devices get events only after the guest
/// driver starts, and one send is not sufficient.
pub fn inject_until_exit(socket: &Path, commands: &[String]) {
    let mut qmp = Qmp::connect(socket);
    loop {
        for command in commands {
            if qmp.send(command).is_none() {
                return;
            }
            thread::sleep(INJECT_INTERVAL);
        }
    }
}
