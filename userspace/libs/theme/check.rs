//! The program prints `valid` and exits with status 0, or prints one line for
//! each violation and exits with status 1. If it cannot examine a theme, it
//! prints the reason on the standard error output and exits with status 2.

use std::process::ExitCode;
use std::{env, fs};

use muffin_theme::{Theme, ThemeError};

const NO_THEME_EXAMINED: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [path] = args.as_slice() else {
        eprintln!("usage: check <theme.yaml>");
        return ExitCode::from(NO_THEME_EXAMINED);
    };
    let yaml = match fs::read_to_string(path) {
        Ok(yaml) => yaml,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            return ExitCode::from(NO_THEME_EXAMINED);
        }
    };
    match Theme::from_yaml(&yaml) {
        Ok(_) => {
            println!("valid");
            ExitCode::SUCCESS
        }
        Err(refused @ ThemeError::Refused(_)) => {
            println!("{refused}");
            ExitCode::FAILURE
        }
        Err(ThemeError::Malformed(reason)) => {
            eprintln!("{}: {reason}", path.display());
            ExitCode::from(NO_THEME_EXAMINED)
        }
    }
}
