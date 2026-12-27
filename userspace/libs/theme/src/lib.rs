//! The palette of the design, the WCAG 2 contrast ratio, and the global scale. The
//! design is in `docs/design/`.

mod contrast;
mod named;
mod palette;
mod scale;

pub use custom::{RefusedTheme, ThemeError};
pub use palette::{Hue, Neutral, PaletteColor, Rgb, Step};
pub use scale::Scale;
