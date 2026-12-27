use egui::{Painter, Rect, Response, Ui, WidgetInfo};

use super::Look;
use super::placement::allocate_on_full_pixels;
use super::selection_control::{ControlText, LabelAfterFrame, frame_square, paint_frame};
use crate::icons::{self, Icon};
use crate::states::{Control, Element};
use crate::style;
use crate::writing::TextKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Off,
    On,
    Mixed,
}

impl Value {
    /// A group without items is off.
    #[must_use]
    pub fn of_group(items: impl IntoIterator<Item = bool>) -> Self {
        let mut items = items.into_iter();
        let Some(first) = items.next() else {
            return Self::Off;
        };
        if items.all(|item| item == first) {
            Self::from(first)
        } else {
            Self::Mixed
        }
    }

    const fn after_press(self) -> Self {
        match self {
            Self::Off | Self::Mixed => Self::On,
            Self::On => Self::Off,
        }
    }

    const fn mark(self) -> Option<Icon> {
        match self {
            Self::Off => None,
            Self::On => Some(Icon::Check),
            Self::Mixed => Some(Icon::Minus),
        }
    }

    const fn selected(self) -> Option<bool> {
        match self {
            Self::Off => Some(false),
            Self::On => Some(true),
            // egui reports a checkbox without a `selected` value as mixed.
            Self::Mixed => None,
        }
    }
}

impl From<bool> for Value {
    fn from(is_on: bool) -> Self {
        if is_on { Self::On } else { Self::Off }
    }
}

/// The part of the look of a control that does not come from its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub state: State,
    pub has_focus: bool,
}

impl From<&Interaction> for Look {
    fn from(control: &Interaction) -> Self {
        Self {
            state: control.state,
            has_focus: control.has_focus,
        }
    }
}

/// One option that is independent of the other options. Use it for an option in
/// a form or a list.
///
/// If the label is too long for its place, the checkbox cuts it at the end.
///
/// The functions that show the checkbox panic if the program did not call
/// [`style::apply`] before.
#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the checkbox to the window"]
pub struct Checkbox<'a> {
    text: ControlText<'a>,
}

impl<'a> Checkbox<'a> {
    pub const fn new(label: &'a str) -> Self {
        Self {
            text: ControlText::new(label),
        }
    }

    pub const fn disabled(mut self, reason: &'a str) -> Self {
        self.text = self.text.disabled(reason);
        self
    }

    pub fn show(self, ui: &mut Ui, is_on: &mut bool) -> Response {
        let mut value = Value::from(*is_on);
        let response = self.show_for_group(ui, &mut value);
        *is_on = value == Value::On;
        response
    }

    /// Changes only `value`. When `Response::changed` is true, the program gives
    /// the new value, which is `On` or `Off`, to each item of the group.
    pub fn show_for_group(self, ui: &mut Ui, value: &mut Value) -> Response {
        let label = LabelAfterFrame::lay_out(ui, self.text.label);
        let (id, target) = allocate_on_full_pixels(ui, label.target_size());
        let mut control = Control::new(id, target)
            .enabled(self.text.is_enabled())
            .act_on_press(ui);
        if control.is_activated {
            *value = value.after_press();
            control.response.mark_changed();
        }
        if ui.is_rect_visible(target) {
            paint(ui.painter(), label, target, *value, Look::from(&control));
        }
        self.text.show_reason_tooltip(ui, &control.response);
        self.text
            .record(ui.ctx(), TextKind::Checkbox, control.state);
        control.response.widget_info(|| WidgetInfo {
            selected: value.selected(),
            ..self.text.widget_info(egui::Role::CheckBox, control.state)
        });
        control.response
    }

    pub fn show_picture(self, ui: &mut Ui, value: Value, look: Look) -> Rect {
        let label = LabelAfterFrame::lay_out(ui, self.text.label);
        let (_, place) = allocate_on_full_pixels(ui, label.target_size());
        paint(ui.painter(), label, place, value, look);
        place
    }
}

fn paint(painter: &Painter, label: LabelAfterFrame, target: Rect, value: Value, look: Look) {
    let frame = frame_square(painter, target);
    paint_frame(painter, frame, value != Value::Off, look);
    if let Some(icon) = value.mark() {
        let role = Element::Accent.text_role(look.state());
        icons::paint(painter, frame, icon, style::color(painter.ctx(), role));
    }
    label.paint(painter, target, look.state());
}

#[cfg(test)]
mod tests {
    use egui::{Context, Event, Key, Pos2, Shape, pos2, vec2};
    use muffin_settings::Scale;
    use muffin_theme::{Role, TextStyle};

    use super::super::testing::{
        assert_near, context_with_scale, first_label, key_down, key_up, mouse, painted,
        painted_rects, run,
    };
    use super::*;
    use crate::style::tests::{appearance_with, context};
    use crate::text;

    struct WindowWithTwoCheckboxes {
        ctx: Context,
        values: [bool; 2],
        is_second_disabled: bool,
    }

    impl WindowWithTwoCheckboxes {
        fn after_first_frame() -> Self {
            let mut window = Self {
                ctx: context(appearance_with("")),
                values: [false; 2],
                is_second_disabled: false,
            };
            window.run(vec![]);
            window
        }

        fn run(&mut self, events: Vec<Event>) -> [Response; 2] {
            let Self {
                ctx,
                values: [first, second],
                is_second_disabled,
            } = self;
            run(ctx, events, |ui| {
                let mut checkbox = Checkbox::new("Images");
                let first = Checkbox::new("Include the completed items").show(ui, first);
                if *is_second_disabled {
                    checkbox = checkbox.disabled("The folder has no images.");
                }
                [first, checkbox.show(ui, second)]
            })
        }

        fn run_and_get_changes(&mut self, events: Vec<Event>) -> [bool; 2] {
            self.run(events).map(|response| response.changed())
        }

        fn run_and_get_focus(&mut self) -> [bool; 2] {
            let focus = self.ctx.memory(|memory| memory.focused());
            self.run(vec![]).map(|response| Some(response.id) == focus)
        }
    }

    #[test]
    fn given_press_on_each_part_when_button_goes_down_then_value_changes_one_time_and_no_focus() {
        let mut window = WindowWithTwoCheckboxes::after_first_frame();
        let target = window.run(vec![])[0].rect;
        let y = target.center().y;
        let box_center_x = target.left() + 8.0;
        let gap_center_x = target.left() + 20.0;
        let parts = [
            pos2(box_center_x, y),
            pos2(gap_center_x, y),
            pos2(target.right() - 2.0, y),
            pos2(box_center_x, target.top() + 1.0),
            pos2(box_center_x, target.bottom() - 1.0),
        ];
        let mut is_on = false;

        for part in parts {
            is_on = !is_on;
            assert_eq!(
                window.run_and_get_changes(mouse(part, true)),
                [true, false],
                "{part}"
            );
            assert_eq!(window.values, [is_on, false], "{part}");
            assert_eq!(
                window.run_and_get_changes(mouse(part, false)),
                [false; 2],
                "{part}"
            );
            assert_eq!(window.values, [is_on, false], "{part}");
        }

        let beside_label = pos2(target.right() + 4.0, y);
        window.run(mouse(beside_label, true));
        assert_eq!(window.values, [is_on, false]);
        assert_eq!(window.run_and_get_focus(), [false; 2]);
    }

    #[test]
    fn given_press_at_the_edge_when_cursor_moves_in_the_same_frame_then_neighbor_stays() {
        let mut window = WindowWithTwoCheckboxes::after_first_frame();
        let [first, second] = window.run(vec![]).map(|response| response.rect);
        let mut events = mouse(first.left_bottom() + vec2(4.0, -1.0), true);
        events.push(Event::PointerMoved(second.left_center() + vec2(4.0, 0.0)));

        assert_eq!(window.run_and_get_changes(events), [true, false]);
        window.run(mouse(second.left_center() + vec2(4.0, 0.0), false));

        assert_eq!(window.values, [true, false]);
    }

    #[test]
    fn given_focus_when_space_goes_down_then_value_changes_one_time() {
        let mut window = WindowWithTwoCheckboxes::after_first_frame();
        window.run(key_down(Key::Tab));
        assert_eq!(window.run_and_get_focus(), [true, false]);
        let mut repeat = key_down(Key::Space);
        if let Event::Key { repeat, .. } = &mut repeat[0] {
            *repeat = true;
        }

        assert_eq!(
            window.run_and_get_changes(key_down(Key::Space)),
            [true, false]
        );
        assert_eq!(window.run_and_get_changes(repeat), [false; 2]);
        assert_eq!(window.run_and_get_changes(key_up(Key::Space)), [false; 2]);
        assert_eq!(window.values, [true, false]);

        assert_eq!(window.run_and_get_changes(key_down(Key::Enter)), [false; 2]);
        window.run(key_up(Key::Enter));
        window.run(key_down(Key::Space));
        assert_eq!(window.values, [false; 2]);
    }

    #[test]
    fn given_disabled_when_pressed_and_tab_then_value_stays_and_no_stop() {
        let mut window = WindowWithTwoCheckboxes::after_first_frame();
        window.is_second_disabled = true;
        let target = window.run(vec![])[1].rect;

        window.run(mouse(target.center(), true));
        window.run(mouse(target.center(), false));
        assert_eq!(window.values, [false; 2]);

        for _ in 0..2 {
            window.run(key_down(Key::Tab));
            window.run(key_up(Key::Tab));
            assert_eq!(window.run_and_get_focus(), [true, false]);
        }
    }

    #[test]
    fn given_items_when_value_of_group_made_then_mixed_only_if_they_differ() {
        assert_eq!(Value::of_group([]), Value::Off);
        assert_eq!(Value::of_group([false, false]), Value::Off);
        assert_eq!(Value::of_group([true, true]), Value::On);
        assert_eq!(Value::of_group([true, false]), Value::Mixed);
        assert_eq!(Value::of_group([false, false, true]), Value::Mixed);
    }

    #[test]
    fn given_mixed_when_pressed_two_times_then_on_and_off() {
        let ctx = context(appearance_with(""));
        let mut value = Value::Mixed;
        let mut run_frame = |events| {
            let response = run(&ctx, events, |ui| {
                Checkbox::new("Attachments").show_for_group(ui, &mut value)
            });
            (response.rect.center(), response.changed(), value)
        };
        let (center, ..) = run_frame(vec![]);

        let values = [true, false, true].map(|is_down| run_frame(mouse(center, is_down)));

        assert_eq!(
            values.map(|(_, is_changed, value)| (is_changed, value)),
            [(true, Value::On), (false, Value::On), (true, Value::Off)]
        );
    }

    struct PlacesInDisplayPixels {
        target: Rect,
        frame: Rect,
        label_min: Pos2,
    }

    fn places_of_checkbox_between_pixels(scale: Scale) -> PlacesInDisplayPixels {
        let ctx = context_with_scale(scale);
        let mut target = Rect::NOTHING;
        let shapes = painted(&ctx, |ui| {
            ui.add_space(0.3);
            target = Checkbox::new("Images").show(ui, &mut true).rect;
        });
        let frame = painted_rects(&shapes)
            .next()
            .expect("the box is a rectangle")
            .rect;
        let factor = scale.factor();
        PlacesInDisplayPixels {
            target: target * factor,
            frame: frame * factor,
            label_min: first_label(&shapes).rect.min * factor,
        }
    }

    #[test]
    fn given_scale_when_drawn_then_sizes_of_the_design_on_full_pixels() {
        for (scale, row, side, gap) in [
            (Scale::Percent100, 28.0, 16.0, 8.0),
            (Scale::Percent125, 35.0, 20.0, 10.0),
            (Scale::Percent200, 56.0, 32.0, 16.0),
        ] {
            let PlacesInDisplayPixels {
                target,
                frame,
                label_min,
            } = places_of_checkbox_between_pixels(scale);
            let message = format!("{scale:?}");

            assert_near(target.height(), row, &message);
            assert_near(frame.width(), side, &message);
            assert_near(frame.height(), side, &message);
            assert_near(frame.left(), target.left(), &message);
            assert_near(label_min.x, frame.right() + gap, &message);
            assert!(target.right() > label_min.x, "{scale:?}: {target}");
            for position in [
                target.top(),
                target.right(),
                frame.top(),
                frame.left(),
                label_min.y,
            ] {
                assert_near(position, position.round(), &message);
            }
            let middle = target.center().y;
            assert!(
                (frame.center().y - middle).abs() <= 0.51,
                "{scale:?}: {frame}"
            );
        }
    }

    #[test]
    fn given_disabled_when_drawn_then_no_fill_and_gray_label() {
        let ctx = context(appearance_with(""));
        let draw = |ui: &mut Ui| {
            Checkbox::new("Images")
                .disabled("The folder has no images.")
                .show(ui, &mut true);
        };
        painted(&ctx, draw);
        let shapes = painted(&ctx, draw);

        assert_eq!(painted_rects(&shapes).count(), 0);
        assert_eq!(
            first_label(&shapes).override_color,
            Some(style::color(&ctx, Role::TextDisabled))
        );
    }

    #[test]
    fn given_label_when_drawn_then_body_style() {
        let ctx = context(appearance_with(""));
        let shapes = painted(&ctx, |ui| {
            Checkbox::new("Images").show(ui, &mut false);
        });
        let galley = shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Text(text) => Some(&text.galley),
                _ => None,
            })
            .expect("the checkbox has a label");

        let body = text::format(&ctx, TextStyle::Body, Role::Text);
        assert_eq!(galley.job.sections.len(), 1);
        assert_eq!(galley.job.sections[0].format.font_id, body.font_id);
        assert_eq!(Some(galley.size().y), body.line_height);
    }

    #[test]
    fn given_long_label_when_drawn_then_not_wider_than_its_place() {
        let ctx = context(appearance_with(""));
        let widths = run(&ctx, vec![], |ui| {
            ui.set_max_width(100.0);
            let is_on = &mut false;
            let long = Checkbox::new("Include the completed items").show(ui, is_on);
            [long, Checkbox::new("Images").show(ui, is_on)].map(|response| response.rect.width())
        });

        assert!((80.0..=100.0).contains(&widths[0]), "{widths:?}");
        assert!(widths[1] < widths[0], "{widths:?}");
    }
}
