//! The text styles of `docs/design/typography.md`.

use std::collections::BTreeMap;

use egui::FontId;
use muffin_theme::{TextStyle, Theme, Typeface};

use crate::fonts;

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
    let metrics = theme.text_metrics(style);
    fonts::font_id(typeface_of(style), metrics.weight, f32::from(metrics.size))
}

const fn typeface_of(style: TextStyle) -> Typeface {
    match style {
        TextStyle::Code => Typeface::Code,
        _ => Typeface::Ui,
    };
    fonts::font_id(typeface, metrics.weight, f32::from(metrics.size))
}
