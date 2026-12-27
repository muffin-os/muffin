//! The appearance and the input of the states in `docs/design/behaviors/states.md`.
//!
//! ```ignore
//! let (id, rect) = ui.allocate_space(size);
//! let button = Control::new(id, rect).act_on_release(ui);
//! if let Some(fill) = Element::Fill.fill(ui.ctx(), button.state) {
//!     ui.painter().rect_filled(rect, corner_radius, fill);
//! }
//! if button.has_focus {
//!     focus_ring::outside(ui.painter(), rect);
//! }
//! if button.is_activated {
//!     export();
//! }
//! ```

use egui::{
    Color32, Context, Event, Id, LayerId, PointerButton, Pos2, Rect, Response, Sense, Ui,
    WidgetRect, WidgetRects,
};
use muffin_theme::Role;

use crate::keys::{self, Arrival, ControlKeys, EnterActivation, GroupMembership, Stop, StopKeys};
use crate::overlay::{OverlayHost, PerViewport};
use crate::style;

/// The kinds of elements for which `docs/design/behaviors/states.md` gives the
/// fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    NoFill,
    Fill,
    Accent,
}

/// The focus is in [`Interaction::has_focus`], because a control with the focus
/// can also have the hover state or the pressed state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Default,
    Hover,
    Pressed,
    Disabled,
}

impl Element {
    #[must_use]
    pub const fn fill_role(self, state: State) -> Option<Role> {
        match (self, state) {
            (_, State::Disabled) | (Self::NoFill, State::Default) => None,
            (Self::NoFill, State::Hover) | (Self::Fill, State::Default) => Some(Role::Fill),
            (Self::NoFill, State::Pressed) | (Self::Fill, State::Hover) => Some(Role::FillHover),
            (Self::Fill, State::Pressed) => Some(Role::FillPressed),
            (Self::Accent, State::Default) => Some(Role::Accent),
            (Self::Accent, State::Hover) => Some(Role::AccentHover),
            (Self::Accent, State::Pressed) => Some(Role::AccentPressed),
        }
    }

    #[must_use]
    pub fn fill(self, ctx: &Context, state: State) -> Option<Color32> {
        self.fill_role(state).map(|role| style::color(ctx, role))
    }

    #[must_use]
    pub const fn text_role(self, state: State) -> Role {
        match (self, state) {
            (_, State::Disabled) => Role::TextDisabled,
            (Self::Accent, _) => Role::OnAccent,
            (Self::NoFill | Self::Fill, _) => Role::Text,
        }
    }
}

/// A control that the user activates with the mouse or with `Space`.
///
/// A control that takes text or a value, for example a text input, uses
/// [`keys::add_stop`].
#[derive(Debug, Clone, Copy)]
#[must_use = "`act_on_press` or `act_on_release` adds the control to the window"]
pub struct Control {
    id: Id,
    mouse_target: Rect,
    is_enabled: bool,
    keys: ControlKeys,
}

impl Control {
    pub const fn new(id: Id, mouse_target: Rect) -> Self {
        Self {
            id,
            mouse_target,
            is_enabled: true,
            keys: ControlKeys::DEFAULT,
        }
    }

    pub const fn enabled(mut self, is_enabled: bool) -> Self {
        self.is_enabled = is_enabled;
        self
    }

    /// Makes the control the primary button of its view, which `Enter`
    /// activates.
    pub const fn primary(mut self) -> Self {
        self.keys.enter_activation = EnterActivation::AsPrimaryButton;
        self
    }

    /// While the control has the focus, `Enter` activates it, and `Enter` does
    /// not activate the primary button. This is for a link.
    pub const fn activated_by_enter(mut self) -> Self {
        self.keys.enter_activation = EnterActivation::WithFocus;
        self
    }

    /// The control has rows and scrolls to its current row itself. This is for a list.
    /// Its place can be only a part of the rows, from the top of the view to the last
    /// row.
    pub(crate) const fn has_rows(mut self) -> Self {
        self.keys.has_rows = true;
        self
    }

    /// Puts the control into a group, for example a tab strip. The arrow keys
    /// move the focus inside the group, and the group is one stop for `Tab`.
    /// The stop is the current member, for example the selected tab. If no
    /// member is current, the stop is the first member.
    pub const fn in_group(mut self, group: Id, is_current: bool) -> Self {
        self.keys.membership = Some(GroupMembership { group, is_current });
        self
    }

    /// Adds a control that does its action when the primary mouse button or the
    /// key goes down. This is for a change of the view, or for a change that the
    /// same control can reverse.
    pub fn act_on_press(self, ui: &Ui) -> Interaction {
        self.interact(ui, |activity| activity.starts_press)
    }

    /// Adds a control that does its action when the primary mouse button or the
    /// key goes up. This is for a command. The user cancels it with a release
    /// outside the control, or with a move of the focus while the key is down.
    pub fn act_on_release(self, ui: &Ui) -> Interaction {
        self.interact(ui, |activity| activity.completes_press)
    }

    fn interact(self, ui: &Ui, is_action: impl Fn(Activity) -> bool) -> Interaction {
        if !self.is_enabled || !ui.is_enabled() {
            return Interaction::disabled(ui.interact(self.mouse_target, self.id, Sense::hover()));
        }

        // Without the sense for drags, a press on the control can also drag the
        // scroll area below it.
        let response = ui.interact(self.mouse_target, self.id, Sense::click_and_drag());
        let ctx = ui.ctx();
        let stop = Stop::new(ui, &response, StopKeys::Control(self.keys));
        stop.scroll_into_view_on_arrival(ui);
        stop.add(ctx);
        let key_activity = keys::activity(ctx, self.id);
        let (mouse_activity, can_hover) = Mouse::with_primary_button(ctx, |button| {
            button.confirm_press_on(self.id);
            (
                button.activity_on(self.id),
                button.is_up_or_held_on(ctx, self.id),
            )
        };

        // `Response::hovered` is not correct after a press and a move in one
        // frame. egui keeps the hits for one frame after the cursor leaves the
        // window.
        let is_top_widget = ui.ctx().viewport(|viewport| {
            let top = viewport.hits.click.or(viewport.hits.drag);
            top.is_some_and(|widget| widget.id == self.id)
        });

        let is_hit = is_hit_by_cursor(ctx, self.id);
        let state = if key_activity.is_down || mouse_activity.is_down && is_hit {
            State::Pressed
        } else if is_hit && can_hover {
            State::Hover
        } else {
            State::Default
        };
        Interaction {
            state,
            is_activated: is_action(key_activity) || is_action(mouse_activity),
            has_focus: keys::has_focus(ctx, self.id),
            arrival: keys::arrival(ctx, self.id),
            response,
        }
    }
}

pub(crate) fn is_hit_by_cursor(ctx: &Context, control: Id) -> bool {
    // `Response::hovered` is not correct after a press and a move in one frame.
    let is_top_widget = ctx.viewport(|viewport| {
        let top = viewport.hits.click.or(viewport.hits.drag);
        top.is_some_and(|widget| widget.id == control)
    });
    // egui keeps the hits for one frame after the cursor leaves the window.
    is_top_widget && ctx.input(|input| input.pointer.has_pointer())
}

/// What the user does with a control in this frame.
#[derive(Debug, Clone)]
pub struct Interaction {
    pub response: Response,
    pub state: State,
    pub is_activated: bool,
    /// This is also true in a window without the focus, where
    /// `Response::has_focus` is false.
    pub has_focus: bool,
    /// The value is `None` in each frame in which no key moved the focus to the
    /// control.
    pub arrival: Option<Arrival>,
}

impl Interaction {
    fn disabled(response: Response) -> Self {
        Self {
            response,
            state: State::Disabled,
            is_activated: false,
            has_focus: false,
            arrival: None,
        }
    }

    pub(crate) fn is_pressed_or_clicked_with_mouse(&self) -> bool {
        let Response { id, ctx, .. } = &self.response;
        let activity = Mouse::with_primary_button(ctx, |button| button.activity_on(*id));
        activity.starts_press || activity.completes_press
    }

    pub(crate) fn is_selected_by_user(&self) -> bool {
        self.is_activated || self.arrival == Some(Arrival::Arrow)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Activity {
    pub is_down: bool,
    pub starts_press: bool,
    pub completes_press: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointerChange {
    Move,
    PrimaryPress,
    PrimaryRelease,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PointerEvent {
    pub change: PointerChange,
    pub position: Pos2,
}

impl PointerEvent {
    fn from_move_or_primary_button(event: &Event) -> Option<Self> {
        match *event {
            Event::PointerMoved(position) => Some(Self {
                change: PointerChange::Move,
                position,
            }),
            Event::PointerButton {
                pos: position,
                button: PointerButton::Primary,
                pressed,
                ..
            } => Some(Self {
                change: if pressed {
                    PointerChange::PrimaryPress
                } else {
                    PointerChange::PrimaryRelease
                },
                position,
            }),
            _ => None,
        }
    }

    pub fn moves_and_primary_button_in_pass(ctx: &Context) -> Vec<Self> {
        ctx.input(|input| {
            input
                .events
                .iter()
                .filter_map(Self::from_move_or_primary_button)
                .collect()
        })
    }
}

struct HeldButton {
    widget: WidgetRect,
    press: Press,
}

impl HeldButton {
    fn is_on(&self, control: Id) -> bool {
        self.widget.id == control
    }

    fn is_down_on(&self, control: Id) -> bool {
        self.is_on(control) && self.press != Press::Canceled
    }

    fn confirm_on(&mut self, control: Id) {
        if self.is_on(control) && self.press == Press::WaitsForControl {
            self.press = Press::Confirmed;
        }
    }

    fn begin_pass(&mut self, ctx: &Context) {
        self.press = match self.press {
            Press::Confirmed if !OverlayHost::takes_mouse_from(ctx, self.widget.layer_id) => {
                Press::WaitsForControl
            }
            _ => Press::Canceled,
        };
    }
}

// If the control disappears or becomes disabled, or if the widget is not a `Control`,
// no control confirms the press, and the next pass cancels it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    WaitsForControl,
    Confirmed,
    Canceled,
}

#[derive(Default)]
pub(crate) struct Mouse {
    viewports: PerViewport<PrimaryMouseButton>,
}

impl Mouse {
    fn with_primary_button<R>(
        ctx: &Context,
        use_button: impl FnOnce(&mut PrimaryMouseButton) -> R,
    ) -> R {
        let mouse = ctx.plugin_or_default::<Self>();
        let mut mouse = mouse.lock();
        use_button(mouse.viewports.get_or_default(ctx.viewport_id()))
    }
}

// egui ends a click after a time and after a distance, but the design ends it only
// at the release. For a press, egui also uses the last position of the cursor in the
// frame, and it does not separate the buttons. Thus we follow the primary mouse
// button ourselves.
#[derive(Default)]
struct PrimaryMouseButton {
    held: Option<HeldButton>,
    pressed_in_pass: Vec<Id>,
    clicked_in_pass: Vec<Id>,
}

pub(crate) fn mouse_target_at(ctx: &Context, position: Pos2) -> Option<WidgetRect> {
    let layer = ctx.layer_id_at(position)?;
    // The user aims at the places of the previous pass, which are on the screen.
    ctx.viewport(|viewport| top_mouse_target(&viewport.prev_pass.widgets, layer, position))
}

fn top_mouse_target(widgets: &WidgetRects, layer: LayerId, position: Pos2) -> Option<WidgetRect> {
    widgets
        .get_layer(layer)
        .filter(|widget| widget.enabled && widget.interact_rect.contains(position))
        .filter(|widget| widget.sense.senses_click() || widget.sense.senses_drag())
        .last()
        .copied()
}

impl PrimaryMouseButton {
    fn confirm_press_on(&mut self, control: Id) {
        if let Some(held) = &mut self.held {
            held.confirm_on(control);
        }
    }

    fn activity_on(&self, control: Id) -> Activity {
        Activity {
            is_down: self
                .held
                .as_ref()
                .is_some_and(|held| held.is_down_on(control)),
            starts_press: self.pressed_in_pass.contains(&control),
            completes_press: self.clicked_in_pass.contains(&control),
        }
    }

    fn is_up_or_held_on(&self, ctx: &Context, control: Id) -> bool {
        self.held.as_ref().is_some_and(|held| held.is_on(control))
            || !ctx.input(|input| input.pointer.primary_down())
    }
}

    fn begin_pass(&mut self, ctx: &Context) {
        self.pressed_in_pass.clear();
        self.clicked_in_pass.clear();
        if let Some(held) = &mut self.held {
            held.begin_pass(ctx);
        }
        let events = PointerEvent::moves_and_primary_button_in_pass(ctx);
        for PointerEvent { change, position } in events {
            match change {
                PointerChange::Move => {}
                PointerChange::PrimaryPress => self.press(mouse_target_at(ctx, position)),
                PointerChange::PrimaryRelease => self.release(mouse_target_at(ctx, position)),
            }
        }
    }

    fn press(&mut self, target: Option<WidgetRect>) {
        self.held = target.map(|widget| HeldButton {
            widget,
            press: Press::WaitsForControl,
        });
        self.pressed_in_pass.extend(target.map(|widget| widget.id));
    }

    fn release(&mut self, target: Option<WidgetRect>) {
        if let Some(held) = self.held.take()
            && target.is_some_and(|widget| held.is_down_on(widget.id))
        {
            self.clicked_in_pass.push(held.widget.id);
        }
    }
}

impl egui::Plugin for Mouse {
    fn debug_name(&self) -> &'static str {
        "muffin_ui mouse"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        self.viewports.begin_pass(ctx.viewport_id()).begin_pass(ctx);
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        // A control can change, move, or appear below a cursor that rests. egui
        // finds the widget below the cursor in the widgets of the last pass, so the
        // hover state changes only in the next frame.
        let ctx = ui.ctx();
        let Some(position) = ctx.input(|input| input.pointer.latest_pos()) else {
            return;
        };
        let Some(layer) = ctx.layer_id_at(position) else {
            return;
        };
        let is_target_changed = ctx.viewport(|viewport| {
            let [before, now] = [&viewport.prev_pass, &viewport.this_pass]
                .map(|pass| top_mouse_target(&pass.widgets, layer, position));
            before.map(|widget| widget.id) != now.map(|widget| widget.id)
        });
        if is_target_changed {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use egui::{Key, Modifiers, RawInput, pos2, vec2};

    use super::*;
    use crate::style::tests::{appearance_with, context, frame, window_input};

    const RECT: Rect = Rect::from_min_max(pos2(20.0, 20.0), pos2(100.0, 48.0));
    const INSIDE: Pos2 = pos2(50.0, 30.0);
    const OUTSIDE: Pos2 = pos2(200.0, 200.0);

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Moment {
        Press,
        Release,
    }

    impl Moment {
        fn act(self, control: Control, ui: &Ui) -> Interaction {
            match self {
                Self::Press => control.act_on_press(ui),
                Self::Release => control.act_on_release(ui),
            }
        }
    }

    struct Window {
        ctx: Context,
        moment: Moment,
        time_seconds: f64,
        is_enabled: bool,
    }

    impl Window {
        fn new(moment: Moment) -> Self {
            let window = Self {
                ctx: context(appearance_with("")),
                moment,
                time_seconds: 0.0,
                is_enabled: true,
            };
            // The first frame tells egui where the control is.
            window.run(vec![]);
            window
        }

        fn run(&self, events: Vec<Event>) -> Interaction {
            let input = RawInput {
                time: Some(self.time_seconds),
                events,
                ..window_input()
            };
            frame(&self.ctx, input, |ui| {
                let control = Control::new(Id::unique("control"), RECT).enabled(self.is_enabled);
                self.moment.act(control, ui)
            })
        }

        fn focus_control(&self) {
            self.ctx
                .memory_mut(|memory| memory.request_focus(Id::unique("control")));
        }
    }

    #[derive(Debug, PartialEq)]
    struct Frame {
        state: State,
        actions: Vec<Moment>,
    }

    fn idle(state: State) -> Frame {
        acting(state, &[])
    }

    fn acting(state: State, actions: &[Moment]) -> Frame {
        Frame {
            state,
            actions: actions.to_vec(),
        }
    }

    fn frames(is_enabled: bool, frame_events: &[&[Event]]) -> Vec<Frame> {
        // This is longer than a click of egui, so a control that uses the clicks of egui
        // fails the tests.
        const SECONDS_BETWEEN_FRAMES: f64 = 1.0;
        let run = |moment| {
            let mut window = Window::new(moment);
            window.is_enabled = is_enabled;
            frame_events
                .iter()
                .map(|events| {
                    window.time_seconds += SECONDS_BETWEEN_FRAMES;
                    window.run(events.to_vec())
                })
                .collect::<Vec<_>>()
        };
        run(Moment::Press)
            .into_iter()
            .zip(run(Moment::Release))
            .map(|(press, release)| {
                assert_eq!(press.state, release.state);
                let actions = [
                    (Moment::Press, press.is_activated),
                    (Moment::Release, release.is_activated),
                ];
                Frame {
                    state: press.state,
                    actions: actions
                        .into_iter()
                        .filter_map(|(moment, is_activated)| is_activated.then_some(moment))
                        .collect(),
                }
            })
            .collect()
    }

    pub(crate) fn moved(position: Pos2) -> Event {
        Event::PointerMoved(position)
    }

    pub(crate) fn button(button: PointerButton, pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    pub(crate) fn down(position: Pos2) -> Event {
        button(PointerButton::Primary, position, true)
    }

    pub(crate) fn up(position: Pos2) -> Event {
        button(PointerButton::Primary, position, false)
    }

    #[test]
    fn given_each_element_and_state_when_drawn_then_role_of_the_design() {
        let fills = [Element::NoFill, Element::Fill, Element::Accent].map(|element| {
            [
                State::Default,
                State::Hover,
                State::Pressed,
                State::Disabled,
            ]
            .map(|state| element.fill_role(state))
        });

        assert_eq!(
            fills,
            [
                [None, Some(Role::Fill), Some(Role::FillHover), None],
                [
                    Some(Role::Fill),
                    Some(Role::FillHover),
                    Some(Role::FillPressed),
                    None
                ],
                [
                    Some(Role::Accent),
                    Some(Role::AccentHover),
                    Some(Role::AccentPressed),
                    None
                ],
            ]
        );
    }

    #[test]
    fn given_each_element_and_state_when_text_drawn_then_role_of_the_design() {
        for (element, role) in [
            (Element::NoFill, Role::Text),
            (Element::Fill, Role::Text),
            (Element::Accent, Role::OnAccent),
        ] {
            for state in [State::Default, State::Hover, State::Pressed] {
                assert_eq!(element.text_role(state), role, "{element:?} {state:?}");
            }
            assert_eq!(element.text_role(State::Disabled), Role::TextDisabled);
        }
    }

    #[test]
    fn given_window_without_focus_when_accent_drawn_then_gray_fill() {
        let appearance = appearance_with("");
        let gray = appearance.color(Role::FillHover, muffin_theme::Focus::Focused);
        let ctx = context(appearance);
        let input = RawInput {
            focused: false,
            ..window_input()
        };

        let fill = frame(&ctx, input, |ui| {
            Element::Accent.fill(ui.ctx(), State::Hover)
        });

        assert_eq!(fill, Some(gray));
    }

    #[test]
    fn given_long_press_when_released_inside_then_each_state_in_its_frame() {
        assert_eq!(
            frames(
                true,
                &[
                    &[moved(OUTSIDE)],
                    &[moved(INSIDE)],
                    &[down(INSIDE)],
                    &[],
                    &[moved(INSIDE + vec2(20.0, 5.0))],
                    &[up(INSIDE + vec2(20.0, 5.0))],
                    &[],
                    &[moved(OUTSIDE)],
                ]
            ),
            [
                idle(State::Default),
                idle(State::Hover),
                acting(State::Pressed, &[Moment::Press]),
                idle(State::Pressed),
                idle(State::Pressed),
                acting(State::Hover, &[Moment::Release]),
                idle(State::Hover),
                idle(State::Default),
            ]
        );
    }

    #[test]
    fn given_press_when_released_outside_then_no_action_on_release() {
        assert_eq!(
            frames(
                true,
                &[
                    &[moved(INSIDE), down(INSIDE)],
                    &[moved(OUTSIDE)],
                    &[up(OUTSIDE)],
                    &[moved(INSIDE)],
                ]
            ),
            [
                acting(State::Pressed, &[Moment::Press]),
                idle(State::Default),
                idle(State::Default),
                idle(State::Hover),
            ]
        );
    }

    #[test]
    fn given_press_that_leaves_and_comes_back_when_released_then_action() {
        assert_eq!(
            frames(
                true,
                &[
                    &[moved(INSIDE), down(INSIDE)],
                    &[moved(OUTSIDE)],
                    &[moved(INSIDE)],
                    &[up(INSIDE)],
                ]
            ),
            [
                acting(State::Pressed, &[Moment::Press]),
                idle(State::Default),
                idle(State::Pressed),
                acting(State::Hover, &[Moment::Release]),
            ]
        );
    }

    #[test]
    fn given_press_outside_when_released_inside_then_no_action() {
        assert_eq!(
            frames(
                true,
                &[
                    &[moved(OUTSIDE), down(OUTSIDE)],
                    &[moved(INSIDE)],
                    &[up(INSIDE)]
                ]
            ),
            [
                idle(State::Default),
                idle(State::Default),
                idle(State::Hover),
            ]
        );
    }

    #[test]
    fn given_more_events_in_one_frame_when_run_then_no_click_is_lost() {
        assert_eq!(
            frames(
                true,
                &[
                    &[moved(INSIDE)],
                    &[down(INSIDE), up(INSIDE)],
                    &[down(INSIDE)],
                    &[up(INSIDE), down(INSIDE)],
                    &[],
                    &[up(INSIDE), moved(OUTSIDE), Event::PointerGone],
                ]
            ),
            [
                idle(State::Hover),
                acting(State::Hover, &[Moment::Press, Moment::Release]),
                acting(State::Pressed, &[Moment::Press]),
                acting(State::Pressed, &[Moment::Press, Moment::Release]),
                idle(State::Pressed),
                acting(State::Default, &[Moment::Release]),
            ]
        );
    }

    #[test]
    fn given_secondary_button_when_clicked_then_no_press() {
        let secondary = |pressed| button(PointerButton::Secondary, INSIDE, pressed);

        assert_eq!(
            frames(
                true,
                &[&[moved(INSIDE)], &[secondary(true)], &[secondary(false)]]
            ),
            [idle(State::Hover), idle(State::Hover), idle(State::Hover)]
        );
    }

    #[derive(Clone, Copy)]
    struct Placement {
        mouse_target: Rect,
        is_enabled: bool,
    }

    #[derive(Debug, PartialEq)]
    enum NextFrame {
        Immediate,
        Later,
    }

    fn states_below_resting_cursor(placements: &[Placement]) -> Vec<(State, NextFrame)> {
        let ctx = context(appearance_with(""));
        // The plugin must see each frame, also one without an enabled control.
        ctx.plugin_or_default::<Mouse>();
        let mut events = vec![moved(INSIDE)];
        // After an event, egui itself asks for some frames.
        let settling_frames = [placements[0]; 4];
        let states: Vec<_> = settling_frames
            .iter()
            .chain(&placements[1..])
            .zip(0_u8..)
            .map(|(placement, second)| {
                let input = RawInput {
                    time: Some(f64::from(second)),
                    events: std::mem::take(&mut events),
                    ..window_input()
                };
                let mut state = None;
                let output = ctx.run_ui(input, |ui| {
                    let control = Control::new(Id::unique("control"), placement.mouse_target)
                        .enabled(placement.is_enabled);
                    state = Some(control.act_on_release(ui).state);
                });
                let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
                output.drop_without_applying_deltas();
                let next_frame = if delay.is_zero() {
                    NextFrame::Immediate
                } else {
                    NextFrame::Later
                };
                (state.unwrap(), next_frame)
            })
            .collect();
        states.into_iter().skip(settling_frames.len() - 1).collect()
    }

    #[test]
    fn given_resting_cursor_when_control_below_it_changes_then_new_state_in_the_next_frame() {
        let on = Placement {
            mouse_target: RECT,
            is_enabled: true,
        };
        let off = Placement {
            is_enabled: false,
            ..on
        };
        let away = Placement {
            mouse_target: RECT.translate(vec2(200.0, 0.0)),
            ..on
        };

        let enabled = states_below_resting_cursor(&[off, on, on, on]);
        let moved_away = states_below_resting_cursor(&[on, away, away, away]);

        // egui runs two frames after a request.
        assert_eq!(
            enabled,
            [
                (State::Disabled, NextFrame::Later),
                (State::Default, NextFrame::Immediate),
                (State::Hover, NextFrame::Immediate),
                (State::Hover, NextFrame::Later),
            ]
        );
        assert_eq!(
            moved_away,
            [
                (State::Hover, NextFrame::Later),
                (State::Hover, NextFrame::Immediate),
                (State::Default, NextFrame::Immediate),
                (State::Default, NextFrame::Later),
            ]
        );
    }

    #[derive(Debug, PartialEq)]
    struct NeighborsFrame {
        states: [State; 2],
        acting_on_press: Vec<&'static str>,
        acting_on_release: Vec<&'static str>,
    }

    fn neighbors_frame(
        states: [State; 2],
        acting_on_press: &[&'static str],
        acting_on_release: &[&'static str],
    ) -> NeighborsFrame {
        NeighborsFrame {
            states,
            acting_on_press: acting_on_press.to_vec(),
            acting_on_release: acting_on_release.to_vec(),
        }
    }

    const COMMON_EDGE_X: f32 = RECT.max.x;
    const ON_A: Pos2 = pos2(COMMON_EDGE_X - 2.0, 30.0);
    const ON_B: Pos2 = pos2(COMMON_EDGE_X + 2.0, 30.0);

    fn run_neighbors(frame_events: &[&[Event]]) -> Vec<NeighborsFrame> {
        let run = |moment: Moment| {
            let ctx = context(appearance_with(""));
            let run_frame = |events: &[Event]| {
                let input = RawInput {
                    events: events.to_vec(),
                    ..window_input()
                };
                frame(&ctx, input, |ui| {
                    let b = Rect::from_min_max(pos2(COMMON_EDGE_X, 20.0), pos2(180.0, 48.0));
                    [("a", RECT), ("b", b)].map(|(name, rect)| {
                        let control = moment.act(Control::new(Id::unique(name), rect), ui);
                        (control.state, control.is_activated.then_some(name))
                    })
                })
            };
            run_frame(&[]);
            frame_events
                .iter()
                .map(|events| run_frame(events))
                .collect::<Vec<_>>()
        };
        run(Moment::Press)
            .into_iter()
            .zip(run(Moment::Release))
            .map(|(press, release)| {
                let states = press.map(|(state, _)| state);
                assert_eq!(states, release.map(|(state, _)| state));
                let acting = |controls: [(State, Option<&'static str>); 2]| {
                    controls.into_iter().filter_map(|(_, name)| name).collect()
                };
                NeighborsFrame {
                    states,
                    acting_on_press: acting(press),
                    acting_on_release: acting(release),
                }
            })
            .collect()
    }

    const NO_HOVER: [State; 2] = [State::Default, State::Default];
    const HOVER_A: [State; 2] = [State::Hover, State::Default];
    const HOVER_B: [State; 2] = [State::Default, State::Hover];

    #[test]
    fn given_press_and_move_to_the_neighbor_in_one_frame_when_run_then_only_first_control_acts() {
        assert_eq!(
            run_neighbors(&[
                &[moved(ON_A)],
                &[down(ON_A), moved(ON_B)],
                &[],
                &[moved(ON_A)],
                &[up(ON_A)],
                &[down(ON_A), moved(ON_B)],
                &[up(ON_B)],
            ]),
            [
                neighbors_frame(HOVER_A, &[], &[]),
                neighbors_frame(NO_HOVER, &["a"], &[]),
                neighbors_frame(NO_HOVER, &[], &[]),
                neighbors_frame([State::Pressed, State::Default], &[], &[]),
                neighbors_frame(HOVER_A, &[], &["a"]),
                neighbors_frame(NO_HOVER, &["a"], &[]),
                neighbors_frame(HOVER_B, &[], &[]),
            ]
        );
    }

    #[test]
    fn given_clicks_and_moves_in_one_frame_when_run_then_each_control_gets_its_click() {
        assert_eq!(
            run_neighbors(&[
                &[moved(ON_A)],
                &[down(ON_A), up(ON_A), moved(ON_B)],
                &[
                    moved(ON_A),
                    down(ON_A),
                    up(ON_A),
                    moved(ON_B),
                    down(ON_B),
                    up(ON_B)
                ],
            ]),
            [
                neighbors_frame(HOVER_A, &[], &[]),
                neighbors_frame(HOVER_B, &["a"], &["a"]),
                neighbors_frame(HOVER_B, &["a", "b"], &["a", "b"]),
            ]
        );
    }

    #[test]
    fn given_secondary_button_down_when_primary_button_pressed_on_the_neighbor_then_it_acts() {
        let secondary = button(PointerButton::Secondary, ON_A, true);
        assert_eq!(
            run_neighbors(&[
                &[moved(ON_A)],
                &[secondary],
                &[moved(ON_B)],
                &[down(ON_B)],
                &[up(ON_B)],
            ])
            .into_iter()
            .map(|frame| (frame.acting_on_press, frame.acting_on_release))
            .collect::<Vec<_>>(),
            [
                (vec![], vec![]),
                (vec![], vec![]),
                (vec![], vec![]),
                (vec!["b"], vec![]),
                (vec![], vec!["b"]),
            ]
        );
    }

    #[test]
    fn given_primary_button_down_outside_when_other_button_pressed_on_control_then_no_action() {
        let secondary = |pressed| button(PointerButton::Secondary, INSIDE, pressed);
        let used = frames(
            true,
            &[
                &[moved(OUTSIDE)],
                &[down(OUTSIDE)],
                &[moved(INSIDE)],
                &[secondary(true)],
                &[up(INSIDE)],
                &[secondary(false)],
            ],
        );

        for frame in used {
            assert_ne!(frame.state, State::Pressed);
            assert!(frame.actions.is_empty(), "{frame:?}");
        }
    }

    #[test]
    fn given_widget_above_a_control_when_pressed_then_control_does_not_act() {
        for sense in [Sense::click(), Sense::drag(), Sense::click_and_drag()] {
            let ctx = context(appearance_with(""));
            let run = |events| {
                let input = RawInput {
                    events,
                    ..window_input()
                };
                frame(&ctx, input, |ui| {
                    let control = Control::new(Id::unique("control"), RECT).act_on_press(ui);
                    let above = Rect::from_center_size(INSIDE, vec2(10.0, 10.0));
                    ui.interact(above, Id::unique("above"), sense);
                    control.is_activated
                })
            };
            let beside = INSIDE + vec2(20.0, 0.0);
            run(vec![]);
            run(vec![moved(INSIDE)]);

            assert!(!run(vec![down(INSIDE), moved(beside)]), "{sense:?}");
            assert!(!run(vec![up(beside)]), "{sense:?}");
            assert!(!run(vec![moved(INSIDE), down(INSIDE)]), "{sense:?}");
            run(vec![up(INSIDE)]);
            assert!(run(vec![moved(beside), down(beside)]), "{sense:?}");
        }
    }

    #[test]
    fn given_press_on_control_when_released_on_a_widget_above_it_then_no_action() {
        let ctx = context(appearance_with(""));
        let run = |events| {
            let input = RawInput {
                events,
                ..window_input()
            };
            frame(&ctx, input, |ui| {
                let control = Control::new(Id::unique("control"), RECT).act_on_release(ui);
                let above = Rect::from_center_size(INSIDE, vec2(10.0, 10.0));
                Control::new(Id::unique("above"), above).act_on_release(ui);
                (control.state, control.is_activated)
            })
        };
        let beside = INSIDE + vec2(20.0, 0.0);
        run(vec![]);
        run(vec![moved(beside)]);
        assert_eq!(run(vec![down(beside)]), (State::Pressed, false));

        assert_eq!(run(vec![moved(INSIDE)]), (State::Default, false));
        assert_eq!(run(vec![up(INSIDE)]), (State::Default, false));

        run(vec![moved(beside), down(beside)]);
        assert_eq!(run(vec![up(beside)]), (State::Hover, true));
    }

    #[test]
    fn given_cursor_that_leaves_the_window_when_frame_runs_then_no_hover() {
        assert_eq!(
            frames(true, &[&[moved(INSIDE)], &[Event::PointerGone]]),
            [idle(State::Hover), idle(State::Default)]
        );
    }

    #[test]
    fn given_disabled_control_when_used_then_no_hover_no_action_and_no_focus() {
        let mut window = Window::new(Moment::Release);
        window.focus_control();
        assert!(window.run(vec![]).has_focus);
        window.is_enabled = false;

        assert!(!window.run(vec![]).has_focus);
        assert!(window.ctx.memory(|memory| memory.focused()).is_none());
        let used = frames(false, &[&[moved(INSIDE)], &[down(INSIDE)], &[up(INSIDE)]]);
        assert_eq!(
            used,
            [
                idle(State::Disabled),
                idle(State::Disabled),
                idle(State::Disabled),
            ]
        );
    }

    #[test]
    fn given_press_when_control_was_disabled_then_no_action_until_the_next_press() {
        for moment in [Moment::Press, Moment::Release] {
            let mut window = Window::new(moment);
            window.run(vec![moved(INSIDE)]);
            window.run(vec![down(INSIDE)]);

            window.is_enabled = false;
            window.run(vec![]);
            window.is_enabled = true;
            assert!(!window.run(vec![]).is_activated);
            let enabled = window.run(vec![]);
            let released = window.run(vec![up(INSIDE)]);

            assert_eq!((enabled.state, enabled.is_activated), (State::Hover, false));
            assert!(!released.is_activated);
            let click = window.run(vec![down(INSIDE), up(INSIDE)]);
            assert!(click.is_activated);
        }
    }

    #[test]
    fn given_focus_when_other_place_pressed_then_focus_and_ring_stay() {
        let window = Window::new(Moment::Release);
        window.focus_control();

        for events in [
            vec![moved(OUTSIDE), down(OUTSIDE)],
            vec![up(OUTSIDE)],
            vec![],
        ] {
            assert!(window.run(events).has_focus);
        }
    }

    #[test]
    fn given_space_when_down_then_pressed_and_action_as_with_the_mouse() {
        let space = |pressed| Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        for moment in [Moment::Press, Moment::Release] {
            let window = Window::new(moment);
            window.focus_control();
            window.run(vec![]);

            // egui makes the second press a repeat, because the key is still down.
            let used: Vec<_> = [space(true), space(true), space(false)]
                .map(|event| window.run(vec![event]))
                .into_iter()
                .map(|control| (control.state, control.is_activated))
                .collect();

            assert_eq!(
                used,
                [
                    (State::Pressed, moment == Moment::Press),
                    (State::Pressed, false),
                    (State::Default, moment == Moment::Release),
                ]
            );
        }
    }
}
