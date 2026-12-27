//! This crate connects the window management of `muffin_wm` to the configuration of the
//! system. [`Config`] holds the settings and the theme.
//!
//! The crate has no device code, so it builds and tests on the host.

mod config;

pub use config::Config;
