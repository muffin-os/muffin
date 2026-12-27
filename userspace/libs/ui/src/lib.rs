//! The toolkit of muffin. It makes egui look as `docs/design/` specifies.
//!
//! - [`theme_source`] loads the settings of the user and the theme.
//! - [`style`] applies them to an egui context and gives the color and the
//!   length of each token.
//! - [`text`] has the text styles, and [`fonts`] has their typefaces.
//! - [`scale`] rounds the sizes of the design to full pixels of the display.
//! - [`pattern`] paints the desktop.

pub mod app;
pub mod audit;
pub mod controls;
pub mod dashed;
pub mod focus_ring;
pub mod fonts;
pub mod format;
pub mod icons;
pub mod keys;
pub mod menu_structure;
pub mod overlay;
pub mod pattern;
pub mod runtime;
pub mod scale;
pub mod states;
pub mod style;
pub mod text;
pub mod theme_source;
pub mod tooltip;
pub mod writing;
