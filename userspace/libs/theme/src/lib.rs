//! The palette of the design and the WCAG 2 contrast ratio. The design is in
//! `docs/design/palette.md`.

mod contrast;
mod named;
mod palette;

pub use custom::{RefusedTheme, ThemeError};
pub use palette::{Hue, Neutral, PaletteColor, Rgb, Step};
