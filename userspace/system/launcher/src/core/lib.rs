//! The search of the launcher. `docs/design/components/launcher.md` describes it.
//!
//! - [`search`] finds the results for the text of the user.
//! - [`applications`] and [`files`] read the items on the disk. [`recent`] keeps the items
//!   that the user opened, and [`calculation`] calculates.

pub mod applications;
mod calculation;
mod files;
pub mod launcher;
pub mod recent;
mod search;
mod view;
