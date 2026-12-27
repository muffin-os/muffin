use egui::{Rect, StrokeKind, Ui, Vec2, pos2, vec2};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::icons::{self, Icon};
use muffin_ui::{probe, style, text};

use crate::page_widgets;

const CELL_WIDTH_POINTS: f32 = 152.0;

pub(super) fn show_text_styles(ui: &mut Ui) {
    let appearance = style::appearance(ui.ctx());
    for text_style in TextStyle::ALL {
        let name = text_style.name();
        let metrics = appearance.theme.text_metrics(text_style);
        let description = format!(
            "{name}, {} px / {} px, weight {}",
            metrics.size, metrics.line_height, metrics.weight as u16,
        );
        let caption = text::job(ui.ctx(), description, TextStyle::Caption, Role::TextMuted);
        ui.label(caption);
        let sample = text::job(ui.ctx(), "Muffin 14:32", text_style, Role::Text);
        let place = ui.label(sample).rect;
        probe::widget(ui.ctx(), name, place);
    }
}

pub(super) fn show_colors(ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        for role in Role::ALL {
            let swatch = show_label_after_free_square(ui, role.name());
            let appearance = style::appearance(ui.ctx());
            let radius = appearance.corner_radius();
            let painter = ui.painter();
            painter.rect_filled(swatch, radius, style::color(ui.ctx(), role));
            // A role can have the color of the page, so each swatch has an outline.
            let outline_width = appearance
                .scale()
                .round_line(appearance.length(Length::LineWidth));
            let outline = (outline_width, style::color(ui.ctx(), Role::BorderStrong));
            painter.rect_stroke(swatch, radius, outline, StrokeKind::Outside);
            probe::widget(ui.ctx(), &format!("color-{}", role.name()), swatch);
        }
    });
}

pub(super) fn show_icons(ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        for icon in Icon::ALL {
            let place = show_label_after_free_square(ui, icon.name());
            icons::paint(
                ui.painter(),
                place,
                icon,
                style::color(ui.ctx(), Role::Text),
            );
            probe::widget(ui.ctx(), &format!("icon-{}", icon.name()), place);
        }
    });
}

fn show_label_after_free_square(ui: &mut Ui, label: &str) -> Rect {
    let appearance = style::appearance(ui.ctx());
    let size = vec2(
        appearance.scale().round(CELL_WIDTH_POINTS),
        appearance.length(Length::SizeRow),
    );
    let (_, cell) = ui.allocate_space(size);
    let side = appearance.length(Length::SizeIcon);
    let gap = appearance.length(Length::Space8);
    let min = pos2(
        cell.left() + appearance.length(Length::Space4),
        cell.center().y - side / 2.0,
    );
    let square = appearance
        .scale()
        .round_rect(Rect::from_min_size(min, Vec2::splat(side)));
    let label_place = cell.with_min_x(square.right() + gap);
    page_widgets::paint_label(ui, label_place, label, TextStyle::Body, Role::Text);
    square
}
