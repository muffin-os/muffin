//! The colors and the lengths of `muffin_theme` on a captured screen.
//!
//! A test writes the expected roles itself. If it took them from `muffin_ui`, a wrong role in the
//! toolkit would also be the expected role, and the test would pass.

mod look;
mod screen;

pub use look::{Look, rgb};
pub use screen::{Screen, check_shot};

pub const ROW_COUNT_PER_WHEEL_STEP: u32 = 3;

/// A letter or a curve covers some pixels only in part, so their color is between two colors of
/// the theme.
pub const ANTIALIASED_TOLERANCE: u8 = 24;

/// No pixel of a diagonal line has the full color, for example in the key `/` or in the icon of a
/// close button.
pub const DIAGONAL_LINE_TOLERANCE: u8 = 100;

/// A probe line gives the place of a text with the empty columns at the two sides of its letters.
pub const MAX_SIDE_BEARING: u32 = 3;

pub fn check_side_bearing(side: &str, bearing: i32) -> Result<(), String> {
    if (0..=MAX_SIDE_BEARING as i32).contains(&bearing) {
        Ok(())
    } else {
        Err(format!("the {side} side bearing is {bearing} px"))
    }
}
