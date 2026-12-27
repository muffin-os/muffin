use std::fmt;

use crate::screen::{Rect, Rgb};

pub const BACKGROUND_MARKER: &str = "compositor: background ";

/// The line `<program>: widget <name> x=<n> y=<n> w=<n> h=<n>`. A program prints it when one of
/// its parts appears or moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WidgetLine<'a> {
    pub program: &'a str,
    pub name: &'a str,
    pub place: Rect,
}

impl<'a> WidgetLine<'a> {
    #[must_use]
    pub fn parse(line: &'a str) -> Option<Self> {
        let (before, after) = line.split_once(": widget ")?;
        let (name, place) = after.split_once(' ')?;
        Some(Self {
            program: before.split_whitespace().next_back()?,
            name,
            place: Rect::from_probe_text(place)?,
        })
    }

    /// The widget has the name of its program, as a program prints it for its full surface.
    #[must_use]
    pub const fn of_surface(program: &'a str, place: Rect) -> Self {
        Self {
            program,
            name: program,
            place,
        }
    }
}

impl fmt::Display for WidgetLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            program,
            name,
            place,
        } = self;
        write!(f, "{program}: widget {name} {place}")
    }
}

pub fn first_text_after<'a>(transcript: &'a [String], marker: &str) -> Result<&'a str, String> {
    transcript
        .iter()
        .find_map(|line| line.split_once(marker))
        .map(|(_, text)| text.trim())
        .ok_or_else(|| format!("no line with {marker:?}"))
}

/// Reads the color from the text `0xAARRGGBB` after `marker`.
pub fn first_color_after(transcript: &[String], marker: &str) -> Result<Rgb, String> {
    let text = first_text_after(transcript, marker)?;
    let argb = text
        .strip_prefix("0x")
        .and_then(|digits| u32::from_str_radix(digits, 16).ok())
        .ok_or_else(|| format!("{text:?} after {marker:?} is not a color"))?;
    let [_alpha, red, green, blue] = argb.to_be_bytes();
    Ok([red, green, blue])
}

/// Reads the place from the first line `<program>: window <width>x<height> at (<x>,<y>)`.
pub fn first_window_place(transcript: &[String], program: &str) -> Result<Rect, String> {
    let marker = format!("{program}: window ");
    transcript
        .iter()
        .find_map(|line| parse_window_place(line.split_once(&marker)?.1))
        .ok_or_else(|| format!("no line with {marker:?} and a place"))
}

fn parse_window_place(text: &str) -> Option<Rect> {
    let (size, position) = text.trim().split_once(" at ")?;
    let (width, height) = size.split_once('x')?;
    let (x, y) = position
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split_once(',')?;
    Some(Rect {
        x: x.parse().ok()?,
        y: y.parse().ok()?,
        width: width.parse().ok()?,
        height: height.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: WidgetLine = WidgetLine {
        program: "menu",
        name: "row-1",
        place: Rect {
            x: -4,
            y: 0,
            width: 120,
            height: 28,
        },
    };

    #[test]
    fn a_widget_line_can_have_a_log_prefix_and_a_negative_position() {
        let line = "[INFO] menu: widget row-1 x=-4 y=0 w=120 h=28";
        assert_eq!(WidgetLine::parse(line), Some(ROW));
    }

    #[test]
    fn a_printed_widget_line_has_the_form_that_the_parser_reads() {
        assert_eq!(WidgetLine::parse(&ROW.to_string()), Some(ROW));
    }

    #[test]
    fn the_place_and_the_color_of_a_window_come_from_the_first_line_that_has_them() {
        let transcript = [
            "compositor: window \"shell\" app=shell",
            "shell: window 784x584 at (8,8)",
            "compositor: blit 784x584 first=0xfff8fafc",
            "shell: window 600x584 at (8,8)",
        ]
        .map(str::to_owned);
        assert_eq!(
            first_window_place(&transcript, "shell"),
            Ok(Rect {
                x: 8,
                y: 8,
                width: 784,
                height: 584,
            })
        );
        assert_eq!(
            first_color_after(&transcript, "compositor: blit 784x584 first="),
            Ok([0xf8, 0xfa, 0xfc])
        );
        assert!(first_color_after(&transcript, "shell: window ").is_err());
    }

    #[test]
    fn a_damaged_widget_line_is_refused() {
        for line in [
            "egui-demo: widget button x=1 y=2 w=3",
            "egui-demo: widget button x=1 y=2 w=3 h=\u{fffd}",
            "egui-demo: widget button y=2 x=1 w=3 h=4",
            "egui-demo: ready",
        ] {
            assert_eq!(WidgetLine::parse(line), None, "{line}");
        }
    }
}
