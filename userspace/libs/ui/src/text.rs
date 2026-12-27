//! The text styles of `docs/design/typography.md`.

use std::collections::BTreeMap;

use egui::{FontFamily, FontId};
use muffin_theme::{TextStyle, Theme};

/// The fonts for the egui widgets.
pub(crate) fn egui_text_styles(theme: &Theme) -> BTreeMap<egui::TextStyle, FontId> {
    [
        (egui::TextStyle::Small, TextStyle::Caption),
        (egui::TextStyle::Body, TextStyle::Body),
        (egui::TextStyle::Button, TextStyle::Body),
        (egui::TextStyle::Heading, TextStyle::Heading),
        (egui::TextStyle::Monospace, TextStyle::Code),
    ]
    .map(|(egui_style, style)| (egui_style, font_id(theme, style)))
    .into()
}

fn font_id(theme: &Theme, style: TextStyle) -> FontId {
    // The design does not round text sizes. egui multiplies the size by the
    // scale and also does not round it.
    let family = match style {
        TextStyle::Code => FontFamily::Monospace,
        _ => FontFamily::Proportional,
    };
    FontId::new(f32::from(theme.text_metrics(style).size), family)
}
