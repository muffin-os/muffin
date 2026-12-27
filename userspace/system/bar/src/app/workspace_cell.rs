use std::mem;
use std::rc::Rc;

use egui::{Context, Painter, Pos2, Rect};
use egui_muffin::Workspace;
use muffin_settings::{Action, WorkspaceNumber};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{self, Availability, ControlName, ControlRecord, Record};
use muffin_ui::icons::Icon;
use muffin_ui::states::{Element, State};
use muffin_ui::{probe, style, tooltip};

use crate::paint::{self, CellLayout, PlacedIcon, PlacedText};
use crate::{ApplicationNames, shortcut_text};

pub const MAX_ICONS_PER_CELL: usize = 4;

const NEEDS_ATTENTION: &str = "Needs attention";

pub struct WorkspaceCell {
    pub number: WorkspaceNumber,
    is_active: bool,
    number_text: PlacedText,
    attention_dot: Option<PlacedIcon>,
    window_icons: Vec<WindowIcon>,
    hidden_window_count: Option<PlacedText>,
    distinct_application_names: Vec<Rc<str>>,
    width: f32,
}

struct WindowIcon {
    placed: PlacedIcon,
    application_name: Option<Rc<str>>,
}

impl WorkspaceCell {
    pub fn new(
        ctx: &Context,
        workspace: &Workspace,
        is_active: bool,
        application_names: &ApplicationNames,
        max_icons: usize,
    ) -> Self {
        let appearance = style::appearance(ctx);
        let mut layout = CellLayout::new(&appearance);

        // The number is strong only in the active cell. Each cell has space for the two forms, so
        // the bar does not move when the user goes to a different workspace.
        let number = workspace.number.to_string();
        let normal = paint::single_line(ctx, &number, TextStyle::Caption);
        let strong = paint::strong_caption(ctx, &number);
        let number_width =
            paint::text_width(&appearance, &normal).max(paint::text_width(&appearance, &strong));
        let number_text =
            layout.text_with_reserved_width(if is_active { strong } else { normal }, number_width);

        let mut next_gap = Length::Space8;
        let mut add_icon = |icon| {
            layout.gap(mem::replace(&mut next_gap, Length::Space4));
            layout.icon(icon)
        };
        let attention_dot = workspace.needs_attention.then(|| add_icon(Icon::Dot));
        let windows = &workspace.windows;
        let window_icons = windows
            .iter()
            .take(max_icons)
            .map(|window| WindowIcon {
                placed: add_icon(Icon::of_window(&window.icon)),
                application_name: application_names.name(&window.app_id),
            })
            .collect();
        let hidden_count = windows.len().saturating_sub(max_icons);
        // A bar that has no space for one icon also has no space for the count.
        let hidden_window_count = (max_icons > 0 && hidden_count > 0).then(|| {
            layout.gap(next_gap);
            layout.text(paint::single_line(
                ctx,
                &format!("+{hidden_count}"),
                TextStyle::Caption,
            ))
        });

        let mut distinct_application_names: Vec<Rc<str>> = Vec::new();
        for window in windows {
            if let Some(name) = application_names.name(&window.app_id)
                && !distinct_application_names.contains(&name)
            {
                distinct_application_names.push(name);
            }
        }
        Self {
            number: workspace.number,
            is_active,
            number_text,
            attention_dot,
            window_icons,
            hidden_window_count,
            distinct_application_names,
            width: layout.width(),
        }
    }

    pub const fn width(&self) -> f32 {
        self.width
    }

    pub const fn element(&self) -> Element {
        if self.is_active {
            Element::Accent
        } else {
            Element::NoFill
        }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, state: State) {
        let ctx = painter.ctx();
        let element = self.element();
        let color = paint::color(ctx, element.text_role(state));
        let probe_name = |part: &str| format!("workspace-{}{part}", self.number);

        paint::fill(painter, rect, element, state);
        if self.is_active {
            paint::line_inside_bottom_edge(painter, rect, Length::Space2, Role::OnAccent);
        }
        let number = self.number_text.paint(painter, rect, color);
        probe::widget(ctx, &probe_name("-number"), number);
        if let Some(dot) = &self.attention_dot {
            let color = if self.is_active {
                color
            } else {
                paint::color(ctx, Role::InfoText)
            };
            probe::widget(ctx, &probe_name("-dot"), dot.paint(painter, rect, color));
        }
        for (index, icon) in self.window_icons.iter().enumerate() {
            let square = icon.placed.paint(painter, rect, color);
            probe::widget(ctx, &probe_name(&format!("-icon-{index}")), square);
        }
        if let Some(count) = &self.hidden_window_count {
            probe::widget(
                ctx,
                &probe_name("-count"),
                count.paint(painter, rect, color),
            );
        }
        probe::widget(ctx, &probe_name(""), rect);
    }

    pub fn tooltip(&self, ctx: &Context, rect: Rect, cursor: Option<Pos2>) -> String {
        let appearance = style::appearance(ctx);
        let is_below_cursor = |icon: &PlacedIcon| {
            cursor.is_some_and(|cursor| {
                let pixel_center = appearance.scale().pixel_center(cursor);
                icon.square(&appearance, rect).contains(pixel_center)
            })
        };
        let summary = self.summary(ctx);
        let icon_tooltip = self
            .icons_with_tooltips(&summary)
            .find(|&(icon, _)| is_below_cursor(icon))
            .map(|(_, tooltip)| tooltip.to_owned());
        icon_tooltip.unwrap_or(summary)
    }

    fn icons_with_tooltips<'a>(
        &'a self,
        summary: &'a str,
    ) -> impl Iterator<Item = (&'a PlacedIcon, &'a str)> {
        let dot = self.attention_dot.iter().map(|dot| (dot, NEEDS_ATTENTION));
        let windows = self.window_icons.iter().map(move |icon| {
            let tooltip = icon.application_name.as_deref().unwrap_or(summary);
            (&icon.placed, tooltip)
        });
        dot.chain(windows)
    }

    fn name(&self) -> String {
        format!("Workspace {}", self.number)
    }

    fn summary(&self, ctx: &Context) -> String {
        let mut content = self.name();
        if !self.distinct_application_names.is_empty() {
            content = format!("{content}: {}", self.distinct_application_names.join(", "));
        }
        let shortcut = self.shortcut(ctx);
        if self.attention_dot.is_some() {
            tooltip::join_parts(&[&content, NEEDS_ATTENTION, &shortcut])
        } else {
            tooltip::join_parts(&[&content, &shortcut])
        }
    }

    fn shortcut(&self, ctx: &Context) -> String {
        shortcut_text(ctx, Action::GoToWorkspace(self.number))
    }

    pub fn record_for_audit(&self, ctx: &Context) {
        let summary = self.summary(ctx);
        for (icon, tooltip) in self.icons_with_tooltips(&summary) {
            audit::record(ctx, || Record::IconWithoutLabel {
                icon: icon.icon,
                tooltip: Some(tooltip.to_owned()),
            });
        }
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: ControlName::VisibleLabel(self.name()),
                availability: Availability::Enabled,
                shortcut: Some(self.shortcut(ctx)),
                tooltip: Some(summary.clone()),
            })
        });
    }
}
