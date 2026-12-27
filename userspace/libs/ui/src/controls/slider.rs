//! ```ignore
//! let percent = |volume| format::number_with_unit(volume, "%");
//! ui.label("Volume");
//! let slider = Slider::new("Volume", &mut volume, 0..=100, 1)
//!     .value_text(&percent)
//!     .show(ui);
//! if slider.response.changed() {
//!     set_volume(volume);
//! }
//! ```

use std::ops::RangeInclusive;
use std::sync::Arc;

use egui::emath::Numeric;
use egui::{
    Context, Event, Galley, Id, Key, Modifiers, Painter, Rangef, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, lerp, pos2, remap_clamp, vec2,
};
use muffin_theme::{Length, Role, TextStyle};

use super::placement::left_center_rect;
use super::scrollbar::{follow_primary_drag, mouse_state};
use crate::audit::{self, Availability, ControlName, ControlRecord, Record};
use crate::keys::{self, OwnKeys};
use crate::scale::GlobalScale;
use crate::states::{Element, State};
use crate::tooltip::Tooltip;
use crate::{dashed, focus_ring, style, text};

// The theme has no tokens for these sizes of `docs/design/components/slider.md`.
const TRACK_HEIGHT: f32 = 2.0;
const FILLED_TRACK_HEIGHT: f32 = 4.0;
const THUMB_WIDTH: f32 = 12.0;
const THUMB_HEIGHT: f32 = 20.0;
const MIN_WIDTH: f32 = 96.0;

const STEPS_PER_SHIFT_ARROW: f64 = 10.0;

#[must_use = "`show` adds the slider to the window"]
pub struct Slider<'a, Num> {
    label: &'a str,
    value: &'a mut Num,
    range: SteppedRange,
    width: Option<f32>,
    value_to_text: Option<&'a dyn Fn(Num) -> String>,
    disabled_reason: Option<&'a str>,
}

#[derive(Debug, Clone)]
pub struct SliderOutput {
    /// The rectangle does not contain the value text.
    pub response: Response,
    pub state: State,
    pub track: Rect,
    pub thumb: Rect,
    pub value_text: Option<Rect>,
}

impl<'a, Num: Numeric> Slider<'a, Num> {
    /// The slider does not show `label`, so the program must show that text next to
    /// the slider.
    ///
    /// The mouse selects the start of `range`, its end, and each value between them
    /// that is a full number of steps from the start. If `step` is not larger than
    /// zero, only the start and the end are left. An empty `range` has only its
    /// start.
    pub fn new(label: &'a str, value: &'a mut Num, range: RangeInclusive<Num>, step: Num) -> Self {
        Self {
            label,
            value,
            range: SteppedRange::new(range, step),
            width: None,
            value_to_text: None,
            disabled_reason: None,
        }
    }

    /// The width without the value text, 96 points or more. Without this call, the
    /// slider and its text fill the available width.
    pub const fn width(mut self, points: f32) -> Self {
        self.width = Some(points);
        self
    }

    /// Shows the value as text at the right of the slider. The text has space for
    /// the two ends of the range. If a value has a longer text, a slider without
    /// [`Self::width`] is narrower while it shows that value.
    pub const fn value_text(mut self, to_text: &'a dyn Fn(Num) -> String) -> Self {
        self.value_to_text = Some(to_text);
        self
    }

    /// `Some` disables the slider and shows the reason in a tooltip. In a form,
    /// also show the reason as a text next to the slider, because `Tab` does not
    /// stop at a disabled control.
    pub const fn disabled_reason(mut self, reason: Option<&'a str>) -> Self {
        self.disabled_reason = reason;
        self
    }

    /// The result includes the value text, but the parameter of [`Self::width`] does not.
    pub fn min_width(&self, ui: &Ui) -> f32 {
        let scale = style::appearance(ui.ctx()).scale();
        scale.round(MIN_WIDTH) + self.value_text_space(ui)
    }

    /// For a value outside the range, the thumb is at the nearest end of the range.
    /// The value stays until the user changes it.
    pub fn show(self, ui: &mut Ui) -> SliderOutput {
        let ctx = ui.ctx().clone();
        let is_enabled = ui.is_enabled() && self.disabled_reason.is_none();
        let (id, target) = self.allocate(ui);
        let geometry = Geometry::new(ui.painter(), target);

        let previous_value = *self.value;
        let mut thumb_value = previous_value.to_f64();
        let is_held = if is_enabled {
            apply_keys(ui, id, &self.range, &mut thumb_value);
            drag_thumb(ui, id, &self.range, &geometry, &mut thumb_value)
        } else {
            false
        };
        if thumb_value != previous_value.to_f64() {
            *self.value = Num::from_f64(if Num::INTEGRAL {
                thumb_value.round()
            } else {
                thumb_value
            });
        }

        let sense = if is_enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let mut response = ui.interact(target, id, sense);
        if *self.value != previous_value {
            response.mark_changed();
        }
        let (state, has_focus) = if is_enabled {
            keys::add_stop(ui, &response, OwnKeys::default());
            (mouse_state(ui, id, is_held), keys::has_focus(&ctx, id))
        } else {
            (State::Disabled, false)
        };
        if let Some(reason) = self.disabled_reason {
            Tooltip::new(reason).show(ui, &response);
        }
        self.record_for_audit(&ctx, is_enabled);

        let thumb = geometry.thumb(self.range.fraction_at(thumb_value));
        geometry.paint(ui.painter(), thumb, state);
        if has_focus {
            focus_ring::outside(ui.painter(), thumb);
        }
        let text_role = Element::NoFill.text_role(state);
        let value_text = self
            .lay_out_value(&ctx, *self.value, text_role)
            .map(|text| paint_value_text(ui.painter(), target, text, text_role));
        SliderOutput {
            response,
            state,
            track: geometry.track,
            thumb,
            value_text,
        }
    }

    fn allocate(&self, ui: &mut Ui) -> (Id, Rect) {
        let appearance = style::appearance(ui.ctx());
        let scale = appearance.scale();
        let text_space = self.value_text_space(ui);
        let width = self
            .width
            .unwrap_or_else(|| ui.available_width() - text_space)
            .max(MIN_WIDTH);
        let width = scale.round(width);
        let row_height = appearance.length(Length::SizeRow);
        let (id, place) = ui.allocate_space(vec2(width + text_space, row_height));
        let place = scale.round_rect(place);
        let target = Rect::from_min_size(place.min, vec2(width, place.height()));
        (id, target)
    }

    fn value_text_space(&self, ui: &Ui) -> f32 {
        let scale = style::appearance(ui.ctx()).scale();
        let [min, max] = [self.range.min, self.range.max].map(Num::from_f64);
        [min, max, *self.value]
            .into_iter()
            .filter_map(|value| self.lay_out_value(ui.ctx(), value, Role::Text))
            .map(|text| scale.round_up(text.size().x))
            .reduce(f32::max)
            .map_or(0.0, |width| value_text_gap(ui.ctx()) + width)
    }

    fn lay_out_value(&self, ctx: &Context, value: Num, role: Role) -> Option<Arc<Galley>> {
        let to_text = self.value_to_text?;
        let job = text::tabular_numbers(ctx, &to_text(value), TextStyle::Body, role);
        Some(ctx.fonts_mut(|fonts| fonts.layout_job(job)))
    }

    fn record_for_audit(&self, ctx: &Context, is_enabled: bool) {
        let reason = || self.disabled_reason.map(str::to_owned);
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: ControlName::VisibleLabel(self.label.to_owned()),
                availability: if is_enabled {
                    Availability::Enabled
                } else {
                    Availability::Disabled { reason: reason() }
                },
                shortcut: None,
                tooltip: reason(),
            })
        });
    }
}

struct SteppedRange {
    min: f64,
    max: f64,
    step: f64,
}

impl SteppedRange {
    fn new<Num: Numeric>(range: RangeInclusive<Num>, step: Num) -> Self {
        let min = range.start().to_f64();
        let step = step.to_f64();
        Self {
            min,
            max: range.end().to_f64().max(min),
            // With an infinite step, no value between the two ends is a full step.
            step: if step > 0.0 { step } else { f64::INFINITY },
        }
    }

    fn nearest_in_range(&self, value: f64) -> f64 {
        // `f64::clamp` panics if a limit is not a number.
        value.max(self.min).min(self.max)
    }

    fn fraction_at(&self, value: f64) -> f32 {
        if self.max > self.min {
            ((self.nearest_in_range(value) - self.min) / (self.max - self.min)) as f32
        } else {
            0.0
        }
    }

    fn value_at(&self, steps_from_min: f64) -> f64 {
        self.nearest_in_range(self.min + steps_from_min * self.step)
    }

    fn nearest_selectable_value(&self, fraction: f32) -> f64 {
        let value = self.min + f64::from(fraction) * (self.max - self.min);
        let on_step = self.value_at(((value - self.min) / self.step).round());
        if (self.max - value).abs() < (on_step - value).abs() {
            self.max
        } else {
            on_step
        }
    }

    fn moved_by_steps(&self, value: f64, step_count: f64) -> f64 {
        // An `f32` near 300 can be 0.00015 steps of 0.1 away from its step. Without a
        // correction, such errors add up while the user holds an arrow key.
        const MAX_ROUNDING_ERROR_STEPS: f64 = 1e-3;
        let steps_from_min = (self.nearest_in_range(value) - self.min) / self.step + step_count;
        let whole_steps_from_min = steps_from_min.round();
        if (steps_from_min - whole_steps_from_min).abs() <= MAX_ROUNDING_ERROR_STEPS {
            self.value_at(whole_steps_from_min)
        } else {
            self.value_at(steps_from_min)
        }
    }
}

struct Geometry {
    scale: GlobalScale,
    track: Rect,
    filled_track_y_range: Rangef,
    thumb_y_range: Rangef,
    thumb_width: f32,
}

impl Geometry {
    fn new(painter: &Painter, target: Rect) -> Self {
        let scale = style::appearance(painter.ctx()).scale();
        let centered = |height: f32| {
            let size = vec2(target.width(), scale.round(height));
            left_center_rect(painter, target, size).y_range()
        };
        Self {
            scale,
            track: Rect::from_x_y_ranges(target.x_range(), centered(TRACK_HEIGHT)),
            filled_track_y_range: centered(FILLED_TRACK_HEIGHT),
            thumb_y_range: centered(THUMB_HEIGHT),
            thumb_width: scale.round(THUMB_WIDTH),
        }
    }

    fn thumb_center_range(&self) -> Rangef {
        self.track.x_range().shrink(self.thumb_width / 2.0)
    }

    fn thumb_center(&self, fraction: f32) -> f32 {
        lerp(self.thumb_center_range(), fraction)
    }

    fn fraction_at(&self, thumb_center: f32) -> f32 {
        remap_clamp(thumb_center, self.thumb_center_range(), 0.0..=1.0)
    }

    fn thumb(&self, fraction: f32) -> Rect {
        let left = self
            .scale
            .round(self.thumb_center(fraction) - self.thumb_width / 2.0);
        Rect::from_x_y_ranges(left..=left + self.thumb_width, self.thumb_y_range)
    }

    fn paint(&self, painter: &Painter, thumb: Rect, state: State) {
        let ctx = painter.ctx();
        let Some(thumb_fill) = Element::Accent.fill(ctx, state) else {
            // The disabled thumb has no fill, so a track behind it would be visible.
            for beside_thumb in [
                painter.clip_rect().with_max_x(thumb.left()),
                painter.clip_rect().with_min_x(thumb.right()),
            ] {
                dashed::horizontal_line(&painter.with_clip_rect(beside_thumb), self.track);
            }
            dashed::outline(painter, thumb);
            return;
        };
        let appearance = style::appearance(ctx);
        painter.rect_filled(self.track, 0.0, style::color(ctx, Role::BorderStrong));
        let accent = style::color(ctx, Role::AccentBorder);
        let filled_track = Rect::from_x_y_ranges(
            self.track.left()..=thumb.center().x,
            self.filled_track_y_range,
        );
        painter.rect_filled(filled_track, 0.0, accent);
        painter.rect(
            thumb,
            appearance.corner_radius(),
            thumb_fill,
            Stroke::new(appearance.length(Length::LineWidth), accent),
            StrokeKind::Inside,
        );
    }
}

fn apply_keys(ui: &Ui, id: Id, range: &SteppedRange, value: &mut f64) {
    if !keys::has_focus(ui.ctx(), id) {
        return;
    }
    ui.input(|input| {
        for event in &input.events {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = *event
            else {
                continue;
            };
            let step_count = match modifiers {
                Modifiers::NONE => 1.0,
                Modifiers::SHIFT => STEPS_PER_SHIFT_ARROW,
                _ => continue,
            };
            *value = match key {
                Key::ArrowRight | Key::ArrowUp => range.moved_by_steps(*value, step_count),
                Key::ArrowLeft | Key::ArrowDown => range.moved_by_steps(*value, -step_count),
                Key::Home if modifiers == Modifiers::NONE => range.min,
                Key::End if modifiers == Modifiers::NONE => range.max,
                _ => continue,
            };
        }
    });
}

fn drag_thumb(ui: &Ui, id: Id, range: &SteppedRange, geometry: &Geometry, value: &mut f64) -> bool {
    follow_primary_drag(ui, id, |held_offset_from_center: Option<f32>, cursor| {
        let fraction = range.fraction_at(*value);
        let thumb = geometry.thumb(fraction);
        let is_on_thumb = (thumb.left()..thumb.right()).contains(&cursor.x);
        if held_offset_from_center.is_none() && is_on_thumb {
            return cursor.x - geometry.thumb_center(fraction);
        }
        let offset_from_center = held_offset_from_center.unwrap_or(0.0);
        let thumb_center = cursor.x - offset_from_center;
        *value = range.nearest_selectable_value(geometry.fraction_at(thumb_center));
        offset_from_center
    })
}

fn value_text_gap(ctx: &Context) -> f32 {
    style::appearance(ctx).length(Length::Space8)
}

fn paint_value_text(painter: &Painter, target: Rect, text: Arc<Galley>, role: Role) -> Rect {
    let ctx = painter.ctx();
    let left = target.right() + value_text_gap(ctx);
    let top = left_center_rect(painter, target, text.size()).top();
    let place = Rect::from_min_size(pos2(left, top), text.size());
    painter.galley(place.min, text, style::color(ctx, role));
    place
}

#[cfg(test)]
mod tests {
    use egui::{PointerButton, Pos2, RawInput, UiBuilder};
    use muffin_theme::Focus;

    use super::super::scrollbar::tests::fills_without_focus;
    use super::super::testing::key;
    use super::*;
    use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
    use crate::style::tests::{appearance_with, context, frame, window_input};

    const POINTS_PER_PERCENT: f32 = 2.0;
    const PLACE: Rect = Rect::from_min_max(
        pos2(20.0, 20.0),
        pos2(20.0 + 100.0 * POINTS_PER_PERCENT + THUMB_WIDTH, 60.0),
    );
    const ROW_CENTER: f32 = 34.0;

    struct Window {
        ctx: Context,
        value: u8,
        disabled_reason: Option<&'static str>,
        has_dialog: bool,
    }

    impl Window {
        fn new(value: u8) -> Self {
            Self::with_tokens(value, "")
        }

        fn with_tokens(value: u8, tokens: &str) -> Self {
            let mut window = Self {
                ctx: context(appearance_with(tokens)),
                value,
                disabled_reason: None,
                has_dialog: false,
            };
            window.run(vec![]);
            window
        }

        fn run(&mut self, events: Vec<Event>) -> SliderOutput {
            let input = RawInput {
                events,
                ..window_input()
            };
            let mut is_changed = false;
            let mut output = frame(&self.ctx, input, |ui| {
                if self.has_dialog {
                    let dialog = Overlay {
                        id: Id::unique("dialog"),
                        name: "dialog",
                        kind: OverlayKind::Dialog,
                        place: OverlayPlace::Below {
                            control: PLACE,
                            gap: 100.0,
                        },
                        size: vec2(20.0, 20.0),
                    };
                    OverlayHost::show(ui, dialog, |_| {});
                }
                let mut ui = ui.new_child(UiBuilder::new().max_rect(PLACE));
                let output = Slider::new("Volume", &mut self.value, 0..=100, 1)
                    .disabled_reason(self.disabled_reason)
                    .show(&mut ui);
                is_changed |= output.response.changed();
                output
            });
            if is_changed {
                output.response.mark_changed();
            }
            output
        }

        fn values_after_each(&mut self, events: impl IntoIterator<Item = Event>) -> Vec<u8> {
            events
                .into_iter()
                .map(|event| {
                    self.run(vec![event]);
                    self.value
                })
                .collect()
        }
    }

    fn thumb_center_at(percent: f32) -> Pos2 {
        let center_at_start = PLACE.left() + THUMB_WIDTH / 2.0;
        pos2(center_at_start + percent * POINTS_PER_PERCENT, ROW_CENTER)
    }

    fn moved(position: Pos2) -> Event {
        Event::PointerMoved(position)
    }

    fn button(button: PointerButton, pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn down(position: Pos2) -> Event {
        button(PointerButton::Primary, position, true)
    }

    fn up(position: Pos2) -> Event {
        button(PointerButton::Primary, position, false)
    }

    fn key_press(name: Key) -> Event {
        key(name, true, Modifiers::NONE)
    }

    #[test]
    fn given_value_when_shown_then_parts_have_sizes_of_the_design() {
        let slider = Window::new(40).run(vec![]);

        assert_eq!(
            slider.track,
            Rect::from_min_size(pos2(20.0, 33.0), vec2(212.0, 2.0))
        );
        assert_eq!(
            slider.thumb,
            Rect::from_center_size(thumb_center_at(40.0), vec2(12.0, 20.0))
        );
        assert_eq!(slider.response.rect.height(), 28.0);
        assert_eq!(slider.state, State::Default);
    }

    #[test]
    fn given_window_without_focus_when_shown_then_gray_parts() {
        let ctx = context(appearance_with(""));

        let fills = fills_without_focus(&ctx, vec![], |ui| {
            let mut ui = ui.new_child(UiBuilder::new().max_rect(PLACE));
            Slider::new("Volume", &mut 40, 0..=100, 1).show(&mut ui);
        });

        let color = |role| appearance_with("").color(role, Focus::Focused);
        let filled_track =
            Rect::from_min_max(pos2(20.0, 32.0), pos2(thumb_center_at(40.0).x, 36.0));
        let thumb = Rect::from_center_size(thumb_center_at(40.0), vec2(12.0, 20.0));
        assert!(fills.contains(&(filled_track, color(Role::BorderStrong))));
        assert!(fills.contains(&(thumb, color(Role::Fill))));
    }

    #[test]
    fn given_ends_of_the_range_when_shown_then_thumb_stays_on_the_track() {
        let [first, last] = [0, 100].map(|value| Window::new(value).run(vec![]).thumb);

        assert_eq!((first.left(), last.right()), (20.0, 232.0));
    }

    #[test]
    fn given_press_on_the_track_when_moved_then_value_follows_to_the_release() {
        let mut window = Window::new(40);
        let below_slider = pos2(thumb_center_at(30.0).x, 300.0);
        let right_of_slider = pos2(600.0, 300.0);

        let values = window.values_after_each([
            moved(thumb_center_at(70.0)),
            down(thumb_center_at(70.0)),
            moved(thumb_center_at(80.0)),
            moved(below_slider),
            moved(right_of_slider),
            up(right_of_slider),
            moved(thumb_center_at(20.0)),
        ]);

        assert_eq!(values, [40, 70, 80, 30, 100, 100, 100]);
    }

    #[test]
    fn given_press_beside_the_center_of_the_thumb_when_moved_then_thumb_does_not_jump() {
        let mut window = Window::new(40);
        let beside_center = thumb_center_at(40.0) + vec2(5.0, 0.0);

        let values = window.values_after_each([
            moved(beside_center),
            down(beside_center),
            moved(beside_center + vec2(20.0, 0.0)),
        ]);

        assert_eq!(values, [40, 40, 50]);
    }

    #[test]
    fn given_mouse_when_used_then_state_of_each_frame() {
        let mut window = Window::new(40);
        let edge_of_row = pos2(100.0, 21.0);

        let states = [
            moved(edge_of_row),
            down(edge_of_row),
            moved(pos2(600.0, 300.0)),
            up(pos2(600.0, 300.0)),
            moved(edge_of_row),
            Event::PointerGone,
        ]
        .map(|event| window.run(vec![event]).state);

        assert_eq!(
            states,
            [
                State::Hover,
                State::Pressed,
                State::Pressed,
                State::Default,
                State::Hover,
                State::Default
            ]
        );
    }

    #[test]
    fn given_other_button_when_pressed_then_value_stays() {
        let mut window = Window::new(40);

        let values = window.values_after_each([
            moved(thumb_center_at(70.0)),
            button(PointerButton::Secondary, thumb_center_at(70.0), true),
            moved(thumb_center_at(80.0)),
        ]);

        assert_eq!(values, [40; 3]);
    }

    #[test]
    fn given_held_thumb_when_disabled_or_covered_then_value_stays() {
        let changes: [fn(&mut Window, bool); 2] = [
            |window, is_on| window.disabled_reason = is_on.then_some("No sound device."),
            |window, is_on| window.has_dialog = is_on,
        ];
        for change in changes {
            let mut window = Window::new(40);
            window.values_after_each([moved(thumb_center_at(40.0)), down(thumb_center_at(40.0))]);

            change(&mut window, true);
            window.run(vec![]);
            window.run(vec![moved(thumb_center_at(60.0))]);
            change(&mut window, false);
            window.run(vec![]);
            let slider = window.run(vec![moved(thumb_center_at(80.0))]);

            assert_eq!(window.value, 40);
            assert_ne!(slider.state, State::Pressed);
        }
    }

    #[test]
    fn given_focus_when_keys_pressed_then_steps_of_the_design() {
        let mut window = Window::new(40);
        let without_focus = window.values_after_each([key_press(Key::ArrowRight)]);
        window.run(vec![key_press(Key::Tab)]);

        let values = window.values_after_each([
            key_press(Key::ArrowRight),
            key_press(Key::ArrowUp),
            key_press(Key::ArrowLeft),
            key_press(Key::ArrowDown),
            key(Key::ArrowRight, true, Modifiers::SHIFT),
            key(Key::ArrowDown, true, Modifiers::SHIFT),
            key_press(Key::End),
            key_press(Key::ArrowRight),
            key_press(Key::Home),
            key(Key::ArrowLeft, true, Modifiers::SHIFT),
            key(Key::ArrowRight, true, Modifiers::CTRL),
        ]);

        assert_eq!(without_focus, [40]);
        assert_eq!(values, [41, 42, 41, 40, 50, 40, 100, 100, 0, 0, 0]);
    }

    #[test]
    fn given_input_when_value_changes_then_changed_only_in_that_frame() {
        let mut window = Window::new(99);
        window.run(vec![key_press(Key::Tab)]);

        let changes = [Key::ArrowRight, Key::ArrowRight, Key::ArrowLeft]
            .map(|pressed| window.run(vec![key_press(pressed)]).response.changed());

        assert_eq!(changes, [true, false, true]);
    }

    #[test]
    fn given_disabled_slider_when_used_then_value_stays_and_no_stop() {
        let mut window = Window::new(40);
        window.disabled_reason = Some("No sound device.");
        window.run(vec![]);

        window.values_after_each([
            key_press(Key::Tab),
            key_press(Key::ArrowRight),
            moved(thumb_center_at(70.0)),
        ]);
        let slider = window.run(vec![down(thumb_center_at(70.0))]);

        assert_eq!((window.value, slider.state), (40, State::Disabled));
        assert_eq!(window.ctx.memory(|memory| memory.focused()), None);
    }

    #[test]
    fn given_each_scale_when_shown_then_parts_on_full_display_pixels() {
        for scale in ["1.25", "1.5", "2"] {
            let mut window = Window::with_tokens(33, &format!("scale: {scale}"));
            let factor = window.ctx.pixels_per_point();
            let slider = window.run(vec![]);
            for rect in [slider.track, slider.thumb] {
                for edge in [rect.left(), rect.right(), rect.top(), rect.bottom()] {
                    let pixels = edge * factor;
                    assert!((pixels - pixels.round()).abs() < 1e-3, "{scale}: {pixels}");
                }
            }
            let below = slider.response.rect.bottom() - slider.thumb.bottom();
            let above = slider.thumb.top() - slider.response.rect.top();
            assert!((above - below).abs() * factor < 1.01, "{scale}");
        }
    }

    #[test]
    fn given_steps_when_mouse_moves_then_values_on_steps_and_the_end() {
        let range = SteppedRange::new(1.0..=11.0, 3.0);

        let values = [0.0, 0.1, 0.2, 0.9, 0.97, 1.0]
            .map(|fraction| range.nearest_selectable_value(fraction));

        assert_eq!(values, [1.0, 1.0, 4.0, 10.0, 11.0, 11.0]);
        assert_eq!(range.moved_by_steps(11.0, -1.0), 8.0);
        assert_eq!(range.moved_by_steps(40.0, -1.0), 8.0);
    }

    #[test]
    fn given_small_steps_when_repeated_then_no_error_adds_up() {
        let range = SteppedRange::new(0.0..=1.0, 0.1);
        let value = (0..7).fold(0.0, |value, _| range.moved_by_steps(value, 1.0));
        assert_eq!(value, 7.0 * 0.1);

        let range = SteppedRange::new(0.0_f32..=1000.0, 0.1);
        let value = (0..3000).fold(0.0_f32, |value, _| {
            range.moved_by_steps(f64::from(value), 1.0) as f32
        });
        assert_eq!(value, 300.0);
    }

    #[test]
    fn given_value_off_its_step_by_the_largest_rounding_error_when_moved_then_on_the_step() {
        let range = SteppedRange::new(0.0..=10.0, 1.0);

        assert_eq!(range.moved_by_steps(0.001, 0.0), 0.0);
    }

    #[test]
    fn given_range_with_one_value_or_without_values_when_used_then_only_its_start() {
        for end in [5.0, 2.0, f64::NAN] {
            let range = SteppedRange::new(5.0..=end, 0.1);
            assert_eq!(range.fraction_at(3.0), 0.0);
            assert_eq!(range.nearest_selectable_value(0.7), 5.0);
            assert_eq!(range.moved_by_steps(5.0, 1.0), 5.0);
        }
    }

    #[test]
    fn given_step_that_is_not_positive_when_used_then_only_the_start_and_the_end() {
        for step in [0.0, -1.0, f64::NAN] {
            let range = SteppedRange::new(2.0..=6.0, step);

            let values =
                [0.0, 0.4, 0.6, 1.0].map(|fraction| range.nearest_selectable_value(fraction));

            assert_eq!(values, [2.0, 2.0, 6.0, 6.0], "{step}");
            assert_eq!(range.moved_by_steps(2.0, 1.0), 6.0, "{step}");
            assert_eq!(range.moved_by_steps(6.0, -1.0), 2.0, "{step}");
        }
    }

    #[test]
    fn given_empty_range_when_shown_and_used_then_no_panic_and_thumb_at_the_start() {
        let ctx = context(appearance_with(""));
        let mut value = 7_u8;
        let [first, last] = [9, 1];
        let mut show = |events| {
            let input = RawInput {
                events,
                ..window_input()
            };
            frame(&ctx, input, |ui| {
                let mut ui = ui.new_child(UiBuilder::new().max_rect(PLACE));
                Slider::new("Volume", &mut value, first..=last, 0).show(&mut ui)
            })
        };

        let slider = show(vec![]);
        show(vec![key_press(Key::Tab)]);
        show(vec![key_press(Key::ArrowRight)]);

        assert_eq!(slider.thumb.left(), PLACE.left());
        assert_eq!(value, 9);
    }

    fn show_with_value_text(value: i32, width: Option<f32>) -> SliderOutput {
        let ctx = context(appearance_with(""));
        frame(&ctx, window_input(), |ui| {
            let mut ui = ui.new_child(UiBuilder::new().max_rect(PLACE));
            let mut value = value;
            let to_text = |value| format!("{value} %");
            let mut slider = Slider::new("Volume", &mut value, 0..=100, 1).value_text(&to_text);
            if let Some(width) = width {
                slider = slider.width(width);
            }
            slider.show(&mut ui)
        })
    }

    fn value_text_of(value: i32) -> Rect {
        show_with_value_text(value, None).value_text.unwrap()
    }

    #[test]
    fn given_value_text_when_value_changes_then_track_keeps_its_width() {
        let [track, track_at_end] = [1, 100].map(|value| show_with_value_text(value, None).track);
        let [short, long] = [1, 100].map(value_text_of);

        assert_eq!(track, track_at_end);
        assert!(short.width() < long.width());
        for text in [short, long] {
            assert_eq!(text.left(), track.right() + 8.0);
            assert_eq!(text.height(), 20.0);
        }
        assert!((PLACE.right() - long.right()).abs() < 1.0);
    }

    #[test]
    fn given_narrow_and_wide_digits_when_shown_then_texts_have_equal_widths() {
        let [narrow, wide] = [11, 88].map(|value| value_text_of(value).width());

        assert_eq!(narrow, wide);
    }

    #[test]
    fn given_small_width_when_shown_then_slider_is_96_points_wide() {
        let track_width = |width| show_with_value_text(1, Some(width)).track.width();

        assert_eq!(track_width(10.0), 96.0);
        assert_eq!(track_width(120.0), 120.0);
    }

    #[test]
    fn given_value_outside_the_range_when_shown_then_value_stays() {
        let mut window = Window::new(200);

        let slider = window.run(vec![]);

        assert_eq!((window.value, slider.thumb.right()), (200, 232.0));
    }
}
