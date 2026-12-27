//! The serial lines go to stderr. Thus stdout has only one line
//! `screenshot: <path>` for each screenshot, and a script can read the paths.

mod script;

use std::num::{NonZeroU32, ParseIntError};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;
use std::time::Duration;
use std::{env, fmt, fs};

use clap::Parser;
use script::Step;
use test_support::HostEnv;
use test_support::ui::{DEFAULT_SCREEN_SIZE, UiRun};

const PARENT_OF_DEFAULT_OUT_DIR: &str = "/tmp/muffin-screens";

#[derive(Parser)]
#[command(about = "Take screenshots of the main disk in a headless QEMU", after_help = script::HELP)]
struct Args {
    #[arg(long, help = "The file with the steps")]
    script: PathBuf,
    #[arg(
        long,
        help = format!("The directory for the screenshots [default: {PARENT_OF_DEFAULT_OUT_DIR}/<name of the workspace directory>]")
    )]
    out_dir: Option<PathBuf>,
    #[arg(
        long,
        value_name = "SECONDS",
        value_parser = parse_seconds,
        help = "The time limit for the boot and all steps",
        default_value = "120"
    )]
    time_limit: Duration,
    #[arg(
        long = "size",
        value_name = "SIZE",
        help = "The size of the screen in pixels",
        default_value_t = ScreenSize::DEFAULT
    )]
    screen_size: ScreenSize,
}

fn parse_seconds(text: &str) -> Result<Duration, ParseIntError> {
    text.parse().map(Duration::from_secs)
}

#[derive(Debug, Clone, Copy)]
struct ScreenSize {
    width_px: NonZeroU32,
    height_px: NonZeroU32,
}

impl ScreenSize {
    const DEFAULT: Self = Self {
        width_px: NonZeroU32::new(DEFAULT_SCREEN_SIZE.0).unwrap(),
        height_px: NonZeroU32::new(DEFAULT_SCREEN_SIZE.1).unwrap(),
    };
}

impl fmt::Display for ScreenSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width_px, self.height_px)
    }
}

impl FromStr for ScreenSize {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        text.split_once('x')
            .and_then(|(width, height)| {
                Some(Self {
                    width_px: width.parse().ok()?,
                    height_px: height.parse().ok()?,
                })
            })
            .ok_or_else(|| "write the size as <width>x<height>".to_owned())
    }
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("screenshot: FAIL {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), String> {
    let steps = read_script(&bazel_run::resolve_user_path(&args.script))?;
    let out_dir = match args.out_dir {
        Some(dir) => bazel_run::resolve_user_path(&dir),
        None => default_out_dir()?,
    };
    fs::create_dir_all(&out_dir).map_err(|e| format!("create {}: {e}", out_dir.display()))?;

    let scratch = ScratchDir::new()?;
    let env = HostEnv {
        iso: env!("BOOTABLE_ISO").into(),
        disk: env!("DISK_IMAGE").into(),
        ovmf_code: env!("OVMF_X86_64_CODE").into(),
        ovmf_vars: env!("OVMF_X86_64_VARS").into(),
        work_dir: scratch.path.clone(),
        e2fsck: env!("MUFFIN_E2FSCK").into(),
        debugfs: env!("MUFFIN_DEBUGFS").into(),
    };
    UiRun::new("screenshot", env)
        .screen_size(
            args.screen_size.width_px.get(),
            args.screen_size.height_px.get(),
        )
        .time_limit(args.time_limit)
        .screenshot_dir(out_dir)
        .run(|ui| steps.iter().try_for_each(|step| step.run(ui)))
}

fn read_script(path: &Path) -> Result<Vec<Step>, String> {
    let script = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    script::parse(&script).map_err(|e| format!("{}: {e}", path.display()))
}

fn default_out_dir() -> Result<PathBuf, String> {
    let workspace = env::var_os("BUILD_WORKSPACE_DIRECTORY")
        .ok_or("without `bazel run`, the tool needs --out-dir")?;
    let name = Path::new(&workspace)
        .file_name()
        .ok_or("the workspace directory has no name")?;
    Ok(Path::new(PARENT_OF_DEFAULT_OUT_DIR).join(name))
}

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new() -> Result<Self, String> {
        let path = env::temp_dir().join(format!("muffin-screenshot-{}", std::process::id()));
        fs::create_dir_all(&path).map_err(|e| format!("create {}: {e}", path.display()))?;
        Ok(Self { path })
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        // The directory has a copy of the main disk. Without the removal, each run
        // leaves one more copy in the temporary directory.
        if let Err(e) = fs::remove_dir_all(&self.path) {
            eprintln!("screenshot: remove {}: {e}", self.path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_time_limit_in_seconds_when_parsed_then_its_duration() {
        let args = Args::try_parse_from(["screenshot", "--script", "s", "--time-limit", "30"]);

        assert_eq!(args.unwrap().time_limit, Duration::from_secs(30));
    }

    #[test]
    fn given_size_without_positive_width_and_height_when_parsed_then_error() {
        for size in ["1280", "x800", "1280x", "0x800", "1280x0"] {
            assert!(size.parse::<ScreenSize>().is_err(), "{size}");
        }
    }
}
