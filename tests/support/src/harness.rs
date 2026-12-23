//! Host-side harness for booting userspace test executables inside the real
//! kernel under QEMU and asserting on their serial output and exit codes.
//!
//! A test names a [`KernelTest`], boots the shared `test-kernel` under QEMU
//! against the ISO and disk its Bazel target declared, and collects the serial
//! transcript. The kernel starts the `init=` executable from its cmdline as
//! pid 1. The integration disks put `test-init` there. It forks and execs
//! every file in `/bin/tests` in sorted name order, so one boot can fan out into
//! several processes whose outcomes `test-init` reports after `waitpid`.
//!
//! The wire contract is four serial lines. `test-init` prints
//! `test-init: spawned {path} pid={N}` per `/bin/tests` entry, then
//! `test-init: spawn complete count={N}`, then per child
//! `test-init: outcome pid={N} exit={code}` or
//! `test-init: outcome pid={N} signal={NAME}`, then `test-init: complete` and
//! shuts the machine down, which syncs the disk and powers QEMU off. Every
//! parser below tolerates a leading log prefix (timestamp, level, target) by
//! anchoring on a substring inside the payload rather than matching from the
//! start.
//!
//! The harness writes every serial line to stderr when it arrives. The Rust
//! test framework captures stderr and shows it only for a failed test. Run
//! with `--test_arg=--nocapture` to see the serial lines of a passing test.

use std::io::{self, BufRead, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};
use std::{fs, thread};

/// Overall wall-clock budget for a single boot. QEMU under TCG in CI is slow.
const DEFAULT_DEADLINE: Duration = Duration::from_secs(180);

/// Paths to the images and firmware a single test boots.
///
/// `tests/support` cannot `env!` these itself because `rustc_env` sets them on
/// each test crate, not here. The [`host_env!`] macro expands at the caller and
/// hands the values over.
pub struct HostEnv {
    pub iso: PathBuf,
    pub disk: PathBuf,
    pub ovmf_code: PathBuf,
    pub ovmf_vars: PathBuf,
    pub work_dir: PathBuf,
    pub e2fsck: PathBuf,
    pub debugfs: PathBuf,
}

/// Builds a [`HostEnv`] from the calling test crate's compile-time environment.
///
/// This must expand at the caller's site, which is the only crate whose
/// `rustc_env` carries the four image and firmware paths.
#[macro_export]
macro_rules! host_env {
    () => {
        $crate::HostEnv {
            iso: ::std::path::PathBuf::from(env!("MUFFIN_TEST_ISO")),
            disk: ::std::path::PathBuf::from(env!("MUFFIN_TEST_DISK")),
            ovmf_code: ::std::path::PathBuf::from(env!("OVMF_X86_64_CODE")),
            ovmf_vars: ::std::path::PathBuf::from(env!("OVMF_X86_64_VARS")),
            work_dir: ::std::path::PathBuf::from(
                ::std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR is set by bazel test"),
            ),
            e2fsck: ::std::path::PathBuf::from(env!("MUFFIN_E2FSCK")),
            debugfs: ::std::path::PathBuf::from(env!("MUFFIN_DEBUGFS")),
        }
    };
}

/// A configured but not-yet-booted kernel test.
pub struct KernelTest {
    name: &'static str,
    env: HostEnv,
    deadline: Duration,
    qemu_args: Vec<String>,
    qemu_env: Vec<(String, String)>,
}

impl KernelTest {
    #[must_use]
    pub fn new(name: &'static str, env: HostEnv) -> Self {
        Self {
            name,
            env,
            deadline: DEFAULT_DEADLINE,
            qemu_args: vec![],
            qemu_env: vec![],
        }
    }

    #[must_use]
    pub fn deadline(mut self, d: Duration) -> Self {
        self.deadline = d;
        self
    }

    /// Appends extra QEMU arguments to the hardcoded baseline, for example a
    /// virtio-gpu device pinned to a fixed resolution.
    #[must_use]
    pub fn qemu_args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.qemu_args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Sets an environment variable of the QEMU process, for example a Mesa
    /// driver override.
    #[must_use]
    pub fn qemu_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.qemu_env.push((key.into(), value.into()));
        self
    }

    /// Adds a headless virgl GPU of `width` by `height` pixels.
    #[must_use]
    pub fn virgl_gpu(self, width: u32, height: u32) -> Self {
        // With the host radeonsi driver (Mesa 26.2), QEMU 11.1 segfaults in its
        // EGL teardown after the guest powers off, and the nonzero exit counts
        // as a failed run. No upstream issue is filed.
        // TODO(tpdenk): drop the override once the GPU tests exit 0 without it
        // on a radeonsi host.
        self.qemu_env("MESA_LOADER_DRIVER_OVERRIDE", "llvmpipe")
            .qemu_args([
                "-device".to_owned(),
                format!("virtio-gpu-gl,xres={width},yres={height}"),
                "-vga".to_owned(),
                "none".to_owned(),
                "-display".to_owned(),
                "egl-headless".to_owned(),
            ])
    }

    fn disk_image(&self) -> PathBuf {
        self.env.work_dir.join(self.name).join("disk.img")
    }

    /// Stages the writable images and spawns QEMU. Shared by [`Self::run`] and
    /// [`Self::run_until_poweroff`].
    fn boot(&self) -> Child {
        let out_dir = self.env.work_dir.join(self.name);
        fs::create_dir_all(&out_dir).expect("should be able to create the test work directory");
        let disk_image = stage_writable(&self.env.disk, &self.disk_image());
        let ovmf_vars_image = stage_writable(&self.env.ovmf_vars, &out_dir.join("ovmf-vars.fd"));

        let ovmf_code = self.env.ovmf_code.display();
        let ovmf_vars = ovmf_vars_image.display();
        // Falls back to TCG so CI hosts without /dev/kvm still boot. `-cpu max`
        // below stays valid under both, unlike `-cpu host`.
        let accel: &[&str] = if cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            &["-machine", "accel=kvm:tcg"]
        } else {
            &[]
        };
        Command::new("qemu-system-x86_64")
            .arg("-serial")
            .arg("stdio")
            .arg("-display")
            .arg("none")
            // 512M OOMs the kernel heap during boot.
            .arg("-m")
            .arg("4G")
            .arg("-drive")
            .arg(format!(
                "if=pflash,unit=0,format=raw,file={ovmf_code},readonly=on"
            ))
            .arg("-drive")
            .arg(format!("if=pflash,unit=1,format=raw,file={ovmf_vars}"))
            .arg("-device")
            .arg("ahci,id=ahci0")
            .arg("-drive")
            .arg(format!(
                "if=none,id=cd0,media=cdrom,format=raw,file={}",
                self.env.iso.display()
            ))
            .arg("-device")
            .arg("ide-cd,drive=cd0,bus=ahci0.0")
            .arg("-cpu")
            .arg("max")
            .arg("-smp")
            .arg("4")
            .args(accel)
            .arg("-drive")
            .arg(format!(
                "id=virtio-disk0,file={},format=raw,if=none",
                disk_image.display()
            ))
            .arg("-device")
            .arg("virtio-blk-pci,drive=virtio-disk0")
            .args(&self.qemu_args)
            .envs(self.qemu_env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("failed to spawn qemu-system-x86_64")
    }

    /// Boots the test kernel under QEMU and returns the collected transcript
    /// and per-process outcomes.
    ///
    /// # Panics
    /// Panics if the guest powers off before `test-init` reports completion,
    /// if the deadline expires first, or if any serial line contains `kernel
    /// panicked`.
    #[must_use]
    pub fn run(self) -> RunReport {
        self.run_observing(|_| Ok(()))
    }

    /// Does the same as [`Self::run`], and also gives each serial line to
    /// `observe` after the `test-init` contract check. An error from
    /// `observe` stops the guest and fails the test.
    ///
    /// # Panics
    /// Panics in the same conditions as [`Self::run`], or if `observe`
    /// rejects a line.
    #[must_use]
    pub fn run_observing(self, mut observe: impl FnMut(&str) -> Result<(), String>) -> RunReport {
        let mut tracker = SpawnTracker::default();
        let transcript = self.run_until_poweroff_observing(|line| {
            tracker.observe(line)?;
            observe(line)
        });
        assert!(
            tracker.complete(),
            "the guest powered off before test-init reported completion"
        );

        let processes = tracker
            .pending
            .into_iter()
            .map(|p| SpawnedProcess {
                path: p.path,
                pid: p.pid,
                outcome: p
                    .outcome
                    .expect("completion guarantees every process has an outcome"),
            })
            .collect();

        RunReport {
            transcript,
            processes,
            disk: self.disk_image(),
            e2fsck: self.env.e2fsck,
            debugfs: self.env.debugfs,
        }
    }

    /// `run_until_poweroff` boots and waits for QEMU to exit, without parsing
    /// the `test-init` contract.
    #[must_use]
    pub fn run_until_poweroff(self) -> Vec<String> {
        self.run_until_poweroff_observing(|_| Ok(()))
    }

    /// Does the same as [`Self::run_until_poweroff`], and also gives each
    /// serial line to `observe`. The run succeeds when QEMU exits with status 0
    /// before the deadline. Only an ACPI poweroff that the guest starts or a QMP `quit`
    /// from the test ([`crate::qmp::Qmp::quit`]) causes this exit. A panic
    /// stops in a hlt loop and a triple fault reboots, so both reach the
    /// deadline. The function panics on a
    /// `kernel panicked` line, on the deadline, on a nonzero exit status, and
    /// when `observe` rejects a line.
    #[must_use]
    pub fn run_until_poweroff_observing(
        &self,
        mut observe: impl FnMut(&str) -> Result<(), String>,
    ) -> Vec<String> {
        let mut child = self.boot();
        let (rx, reader) = spawn_serial_reader(&mut child);

        let mut transcript: Vec<String> = vec![];
        let deadline = Instant::now() + self.deadline;

        loop {
            let now = Instant::now();
            if now >= deadline {
                fail(
                    &mut child,
                    "deadline expired before QEMU exited".to_owned(),
                );
            }
            match rx.recv_timeout(deadline - now) {
                Ok(Err(e)) => fail(&mut child, format!("serial read failed: {e}")),
                Ok(Ok(line)) => {
                    eprintln!("{line}");
                    if line.contains("kernel panicked") {
                        fail(
                            &mut child,
                            format!("kernel panicked during the run: {line:?}"),
                        );
                    }
                    if let Err(message) = observe(&line) {
                        fail(&mut child, message);
                    }
                    transcript.push(line);
                }
                Err(RecvTimeoutError::Timeout) => {
                    fail(
                        &mut child,
                        "deadline expired before QEMU exited".to_owned(),
                    );
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }

        let status = child.wait().expect("should be able to wait on qemu");
        let _ = reader.join();

        assert!(
            status.success(),
            "QEMU exited with {status}, expected a poweroff or a QMP quit with status 0"
        );

        transcript
    }
}

/// Takes the child's stdout and streams serial lines over a channel until
/// QEMU closes the pipe or a read fails, which is sent as the last item.
fn spawn_serial_reader(
    child: &mut Child,
) -> (mpsc::Receiver<io::Result<String>>, thread::JoinHandle<()>) {
    let stdout = child.stdout.take().expect("child stdout was not captured");
    let (tx, rx) = mpsc::channel();
    let reader = thread::spawn(move || read_serial_lines(stdout, &tx));
    (rx, reader)
}

fn read_serial_lines(from: impl Read, tx: &mpsc::Sender<io::Result<String>>) {
    // Lines are split on raw bytes and decoded lossily, so one stray byte
    // cannot drop the rest of the transcript the way `lines()` would.
    for line in BufReader::new(from).split(b'\n') {
        let line = line.map(|mut bytes| {
            if bytes.last() == Some(&b'\r') {
                bytes.pop();
            }
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let failed = line.is_err();
        if tx.send(line).is_err() || failed {
            break;
        }
    }
}

/// Stages a runfiles image at `dest`, writable, and returns `dest`.
fn stage_writable(src: &Path, dest: &Path) -> PathBuf {
    // Runfiles are read-only build outputs, and QEMU opens the vars flash and
    // the disk read-write. Writing them in place corrupts the action cache. The
    // previous run left a read-only copy that must go before it can be replaced.
    let _ = fs::remove_file(dest);
    fs::copy(src, dest).unwrap_or_else(|e| {
        panic!(
            "should be able to stage {} at {}: {e}",
            src.display(),
            dest.display()
        )
    });

    fs::set_permissions(dest, fs::Permissions::from_mode(0o600))
        .unwrap_or_else(|e| panic!("should be able to make {} writable: {e}", dest.display()));

    dest.to_owned()
}

/// A spawned process whose outcome is still being awaited during the run.
struct PendingProcess {
    path: String,
    pid: u64,
    outcome: Option<Outcome>,
}

/// Spawn bookkeeping for one boot, fed every serial line in order.
#[derive(Default)]
struct SpawnTracker {
    pending: Vec<PendingProcess>,
    init_done: bool,
}

impl SpawnTracker {
    /// Records `line` if it is one of the wire-contract lines, ignoring every
    /// other line. A contract line that does not parse, a spawn count that
    /// disagrees with the announcements, an outcome for an unannounced pid, or
    /// a completion while a child still has no outcome is an error.
    fn observe(&mut self, line: &str) -> Result<(), String> {
        if let Some(rest) = anchor_after(line, "test-init: spawned ") {
            let (path, pid) =
                parse_spawned(rest).ok_or_else(|| format!("garbled spawned line {line:?}"))?;
            self.pending.push(PendingProcess {
                path,
                pid,
                outcome: None,
            });
        } else if let Some(rest) = anchor_after(line, "test-init: spawn complete count=") {
            let count: usize = rest
                .trim()
                .parse()
                .map_err(|_| format!("garbled spawn complete line {line:?}"))?;
            if count != self.pending.len() {
                return Err(format!(
                    "spawn complete count={count} but {} processes were announced",
                    self.pending.len()
                ));
            }
        } else if let Some(rest) = anchor_after(line, "test-init: outcome pid=") {
            let (pid, outcome) =
                parse_outcome(rest).ok_or_else(|| format!("garbled outcome line {line:?}"))?;
            let proc = self
                .pending
                .iter_mut()
                .find(|p| p.pid == pid)
                .ok_or_else(|| format!("outcome for a pid never announced {line:?}"))?;
            proc.outcome = Some(outcome);
        } else if line.contains("test-init: complete") {
            if let Some(p) = self.pending.iter().find(|p| p.outcome.is_none()) {
                return Err(format!(
                    "test-init completed before pid {} ({}) reported an outcome",
                    p.pid, p.path
                ));
            }
            self.init_done = true;
        }
        Ok(())
    }

    /// True once `test-init` has reported completion.
    fn complete(&self) -> bool {
        self.init_done
    }
}

/// How a spawned process ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Exited(u64),
    Signaled(String),
}

/// A process `test-init` spawned from `/bin/tests`, with its final outcome.
pub struct SpawnedProcess {
    pub path: String,
    pub pid: u64,
    pub outcome: Outcome,
}

/// The result of a completed boot: the full serial transcript and the outcome
/// of every spawned process in `/bin/tests` (and thus pid) order.
pub struct RunReport {
    pub transcript: Vec<String>,
    pub processes: Vec<SpawnedProcess>,
    disk: PathBuf,
    e2fsck: PathBuf,
    debugfs: PathBuf,
}

impl RunReport {
    /// The disk image as the guest left it.
    #[must_use]
    pub fn disk_image(&self) -> &Path {
        &self.disk
    }

    /// Asserts `e2fsck -fn` finds nothing wrong with the post-run disk.
    ///
    /// # Panics
    /// Panics with e2fsck's stdout and stderr if it exits non-zero or cannot
    /// be spawned.
    pub fn assert_fsck_clean(&self) {
        let out = Command::new(&self.e2fsck)
            .arg("-fn")
            .arg(&self.disk)
            .output()
            .unwrap_or_else(|e| panic!("failed to spawn {}: {e}", self.e2fsck.display()));
        assert!(
            out.status.success(),
            "e2fsck -fn {} found problems ({}):\n{}{}",
            self.disk.display(),
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Returns the bytes of `path` in the post-run disk, read by debugfs.
    ///
    /// # Panics
    /// Panics with debugfs's stderr if it cannot be spawned, exits non-zero,
    /// or reports the file missing (which it does with exit status 0).
    #[must_use]
    pub fn debugfs_cat(&self, path: &str) -> Vec<u8> {
        let out = Command::new(&self.debugfs)
            .arg("-R")
            .arg(format!("cat {path}"))
            .arg(&self.disk)
            .output()
            .unwrap_or_else(|e| panic!("failed to spawn {}: {e}", self.debugfs.display()));
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() && !stderr.contains("File not found"),
            "debugfs cat {path} failed ({}):\n{stderr}",
            out.status
        );
        out.stdout
    }

    /// Asserts the `index`-th spawned process exited with `expected`.
    ///
    /// # Panics
    /// Panics if the process is missing, was signaled, or exited with a
    /// different code.
    pub fn assert_exit_code(&self, index: usize, expected: u64) {
        match self.processes.get(index).map(|p| &p.outcome) {
            Some(Outcome::Exited(code)) if *code == expected => {}
            other => {
                panic!("process index {index} outcome was {other:?}, expected Exited({expected})")
            }
        }
    }

    /// This function checks the outcome of the `index`-th spawned process. The outcome must
    /// be the signal `signal`, for example `"SIGSEGV"`.
    ///
    /// # Panics
    /// This function panics if the process is missing or its outcome differs from the specified signal.
    pub fn assert_signaled(&self, index: usize, signal: &str) {
        match self.processes.get(index).map(|p| &p.outcome) {
            Some(Outcome::Signaled(name)) if name == signal => {}
            other => {
                panic!("process index {index} outcome was {other:?}, expected Signaled({signal})")
            }
        }
    }

    /// Asserts every marker appears in the transcript in order, each at or after
    /// the previous one's line.
    ///
    /// # Panics
    /// Panics naming the first marker index not found at or after its
    /// predecessor.
    pub fn assert_markers_in_order(&self, markers: &[&str]) {
        let mut search_from = 0usize;
        for (i, marker) in markers.iter().enumerate() {
            match self.transcript[search_from..]
                .iter()
                .position(|line| line.contains(marker))
            {
                Some(offset) => search_from += offset,
                None => {
                    panic!("marker {i} ({marker:?}) not found at or after the previous marker")
                }
            }
        }
    }

    /// Asserts some transcript line contains `needle`.
    ///
    /// # Panics
    /// Panics if no line contains `needle`.
    pub fn assert_line_contains(&self, needle: &str) {
        assert!(
            self.transcript.iter().any(|line| line.contains(needle)),
            "no transcript line contained {needle:?}"
        );
    }

    /// Asserts no transcript line contains `needle`.
    ///
    /// # Panics
    /// Panics if any line contains `needle`.
    pub fn assert_no_line_contains(&self, needle: &str) {
        if let Some(line) = self.transcript.iter().find(|line| line.contains(needle)) {
            panic!("found forbidden line containing {needle:?}: {line:?}");
        }
    }
}

/// Kills the child, then fails the test.
fn fail(child: &mut Child, message: String) -> ! {
    let _ = child.kill();
    let _ = child.wait();
    panic!("{message}");
}

/// Parses the `{path} pid={N}` payload of a spawned line into `(path, pid)`.
fn parse_spawned(payload: &str) -> Option<(String, u64)> {
    let (path, pid) = payload.rsplit_once(" pid=")?;
    Some((path.trim().to_owned(), pid.trim().parse().ok()?))
}

/// Parses the `{N} exit={code}` or `{N} signal={NAME}` payload of an outcome
/// line into the pid and its outcome.
fn parse_outcome(payload: &str) -> Option<(u64, Outcome)> {
    let (pid, rest) = payload.trim().split_once(' ')?;
    let outcome = match rest.split_once('=')? {
        ("exit", code) => Outcome::Exited(code.parse().ok()?),
        ("signal", name) => Outcome::Signaled(name.to_owned()),
        _ => return None,
    };
    Some((pid.parse().ok()?, outcome))
}

/// Returns the text following `anchor`, or `None` if `anchor` is absent. Used to
/// skip any log prefix (timestamp, level, target) before a known payload.
fn anchor_after<'a>(line: &'a str, anchor: &str) -> Option<&'a str> {
    line.find(anchor).map(|idx| &line[idx + anchor.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_utf8_byte_does_not_truncate_the_transcript() {
        let (tx, rx) = mpsc::channel();
        read_serial_lines(io::Cursor::new(b"ok\n\xffbad\r\nafter\n".to_vec()), &tx);
        drop(tx);
        let lines: Vec<String> = rx.iter().map(Result::unwrap).collect();
        assert_eq!(lines, ["ok", "\u{fffd}bad", "after"]);
    }

    #[test]
    fn parse_outcome_reads_exit_and_signal() {
        assert_eq!(parse_outcome("3 exit=42"), Some((3, Outcome::Exited(42))));
        assert_eq!(
            parse_outcome("1 signal=SIGSEGV"),
            Some((1, Outcome::Signaled("SIGSEGV".to_owned())))
        );
        assert_eq!(parse_outcome("1 exit=x"), None);
    }

    fn observe_all(lines: &[&str]) -> Result<SpawnTracker, String> {
        let mut tracker = SpawnTracker::default();
        for line in lines {
            tracker.observe(line)?;
        }
        Ok(tracker)
    }

    #[test]
    fn garbled_outcome_line_is_an_error() {
        let result = observe_all(&[
            "test-init: spawned /bin/init pid=2",
            "test-init: spawn complete count=1",
            "test-init: outcome pid=2 exit=4\u{fffd}",
        ]);
        assert!(result.is_err(), "garbled outcome was accepted");
    }

    #[test]
    fn spawn_complete_count_must_match_the_spawned_lines() {
        let result = observe_all(&[
            "test-init: spawned /bin/init pid=2",
            "test-init: spawn complete count=2",
        ]);
        assert!(result.is_err(), "count mismatch was accepted");
    }

    #[test]
    fn outcome_for_an_unknown_pid_is_an_error() {
        let result = observe_all(&[
            "test-init: spawned /bin/init pid=2",
            "test-init: spawn complete count=1",
            "test-init: outcome pid=7 exit=0",
        ]);
        assert!(result.is_err(), "outcome for an unspawned pid was accepted");
    }

    #[test]
    fn completion_before_a_child_outcome_is_an_error() {
        let result = observe_all(&[
            "test-init: spawned /bin/a pid=2",
            "test-init: spawn complete count=1",
            "test-init: complete",
        ]);
        assert!(result.is_err(), "missing child outcome was accepted");
    }

    #[test]
    fn completes_on_the_complete_line() {
        let mut tracker = observe_all(&[
            "test-init: spawned /bin/a pid=2",
            "[INFO] test-init: spawned /bin/b pid=3",
            "test-init: spawn complete count=2",
            "test-init: outcome pid=3 signal=SIGSEGV",
            "test-init: outcome pid=2 exit=0",
        ])
        .unwrap();
        assert!(!tracker.complete());
        tracker.observe("test-init: complete").unwrap();
        assert!(tracker.complete());
        assert_eq!(tracker.pending[0].outcome, Some(Outcome::Exited(0)));
    }

    fn signaled_report() -> RunReport {
        RunReport {
            transcript: vec![],
            processes: vec![SpawnedProcess {
                path: "/bin/init".to_owned(),
                pid: 1,
                outcome: Outcome::Signaled("SIGSEGV".to_owned()),
            }],
            disk: PathBuf::new(),
            e2fsck: PathBuf::new(),
            debugfs: PathBuf::new(),
        }
    }

    const BLOCK_SIZE: usize = 1024;
    const GROUP_DESCRIPTOR_TABLE: usize = 2 * BLOCK_SIZE;

    fn mkfs(name: &str) -> PathBuf {
        let disk =
            PathBuf::from(std::env::var("TEST_TMPDIR").expect("set by bazel test")).join(name);
        let status = Command::new(env!("MUFFIN_MKE2FS"))
            .env("MKE2FS_CONFIG", env!("MUFFIN_MKE2FS_CONF"))
            .args(["-q", "-F", "-t", "ext2", "-b", &BLOCK_SIZE.to_string()])
            .arg(&disk)
            .arg("1M")
            .status()
            .expect("mke2fs should spawn");
        assert!(status.success(), "mke2fs failed: {status}");
        disk
    }

    fn report_on(disk: PathBuf) -> RunReport {
        RunReport {
            transcript: vec![],
            processes: vec![],
            disk,
            e2fsck: PathBuf::from(env!("MUFFIN_E2FSCK")),
            debugfs: PathBuf::from(env!("MUFFIN_DEBUGFS")),
        }
    }

    #[test]
    #[should_panic(expected = "File not found")]
    fn debugfs_cat_rejects_a_missing_file() {
        let _ = report_on(mkfs("empty.img")).debugfs_cat("/missing");
    }

    #[test]
    #[should_panic(expected = "found problems")]
    fn fsck_rejects_a_zeroed_block_bitmap() {
        let disk = mkfs("corrupt.img");
        let mut bytes = fs::read(&disk).expect("image should be readable");
        // A zeroed group descriptor sends e2fsck -n into an endless loop.
        let descriptor = &bytes[GROUP_DESCRIPTOR_TABLE..];
        let bg_block_bitmap =
            u32::from_le_bytes([descriptor[0], descriptor[1], descriptor[2], descriptor[3]]);
        let start = usize::try_from(bg_block_bitmap).expect("block number fits usize") * BLOCK_SIZE;
        bytes[start..start + BLOCK_SIZE].fill(0);
        fs::write(&disk, bytes).expect("image should be writable");
        report_on(disk).assert_fsck_clean();
    }

    #[test]
    #[should_panic(expected = "Signaled(\"SIGSEGV\")")]
    fn assert_exit_code_names_the_signal() {
        signaled_report().assert_exit_code(0, 0);
    }

    #[test]
    fn assert_signaled_accepts_the_signal() {
        signaled_report().assert_signaled(0, "SIGSEGV");
    }

    #[test]
    #[should_panic(expected = "Signaled(\"SIGSEGV\")")]
    fn assert_signaled_names_the_other_signal() {
        signaled_report().assert_signaled(0, "SIGABRT");
    }

    #[test]
    #[should_panic(expected = "None")]
    fn assert_exit_code_names_a_missing_process() {
        signaled_report().assert_exit_code(1, 0);
    }
}
