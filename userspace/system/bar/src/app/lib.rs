//! The menu bar of `docs/design/components/menu-bar.md`.

use std::io;
use std::path::Path;

use egui::Context;
use muffin_settings::{Action, KeyboardLayout, Settings};
use muffin_ui::{format, style};

mod application_names;
mod bar;
mod paint;
mod status_item;
#[cfg(test)]
mod tests;
mod window_title;
mod workspace_cell;
mod zones;

pub use application_names::ApplicationNames;
pub use bar::{Bar, Request};

fn shortcut_text(ctx: &Context, action: Action) -> String {
    format::shortcut(style::appearance(ctx).settings.shortcuts.get(action))
}

/// The other settings keep the values of `file`, because a different program can change them.
/// If `file` is not readable or not valid, they get the values of `fallback`.
pub fn store_keyboard_layout(
    file: &Path,
    layout: KeyboardLayout,
    fallback: &Settings,
) -> io::Result<()> {
    let mut settings =
        Settings::load(file).map_or_else(|_| fallback.clone(), |loaded| loaded.settings);
    settings.keyboard_layout = layout;
    settings.store(file)
}
