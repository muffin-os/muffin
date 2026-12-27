use std::error::Error;
use std::fmt;

use muffin_settings::{SettingKey, UnknownSettingKey};

#[derive(Debug, PartialEq, Eq)]
pub enum ArgumentError {
    UnknownOption(String),
    MissingKey,
    UnknownKey(String),
}

impl fmt::Display for ArgumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption(option) => {
                write!(f, "{option} is not an argument of this program")
            }
            Self::MissingKey => f.write_str("--setting needs a key"),
            Self::UnknownKey(key) => write!(f, "{key}: {UnknownSettingKey}"),
        }
    }
}

impl Error for ArgumentError {}

/// The first of the `arguments` is the one after the name of the program.
pub fn requested_setting(
    mut arguments: impl Iterator<Item = String>,
) -> Result<Option<SettingKey>, ArgumentError> {
    let Some(option) = arguments.next() else {
        return Ok(None);
    };
    if option != "--setting" {
        return Err(ArgumentError::UnknownOption(option));
    }
    let key = arguments.next().ok_or(ArgumentError::MissingKey)?;
    match key.parse() {
        Ok(setting) => Ok(Some(setting)),
        Err(UnknownSettingKey) => Err(ArgumentError::UnknownKey(key)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_arguments_when_read_then_setting_or_reason() {
        let read =
            |arguments: &[&str]| requested_setting(arguments.iter().map(ToString::to_string));

        assert_eq!(read(&[]), Ok(None));
        assert_eq!(
            read(&["--setting", "window.layout"]),
            Ok(Some(SettingKey::TilingLayout))
        );
        for (arguments, reason) in [
            (
                &["--other", "scale"][..],
                "--other is not an argument of this program",
            ),
            (&["--setting"], "--setting needs a key"),
            (&["--setting", "volume"], "volume: "),
        ] {
            let error = read(arguments).unwrap_err().to_string();
            assert!(error.starts_with(reason), "{arguments:?}: {error}");
        }
    }
}
