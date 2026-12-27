//! The parts that the demo shows and that the test examines.

use muffin_theme::{Length, Role};

pub const SURFACES: [Role; 5] = [
    Role::Surface,
    Role::SurfaceRaised,
    Role::SurfaceSunken,
    Role::Desktop,
    Role::DesktopPattern,
];

pub const SPACES: [Length; 8] = [
    Length::Space2,
    Length::Space4,
    Length::Space8,
    Length::Space12,
    Length::Space16,
    Length::Space24,
    Length::Space32,
    Length::Space48,
];

pub const EQUAL_WIDTH_NUMBERS: [&str; 2] = ["11:11", "20:48"];
