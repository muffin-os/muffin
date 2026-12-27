use std::str::FromStr;
use std::time::Duration;

use test_support::ui::{MouseButton, UiSession};

pub const HELP: &str = "\
A script has one step in each line:
  wait <text>             Wait for a serial line that contains the text. The
                          search starts after the line of the last wait.
  sleep <ms>              Wait for a time in milliseconds.
  key <qcode>[+<qcode>]   Press the keys together, for example meta_l+spc.
  type <text>             Type the text on the US keyboard layout.
  move <x> <y>            Move the pointer to a pixel of the screen.
  click <button>          Click left, middle, or right.
  wheel <notches>         Turn the wheel down. A negative number turns it up.
  shot <name>             Save the screen as <name>.png.";

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wait { marker: String },
    Sleep(Duration),
    Key(Chord),
    Type { text: String },
    Move { x_px: i32, y_px: i32 },
    Click(MouseButton),
    Wheel { notches_down: i32 },
    Shot(ShotName),
}

impl Step {
    fn parse(line: &str) -> Result<Self, String> {
        let (command, argument) = line
            .split_once(' ')
            .ok_or("a step needs a command, a space, and an argument")?;
        if argument.trim().is_empty() {
            return Err(format!("the step {command:?} needs an argument"));
        }
        Ok(match command {
            "wait" => Self::Wait {
                marker: argument.to_owned(),
            },
            "sleep" => Self::Sleep(Duration::from_millis(parse_number(argument)?)),
            "key" => Self::Key(argument.trim().parse()?),
            "type" => Self::Type {
                text: argument.to_owned(),
            },
            "move" => {
                let (x, y) = argument
                    .trim()
                    .split_once(' ')
                    .ok_or("the step \"move\" needs two numbers")?;
                Self::Move {
                    x_px: parse_number(x)?,
                    y_px: parse_number(y)?,
                }
            }
            "click" => Self::Click(argument.trim().parse()?),
            "wheel" => Self::Wheel {
                notches_down: parse_number(argument)?,
            },
            "shot" => Self::Shot(argument.trim().parse()?),
            _ => return Err(format!("unknown step {command:?}")),
        })
    }

    pub fn run(&self, ui: &mut UiSession) -> Result<(), String> {
        match self {
            Self::Wait { marker } => ui.wait_for(marker),
            Self::Sleep(duration) => ui.sleep(*duration),
            Self::Key(chord) => ui.chord(&chord.qcodes()),
            Self::Type { text } => ui.type_text(text),
            Self::Move { x_px, y_px } => ui.move_to((*x_px, *y_px)),
            Self::Click(button) => ui.click(*button),
            Self::Wheel { notches_down } if *notches_down < 0 => {
                ui.wheel_up(notches_down.unsigned_abs())
            }
            Self::Wheel { notches_down } => ui.wheel_down(notches_down.unsigned_abs()),
            Self::Shot(ShotName(name)) => {
                ui.shot(name)?;
                println!("screenshot: {}", ui.shot_path(name).display());
                Ok(())
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Chord(Vec<String>);

impl Chord {
    fn qcodes(&self) -> Vec<&str> {
        self.0.iter().map(String::as_str).collect()
    }
}

impl FromStr for Chord {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let is_qcode = |key: &str| {
            !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        };
        text.split('+')
            .map(|key| {
                is_qcode(key)
                    .then(|| key.to_owned())
                    .ok_or_else(|| format!("{key:?} is not a QEMU key code"))
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ShotName(String);

impl FromStr for ShotName {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        // A name with a slash can put the file outside the output directory.
        if name.is_empty() || name.contains('/') {
            return Err(format!("{name:?} is not a file name"));
        }
        Ok(Self(name.to_owned()))
    }
}

pub fn parse(script: &str) -> Result<Vec<Step>, String> {
    script
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| Step::parse(line).map_err(|e| format!("line {}: {e}", index + 1)))
        .collect()
}

fn parse_number<T: FromStr>(text: &str) -> Result<T, String> {
    let text = text.trim();
    text.parse()
        .map_err(|_| format!("{text:?} is not a valid number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_has_one_step_in_each_line() {
        let script = "wait compositor: listening\nsleep 3000\nkey meta_l+spc\n\n\
                      type echo a  b\nmove 100 20\nclick left\nwheel -2\nshot check\n";
        assert_eq!(
            parse(script),
            Ok(vec![
                Step::Wait {
                    marker: "compositor: listening".to_owned()
                },
                Step::Sleep(Duration::from_secs(3)),
                Step::Key(Chord(vec!["meta_l".to_owned(), "spc".to_owned()])),
                Step::Type {
                    text: "echo a  b".to_owned()
                },
                Step::Move {
                    x_px: 100,
                    y_px: 20
                },
                Step::Click(MouseButton::Left),
                Step::Wheel { notches_down: -2 },
                Step::Shot(ShotName("check".to_owned())),
            ])
        );
    }

    #[test]
    fn a_bad_step_gives_its_line_number() {
        for step in [
            "jump 3",
            "wait",
            "wait ",
            "sleep soon",
            "key a+",
            "key \"",
            "move 5",
            "click side",
            "shot ../escape",
        ] {
            let error = parse(&format!("sleep 1\n\n{step}\n")).unwrap_err();
            assert!(error.starts_with("line 3: "), "{step:?} gives {error:?}");
        }
    }

    #[test]
    fn an_empty_text_is_no_screenshot_name() {
        assert!("".parse::<ShotName>().is_err());
    }
}
