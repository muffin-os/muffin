//! The rules of window management. The crate has no device code, so host tests
//! can prove each rule.
//!
//! [`layout`] puts the windows of one workspace side by side. [`workspace`]
//! holds the workspaces and gives the focus to one window.

pub mod layout;
pub mod workspace;
