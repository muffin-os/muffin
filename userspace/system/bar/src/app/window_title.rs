use std::sync::Arc;

use egui::{Context, Galley, Painter, Rect};
use egui_muffin::Snapshot;
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::style::{self, Appearance};
use muffin_ui::{probe, text};

use crate::ApplicationNames;
use crate::paint::{self, CellLayout, PLACEHOLDER_ROLE, PlacedText};

#[derive(Clone)]
pub struct WindowTitle {
    title: Arc<Galley>,
    application_suffix: Option<Arc<Galley>>,
    fill_position: Option<Arc<Galley>>,
}

struct PlacedTitle {
    title: PlacedText,
    application_suffix: Option<PlacedText>,
    fill_position: Option<PlacedText>,
    width: f32,
}

impl WindowTitle {
    pub fn of_focused_window(
        ctx: &Context,
        snapshot: &Snapshot,
        application_names: &ApplicationNames,
    ) -> Option<Self> {
        let window = snapshot.focused_shell_window()?;
        let window_title = Some(window.title.trim()).filter(|title| !title.is_empty());
        let application_name = application_names.name(&window.app_id);
        let (title, application_name) = match (window_title, application_name.as_deref()) {
            (None, None) => return None,
            (None, Some(name)) => (name, None),
            (Some(title), name) => (title, name.filter(|name| *name != title)),
        };
        let line = |text: &str| paint::single_line(ctx, text, TextStyle::Body);
        Some(Self {
            title: line(title),
            application_suffix: application_name.map(|name| line(&format!(" — {name}"))),
            fill_position: snapshot
                .fill_position()
                .map(|position| line(&position.to_string())),
        })
    }

    pub fn full_width(&self, ctx: &Context) -> f32 {
        self.placed(&style::appearance(ctx)).width
    }

    fn placed(&self, appearance: &Appearance) -> PlacedTitle {
        let mut layout = CellLayout::new(appearance);
        let title = layout.text(Arc::clone(&self.title));
        let application_suffix = self
            .application_suffix
            .clone()
            .map(|suffix| layout.text(suffix));
        let fill_position = self.fill_position.clone().map(|position| {
            layout.gap(Length::Space12);
            layout.text(position)
        });
        PlacedTitle {
            title,
            application_suffix,
            fill_position,
            width: layout.width(),
        }
    }

    fn cut_to_width(&self, ctx: &Context, max_width: f32) -> Option<Self> {
        let appearance = style::appearance(ctx);
        let full_title_width = paint::text_width(&appearance, &self.title);
        let min_title_width = full_title_width.min(appearance.length(Length::Space48));
        let without_application = Self {
            application_suffix: None,
            ..self.clone()
        };
        let title_alone = Self {
            fill_position: None,
            ..without_application.clone()
        };
        [self.clone(), without_application, title_alone]
            .into_iter()
            .find_map(|candidate| {
                let other_parts_width = candidate.placed(&appearance).width - full_title_width;
                // The sums of the widths have small rounding errors. Without this tolerance, we
                // cut a title that has exactly its full width.
                let max_title_width =
                    max_width - other_parts_width + appearance.scale().half_pixel();
                (max_title_width >= min_title_width).then(|| Self {
                    title: if max_title_width >= full_title_width {
                        Arc::clone(&self.title)
                    } else {
                        text::cut_end(
                            ctx,
                            self.title.text(),
                            TextStyle::Body,
                            PLACEHOLDER_ROLE,
                            max_title_width,
                        )
                    },
                    ..candidate
                })
            })
    }

    pub fn paint(&self, painter: &Painter, rect: Rect) {
        let ctx = painter.ctx();
        let Some(visible) = self.cut_to_width(ctx, rect.width()) else {
            return;
        };
        let placed = visible.placed(&style::appearance(ctx));
        let color = paint::color(ctx, Role::Text);
        let parts = [
            ("window-title", Some(placed.title)),
            ("window-application", placed.application_suffix),
            ("fill-position", placed.fill_position),
        ];
        for (probe_name, part) in parts {
            if let Some(text) = part {
                probe::widget(ctx, probe_name, text.paint(painter, rect, color));
            }
        }
    }
}
