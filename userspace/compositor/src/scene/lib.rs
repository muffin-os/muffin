//! This crate makes the picture that the compositor shows. [`stack`] holds the
//! surfaces in their fixed order. It has no device code, so it builds and tests
//! on the host.

pub mod stack;
