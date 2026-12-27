use egui::{Order, WidgetRect};

use super::super::focus::is_enabled_and_focusable;
use super::*;

const RANDOM_WINDOW_COUNT: u32 = 12;
const STEP_COUNT_IN_WINDOW: usize = 40;

const SHORT_MESSAGE: &str = "Write a name.";
const LONG_MESSAGE: &str = "A note in this folder already has this name. Write a different name.";

#[derive(Debug)]
struct Ring {
    rect: Rect,
    clip_rect: Rect,
}

impl Window {
    fn with_open_form(scale: Scale, size_points: Vec2) -> Self {
        let notes = Notes {
            does_rename_open_form: true,
            ..Notes::default()
        };
        let mut window = Self::at_scale_with_notes(scale, size_points, notes);
        window.open_form();
        window
    }

    fn open_form(&mut self) {
        self.start_from_launcher("rename");
        self.run_until_frame_loop_waits();
        assert!(self.notes.is_rename_form_open());
    }

    fn set_scale_and_size(&mut self, scale: Scale, size_points: Vec2) {
        self.appearance.settings.scale = scale;
        style::apply(&self.ctx, self.appearance.clone());
        self.size_pixels = (size_points * scale.factor()).round();
        self.run_until_frame_loop_waits();
    }

    fn set_disabled_reason_of_confirm(&mut self, reason: Option<&'static str>) {
        self.notes.form.confirm_disabled_reason = reason;
        self.run_until_frame_loop_waits();
    }

    fn tap_tab(&mut self) {
        self.tap_keys("Tab");
        self.run_until_frame_loop_waits();
    }

    fn tap_tab_until_focus_on(&mut self, control: Id) {
        for _ in 0..6 {
            if self.focused() == Some(control) {
                return;
            }
            self.tap_tab();
        }
        panic!("Tab does not go to the control {control:?}");
    }

    fn form_controls(&self) -> RenameFormControls {
        self.notes.form.controls.unwrap()
    }

    fn widget_in_last_frame(&self, control: Id) -> Option<WidgetRect> {
        // After a frame, `Context::read_response` can give the place in the pass before it.
        self.ctx
            .viewport(|viewport| viewport.prev_pass.widgets.get(control).copied())
    }

    fn press_and_release(&mut self, control: Id) {
        let place = |window: &Self| window.widget_in_last_frame(control).unwrap().rect;
        let visible = self.widget_in_last_frame(control).unwrap().interact_rect;
        let had_menu = self.has_menu();
        let position = (visible.center().to_vec2() * self.appearance.scale().factor()).to_pos2();
        self.move_cursor_to(position);
        let place_before = place(self);
        self.press_mouse(position);
        self.run_idle_frames();
        if !had_menu && self.notes.is_rename_form_open() {
            let message = "the dialog scrolled before the release";
            assert_eq!(place(self), place_before, "{message}");
        }
        self.release_mouse(position);
        self.run_until_frame_loop_waits();
    }

    fn pressable_dialog_controls(&self) -> Vec<Id> {
        self.ctx.viewport(|viewport| {
            let widgets = &viewport.prev_pass.widgets;
            let layers = widgets
                .layer_ids()
                .filter(|layer| layer.order == Order::Middle);
            let controls = layers.flat_map(|layer| widgets.get_layer(layer));
            controls
                .filter(|control| {
                    control.sense.interactive()
                        && is_enabled_and_focusable(control)
                        && control.interact_rect.is_positive()
                })
                .map(|control| control.id)
                .collect()
        })
    }

    fn has_menu(&self) -> bool {
        self.ctx.memory(|memory| {
            let layers = memory.areas().visible_layer_ids();
            layers.iter().any(|layer| layer.order == Order::Foreground)
        })
    }

    fn focus_ring(&self) -> Option<Ring> {
        let control = self
            .focused()
            .and_then(|id| self.widget_in_last_frame(id))?;
        // The control can be between two display pixels, and the ring is on full pixels.
        let largest_ring = control
            .rect
            .expand(focus_ring::outset(&self.ctx) + self.display_pixel());
        self.shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                Shape::Rect(ring)
                    if self.is_focus_ring(ring) && largest_ring.contains_rect(ring.rect) =>
                {
                    Some(Ring {
                        rect: ring.rect,
                        clip_rect: shape.clip_rect,
                    })
                }
                _ => None,
            })
    }

    #[track_caller]
    fn check_focus_ring_fills_the_dialog_or_is_fully_visible(&self, case: &str) {
        let focus = self.focused();
        let control = focus.and_then(|id| self.widget_in_last_frame(id));
        let is_in_dialog = control.is_some_and(|control| control.layer_id.order == Order::Middle);
        assert!(is_in_dialog, "{case}: {focus:?} is not in the dialog");
        let ring = self.focus_ring();
        let ring = ring.unwrap_or_else(|| panic!("{case}: no ring around {control:?}"));
        let visible = ring.rect.intersect(ring.clip_rect);
        let largest_visible_height = ring.rect.height().min(ring.clip_rect.height());
        let rounding_error = self.display_pixel() + 0.01;
        assert!(
            visible.is_positive() && visible.height() > largest_visible_height - rounding_error,
            "{case}: {ring:?}"
        );
    }
}

#[test]
fn given_text_input_that_the_dialog_cuts_off_when_pressed_then_ring_visible_after_the_release() {
    let heights = (150..260).step_by(11);
    let sizes = [vec2(330.0, 170.0), vec2(293.0, 233.0), vec2(640.0, 200.0)]
        .into_iter()
        .chain(heights.map(|height| vec2(330.0, height as f32)));
    let mut cut_count = 0;
    for (size, &scale) in sizes.flat_map(|size| Scale::ALL.iter().map(move |scale| (size, scale))) {
        let mut window = Window::with_open_form(scale, size);
        let name = window.form_controls().name_input;
        for tab_count in 0..5 {
            let case = format!("{size:?}, {scale:?}, {tab_count}");
            window.tap_tab();
            window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&case);
            let place = window.widget_in_last_frame(name).unwrap();
            let visible_height = place.interact_rect.height();
            let is_cut = place.interact_rect.is_positive() && visible_height < place.rect.height();
            if window.focused() != Some(name) && is_cut {
                cut_count += 1;
                window.press_and_release(name);
                assert_eq!(window.focused(), Some(name), "{case}");
                window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&case);
            }
        }
    }
    assert!(cut_count > 10, "{cut_count}");
}

#[test]
fn given_view_that_is_lower_than_a_ring_when_checkbox_has_the_focus_then_it_fills_the_view() {
    let mut low_count = 0;
    for &scale in Scale::ALL {
        for size in [
            vec2(115.0, 158.0),
            vec2(146.0, 151.0),
            vec2(171.0, 163.0),
            vec2(171.0, 170.0),
        ] {
            let case = format!("{size:?}, {scale:?}");
            let mut window = Window::with_open_form(scale, vec2(330.0, 360.0));
            let checkbox = window.form_controls().pictures_checkbox;
            window.tap_tab_until_focus_on(checkbox);
            window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&case);
            window.set_scale_and_size(scale, size);
            window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&case);
            for message in [SHORT_MESSAGE, LONG_MESSAGE] {
                window.tap_tab_until_focus_on(checkbox);
                window.set_disabled_reason_of_confirm(Some(message));
                window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&format!(
                    "{case}, {message}"
                ));
                for _ in 0..5 {
                    let ring = window.focus_ring().unwrap();
                    low_count += u32::from(ring.clip_rect.height() < ring.rect.height());
                    window.tap_tab();
                    window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&format!(
                        "{case}, {message}, Tab"
                    ));
                }
                window.set_disabled_reason_of_confirm(None);
                window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&case);
            }
        }
    }
    assert!(low_count > 10, "{low_count}");
}

#[test]
fn given_window_with_little_space_when_it_gets_larger_then_ring_visible_again() {
    for &scale in Scale::ALL {
        for height in 144..176 {
            let case = format!("{scale:?}, {height}");
            let mut window = Window::with_open_form(scale, vec2(915.0, 613.0));
            window.set_scale_and_size(scale, vec2(123.0, height as f32));
            window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&case);
            window.set_scale_and_size(scale, vec2(640.0, 160.0));
            window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&case);
            window.set_scale_and_size(scale, vec2(114.0, height as f32));
            window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&case);
            window.set_scale_and_size(scale, vec2(129.0, 358.0));
            window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&case);
        }
    }
}

struct SeededRandom {
    state: u32,
}

impl SeededRandom {
    fn number_below(&mut self, end: usize) -> usize {
        self.state = self.state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.state >> 16) as usize % end
    }

    fn choose<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.number_below(values.len())]
    }

    fn size_points(&mut self) -> Vec2 {
        vec2(
            100.0 + self.number_below(231) as f32,
            146.0 + self.number_below(215) as f32,
        )
    }
}

#[derive(Debug, Clone, Copy)]
enum Step {
    TapKeys(&'static str),
    PressControl { index_modulo_control_count: usize },
    SetScaleAndSize { scale: Scale, size_points: Vec2 },
    SetDisabledReasonOfConfirm(Option<&'static str>),
    TypeRenameIntoCommandSearch,
}

impl Step {
    fn random(random: &mut SeededRandom, scale: &mut Scale) -> Self {
        match random.number_below(12) {
            0..=3 => {
                Self::TapKeys(random.choose(&["Tab", "Tab", "Tab", "Shift+Tab", "Space", "Down"]))
            }
            4..=6 => Self::PressControl {
                index_modulo_control_count: random.number_below(100),
            },
            7 | 8 => Self::SetScaleAndSize {
                scale: *scale,
                size_points: random.size_points(),
            },
            9 => {
                *scale = random.choose(Scale::ALL);
                Self::SetScaleAndSize {
                    scale: *scale,
                    size_points: random.size_points(),
                }
            }
            10 => {
                let reasons = [None, Some(SHORT_MESSAGE), Some(LONG_MESSAGE)];
                Self::SetDisabledReasonOfConfirm(random.choose(&reasons))
            }
            _ => Self::TypeRenameIntoCommandSearch,
        }
    }
}

#[test]
fn given_random_steps_when_done_then_focus_ring_visible() {
    for seed in 0..RANDOM_WINDOW_COUNT {
        let mut random = SeededRandom { state: seed };
        let mut scale = random.choose(Scale::ALL);
        let mut window = Window::with_open_form(scale, random.size_points());
        let mut steps = Vec::new();
        for _ in 0..STEP_COUNT_IN_WINDOW {
            let is_list_of_select_open = window.has_menu();
            if is_list_of_select_open {
                window.tap_keys("Esc");
            }
            let step = Step::random(&mut random, &mut scale);
            // The command search opens the form itself. If the form is open, it gets the letters.
            let does_step_open_form = matches!(step, Step::TypeRenameIntoCommandSearch);
            if !window.notes.is_rename_form_open() && !does_step_open_form {
                window.open_form();
            }
            steps.push(step);
            match step {
                Step::TapKeys(keys) => window.tap_keys(keys),
                Step::PressControl {
                    index_modulo_control_count,
                } => {
                    let controls = window.pressable_dialog_controls();
                    let index = index_modulo_control_count % controls.len();
                    window.press_and_release(controls[index]);
                }
                Step::SetScaleAndSize { scale, size_points } => {
                    window.set_scale_and_size(scale, size_points);
                }
                Step::SetDisabledReasonOfConfirm(reason) => {
                    window.set_disabled_reason_of_confirm(reason);
                }
                Step::TypeRenameIntoCommandSearch => {
                    window.tap_keys("Ctrl+/");
                    window.type_text("rename");
                    window.tap_keys("Enter");
                }
            }
            window.run_until_frame_loop_waits();
            if window.notes.is_rename_form_open() && !window.has_menu() {
                window.check_focus_ring_fills_the_dialog_or_is_fully_visible(&format!(
                    "{seed}: {steps:?}"
                ));
            }
        }
    }
}
