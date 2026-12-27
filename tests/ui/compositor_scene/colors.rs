//! These are the colors of the windows in the tests of this package.

use muffin_theme::{Base, Focus, Rgb, Role, Theme};

pub fn lower() -> Rgb {
    color(Role::Accent)
}

pub fn upper() -> Rgb {
    color(Role::InfoFill)
}

fn color(role: Role) -> Rgb {
    Theme::built_in(Base::Light).color(role, Focus::Focused)
}

/// Returns an opaque texture pixel in the form `0xAARRGGBB`.
pub fn argb(Rgb { red, green, blue }: Rgb) -> u32 {
    u32::from_be_bytes([u8::MAX, red, green, blue])
}
