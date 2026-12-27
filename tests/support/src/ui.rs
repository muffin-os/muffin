use std::fs;
use std::num::NonZeroU32;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, ScopedJoinHandle};
use std::time::{Duration, Instant};

use crate::harness::{DEFAULT_DEADLINE, HostEnv, KernelTest};
use crate::probe_line::WidgetLine;
use crate::qmp::{self, Qmp};
use crate::screen::Rect;
use crate::vnc::{self, Image};

// `virtio-gpu-gl` has this size by default, so a test has the same screen as
// `bazel run //muffinos`.
pub const DEFAULT_SCREEN_SIZE: (u32, u32) = (1280, 800);
pub const DEFAULT_SCREEN: Rect = Rect::of_size(DEFAULT_SCREEN_SIZE);

// A program can draw a change some frames after the line that a test waits for. Each capture
// takes one half of a second or more.
const MAX_SHOT_ATTEMPTS: NonZeroU32 = NonZeroU32::new(20).unwrap();

// A step that fails at the deadline of the run needs this time to end QEMU with a QMP `quit`,
// before the harness kills it.
const QUIT_GRACE: Duration = Duration::from_secs(10);

const SOCKET_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// The programs of the guest and the audit of `muffin_ui` print this text in the line of an error.
pub const FAILURE_MARKER: &str = "FAIL";

pub const POPUP_CLOSED: &str = "compositor: popup closed";

const DEADLINE_EXPIRED: &str = "the deadline of the run expired";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

impl MouseButton {
    const ALL: [Self; 3] = [Self::Left, Self::Middle, Self::Right];

    fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Middle => "middle",
            Self::Right => "right",
        }
    }
}

impl FromStr for MouseButton {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|button| button.name() == name)
            .ok_or_else(|| format!("unknown mouse button {name:?}"))
    }
}

/// Boots a guest with a virgl GPU, a virtio keyboard, and a virtio mouse.
pub struct UiRun {
    name: &'static str,
    env: HostEnv,
    screen_size: (u32, u32),
    time_limit: Duration,
    screenshot_dir: PathBuf,
}

impl UiRun {
    /// Two runs that are active at the same time in one process must have different names, because
    /// the name is a part of the paths of the disk copy and of the sockets.
    #[must_use]
    pub fn new(name: &'static str, env: HostEnv) -> Self {
        Self {
            name,
            env,
            screen_size: DEFAULT_SCREEN_SIZE,
            time_limit: DEFAULT_DEADLINE,
            screenshot_dir: vnc::test_outputs_dir(),
        }
    }

    #[must_use]
    pub fn screen_size(mut self, width: u32, height: u32) -> Self {
        self.screen_size = (width, height);
        self
    }

    /// The boot and all steps together must end in this time.
    #[must_use]
    pub fn time_limit(mut self, time_limit: Duration) -> Self {
        self.time_limit = time_limit;
        self
    }

    /// The default is the undeclared outputs directory of the Bazel test. Outside Bazel, it is the
    /// temporary directory.
    #[must_use]
    pub fn screenshot_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.screenshot_dir = dir.into();
        self
    }

    /// Ends the guest when `steps` returns or panics.
    ///
    /// # Panics
    /// Panics in the same conditions as [`KernelTest::run_until_poweroff_observing`], for example
    /// when the kernel panics.
    pub fn run<T>(
        self,
        steps: impl FnOnce(&mut UiSession) -> Result<T, String>,
    ) -> Result<T, String> {
        let sockets = SocketFiles::new(self.name);
        let (width, height) = self.screen_size;
        let deadline = Instant::now() + self.time_limit;
        let kernel_test = KernelTest::new(self.name, self.env)
            .deadline(self.time_limit + QUIT_GRACE)
            .virgl_gpu(width, height)
            .qemu_args([
                "-device",
                "virtio-mouse-pci",
                "-device",
                "virtio-keyboard-pci",
            ])
            .qemu_args(qmp::qemu_args(&sockets.qmp))
            .qemu_args(vnc::qemu_args(&sockets.vnc));
        let (line_sender, lines) = mpsc::channel();

        thread::scope(|scope| {
            let guest = scope.spawn(move || {
                kernel_test.run_until_poweroff_observing(|line| {
                    // The session can end before the guest.
                    let _ = line_sender.send(line.to_owned());
                    Ok(())
                })
            });
            let result = wait_for_qmp(&sockets.qmp, &guest, deadline).and_then(|qmp| {
                let mut session = UiSession {
                    qmp,
                    vnc_socket: &sockets.vnc,
                    lines,
                    transcript: Vec::new(),
                    first_unsearched_line_index: 0,
                    known_pointer_position: None,
                    screen: Rect::of_size(self.screen_size),
                    screenshot_dir: self.screenshot_dir,
                    deadline,
                };
                steps(&mut session)
            });
            if let Err(panic) = guest.join() {
                // The panic of the guest is the cause of the failed step.
                if let Err(message) = &result {
                    eprintln!("the step also failed: {message}");
                }
                resume_unwind(panic);
            }
            result
        })
    }
}

fn wait_for_qmp<T>(
    socket: &Path,
    guest: &ScopedJoinHandle<'_, T>,
    deadline: Instant,
) -> Result<Qmp, String> {
    while !socket.exists() {
        if guest.is_finished() {
            return Err("QEMU ended before it made the QMP socket".to_owned());
        }
        if Instant::now() >= deadline {
            return Err("QEMU made no QMP socket before the deadline".to_owned());
        }
        thread::sleep(SOCKET_POLL_INTERVAL);
    }
    Ok(Qmp::connect(socket))
}

struct SocketFiles {
    qmp: PathBuf,
    vnc: PathBuf,
}

impl SocketFiles {
    fn new(name: &str) -> Self {
        Self {
            qmp: qmp::socket_path(name),
            vnc: vnc::socket_path(name),
        }
    }
}

impl Drop for SocketFiles {
    fn drop(&mut self) {
        // QEMU can remove its socket files itself.
        let _ = fs::remove_file(&self.qmp);
        let _ = fs::remove_file(&self.vnc);
    }
}

/// Each step that needs time returns an error when the deadline of the run comes first.
pub struct UiSession<'a> {
    qmp: Qmp,
    vnc_socket: &'a Path,
    lines: Receiver<String>,
    transcript: Vec<String>,
    first_unsearched_line_index: usize,
    known_pointer_position: Option<(i32, i32)>,
    screen: Rect,
    screenshot_dir: PathBuf,
    deadline: Instant,
}

impl UiSession<'_> {
    /// The search starts after the line that the last call found.
    pub fn wait_for(&mut self, marker: &str) -> Result<(), String> {
        let line_index = self.wait_for_line(self.first_unsearched_line_index, marker)?;
        self.first_unsearched_line_index = line_index + 1;
        Ok(())
    }

    /// `first_line_index` is an index of [`Self::transcript`]. The lines can come in any sequence,
    /// and [`Self::wait_for`] can find them again.
    pub fn wait_for_lines(
        &mut self,
        first_line_index: usize,
        markers: &[impl AsRef<str>],
    ) -> Result<(), String> {
        markers.iter().try_for_each(|marker| {
            self.wait_for_line(first_line_index, marker.as_ref())
                .map(drop)
        })
    }

    /// Searches as [`Self::wait_for_lines`], but only the lines that come after the start of
    /// `action`. Returns the index of the first line after this start.
    pub fn act_and_wait(
        &mut self,
        action: impl FnOnce(&mut Self) -> Result<(), String>,
        markers: &[impl AsRef<str>],
    ) -> Result<usize, String> {
        let first_line_index = self.transcript().len();
        action(self)?;
        self.wait_for_lines(first_line_index, markers)?;
        Ok(first_line_index)
    }

    /// Examines `is_reached` again after each new line.
    pub fn wait_until(
        &mut self,
        state_name: &str,
        mut is_reached: impl FnMut(&mut Self) -> bool,
    ) -> Result<(), String> {
        while !is_reached(self) {
            self.receive_line()
                .map_err(|e| format!("not reached: {state_name}: {e}"))?;
        }
        Ok(())
    }

    /// Waits until the last line with `marker` has the text `value` after it.
    pub fn wait_for_last_value(&mut self, marker: &str, value: &str) -> Result<(), String> {
        self.wait_until(&format!("{value:?} after the last {marker:?}"), |ui| {
            let mut lines = ui.transcript().iter().rev();
            let last = lines.find_map(|line| line.split_once(marker));
            last.is_some_and(|(_, last_value)| last_value.trim() == value)
        })
    }

    /// Waits until the compositor shows no menu and no tooltip. A program prints the line of an
    /// action before it removes its menu, and until then the menu gets the keys and the presses.
    pub fn wait_for_closed_popups(&mut self) -> Result<(), String> {
        self.wait_until("each popup is closed", |ui| {
            let opened_count = ui.count_lines_with("compositor: popup menu ")
                + ui.count_lines_with("compositor: popup tooltip ");
            opened_count == ui.count_lines_with(POPUP_CLOSED)
        })
    }

    pub fn check_no_line(&mut self, first_line_index: usize, marker: &str) -> Result<(), String> {
        let mut lines = self.transcript().iter().skip(first_line_index);
        match lines.find(|line| line.contains(marker)) {
            Some(line) => Err(format!("unexpected line {line:?}")),
            None => Ok(()),
        }
    }

    pub fn check_no_failure(&mut self) -> Result<(), String> {
        self.check_no_line(0, FAILURE_MARKER)
    }

    /// Checks that one line of `test_guest::print_audit_records` has all the texts in `parts`.
    pub fn check_audit_record(&mut self, parts: &[&str]) -> Result<(), String> {
        let has_record = self
            .transcript()
            .iter()
            .filter_map(|line| line.split_once(": record "))
            .any(|(_, record)| parts.iter().all(|part| record.contains(part)));
        if has_record {
            Ok(())
        } else {
            Err(format!("no audit record has {parts:?}"))
        }
    }

    pub fn count_lines_with(&mut self, marker: &str) -> usize {
        let lines = self.transcript().iter();
        lines.filter(|line| line.contains(marker)).count()
    }

    pub fn values_after(&mut self, first_line_index: usize, marker: &str) -> Vec<String> {
        let lines = self.transcript().iter().skip(first_line_index);
        lines
            .filter_map(|line| line.split_once(marker))
            .map(|(_, value)| value.trim().to_owned())
            .collect()
    }

    fn wait_for_line(&mut self, first_line_index: usize, marker: &str) -> Result<usize, String> {
        let mut line_index = first_line_index;
        loop {
            match self.transcript.get(line_index) {
                Some(line) if line.contains(marker) => return Ok(line_index),
                Some(_) => line_index += 1,
                None => self
                    .receive_line()
                    .map_err(|e| format!("no line with {marker:?}: {e}"))?,
            }
        }
    }

    fn receive_line(&mut self) -> Result<(), String> {
        let time_left = self.deadline.saturating_duration_since(Instant::now());
        let line = self.lines.recv_timeout(time_left).map_err(|e| match e {
            RecvTimeoutError::Timeout => DEADLINE_EXPIRED,
            RecvTimeoutError::Disconnected => "the guest ended",
        })?;
        self.transcript.push(line);
        Ok(())
    }

    pub fn transcript(&mut self) -> &[String] {
        self.transcript.extend(self.lines.try_iter());
        &self.transcript
    }

    /// Returns the place from the last [`WidgetLine`] with this name.
    pub fn widget(&mut self, name: &str) -> Result<Rect, String> {
        self.last_place(|line| line.name == name)
            .ok_or_else(|| format!("no probe line for the widget {name:?}"))
    }

    /// Returns the place as [`Self::widget`]. Use it for a name that more than one program has.
    pub fn widget_of(&mut self, program: &str, name: &str) -> Result<Rect, String> {
        self.last_place(|line| line.program == program && line.name == name)
            .ok_or_else(|| format!("no probe line for the widget {name:?} of {program:?}"))
    }

    pub fn widgets<const N: usize>(&mut self, names: [&str; N]) -> Result<[Rect; N], String> {
        let mut places = [Rect::default(); N];
        for (place, name) in places.iter_mut().zip(names) {
            *place = self.widget(name)?;
        }
        Ok(places)
    }

    fn last_place(&mut self, is_searched: impl Fn(&WidgetLine) -> bool) -> Option<Rect> {
        self.transcript()
            .iter()
            .rev()
            .filter_map(|line| WidgetLine::parse(line))
            .find(is_searched)
            .map(|line| line.place)
    }

    pub fn click_widget(&mut self, name: &str) -> Result<(), String> {
        let place = self.widget(name)?;
        self.move_to(place.center())?;
        self.click(MouseButton::Left)
    }

    /// Moves the pointer to the last pixel of the screen, where it covers only this pixel.
    pub fn park_pointer(&mut self) -> Result<(), String> {
        self.move_to(self.screen.last_pixel())
    }

    /// Does `steps` while the window of the demo `program` does not have the focus. The demo uses
    /// the crate `test_guest`: it calls `start_focus_taker` at a press of `F6`, and it has a
    /// `FocusReport` or a `WindowReport`.
    pub fn without_focus(
        &mut self,
        program: &str,
        steps: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let focus = format!("{program}: focus=");
        self.act_and_wait(|ui| ui.key("f6"), &["focus-taker: ready"])?;
        self.wait_for_last_value(&focus, "false")?;
        // The compositor gives the windows new sizes, and the demo prints its new places one frame
        // later.
        self.sleep(vnc::FRAME_SETTLE)?;
        steps(self)?;
        self.key("esc")?;
        self.wait_for_last_value(&focus, "true")?;
        self.sleep(vnc::FRAME_SETTLE)
    }

    /// The demo `program` selects the dark theme at a press of `F5`, and it has a `WindowReport` of
    /// the crate `test_guest`.
    pub fn select_dark_theme(&mut self, program: &str) -> Result<(), String> {
        self.key("f5")?;
        self.wait_for(&format!("{program}: theme dark"))
    }

    /// The demo `program` calls `test_guest::print_audit_records` or `test_guest::print_records` at
    /// a press of `F7`. Returns the index of the first line after this press.
    pub fn request_audit_records(&mut self, program: &str) -> Result<usize, String> {
        self.act_and_wait(|ui| ui.key("f7"), &[format!("{program}: end of records")])
    }

    /// Returns the first success, or the error of the last attempt.
    pub fn retry<T>(
        &mut self,
        max_attempts: NonZeroU32,
        mut attempt: impl FnMut(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        for _ in 1..max_attempts.get() {
            if let Ok(success) = attempt(self) {
                return Ok(success);
            }
        }
        attempt(self)
    }

    /// Repeats [`Self::shot`] until `check` passes. Returns the error of the last attempt when the
    /// maximum number of attempts is reached.
    pub fn shot_when(
        &mut self,
        name: &str,
        mut check: impl FnMut(&mut Self, &Image) -> Result<(), String>,
    ) -> Result<Image, String> {
        self.retry(MAX_SHOT_ATTEMPTS, |ui| {
            let image = ui.shot(name)?;
            check(ui, &image)?;
            Ok(image)
        })
        .map_err(|e| format!("{name}: {e}"))
    }

    /// Returns an error for a position outside the screen.
    pub fn move_to(&mut self, (x, y): (i32, i32)) -> Result<(), String> {
        let (width, height) = self.screen.size();
        // The guest stops the pointer at the edge of the screen, and then we do not know its
        // position.
        if !self.screen.contains((x, y)) {
            return Err(format!("({x},{y}) is outside the {width}x{height} screen"));
        }
        let (from_x, from_y) = match self.known_pointer_position {
            Some(position) => position,
            None => {
                // A move by the full size of the screen always ends in the corner.
                self.inject(&qmp::mouse_move(-(width as i32), -(height as i32)))?;
                (0, 0)
            }
        };
        self.inject(&qmp::mouse_move(x - from_x, y - from_y))?;
        self.known_pointer_position = Some((x, y));
        Ok(())
    }

    pub fn press(&mut self, button: MouseButton) -> Result<(), String> {
        self.inject(&qmp::mouse_button(button.name(), true))
    }

    pub fn release(&mut self, button: MouseButton) -> Result<(), String> {
        self.inject(&qmp::mouse_button(button.name(), false))
    }

    pub fn click(&mut self, button: MouseButton) -> Result<(), String> {
        self.press(button)?;
        self.release(button)
    }

    pub fn wheel_down(&mut self, steps: u32) -> Result<(), String> {
        self.turn_wheel("wheel-down", steps)
    }

    pub fn wheel_up(&mut self, steps: u32) -> Result<(), String> {
        self.turn_wheel("wheel-up", steps)
    }

    fn turn_wheel(&mut self, qmp_button: &str, steps: u32) -> Result<(), String> {
        for _ in 0..steps {
            self.inject(&qmp::mouse_button(qmp_button, true))?;
            self.inject(&qmp::mouse_button(qmp_button, false))?;
        }
        Ok(())
    }

    /// `qcode` is a `QKeyCode` of QEMU, for example `a`, `ret`, or `meta_l`.
    pub fn key(&mut self, qcode: &str) -> Result<(), String> {
        self.chord(&[qcode])
    }

    pub fn chord(&mut self, qcodes: &[&str]) -> Result<(), String> {
        self.inject(&qmp::key_chord(qcodes))
    }

    /// The guest must use the US keyboard layout. Returns an error for a character that this layout
    /// does not have.
    pub fn type_text(&mut self, text: &str) -> Result<(), String> {
        for c in text.chars() {
            let key = TextKey::on_us_layout(c).ok_or_else(|| format!("no key types {c:?}"))?;
            if key.needs_shift {
                self.chord(&["shift", &key.qcode])?;
            } else {
                self.key(&key.qcode)?;
            }
        }
        Ok(())
    }

    pub fn sleep(&self, duration: Duration) -> Result<(), String> {
        if self.deadline.saturating_duration_since(Instant::now()) <= duration {
            return Err(DEADLINE_EXPIRED.to_owned());
        }
        thread::sleep(duration);
        Ok(())
    }

    /// Waits [`vnc::FRAME_SETTLE`] before the capture, and also saves the image at
    /// [`Self::shot_path`].
    pub fn shot(&mut self, name: &str) -> Result<Image, String> {
        self.sleep(vnc::FRAME_SETTLE)?;
        let image = vnc::capture(self.vnc_socket)?;
        let path = self.shot_path(name);
        image
            .save_as(&path)
            .map_err(|e| format!("write {}: {e}", path.display()))?;
        eprintln!("ui: screenshot {}", path.display());
        Ok(image)
    }

    #[must_use]
    pub fn shot_path(&self, name: &str) -> PathBuf {
        self.screenshot_dir.join(format!("{name}.png"))
    }

    fn inject(&mut self, command: &str) -> Result<(), String> {
        self.qmp.execute(command)?;
        self.sleep(qmp::INJECT_INTERVAL)
    }
}

impl Drop for UiSession<'_> {
    fn drop(&mut self) {
        self.qmp.quit();
    }
}

#[derive(Debug, PartialEq, Eq)]
struct TextKey {
    qcode: String,
    needs_shift: bool,
}

impl TextKey {
    fn on_us_layout(c: char) -> Option<Self> {
        const SYMBOL_KEYS: [(&str, char, char); 21] = [
            ("1", '1', '!'),
            ("2", '2', '@'),
            ("3", '3', '#'),
            ("4", '4', '$'),
            ("5", '5', '%'),
            ("6", '6', '^'),
            ("7", '7', '&'),
            ("8", '8', '*'),
            ("9", '9', '('),
            ("0", '0', ')'),
            ("minus", '-', '_'),
            ("equal", '=', '+'),
            ("bracket_left", '[', '{'),
            ("bracket_right", ']', '}'),
            ("backslash", '\\', '|'),
            ("semicolon", ';', ':'),
            ("apostrophe", '\'', '"'),
            ("grave_accent", '`', '~'),
            ("comma", ',', '<'),
            ("dot", '.', '>'),
            ("slash", '/', '?'),
        ];
        let (qcode, needs_shift) = match c {
            'a'..='z' | 'A'..='Z' => (c.to_ascii_lowercase().to_string(), c.is_ascii_uppercase()),
            ' ' => ("spc".to_owned(), false),
            '\n' => ("ret".to_owned(), false),
            '\t' => ("tab".to_owned(), false),
            _ => SYMBOL_KEYS
                .into_iter()
                .find(|&(_, unshifted, shifted)| c == unshifted || c == shifted)
                .map(|(qcode, unshifted, _)| (qcode.to_owned(), c != unshifted))?,
        };
        Some(Self { qcode, needs_shift })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_selects_its_key_and_shift() {
        let key = |qcode: &str, needs_shift| {
            Some(TextKey {
                qcode: qcode.to_owned(),
                needs_shift,
            })
        };
        assert_eq!(TextKey::on_us_layout('q'), key("q", false));
        assert_eq!(TextKey::on_us_layout('Q'), key("q", true));
        assert_eq!(TextKey::on_us_layout('0'), key("0", false));
        assert_eq!(TextKey::on_us_layout(')'), key("0", true));
        assert_eq!(TextKey::on_us_layout('?'), key("slash", true));
        assert_eq!(TextKey::on_us_layout('ä'), None);
    }
}
