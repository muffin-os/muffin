//! Host-side support for the QEMU integration tests.
//!
//! Image assembly lives in `//bazel/rules:image.bzl`. Every test receives a
//! finished ISO and a finished ext2 disk through runfiles, so this crate only
//! boots them and reads the serial transcript back.

mod check;
pub mod harness;
pub mod probe_line;
pub mod qmp;
pub mod screen;
pub mod ui;
pub mod vnc;

pub use check::check_eq;
pub use harness::{HostEnv, KernelTest, Outcome, RunReport, SpawnedProcess};
