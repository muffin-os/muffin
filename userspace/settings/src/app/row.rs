use std::fmt::Debug;
use std::hash::Hash;

use egui::{Align, Id, Layout, Rect, Ui, UiBuilder, Vec2, pos2, vec2};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{self, Record};
use muffin_ui::icons::{self, Icon};
use muffin_ui::style::Appearance;
use muffin_ui::writing::TextKind;
use muffin_ui::{style, text};

// A toggle needs 53 px if its label shows only `…`.
const MIN_LABEL_WIDTH: u16 = 56;

#[derive(Debug, Clone, Copy)]
pub struct ControlWidths<const N: usize> {
    pub preferred: [u16; N],
    pub min_first_width: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelPlace {
    Beside,
    Above,
}

impl LabelPlace {
    pub fn for_group<const N: usize>(
        ui: &Ui,
        mut label_widths: impl Iterator<Item = f32>,
        control_widths: [u16; N],
    ) -> Self {
        let appearance = style::appearance(ui.ctx());
        let line = LineMetrics::of(&appearance);
        let widths = control_widths.map(|width| appearance.scale().round(width));
        let space = ui.available_width() - line.controls_width(&widths) - line.gap;
        // The labels of a group are at the same side, so one long label moves all of them.
        if label_widths.any(|width| width > space) {
            Self::Above
        } else {
            Self::Beside
        }
    }
}

pub fn label_width(ui: &Ui, label: &str) -> f32 {
    let job = text::job(ui.ctx(), label, TextStyle::Body, Role::Text);
    ui.fonts_mut(|fonts| fonts.layout_job(job)).size().x
}

struct LineMetrics {
    height: f32,
    gap: f32,
    min_label_width: f32,
}

impl LineMetrics {
    fn of(appearance: &Appearance) -> Self {
        Self {
            height: appearance.length(Length::SizeRow),
            gap: appearance.length(Length::Space8),
            min_label_width: appearance.scale().round(MIN_LABEL_WIDTH),
        }
    }

    fn controls_width(&self, widths: &[f32]) -> f32 {
        let gap_count = widths.len().saturating_sub(1);
        widths.iter().sum::<f32>() + self.gap * gap_count as f32
    }

    fn controls_from<const N: usize>(&self, left: f32, top: f32, widths: [f32; N]) -> [Rect; N] {
        let mut left = left;
        widths.map(|width| {
            let place = Rect::from_min_size(pos2(left, top), vec2(width, self.height));
            left = place.right() + self.gap;
            place
        })
    }
}

pub struct RowLayout<const N: usize> {
    pub rect: Rect,
    pub label: Rect,
    pub controls: [Rect; N],
}

impl<const N: usize> RowLayout<N> {
    pub fn allocate(ui: &mut Ui, controls: ControlWidths<N>, label_place: LabelPlace) -> Self {
        let appearance = style::appearance(ui.ctx());
        let line = LineMetrics::of(&appearance);
        let mut widths = controls
            .preferred
            .map(|width| appearance.scale().round(width));
        let min_first_width = appearance.scale().round(controls.min_first_width);
        let excess = line.controls_width(&widths) - ui.available_width();
        if let Some(first) = widths.first_mut() {
            let fitted_width = *first - excess;
            match label_place {
                LabelPlace::Beside => {
                    if excess > 0.0 {
                        *first = fitted_width.max(min_first_width);
                    }
                }
                LabelPlace::Above if fitted_width < min_first_width => {
                    return Self::with_one_control_per_line(ui, &line, widths);
                }
                // The first control takes the space that the other controls leave, so the last
                // controls of all rows are in one column.
                LabelPlace::Above => *first = fitted_width,
            }
        }
        match label_place {
            LabelPlace::Beside => Self::with_label_beside(ui, &line, widths),
            LabelPlace::Above => Self::with_label_above(ui, &line, widths),
        }
    }

    fn with_label_beside(ui: &mut Ui, line: &LineMetrics, widths: [f32; N]) -> Self {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), line.height));
        let first_left = rect.left() + line.min_label_width + line.gap;
        let left = (rect.right() - line.controls_width(&widths)).max(first_left);
        Self {
            rect,
            label: rect.with_max_x(left - line.gap),
            controls: line.controls_from(left, rect.top(), widths),
        }
    }

    fn with_label_above(ui: &mut Ui, line: &LineMetrics, widths: [f32; N]) -> Self {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 2.0 * line.height));
        let controls_top = rect.top() + line.height;
        Self {
            rect,
            label: rect.with_max_y(controls_top),
            controls: line.controls_from(rect.left(), controls_top, widths),
        }
    }

    fn with_one_control_per_line(ui: &mut Ui, line: &LineMetrics, widths: [f32; N]) -> Self {
        let space = ui.available_width();
        let height = line.height + N as f32 * (line.height + line.gap) - line.gap;
        let (_, rect) = ui.allocate_space(vec2(space, height));
        let controls_top = rect.top() + line.height;
        let mut top = controls_top;
        let controls = widths.map(|width| {
            let size = vec2(width.min(space), line.height);
            let place = Rect::from_min_size(pos2(rect.left(), top), size);
            top = place.bottom() + line.gap;
            place
        });
        Self {
            rect,
            label: rect.with_max_y(controls_top),
            controls,
        }
    }

    pub fn show_label(&self, ui: &Ui, label: &str, style: TextStyle) {
        let galley = text::cut_end(ui.ctx(), label, style, Role::Text, self.label.width());
        let top = self.label.center().y - galley.size().y / 2.0;
        let color = style::color(ui.ctx(), Role::Text);
        ui.painter()
            .galley(pos2(self.label.left(), top), galley, color);
    }
}

pub fn show_in<R>(
    ui: &mut Ui,
    id: impl Hash + Debug,
    place: Rect,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    // egui usually derives the id of a control from the controls before it. The control
    // would then lose the focus when a row or a message appears before it.
    let builder = UiBuilder::new()
        .scope_id(Id::unique(id))
        .max_rect(place)
        .layout(Layout::left_to_right(Align::Center));
    contents(&mut ui.new_child(builder))
}

pub fn show_group_title(ui: &mut Ui, title: &str) {
    ui.add_space(style::appearance(ui.ctx()).length(Length::Space8));
    ui.label(text::job(ui.ctx(), title, TextStyle::Title, Role::Text));
}

pub fn show_error(ui: &mut Ui, sentences: &str) -> Rect {
    let ctx = ui.ctx().clone();
    audit::record(&ctx, || Record::Label {
        kind: TextKind::Message,
        text: sentences.to_owned(),
    });
    let appearance = style::appearance(&ctx);
    let icon_size = appearance.length(Length::SizeIcon);
    let text_left = icon_size + appearance.length(Length::Space8);

    let mut job = text::job(&ctx, sentences, TextStyle::Caption, Role::DangerText);
    job.wrap.max_width = ui.available_width() - text_left;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let height = galley.size().y.max(icon_size);
    let (_, place) = ui.allocate_space(vec2(ui.available_width(), height));
    let color = style::color(&ctx, Role::DangerText);
    let icon = Rect::from_min_size(place.min, Vec2::splat(icon_size));
    icons::paint(ui.painter(), icon, Icon::Danger, color);
    let text_min = place.min + vec2(text_left, 0.0);
    ui.painter().galley(text_min, galley, color);
    place
}

pub fn show_error_details(ui: &mut Ui, details: &str) {
    let ctx = ui.ctx().clone();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for line in details.lines() {
            ui.label(text::job(&ctx, line, TextStyle::Caption, Role::TextMuted));
        }
    });
}
