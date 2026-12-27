use std::sync::Arc;

use egui::{Align, Context, Layout, Pos2, Rangef, Rect, Stroke, Ui, UiBuilder, pos2, vec2};
use egui_muffin::WindowCommand;
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::key_cap;
use muffin_ui::style::{self, Appearance};
use muffin_ui::writing::TextKind;
use muffin_ui::{probe, text};

use crate::rows::{Column, Group, GroupKind, Query, Row, action_groups, command_group};
use crate::{KEYS_WIDTH, show_title};

const NO_SHORTCUT: &str = "No shortcut has this name. Type a different word.";

pub struct List {
    appearance: Arc<Appearance>,
    visible_groups: Vec<Group>,
    min_column_width: f32,
}

impl List {
    pub fn new(ctx: &Context, commands: &[WindowCommand], query: &str) -> Self {
        let appearance = style::appearance(ctx);
        let shortcuts = &appearance.settings.shortcuts;
        let query = Query::new(query);
        let groups = action_groups(shortcuts);
        // The search has no effect on this width, so the columns stay in their places while the user
        // types.
        let max_label_width = groups
            .iter()
            .flat_map(|group| &group.rows)
            .map(|row| {
                let label = row.label.as_ref();
                let galley = text::cut_end(ctx, label, TextStyle::Body, Role::Text, f32::INFINITY);
                galley.size().x
            })
            .fold(0.0, f32::max);
        let mut visible_groups: Vec<Group> = groups
            .into_iter()
            .map(|group| group.with_rows_that_match(&query))
            .collect();
        if !query.is_empty() {
            visible_groups.push(command_group(commands, shortcuts, &query));
        }
        visible_groups.retain(|group| !group.rows.is_empty());
        Self {
            min_column_width: keys_width(&appearance) + max_label_width,
            visible_groups,
            appearance,
        }
    }

    pub fn show(&self, ui: &mut Ui, columns: Rangef) {
        let top = ui.cursor().top();
        let min = pos2(columns.min, top + self.appearance.length(Length::Space16));
        let contents = if self.visible_groups.is_empty() {
            show_no_shortcut_message(ui, min, columns.span())
        } else {
            self.show_columns(ui, min, columns.span())
        };
        let bottom = contents.bottom() + self.appearance.length(Length::Space32);
        ui.allocate_space(vec2(columns.max - ui.cursor().left(), bottom - top));
    }

    fn show_columns(&self, ui: &mut Ui, min: Pos2, width: f32) -> Rect {
        let gap = self.appearance.length(Length::Space32);
        let has_two_columns = 2.0 * self.min_column_width + gap <= width;
        let column_width = if has_two_columns {
            self.appearance.scale().round((width - gap) / 2.0)
        } else {
            width
        };
        let right_column_left = min.x + column_width + gap;
        let mut left_column_next_top = min.y;
        let mut right_column_next_top = min.y;
        let mut bottom = min.y;
        for group in &self.visible_groups {
            let (left, next_top) = match group.kind.column() {
                Column::Right if has_two_columns => (right_column_left, &mut right_column_next_top),
                Column::Left | Column::Right => (min.x, &mut left_column_next_top),
            };
            let shown = self.show_group(ui, pos2(left, *next_top), column_width, group);
            *next_top = shown.bottom() + gap;
            bottom = bottom.max(shown.bottom());
        }
        Rect::from_min_max(min, pos2(min.x + width, bottom))
    }

    fn show_group(&self, ui: &mut Ui, min: Pos2, width: f32, group: &Group) -> Rect {
        let ctx = ui.ctx().clone();
        let title = show_title(ui, group.kind.title(), TextStyle::Title, min, width);
        probe::widget(&ctx, group.kind.probe_name(), title);

        let columns = Rangef::new(min.x, min.x + width);
        let line_width = self.appearance.length(Length::LineWidth);
        let line_top = title.bottom() + self.appearance.length(Length::Space8);
        ui.painter().hline(
            columns,
            line_top + line_width / 2.0,
            Stroke::new(line_width, style::color(&ctx, Role::Border)),
        );

        let row_height = self.appearance.length(Length::SizeRow);
        let mut top = line_top + line_width + self.appearance.length(Length::Space8);
        for row in &group.rows {
            let bottom = top + row_height;
            self.show_row(
                ui,
                Rect::from_x_y_ranges(columns, Rangef::new(top, bottom)),
                row,
            );
            // The audit of the focused application already examines the labels of its commands.
            if group.kind != GroupKind::FocusedApplication {
                audit::record(&ctx, || Record::Label {
                    kind: TextKind::MenuCommand,
                    text: row.label.to_string(),
                });
            }
            top = bottom;
        }
        Rect::from_min_max(min, pos2(columns.max, top))
    }

    fn show_row(&self, ui: &mut Ui, rect: Rect, row: &Row) {
        let ctx = ui.ctx().clone();
        let layout = Layout::left_to_right(Align::Center);
        let mut keys_ui = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
        let key_caps = key_cap::show_keys(&mut keys_ui, &row.keys);
        for (index, key_cap) in key_caps.into_iter().enumerate() {
            probe::widget(&ctx, &format!("key-{}-{index}", row.probe_id), key_cap);
        }

        let left = rect.left() + keys_width(&self.appearance);
        let label = text::cut_end(
            &ctx,
            row.label.as_ref(),
            TextStyle::Body,
            Role::Text,
            rect.right() - left,
        );
        let space_above = (rect.height() - label.size().y) / 2.0;
        let min = pos2(
            left,
            rect.top() + self.appearance.scale().round(space_above),
        );
        let label_place = text::paint(ui.painter(), min, label);
        probe::widget(&ctx, &format!("label-{}", row.probe_id), label_place);
    }
}

fn keys_width(appearance: &Appearance) -> f32 {
    appearance.scale().round(KEYS_WIDTH)
}

fn show_no_shortcut_message(ui: &Ui, min: Pos2, max_width: f32) -> Rect {
    let ctx = ui.ctx();
    let mut job = text::job(ctx, NO_SHORTCUT, TextStyle::Body, Role::TextMuted);
    job.wrap.max_width = max_width;
    let message = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    let place = text::paint(ui.painter(), min, message);
    probe::widget(ctx, "no-shortcut", place);
    audit::record(ctx, || Record::Label {
        kind: TextKind::Message,
        text: NO_SHORTCUT.to_owned(),
    });
    place
}
