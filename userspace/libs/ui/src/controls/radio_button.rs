use egui::{Id, Painter, Rect, Response, Ui, Vec2, WidgetInfo, pos2, vec2};
use muffin_theme::Length;

use super::Look;
use super::placement::allocate_on_full_pixels;
use super::selection_control::{ControlText, FrameRoles, LabelAfterFrame, frame_square};
use crate::states::{Control, Element, Interaction, State};
use crate::writing::TextKind;
use crate::{dashed, focus_ring, style};

const DESIGN_CIRCLE_DIAMETER: f32 = 16.0;
const DESIGN_DOT_DIAMETER: f32 = 6.0;
const DOT_INSET_RATIO: f32 =
    (DESIGN_CIRCLE_DIAMETER - DESIGN_DOT_DIAMETER) / 2.0 / DESIGN_CIRCLE_DIAMETER;

#[derive(Debug, Clone, Copy)]
pub struct RadioOption<'a, T> {
    value: T,
    text: ControlText<'a>,
}

impl<'a, T> RadioOption<'a, T> {
    pub const fn new(value: T, label: &'a str) -> Self {
        Self {
            value,
            text: ControlText::new(label),
        }
    }

    #[must_use]
    pub fn disabled(mut self, reason: &'a str) -> Self {
        self.text = self.text.disabled(reason);
        self
    }

    pub fn show_picture(&self, ui: &mut Ui, is_on: bool, look: Look) -> Rect {
        let label = LabelAfterFrame::lay_out(ui, self.text.label);
        let (_, place) = allocate_on_full_pixels(ui, label.target_size());
        paint(ui.painter(), label, place, is_on, look);
        place
    }
}

#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the group to the window"]
pub struct RadioGroup<'a, T> {
    options: &'a [RadioOption<'a, T>],
    disabled_reason: Option<&'a str>,
}

impl<'a, T: PartialEq + Clone> RadioGroup<'a, T> {
    /// Each option has a different value.
    pub const fn new<const COUNT: usize>(options: &'a [RadioOption<'a, T>; COUNT]) -> Self {
        const {
            assert!(COUNT > 0, "one option of a radio group is always on");
        }
        Self {
            options,
            disabled_reason: None,
        }
    }

    /// An option with its own reason keeps that reason.
    pub const fn disabled(mut self, reason: &'a str) -> Self {
        self.disabled_reason = Some(reason);
        self
    }

    /// If no option has the value `selected`, the group turns on its first enabled
    /// option, or its first option if all options are disabled.
    ///
    /// `Response::rect` is the place of the group. `Response::request_focus`
    /// gives the focus to the option at which `Tab` stops: the option that is on,
    /// or the first enabled option if that option is disabled.
    pub fn show(self, ui: &mut Ui, selected: &mut T) -> Response {
        let labels: Vec<_> = self
            .options
            .iter()
            .map(|option| LabelAfterFrame::lay_out(ui, option.text.label))
            .collect();
        let column_size = labels.iter().fold(Vec2::ZERO, |size, label| {
            let row = label.target_size();
            vec2(size.x.max(row.x), size.y + row.y)
        });
        let (id, place) = allocate_on_full_pixels(ui, column_size);
        let mut next_top = place.top();
        let targets = labels.iter().map(|label| {
            let target = Rect::from_min_size(pos2(place.left(), next_top), label.target_size());
            next_top = target.bottom();
            target
        });

        let previous_index = self
            .index_of(selected)
            .or_else(|| self.first_enabled_index())
            .unwrap_or(0);
        let mut controls = self.add_controls(ui, id, targets, previous_index);
        let current_index = controls
            .iter()
            .position(Interaction::is_selected_by_user)
            .unwrap_or(previous_index);
        let value = &self.options[current_index].value;
        if value != selected {
            *selected = value.clone();
            controls[current_index].response.mark_changed();
        }
        let is_enabled = |control: &Interaction| control.state != State::Disabled;
        let is_current_enabled = is_enabled(&controls[current_index]);
        if is_current_enabled && controls.iter().any(|control| control.has_focus) {
            // A press or the program can turn on an option that does not have the
            // focus. The next arrow key must start at the option that is on.
            move_focus_to(&mut controls, current_index);
        }

        for (index, ((option, label), control)) in
            self.options.iter().zip(labels).zip(&controls).enumerate()
        {
            let is_on = index == current_index;
            let target = control.response.rect;
            if ui.is_rect_visible(target) {
                paint(ui.painter(), label, target, is_on, Look::from(control));
            }
            let text = self.text_with_group_reason(option);
            text.show_reason_tooltip(ui, &control.response);
            text.record(ui.ctx(), TextKind::RadioButton, control.state);
            control.response.widget_info(|| WidgetInfo {
                selected: Some(is_on),
                ..text.widget_info(egui::Role::RadioButton, control.state)
            });
        }

        let tab_stop_index = if is_current_enabled {
            current_index
        } else {
            controls
                .iter()
                .position(is_enabled)
                .unwrap_or(current_index)
        };
        controls
            .swap_remove(tab_stop_index)
            .response
            .with_new_rect(place)
    }

    fn text_with_group_reason(&self, option: &RadioOption<'a, T>) -> ControlText<'a> {
        option.text.with_fallback_reason(self.disabled_reason)
    }

    fn index_of(&self, value: &T) -> Option<usize> {
        self.options
            .iter()
            .position(|option| option.value == *value)
    }

    fn first_enabled_index(&self) -> Option<usize> {
        self.options
            .iter()
            .position(|option| self.text_with_group_reason(option).is_enabled())
    }

    fn add_controls(
        &self,
        ui: &Ui,
        group: Id,
        targets: impl Iterator<Item = Rect>,
        previous_index: usize,
    ) -> Vec<Interaction> {
        self.options
            .iter()
            .zip(targets)
            .enumerate()
            .map(|(index, (option, target))| {
                Control::new(group.with(index), target)
                    .enabled(self.text_with_group_reason(option).is_enabled())
                    .in_group(group, index == previous_index)
                    .act_on_press(ui)
            })
            .collect()
    }
}

fn move_focus_to(controls: &mut [Interaction], target_index: usize) {
    for (index, control) in controls.iter_mut().enumerate() {
        let is_target = index == target_index;
        if is_target && !control.has_focus {
            control.response.request_focus();
        }
        control.has_focus = is_target;
    }
}

fn paint(painter: &Painter, label: LabelAfterFrame, target: Rect, is_on: bool, look: Look) {
    let ctx = painter.ctx();
    let square = frame_square(painter, target);
    let (center, radius) = (square.center(), square.width() / 2.0);
    match FrameRoles::of_enabled(is_on, look.state()) {
        Some(roles) => {
            // If we paint the outline as a line around the fill, the surface
            // shows between the soft edges of the line and of the fill. Thus we
            // paint the outline as a full circle below the fill.
            let line_width = style::appearance(ctx).length(Length::LineWidth);
            painter.circle_filled(center, radius, style::color(ctx, roles.outline()));
            painter.circle_filled(center, radius - line_width, style::color(ctx, roles.fill()));
        }
        None => dashed::circle(painter, center, radius),
    }
    if is_on {
        // We round the inset because the dot then has the same full number of display
        // pixels around it on each side.
        let inset = style::appearance(ctx)
            .scale()
            .round(square.width() * DOT_INSET_RATIO);
        let color = style::color(ctx, Element::Accent.text_role(look.state()));
        painter.circle_filled(center, radius - inset, color);
    }
    if look.has_focus() {
        focus_ring::around_circle(painter, center, radius);
    }
    label.paint(painter, target, look.state());
}

#[cfg(test)]
mod tests {
    use egui::epaint::CircleShape;
    use egui::{Context, Event, Key, Modifiers, Pos2, ScrollArea, Shape};
    use muffin_settings::Scale;
    use muffin_theme::Role;

    use super::super::checkbox::Checkbox;
    use super::super::testing::{
        assert_near, context_with_scale, first_label, key, key_down, key_up, mouse, painted, run,
    };
    use super::*;
    use crate::style::tests::{appearance_with, context};

    const ROW_HEIGHT: f32 = 28.0;
    const CHECKBOX_ROW: usize = 3;

    struct WindowWithGroupAndCheckbox {
        ctx: Context,
        options: [RadioOption<'static, char>; 3],
        selected: char,
    }

    impl WindowWithGroupAndCheckbox {
        fn after_first_frame(selected: char) -> Self {
            let mut window = Self {
                ctx: context(appearance_with("")),
                options: [
                    RadioOption::new('S', "Small"),
                    RadioOption::new('M', "Medium"),
                    RadioOption::new('L', "Large"),
                ],
                selected,
            };
            window.run_and_get_change(vec![]);
            window
        }

        fn run_and_get_change(&mut self, events: Vec<Event>) -> bool {
            let Self {
                ctx,
                options,
                selected,
            } = self;
            run(ctx, events, |ui| {
                let response = RadioGroup::new(options).show(ui, selected);
                Checkbox::new("Images").show(ui, &mut false);
                response.changed()
            })
        }

        fn tap_key_and_get_change(&mut self, key: Key) -> bool {
            let is_changed = self.run_and_get_change(key_down(key));
            assert!(!self.run_and_get_change(key_up(key)));
            is_changed
        }

        fn click(&mut self, row: usize) {
            self.run_and_get_change(mouse(center(row), true));
            assert!(!self.run_and_get_change(mouse(center(row), false)));
        }

        fn focused_row(&self) -> Option<usize> {
            let control = self.ctx.memory(|memory| memory.focused())?;
            let rect = self.ctx.read_response(control)?.rect;
            Some((rect.top() / ROW_HEIGHT) as usize)
        }
    }

    fn center(row: usize) -> Pos2 {
        pos2(8.0, (row as f32 + 0.5) * ROW_HEIGHT)
    }

    #[test]
    fn given_press_on_option_when_button_goes_down_then_only_this_option_is_on() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('M');

        assert!(window.run_and_get_change(mouse(center(2), true)));
        assert_eq!(window.selected, 'L');
        assert!(!window.run_and_get_change(mouse(center(2), false)));
        assert_eq!(window.selected, 'L');

        let press_on_selected = mouse(center(2), true);
        assert!(!window.run_and_get_change(press_on_selected));
        window.run_and_get_change(mouse(center(2), false));
        assert_eq!(window.selected, 'L');
        assert_eq!(window.focused_row(), None);
    }

    #[test]
    fn given_press_at_the_end_of_a_label_when_button_goes_down_then_option_is_on() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('S');
        let mut group = Rect::NOTHING;
        run(&window.ctx, vec![], |ui| {
            group = RadioGroup::new(&window.options).show(ui, &mut 'S').rect;
        });

        let end_of_longest_label = pos2(group.right() - 2.0, center(1).y);
        window.run_and_get_change(mouse(end_of_longest_label, true));

        assert!(group.width() > 60.0, "{group}");
        assert_eq!(window.selected, 'M');
    }

    #[test]
    fn given_press_at_the_edge_when_cursor_moves_in_the_same_frame_then_neighbor_stays_off() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('L');
        let mut events = mouse(pos2(8.0, ROW_HEIGHT - 1.0), true);
        events.push(Event::PointerMoved(pos2(8.0, ROW_HEIGHT + 1.0)));

        window.run_and_get_change(events);
        assert_eq!(window.selected, 'S');
        window.run_and_get_change(mouse(pos2(8.0, ROW_HEIGHT + 1.0), false));
        assert_eq!(window.selected, 'S');
    }

    #[test]
    fn given_focus_when_arrow_keys_then_selection_moves_and_stops_at_the_ends() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('M');
        assert!(!window.tap_key_and_get_change(Key::Tab));
        assert_eq!((window.selected, window.focused_row()), ('M', Some(1)));

        for (key, is_changed, selected, row) in [
            (Key::ArrowDown, true, 'L', 2),
            (Key::ArrowDown, false, 'L', 2),
            (Key::ArrowUp, true, 'M', 1),
            (Key::ArrowLeft, true, 'S', 0),
            (Key::ArrowUp, false, 'S', 0),
            (Key::ArrowRight, true, 'M', 1),
        ] {
            assert_eq!(
                window.tap_key_and_get_change(key),
                is_changed,
                "{key:?} to {selected}"
            );
            assert_eq!(
                (window.selected, window.focused_row()),
                (selected, Some(row))
            );
        }
    }

    #[test]
    fn given_group_when_tab_then_one_stop_at_the_option_that_is_on() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('M');

        for row in [1, CHECKBOX_ROW, 1] {
            window.tap_key_and_get_change(Key::Tab);
            assert_eq!(window.focused_row(), Some(row));
        }
        window.run_and_get_change(vec![key(Key::Tab, true, Modifiers::SHIFT)]);
        assert_eq!(window.focused_row(), Some(CHECKBOX_ROW));
        assert_eq!(window.selected, 'M');
    }

    #[test]
    fn given_group_in_scroll_area_when_tab_then_option_that_is_on_is_visible() {
        const VISIBLE_HEIGHT: f32 = 40.0;
        let WindowWithGroupAndCheckbox { ctx, options, .. } =
            WindowWithGroupAndCheckbox::after_first_frame('S');
        let run_frame = |events| {
            run(&ctx, events, |ui| {
                ScrollArea::vertical()
                    .max_height(VISIBLE_HEIGHT)
                    .min_scrolled_height(0.0)
                    .show(ui, |ui| RadioGroup::new(&options).show(ui, &mut 'L').rect)
                    .inner
            })
        };
        assert_eq!(run_frame(vec![]).top(), 0.0);

        run_frame(key_down(Key::Tab));
        run_frame(key_up(Key::Tab));
        let group = run_frame(vec![]);

        assert_eq!(group.bottom(), VISIBLE_HEIGHT);
    }

    #[test]
    fn given_focus_in_the_group_when_other_option_pressed_then_focus_follows() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('S');
        window.tap_key_and_get_change(Key::Tab);
        assert_eq!(window.focused_row(), Some(0));

        window.click(2);
        assert_eq!((window.selected, window.focused_row()), ('L', Some(2)));
        window.tap_key_and_get_change(Key::ArrowUp);
        assert_eq!((window.selected, window.focused_row()), ('M', Some(1)));
    }

    #[test]
    fn given_focus_outside_the_group_when_option_pressed_then_focus_stays() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('S');
        window.tap_key_and_get_change(Key::Tab);
        window.tap_key_and_get_change(Key::Tab);
        assert_eq!(window.focused_row(), Some(CHECKBOX_ROW));

        window.click(2);
        assert_eq!(
            (window.selected, window.focused_row()),
            ('L', Some(CHECKBOX_ROW))
        );
        window.tap_key_and_get_change(Key::Tab);
        assert_eq!(window.focused_row(), Some(2));
    }

    #[test]
    fn given_focus_in_the_group_when_program_changes_value_then_arrow_starts_there() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('L');
        window.tap_key_and_get_change(Key::Tab);

        window.selected = 'S';
        assert!(!window.run_and_get_change(vec![]));
        assert_eq!(window.focused_row(), Some(0));
        window.tap_key_and_get_change(Key::ArrowDown);
        assert_eq!((window.selected, window.focused_row()), ('M', Some(1)));
    }

    #[test]
    fn given_response_when_focus_requested_then_option_that_is_on_has_it() {
        let window = WindowWithGroupAndCheckbox::after_first_frame('L');
        run(&window.ctx, vec![], |ui| {
            let group = RadioGroup::new(&window.options).show(ui, &mut 'L');
            assert_eq!(group.rect.height(), 3.0 * ROW_HEIGHT);
            group.request_focus();
        });

        assert_eq!(window.focused_row(), Some(2));
    }

    #[test]
    fn given_value_of_no_option_when_shown_then_first_enabled_option_is_on() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('M');
        window.options[0] = window.options[0].disabled("The display is too large.");
        window.selected = '?';

        assert!(window.run_and_get_change(vec![]));
        assert_eq!(window.selected, 'M');
        assert!(!window.run_and_get_change(vec![]));
    }

    #[test]
    fn given_disabled_option_when_used_then_mouse_and_arrow_keys_do_not_select_it() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('S');
        window.options[1] = window.options[1].disabled("The display is too small.");
        window.run_and_get_change(vec![]);

        window.click(1);
        assert_eq!(window.selected, 'S');
        window.tap_key_and_get_change(Key::Tab);
        window.tap_key_and_get_change(Key::ArrowDown);
        assert_eq!((window.selected, window.focused_row()), ('L', Some(2)));
    }

    #[test]
    fn given_option_that_is_on_and_disabled_when_space_then_other_option_is_on() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('M');
        window.options[1] = window.options[1].disabled("The display is too small.");
        window.run_and_get_change(vec![]);

        window.tap_key_and_get_change(Key::Tab);
        assert_eq!((window.selected, window.focused_row()), ('M', Some(0)));
        assert!(window.tap_key_and_get_change(Key::Space));
        assert_eq!((window.selected, window.focused_row()), ('S', Some(0)));
    }

    #[test]
    fn given_option_that_is_on_and_disabled_when_focus_requested_then_first_enabled_gets_focus() {
        let mut window = WindowWithGroupAndCheckbox::after_first_frame('S');
        window.options[0] = window.options[0].disabled("The display is too large.");
        window.run_and_get_change(vec![]);

        run(&window.ctx, vec![], |ui| {
            let group = RadioGroup::new(&window.options).show(ui, &mut 'S');
            assert_eq!(group.rect.top(), 0.0);
            group.request_focus();
        });
        for _ in 0..2 {
            window.run_and_get_change(vec![]);
            assert_eq!((window.selected, window.focused_row()), ('S', Some(1)));
        }
    }

    #[test]
    fn given_disabled_group_when_used_then_value_stays_and_no_stop() {
        let ctx = context(appearance_with(""));
        let mut selected = 'M';
        let options = WindowWithGroupAndCheckbox::after_first_frame('M').options;
        let mut run_frame = |events| {
            run(&ctx, events, |ui| {
                let group = RadioGroup::new(&options).disabled("The display has one size.");
                group.show(ui, &mut selected);
                Checkbox::new("Images").show(ui, &mut false).id
            })
        };
        run_frame(vec![]);

        run_frame(mouse(center(0), true));
        run_frame(mouse(center(0), false));
        let checkbox = run_frame(key_down(Key::Tab));

        assert_eq!(ctx.memory(|memory| memory.focused()), Some(checkbox));
        assert_eq!(selected, 'M');
    }

    fn circles(shapes: &[Shape]) -> Vec<CircleShape> {
        shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Circle(circle) => Some(*circle),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn given_group_when_drawn_then_rows_without_a_gap_and_one_dot() {
        let window = WindowWithGroupAndCheckbox::after_first_frame('M');
        let color = |role| style::color(&window.ctx, role);
        let mut group = Rect::NOTHING;
        let shapes = painted(&window.ctx, |ui| {
            group = RadioGroup::new(&window.options).show(ui, &mut 'M').rect;
        });
        let circles: Vec<_> = circles(&shapes)
            .into_iter()
            .map(|circle| (circle.center, circle.radius, circle.fill))
            .collect();

        assert_eq!(group.min, Pos2::ZERO);
        assert_eq!(group.height(), 3.0 * ROW_HEIGHT);
        let circle = |row, outline, fill| {
            [
                (center(row), 8.0, color(outline)),
                (center(row), 7.0, color(fill)),
            ]
        };
        let expected = [
            circle(0, Role::BorderStrong, Role::SurfaceSunken).to_vec(),
            circle(1, Role::AccentBorder, Role::Accent).to_vec(),
            vec![(center(1), 3.0, color(Role::OnAccent))],
            circle(2, Role::BorderStrong, Role::SurfaceSunken).to_vec(),
        ];
        assert_eq!(circles, expected.concat());
        assert_eq!(first_label(&shapes).rect.min, pos2(24.0, 4.0));
    }

    #[test]
    fn given_scale_when_drawn_then_circle_and_dot_have_full_pixels() {
        for (scale, circle_diameter, dot_diameter) in [
            (Scale::Percent100, 16.0, 6.0),
            (Scale::Percent125, 20.0, 8.0),
            (Scale::Percent175, 28.0, 10.0),
        ] {
            let ctx = context_with_scale(scale);
            let shapes = painted(&ctx, |ui| {
                RadioGroup::new(&[RadioOption::new((), "Large")]).show(ui, &mut ());
            });
            let circles = circles(&shapes);
            let [outline, _, dot] = circles[..] else {
                panic!("{circles:?} is not an outline, a fill, and a dot");
            };
            for (circle, diameter) in [(outline, circle_diameter), (dot, dot_diameter)] {
                let found = 2.0 * circle.radius * scale.factor();
                assert_near(found, diameter, &format!("{scale:?}"));
                assert_eq!(circle.center, outline.center);
            }
        }
    }

    #[test]
    fn given_disabled_group_when_drawn_then_only_a_gray_dot_and_gray_labels() {
        let window = WindowWithGroupAndCheckbox::after_first_frame('M');
        let shapes = painted(&window.ctx, |ui| {
            RadioGroup::new(&window.options)
                .disabled("The display has one size.")
                .show(ui, &mut 'M');
        });
        let gray = style::color(&window.ctx, Role::TextDisabled);

        let dots: Vec<_> = circles(&shapes)
            .into_iter()
            .map(|circle| (circle.radius, circle.fill))
            .collect();
        assert_eq!(dots, [(3.0, gray)]);
        assert_eq!(first_label(&shapes).override_color, Some(gray));
    }
}
