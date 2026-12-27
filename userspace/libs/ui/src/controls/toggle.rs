use egui::{Painter, Rect, Response, Ui, Vec2, WidgetInfo, pos2, vec2};
use muffin_theme::{Length, Role};

use super::Look;
use super::label::Label;
use super::placement::{allocate_on_full_pixels, left_center_rect};
use super::selection_control::{ControlText, paint_frame};
use crate::states::{Control, Element, State};
use crate::style;
use crate::writing::TextKind;

const DESIGN_TRACK_SIZE: Vec2 = vec2(32.0, 16.0);
const DESIGN_THUMB_INSET: f32 = 3.0;
const TRACK_ASPECT_RATIO: f32 = DESIGN_TRACK_SIZE.x / DESIGN_TRACK_SIZE.y;
const THUMB_INSET_RATIO: f32 = DESIGN_THUMB_INSET / DESIGN_TRACK_SIZE.y;

#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the toggle to the window"]
pub struct Toggle<'a> {
    text: ControlText<'a>,
    has_full_width: bool,
}

impl<'a> Toggle<'a> {
    pub const fn new(label: &'a str) -> Self {
        Self {
            text: ControlText::new(label),
            has_full_width: false,
        }
    }

    /// The label is at the left end of the available width, and the track is at the
    /// right end. A press between them also changes the value.
    pub const fn full_width(mut self) -> Self {
        self.has_full_width = true;
        self
    }

    pub const fn disabled(mut self, reason: &'a str) -> Self {
        self.text = self.text.disabled(reason);
        self
    }

    pub fn width_with_full_label(self, ui: &Ui) -> f32 {
        let toggle = Self {
            has_full_width: false,
            ..self
        };
        toggle.lay_out(ui, f32::INFINITY).target_size.x
    }

    pub fn show(self, ui: &mut Ui, is_on: &mut bool) -> Response {
        let layout = self.lay_out(ui, ui.available_width());
        let (id, target) = allocate_on_full_pixels(ui, layout.target_size);
        let mut control = Control::new(id, target)
            .enabled(self.text.is_enabled())
            .act_on_press(ui);
        if control.is_activated {
            *is_on = !*is_on;
            control.response.mark_changed();
        }
        if ui.is_rect_visible(target) {
            layout.paint(ui.painter(), target, *is_on, Look::from(&control));
        }
        self.text.show_reason_tooltip(ui, &control.response);
        self.text.record(ui.ctx(), TextKind::Toggle, control.state);
        control.response.widget_info(|| WidgetInfo {
            selected: Some(*is_on),
            ..self.text.widget_info(egui::Role::Switch, control.state)
        });
        control.response
    }

    pub fn show_picture(self, ui: &mut Ui, is_on: bool, look: Look) -> Rect {
        let layout = self.lay_out(ui, ui.available_width());
        let (_, place) = allocate_on_full_pixels(ui, layout.target_size);
        layout.paint(ui.painter(), place, is_on, look);
        place
    }

    fn lay_out(self, ui: &Ui, available_width: f32) -> ToggleLayout {
        let appearance = style::appearance(ui.ctx());
        let track_height = appearance.length(Length::SizeCheck);
        let track_size = vec2(TRACK_ASPECT_RATIO * track_height, track_height);
        let gap_and_track_width = appearance.length(Length::Space8) + track_size.x;
        let label = Label::lay_out(
            ui.ctx(),
            self.text.label,
            available_width - gap_and_track_width,
        );
        let min_width = label.width_on_full_pixels(appearance.scale()) + gap_and_track_width;
        let width = if self.has_full_width {
            min_width.max(available_width)
        } else {
            min_width
        };
        ToggleLayout {
            label,
            track_size,
            target_size: vec2(width, appearance.length(Length::SizeRow)),
        }
    }
}

struct ToggleLayout {
    label: Label,
    track_size: Vec2,
    target_size: Vec2,
}

impl ToggleLayout {
    fn paint(self, painter: &Painter, target: Rect, is_on: bool, look: Look) {
        let ctx = painter.ctx();
        let appearance = style::appearance(ctx);
        let right_end = target.with_min_x(target.right() - self.track_size.x);
        let track = left_center_rect(painter, right_end, self.track_size);
        paint_frame(painter, track, is_on, look);

        let inset = appearance.scale().round(track.height() * THUMB_INSET_RATIO);
        let thumb_side = track.height() - 2.0 * inset;
        let thumb_left = if is_on {
            track.right() - inset - thumb_side
        } else {
            track.left() + inset
        };
        let thumb = Rect::from_min_size(
            pos2(thumb_left, track.top() + inset),
            Vec2::splat(thumb_side),
        );
        let thumb_color = style::color(ctx, thumb_role(is_on, look.state()));
        painter.rect_filled(thumb, appearance.corner_radius(), thumb_color);

        let label_role = Element::NoFill.text_role(look.state());
        self.label.paint(painter, target, label_role);
    }
}

const fn thumb_role(is_on: bool, state: State) -> Role {
    match (is_on, state) {
        (false, State::Default | State::Hover | State::Pressed) => Role::BorderStrong,
        (true, _) | (false, State::Disabled) => Element::Accent.text_role(state),
    }
}

#[cfg(test)]
mod tests {
    use egui::{Context, Event, Key, Pos2, Shape};
    use muffin_settings::Scale;

    use super::super::testing::{
        assert_near, context_with_scale, first_label, key_down, key_up, mouse, painted,
        painted_rects, run, run_and_paint,
    };
    use super::*;
    use crate::style::tests::{WINDOW, appearance_with, context};

    struct WindowWithFullWidthToggle {
        ctx: Context,
        is_on: bool,
    }

    impl WindowWithFullWidthToggle {
        fn after_first_frame() -> Self {
            let mut window = Self {
                ctx: context(appearance_with("")),
                is_on: false,
            };
            window.run(vec![]);
            window
        }

        fn run(&mut self, events: Vec<Event>) -> Response {
            run(&self.ctx, events, |ui| {
                Toggle::new("Quiet mode")
                    .full_width()
                    .show(ui, &mut self.is_on)
            })
        }
    }

    #[test]
    fn given_press_on_each_part_when_button_goes_down_then_value_changes_one_time() {
        let mut window = WindowWithFullWidthToggle::after_first_frame();
        let row = window.run(vec![]).rect;
        let mut is_on = false;

        for x in [10.0, row.center().x, row.right() - 1.0] {
            is_on = !is_on;
            let place = pos2(x, 1.0);
            assert!(window.run(mouse(place, true)).changed(), "{place}");
            assert_eq!(window.is_on, is_on, "{place}");
            assert!(!window.run(mouse(place, false)).changed(), "{place}");
            assert_eq!(window.is_on, is_on, "{place}");
        }
        assert_eq!(window.ctx.memory(|memory| memory.focused()), None);
    }

    #[test]
    fn given_press_when_frame_drawn_then_thumb_is_at_the_other_side_in_that_frame() {
        let mut window = WindowWithFullWidthToggle::after_first_frame();
        let center = window.run(vec![]).rect.center();

        for is_on in [true, false] {
            let (_, shapes) = run_and_paint(&window.ctx, mouse(center, true), |ui| {
                let toggle = Toggle::new("Quiet mode").full_width();
                toggle.show(ui, &mut window.is_on);
            });
            let (track, thumb) = track_and_thumb(&shapes);

            assert_eq!(window.is_on, is_on);
            let distances = [thumb.left() - track.left(), track.right() - thumb.right()];
            let expected = if is_on { [19.0, 3.0] } else { [3.0, 19.0] };
            assert_eq!(distances, expected, "is_on={is_on}");
            window.run(mouse(center, false));
        }
    }

    #[test]
    fn given_focus_when_space_goes_down_then_value_changes_one_time() {
        let mut window = WindowWithFullWidthToggle::after_first_frame();
        window.run(key_down(Key::Tab));

        assert!(window.run(key_down(Key::Space)).changed());
        assert!(!window.run(key_up(Key::Space)).changed());
        assert!(window.is_on);
        assert!(!window.run(key_down(Key::Enter)).changed());
        assert!(window.is_on);
    }

    #[test]
    fn given_disabled_when_pressed_and_tab_then_value_stays_and_no_stop() {
        let ctx = context(appearance_with(""));
        let mut is_on = false;
        let mut run_frame = |events| {
            run(&ctx, events, |ui| {
                let toggle = Toggle::new("Bluetooth").disabled("The computer has no Bluetooth.");
                toggle.show(ui, &mut is_on).rect.center()
            })
        };
        let center = run_frame(vec![]);

        run_frame(mouse(center, true));
        run_frame(mouse(center, false));
        run_frame(key_down(Key::Tab));

        assert_eq!(ctx.memory(|memory| memory.focused()), None);
        assert!(!is_on);
    }

    fn track_and_thumb(shapes: &[Shape]) -> (Rect, Rect) {
        let rects: Vec<_> = painted_rects(shapes).map(|shape| shape.rect).collect();
        let [track, thumb] = rects[..] else {
            panic!("{rects:?} is not a track and a thumb");
        };
        (track, thumb)
    }

    struct PlacesInDisplayPixels {
        target: Rect,
        track: Rect,
        thumb: Rect,
        label_min: Pos2,
    }

    fn places(toggle: Toggle, is_on: bool, scale: Scale) -> PlacesInDisplayPixels {
        let ctx = context_with_scale(scale);
        let mut target = Rect::NOTHING;
        let shapes = painted(&ctx, |ui| {
            target = toggle.show(ui, &mut { is_on }).rect;
        });
        let (track, thumb) = track_and_thumb(&shapes);
        let factor = scale.factor();
        PlacesInDisplayPixels {
            target: target * factor,
            track: track * factor,
            thumb: thumb * factor,
            label_min: first_label(&shapes).rect.min * factor,
        }
    }

    #[test]
    fn given_scale_when_drawn_then_thumb_has_the_same_distance_to_three_edges() {
        for (scale, height, side, distance) in [
            (Scale::Percent100, 16.0, 10.0, 3.0),
            (Scale::Percent125, 20.0, 12.0, 4.0),
            (Scale::Percent200, 32.0, 20.0, 6.0),
        ] {
            for is_on in [false, true] {
                let toggle = Toggle::new("Quiet mode");
                let PlacesInDisplayPixels { track, thumb, .. } = places(toggle, is_on, scale);
                let distance_to_end = if is_on {
                    track.right() - thumb.right()
                } else {
                    thumb.left() - track.left()
                };
                let message = format!("{scale:?}, is_on={is_on}");
                assert_near(track.width(), 2.0 * height, &message);
                assert_near(track.height(), height, &message);
                assert_near(thumb.width(), side, &message);
                assert_near(thumb.height(), side, &message);
                assert_near(distance_to_end, distance, &message);
                assert_near(thumb.top() - track.top(), distance, &message);
            }
        }
    }

    #[test]
    fn given_width_when_drawn_then_label_at_the_left_and_track_at_the_right() {
        let toggle = Toggle::new("Quiet mode");
        let full = places(toggle.full_width(), true, Scale::Percent100);
        assert_eq!(
            full.target,
            Rect::from_min_size(Pos2::ZERO, vec2(WINDOW.x, 28.0))
        );
        assert_eq!(full.track.right_top(), pos2(WINDOW.x, 6.0));
        assert_eq!(full.label_min, pos2(0.0, 4.0));

        let narrow = places(toggle, true, Scale::Percent100);
        assert_eq!(narrow.target.height(), 28.0);
        assert_eq!(narrow.track.right(), narrow.target.right());
        assert_eq!(narrow.label_min.x, narrow.target.left());
        assert!(narrow.target.width() < 160.0, "{}", narrow.target);
    }

    #[test]
    fn given_scale_when_drawn_then_full_gap_between_label_and_track() {
        for scale in [Scale::Percent100, Scale::Percent125, Scale::Percent175] {
            for label in ["Wi-Fi", "Bluetooth", "Quiet mode", "Reduce motion"] {
                let ctx = context_with_scale(scale);
                let shapes = painted(&ctx, |ui| {
                    Toggle::new(label).show(ui, &mut false);
                });
                let (track, _) = track_and_thumb(&shapes);
                let gap = track.left() - first_label(&shapes).rect.right();
                assert!((7.99..9.0).contains(&gap), "{scale:?}: {label}: {gap}");
            }
        }
    }

    #[test]
    fn given_long_label_when_drawn_then_track_stays_in_its_place() {
        let ctx = context(appearance_with(""));
        let label = "Show the notifications of each application";
        let width = run(&ctx, vec![], |ui| {
            ui.set_max_width(120.0);
            Toggle::new(label).show(ui, &mut false).rect.width()
        });

        assert!((100.0..=120.0).contains(&width), "{width}");
    }

    #[test]
    fn given_each_value_when_drawn_then_thumb_has_the_role_of_the_design() {
        let ctx = context(appearance_with(""));
        let color = |role| style::color(&ctx, role);
        let thumb_color = |is_on, state| {
            let look = Look::new(state, false);
            let shapes = painted(&ctx, |ui| {
                Toggle::new("Quiet mode").show_picture(ui, is_on, look);
            });
            painted_rects(&shapes)
                .last()
                .expect("the thumb is a rectangle")
                .fill
        };

        assert_eq!(
            thumb_color(false, State::Default),
            color(Role::BorderStrong)
        );
        assert_eq!(
            thumb_color(false, State::Pressed),
            color(Role::BorderStrong)
        );
        assert_eq!(thumb_color(true, State::Hover), color(Role::OnAccent));
        for is_on in [false, true] {
            assert_eq!(
                thumb_color(is_on, State::Disabled),
                color(Role::TextDisabled)
            );
        }
    }
}
