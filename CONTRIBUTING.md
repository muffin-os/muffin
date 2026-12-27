# Contributing to Muffin OS

Welcome to Muffin OS! This guide will help you get started with contributing to this hobby x86-64 operating system kernel written in Rust.

## Project Overview

**Muffin OS** is a bare-metal operating system kernel that boots using the Limine bootloader and runs on QEMU. The project is organized into kernel and userspace components.

- **Language:** Rust (Nightly)
- **Target:** x86_64-unknown-none
- **Bootloader:** Limine v12.5.2
- **Build System:** Bazel (bzlmod)

## Architecture

The project uses a modular Bazel build:

```
├── MODULE.bazel                 # External deps, Rust toolchain pin, crate specs
├── muffinos/                    # //muffinos runner, :iso, :disk, :disk_probe
│   ├── disk/                   # Files of the main disk, for example /etc/services
│   └── parts/                  # Programs of the main disk, one file for each owner
├── kernel/
│   ├── boot/                   # //kernel/boot, the bootable ELF + kernel lib
│   │   └── linker-x86_64.ld    # Custom linker script
│   └── <subsystem>/            # //kernel/abi, //kernel/pci, ... crate kernel_<name>
├── userspace/
│   ├── init/, services/        # The first process and the service manager
│   ├── compositor/             # Windows, workspaces, window frames, input
│   ├── system/                 # Clients of the session: bar, desktop, launcher, notifications, shortcut-sheet
│   ├── shell/                  # The terminal
│   ├── settings/, gallery/     # The other applications
│   ├── compositor-demo/, egui-demo/, egui-smoke/  # Programs for the tests
│   ├── utilities/              # evtest, false, poweroff, true
│   ├── assets/                 # Fonts
│   ├── minilib/                # Library for programs without std
│   └── libs/                   # compositor-protocol, egui_muffin, gfx, input, notify, settings, sys, theme, ui, wm
├── tests/                      # QEMU integration tests, test-kernel, test bins
│   ├── support/                # Test harness for QEMU, QMP, and VNC
│   ├── system/                 # Tests of the main disk: boot, session
│   └── ui/                     # Tests of the compositor, the toolkit, the system clients, and the applications on small disks
├── platforms/                  # The target platforms of the kernel and of userspace
├── bazel/                      # Crate graph, image rules, external BUILD files
├── support/                    # Rust standard library for muffin: patches, rust-libc, muffinos-rt
└── tools/
    ├── bazel_run/              # Library for tools that the user starts with `bazel run`
    ├── design_lint/            # Finds errors against the design rules in the source of applications
    ├── ksym/                   # Extracts the symbols of the kernel
    ├── miri/                   # Miri shim over a synthesized Cargo workspace
    └── screenshot/             # Takes screenshots of the main disk with a script
```

### Testability Philosophy

**The kernel crate itself cannot have standard Rust unit tests** because it uses a custom linker script for bare-metal targets. To maintain testability, we extract as much functionality as possible into separate crates (like `kernel_vfs`, `kernel_physical_memory`, etc.) which can be unit tested on the host system. When adding new kernel functionality, consider whether it can be implemented as a separate crate that can be tested independently.

## Prerequisites

Obviously, if you know better, do better. For example, there is no need to use bazelisk.
This is just to get someone started that maybe hasn't worked with bazel or other components yet.

### Required Tools

Install Bazel through [Bazelisk](https://github.com/bazelbuild/bazelisk) so the
version in `.bazelversion` is honored. Bazel downloads the Rust toolchain itself
from the pin in `MODULE.bazel`, so a `rustup` install is not needed to build or
test.

Bazel also builds `xorriso` and `mke2fs` from source, so neither has to be
installed: `//muffinos:iso` and every `ext2_image` target take them as declared
inputs from `@xorriso` and `@e2fsprogs`. Those source builds do need a C
compiler and `make` on the host, which `@limine//:limine` already required.
`qemu-system-x86` is needed to run the OS and to run the `//tests` integration
tests.

```bash
sudo apt update && sudo apt install -y bazelisk build-essential qemu-system-x86
```

`rustup` with the `miri` component is required only for the Miri targets, which
drive Cargo rather than Bazel.

### Optional Tools

- **GDB or LLDB:** For debugging with `--debug` flag

## Building

### Quick Build

To build the project:

```bash
# Build everything
bazel build //...

# Build optimized
bazel build -c opt //...
```

### Full System Build

To build the complete bootable ISO:

```bash
# Builds xorriso and e2fsprogs from source on the first run
bazel build -c opt //muffinos:iso //muffinos:disk
```

This creates:
- Kernel binary (`bazel build //kernel/boot`)
- Bootable ISO image (`bazel-bin/muffinos/muffinos.iso`)
- Disk image (`bazel-bin/muffinos/disk.img`)

The build process automatically:
1. Fetches the pinned Limine bootloader release and builds its `limine` tool
2. Fetches the pinned OVMF firmware for UEFI support
3. Compiles the kernel for bare-metal x86-64
4. Builds xorriso from source and creates a bootable ISO with it
5. Builds e2fsprogs from source and creates an ext2 filesystem image with mke2fs

### Updating External Crates

External Rust dependencies are declared as `crate.spec` tags in `MODULE.bazel`.
They go into one of two crate sets:

- `@kernel_crates` is for the kernel and for the `no_std` libraries that the
  kernel and userspace share (for example `//kernel/abi`). It is also for host
  code that links a kernel library (for example `//tools/ksym`).
- `@user_crates` is for all of userspace and for all other host code (for
  example `//muffinos` and the tests).

Cargo gives each crate in a set all the features that any user in the set asks
for. A crate annotation cannot remove a feature. The kernel and userspace
build for the same triple (the comment on the platform in
`platforms/BUILD.bazel` tells why). If both sides use one set, userspace `std`
features reach the `no_std` kernel. Give each spec and each annotation
`repositories = ["kernel_crates"]` or `repositories = ["user_crates"]`. A tag
without `repositories` goes into both sets. If both sides need a crate, write
one spec in each set. Do not send the types of a crate from one set into code
that uses the other set.

If a crate needs a patch, patch it in the set of its users. Do not make a new
set for it:

- Use `crate.annotation` with `deps`, or `crate.annotation_select`, to add a
  dependency edge that a missing `cfg` removes. For examples, see `memmap2` and
  `parking_lot_core` in `MODULE.bazel`.
- Use `crate.annotation` with `patches` for a small source change.
- Use `override_target_lib` for a large port in this repository. For an example, see
  `rust_libc` (`support/rust-libc`).

After you edit the specs, repin the lock files:

```bash
CARGO_BAZEL_REPIN=1 bazel mod deps
```

Commit the resulting `bazel/kernel.Cargo.Bazel.lock`,
`bazel/kernel-cargo-bazel-lock.json`, `bazel/user.Cargo.Bazel.lock` and
`bazel/user-cargo-bazel-lock.json`. To repin one set only, add
`CARGO_BAZEL_REPIN_ONLY=kernel_crates` or `CARGO_BAZEL_REPIN_ONLY=user_crates`.

### IDE Support

```bash
bazel run //:project
```

This writes a gitignored `rust-project.json` that rust-analyzer picks up.

## Testing

### Running Tests

```bash
# Host unit tests, doc tests, and the QEMU integration tests
bazel test //...

# Test one package, no need to know its target names
bazel test //kernel/vfs/...
```

The integration tests under `//tests` boot the real kernel under QEMU against
Bazel-built images. Many crates may have no tests yet (0 tests is normal).

**Note:** The kernel binary itself cannot be tested with standard unit tests.

### Miri Tests (Undefined Behavior Detection)

Miri is used to detect undefined behavior in unsafe code. These targets are
tagged `manual`, so `bazel test //...` skips them and they must be named
explicitly. Each one synthesizes a throwaway Cargo workspace and runs
`cargo miri test` against it, so it needs `rustup` with the `miri` component.

```bash
bazel test --config=miri //tools/miri:kernel_abi
bazel test --config=miri //tools/miri:kernel_vfs
```

## Development Workflow

### Code Quality Standards

The project uses rustfmt with custom configuration (`rustfmt.toml`) and enforces all clippy warnings as errors in CI.

### Before Submitting a PR

Run these commands in order to validate your changes:

```bash
# 1. Format check (fastest)
bazel build --config=rustfmt //...

# 2. Apply formatting if the check failed
bazel run @rules_rust//tools/rustfmt

# 3. Lint check
bazel build --config=clippy //...

# 4. Build and test
bazel test //...

# 5. (Optional) Miri tests if you changed kernel crates
bazel test --config=miri //tools/miri:vfs

# 6. (Optional) Optimized build
bazel test -c opt //...
```

### CI Pipeline

GitHub Actions runs on every push with these jobs:

1. **Lint:** Runs the rustfmt and clippy aspects with `-D clippy::all`
2. **Test:** Runs `bazel test //...` in both `-c dbg` and `-c opt`
3. **Miri:** Tests each kernel crate with Miri for undefined behavior
4. **Build:** Creates the bootable ISO and uploads artifacts

The CI also runs twice daily on a schedule.

## Running the OS

To build and run Muffin OS in QEMU:

```bash
# Run with default settings
bazel run //muffinos

# Run without GUI
bazel run //muffinos -- --headless

# Run with GDB debugging (connects on localhost:1234)
bazel run //muffinos -- --debug

# Customize CPU cores and memory
bazel run //muffinos -- --smp 4 --mem 512M

# Build the images without booting
bazel run //muffinos -- --no-run

# Boot the ISO and the main disk without a window, save a screenshot, and exit
bazel test //tests/system:boot
```

`bazel run` boots QEMU in the foreground and does not exit on its own, since the
kernel idles once boot completes. Stop it with Ctrl-C. It is a manual smoke test,
not an automated one. Automated coverage lives in `//tests`.

`bazel test //tests/system:boot` boots the same ISO and the same disk image, and
it stops QEMU on its own. It saves the screen as
`bazel-testlogs/tests/system/boot/test.outputs/boot.png`.

## Project Guidelines

### Code Style

- Follow Rust naming conventions and idioms
- Keep functions focused and modular
- Document public APIs with doc comments
- Use descriptive variable names
- Prefer safe Rust; justify all `unsafe` blocks with safety comments

### Commit Messages

- Use clear, descriptive commit messages
- Start with a verb in present tense (e.g., "Add", "Fix", "Update")
- Reference issue numbers when applicable

### Pull Requests

- Keep PRs focused on a single feature or fix
- Update documentation for user-facing changes
- Ensure all CI checks pass
- Add tests when adding testable functionality to crates

## License

Muffin OS is dual-licensed under Apache-2.0 OR MIT. All contributions must be compatible with this licensing.

## Getting Help

- Check existing issues for similar problems
- Review the CI logs for detailed error messages
- Ask questions in issue discussions

## Additional Notes

### Known Limitations

- The kernel binary uses a custom linker script and cannot run standard Rust tests

### Performance Tips

- Bazel caches actions across builds, so iteration after the first build is fast
- The first build downloads the Rust toolchain, Limine, OVMF, and every crate

---

Thank you for contributing to Muffin OS! 🧁
