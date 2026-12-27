//! The keyboard rules of `docs/design/behaviors/keyboard.md` and
//! `docs/design/behaviors/focus.md`. They replace the rules by which egui moves
//! the focus.
//!
//! - `Tab` and `Shift`+`Tab` move the focus from the top left to the bottom
//!   right. A disabled control is not a stop.
//! - An arrow key moves the focus inside a group. A group is one stop.
//! - `Space` activates the control with the focus.
//! - `Enter` activates the primary button of the view, or the link with the
//!   focus.
//!
//! When a rule uses a key, no control gets the press of that key.
//!
//! egui moves the focus in the order in which the program adds the controls,
//! moves it to each control near an arrow key, and removes it after `Esc` or a
//! click. This module replaces these rules. It uses the focus of egui, so
//! `Response::request_focus` gives a control the focus as usual.
//!
//! This module moves the focus at the start of a frame. `egui_muffin` makes
//! each press and each release of a key the first event of its frame. Thus the
//! text before `Tab` goes to the control that had the focus, and the text after
//! `Esc` goes to the control that gets the focus again.
//!
//! While an overlay has the keyboard, the keys apply only to the controls in
//! the overlay. See [`crate::overlay`].

use std::sync::Arc;
use std::{iter, mem};

use egui::{
    Context, Event, FocusDirection, Id, Key, LayerId, Modifiers, Order, Rangef, RawInput, Rect,
    Response, SurrenderFocusOn, Ui, UiKind, UiStack,
};

use crate::focus_ring;
use crate::overlay::{OverlayHost, PerViewport};
use crate::states::Activity;

/// The keys that a control of [`add_stop`] uses itself while it has the focus. It
/// always gets `Space` and the arrow keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OwnKeys {
    /// `Enter` does not activate the primary button. A `TextEdit::singleline` also
    /// needs `return_key(None)`. Without it, the input loses the focus after
    /// `Enter`.
    pub uses_enter: bool,
    /// `Tab` does not move the focus. `Shift`+`Tab` still moves the focus if the
    /// window has a different stop, so the user can leave the control.
    pub uses_tab: bool,
}

/// The key that moved the focus to a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// `Tab` or `Shift`+`Tab`.
    Tab,
    /// An arrow key in a group.
    Arrow,
}

/// Makes a control that is not a [`Control`](crate::states::Control), for example
/// the `TextEdit` of egui, a stop for `Tab`. Call the function in each frame.
///
/// When a key moves the focus to the control, the innermost scroll area around it
/// scrolls until the control is visible.
pub fn add_stop(ui: &Ui, response: &Response, own_keys: OwnKeys) {
    if response.enabled() {
        let stop = Stop::new(ui, response, StopKeys::Own(own_keys));
        stop.scroll_into_view_on_arrival(ui);
        stop.add(ui.ctx());
    }
}

/// Tells if the control has the focus of its window, so that it shows the focus
/// ring. `Response::has_focus` is different: it is false in a window without
/// the focus.
#[must_use]
pub fn has_focus(ctx: &Context, control: Id) -> bool {
    ctx.memory(|memory| memory.has_focus(control))
}

pub(crate) fn pressed_key_without_modifiers(event: &Event) -> Option<Key> {
    match *event {
        Event::Key {
            key,
            pressed: true,
            modifiers: Modifiers::NONE,
            ..
        } => Some(key),
        _ => None,
    }
}

/// The key that moved the focus to `control` in this frame.
#[must_use]
pub fn arrival(ctx: &Context, control: Id) -> Option<Arrival> {
    ViewportKeys::with(ctx, |keys| keys.arrival(control))
}

/// Adds a stop to this pass and tells what the keys do with it.
///
/// If a key gave the focus to the stop, the scroll area around it scrolls until
/// the stop is visible. If that area is in a different scroll area, the outer
/// area does not scroll, because egui gives the request only to the inner one. A
/// [`ScrollView`](crate::controls::scrollbar::ScrollView) also moves the views
/// around it.
pub(crate) fn register(ui: &Ui, stop: Stop) -> Activity {
    let ctx = ui.ctx();
    if arrival(ctx, stop.id).is_some() {
        ui.scroll_to_rect(stop.rect.expand(focus_ring::outset(ctx)), None);
    }
    ViewportKeys::with(ctx, |keys| {
        let activity = keys.activity(stop.id);
        keys.added_stops.push(stop);
        activity
    })
}

/// The result is `false` until the program adds the control in this pass.
pub(crate) fn has_rows(ctx: &Context, control: Id) -> bool {
    ViewportKeys::with(ctx, |keys| {
        keys.added_stop(control).is_some_and(Stop::has_rows)
    })
}

/// Tells if `control` added a stop in this pass for which `condition` is true.
fn is_stop_where(ctx: &Context, control: Id, condition: impl Fn(&Stop) -> bool) -> bool {
    let keys = ctx.plugin_or_default::<Keys>();
    let mut keys = keys.lock();
    let mut stops = keys.viewports.get(ctx.viewport_id()).stops.iter();
    stops.any(|stop| stop.id == control && condition(stop))
}

/// Adds a stop to this pass and tells what the keys do with it.
///
/// If a key gave the focus to the stop, the scroll area around it scrolls until
/// the stop is visible. If that area is in a different scroll area, the outer
/// area does not scroll, because egui gives the request only to the inner one. A
/// [`ScrollView`](crate::controls::scrollbar::ScrollView) also moves the views
/// around it.
pub(crate) fn register(ui: &Ui, stop: Stop) -> Activity {
    let ctx = ui.ctx();
    if arrival(ctx, stop.id).is_some() {
        ui.scroll_to_rect(stop.rect.expand(focus_ring::outset(ctx)), None);
    }
    let keys = ctx.plugin_or_default::<Keys>();
    let mut keys = keys.lock();
    let keys = keys.viewports.get_or_default(ctx.viewport_id());
    let activity = Activity {
        is_down: keys.held.is_some_and(|held| held.control == stop.id),
        change: Change {
            is_press: keys.pressed.contains(&stop.id),
            is_release: keys.released.contains(&stop.id),
        },
    };
    keys.stops.push(stop);
    activity
}

/// The membership of a control in a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GroupMember {
    pub group: Id,
    pub is_current: bool,
}

/// The group and the `Enter` rule of a [`Control`](crate::states::Control).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ControlKeys {
    pub membership: Option<GroupMembership>,
    pub enter_activation: EnterActivation,
    pub has_rows: bool,
}

impl ControlKeys {
    pub const DEFAULT: Self = Self {
        group: None,
        enter_activation: EnterActivation::Never,
        has_rows: false,
    };
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum StopKeys {
    Control(ControlKeys),
    Own(OwnKeys),
}

#[derive(Debug, Clone)]
pub(crate) struct Stop {
    id: Id,
    layer: LayerId,
    rect: Rect,
    /// The `Ui` that has the control, and all `Ui`s around it.
    ui: Arc<UiStack>,
    keys: StopKeys,
}

impl Stop {
    pub fn new(ui: &Ui, response: &Response, keys: StopKeys) -> Self {
        let is_visible = response.interact_rect.is_positive();
        Self {
            id: response.id,
            layer: response.layer_id,
            rect: response.rect,
            ui: Arc::clone(ui.stack()),
            keys,
        }
    }

    pub fn scroll_into_view_on_arrival(&self, ui: &Ui) {
        let ctx = ui.ctx();
        if arrival(ctx, self.id).is_some() {
            ui.scroll_to_rect(self.rect.expand(focus_ring::outset(ctx)), None);
        }
    }

    pub fn add(self, ctx: &Context) {
        ViewportKeys::with(ctx, |keys| keys.added_stops.push(self));
    }

    const fn control_keys(&self) -> Option<ControlKeys> {
        match self.keys {
            StopKeys::Control(keys) => Some(keys),
            StopKeys::Own(_) => None,
        }
    }

    fn has_enter_activation(&self, activation: EnterActivation) -> bool {
        self.control_keys()
            .is_some_and(|keys| keys.enter_activation == activation)
    }

    fn own_keys(&self) -> OwnKeys {
        match self.keys {
            StopKeys::Control(_) => OwnKeys::default(),
            StopKeys::Own(keys) => keys,
        }
    }

    fn membership(&self) -> Option<GroupMembership> {
        self.control_keys()?.membership
    }

    fn group(&self) -> Option<Id> {
        self.membership().map(|membership| membership.group)
    }

    fn is_current_member(&self) -> bool {
        self.membership()
            .is_some_and(|membership| membership.is_current)
    }

    fn without_group(self) -> Self {
        let keys = match self.keys {
            StopKeys::Control(keys) => StopKeys::Control(ControlKeys {
                membership: None,
                ..keys
            }),
            own @ StopKeys::Own(_) => own,
        };
        Self { keys, ..self }
    }

    /// Moves this stop, which is gone, as the contents of its scroll area moved.
    /// The user can scroll the area, and egui also moves the contents when they
    /// become shorter. `stops` are the stops that the user sees now.
    fn moved_with_contents(self, stops: &[&Self]) -> Self {
        let distance = self
            .ui
            .iter()
            .filter(|ui| is_scroll_area(ui))
            .find_map(|before| {
                let shown = shown_stops
                    .iter()
                    .flat_map(|stop| stop.ui_stack.iter())
                    .find(|ui| ui.unique_id == before.unique_id)?;
                Some(shown.max_rect.min - before.max_rect.min)
            })
            .unwrap_or_default();
        let rect = self.rect.translate(offset);
        Self { rect, ..self }
    }
}

#[derive(Debug, Clone, Copy)]
struct HeldKey {
    key: Key,
    control: Id,
    focus_at_press: Option<Id>,
}

#[derive(Clone, Copy)]
struct KeyPress {
    key: Key,
    modifiers: Modifiers,
    is_repeat: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Next,
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Delivery {
    ToControls,
    Consumed,
}

#[derive(Default)]
pub(crate) struct Keys {
    viewports: PerViewport<ViewportKeys>,
}

#[derive(Default)]
struct ViewportKeys {
    added_stops: Vec<Stop>,
    shown_stops: Vec<Stop>,
    // A control can become disabled or disappear while it has the focus. Then `Tab`
    // continues from the place of its stop. We keep one stop for each layer, and the
    // most recent one is the last.
    last_focused_stops: Vec<Stop>,
    held: Option<HeldKey>,
    pressed_controls: Vec<Id>,
    released_controls: Vec<Id>,
    arrived: Option<(Id, Arrival)>,
    focus_before_events: Option<Id>,
}

impl egui::Plugin for Keys {
    fn debug_name(&self) -> &'static str {
        "muffin_ui keys"
    }

    fn setup(&mut self, ctx: &Context) {
        // The host must know the end of each pass, also before the first overlay.
        ctx.plugin_or_default::<OverlayHost>();
        ctx.options_mut(|options| {
            options.input_options.surrender_focus_on = SurrenderFocusOn::Never;
        });
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let viewport = input.viewport_id;
        let focus = if viewport == ctx.viewport_id() {
            OverlayHost::hold_focus_in_top_overlay(ctx);
            ctx.memory(|memory| memory.focused())
        } else {
            // The pass of a popup starts in the pass of its parent, and `ctx` still gives
            // the focus of the parent. The program cannot request the focus of the popup
            // between two passes of the popup.
            OverlayHost::focus_after_last_pass(ctx, viewport)
        };
        self.viewports.get_or_default(viewport).focus_before_events = focus;
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        self.viewports.begin_pass(ctx.viewport_id()).begin_pass(ctx);
    }
}

impl ViewportKeys {
    fn with<R>(ctx: &Context, run: impl FnOnce(&mut Self) -> R) -> R {
        let keys = ctx.plugin_or_default::<Keys>();
        run(keys.lock().viewports.get_or_default(ctx.viewport_id()))
    }

    fn arrival(&self, control: Id) -> Option<Arrival> {
        self.arrived
            .and_then(|(target, arrival)| (target == control).then_some(arrival))
    }

    fn activity(&self, control: Id) -> Activity {
        Activity {
            is_down: self.held.is_some_and(|held| held.control == control),
            change: Change {
                is_press: self.pressed_controls.contains(&control),
                is_release: self.released_controls.contains(&control),
            },
        }
    }

    fn added_stop(&self, control: Id) -> Option<&Stop> {
        self.added_stops.iter().find(|stop| stop.id == control)
    }

    fn focused_stop(&self, focus: Option<Id>) -> Option<&Stop> {
        let focus = focus?;
        self.shown_stops.iter().find(|stop| stop.id == focus)
    }

    fn stops_in_keyboard_layer(&self, ctx: &Context) -> impl Iterator<Item = &Stop> {
        let keyboard_layer = OverlayHost::keyboard_layer(ctx);
        self.shown_stops
            .iter()
            .filter(move |stop| keyboard_layer.is_none_or(|layer| stop.layer == layer))
    }

    fn begin_pass(&mut self, ctx: &Context) {
        // We move the focus at the start of the frame. `egui_muffin` makes each press
        // and each release of a key the first event of its frame. Thus the text before
        // `Tab` goes to the control that had the focus, and the text after it goes to
        // the control that gets the focus.
        mem::swap(&mut self.added_stops, &mut self.shown_stops);
        self.added_stops.clear();
        self.pressed_controls.clear();
        self.released_controls.clear();
        self.arrived = None;

        let egui_focus = ctx.memory_mut(|memory| {
            memory.move_focus(FocusDirection::None);
            memory.focused()
        });
        // egui removes the focus after `Esc`.
        let mut focus = egui_focus.or(self.focus_before_events);
        self.cancel_interrupted_press(ctx, focus);
        // `apply_event` reads the places of the views from egui. It cannot do this
        // inside `Context::input_mut`.
        let mut events = ctx.input_mut(|input| mem::take(&mut input.events));
        events.retain(|event| self.apply_event(ctx, event, &mut focus) == Delivery::ToControls);
        ctx.input_mut(|input| input.events = events);
        if let Some(focus) = focus
            && egui_focus != Some(focus)
        {
            ctx.memory_mut(|memory| memory.request_focus(focus));
            OverlayHost::note_focus(ctx);
        }
        self.update_last_focused_stops(ctx, focus);
    }

    fn cancel_interrupted_press(&mut self, ctx: &Context, focus: Option<Id>) {
        // The mouse or the program can move the focus while the key is down. The
        // control can also become disabled, disappear, or be below a new overlay.
        let is_interrupted = self.held.is_some_and(|held| {
            held.focus_at_press != focus
                || self
                    .stops_in_keyboard_layer(ctx)
                    .all(|stop| stop.id != held.control)
        });
        if is_interrupted {
            self.held = None;
        }
    }

    fn update_last_focused_stops(&mut self, ctx: &Context, focus: Option<Id>) {
        // When an overlay opens again, `Tab` starts at its first stop.
        self.last_focused_stops.retain(|last| {
            last.layer.order == Order::Background || OverlayHost::is_shown(ctx, last.layer)
        });
        if let Some(stop) = self.focused_stop(focus).cloned() {
            self.last_focused_stops
                .retain(|last| last.layer != stop.layer);
            self.last_focused_stops.push(stop);
        }
    }

    /// The stops that the keys can reach: all stops, or the stops in the
    /// overlay that has the keyboard.
    fn reachable(&self, overlay: Option<LayerId>) -> impl Iterator<Item = &Stop> {
        self.shown_stops
            .iter()
            .filter(move |stop| overlay.is_none_or(|layer| stop.layer == layer))
    }

    /// Applies one event. Returns `false` if the controls do not get the event.
    fn apply(
        &mut self,
        ctx: &Context,
        event: &Event,
        overlay: Option<LayerId>,
        focus: &mut Option<Id>,
    ) -> Delivery {
        match *event {
            // `Space` gives a key event and a text event. A control can act on the
            // key and give the focus to a text input. If we keep the text event,
            // that input can type the space in the same frame.
            Event::Text(ref text) if text == " " && self.is_on_control(*focus) => {
                Delivery::Consumed
            }
            Event::WindowFocused(false) => {
                // The release of the key can go to a different window.
                self.held = None;
                Delivery::ToControls
            }
            Event::Key {
                key,
                pressed: true,
                repeat: is_repeat,
                modifiers,
                ..
            } => {
                let press = KeyPress {
                    key,
                    modifiers,
                    is_repeat,
                };
                self.apply_press(ctx, press, focus)
            }
            Event::Key {
                key,
                pressed: false,
                ..
            } => {
                if let Some(held) = self.held.take_if(|held| held.key == key) {
                    self.released_controls.push(held.control);
                }
                Delivery::ToControls
            }
            _ => Delivery::ToControls,
        }
    }

    fn is_on_control(&self, focus: Option<Id>) -> bool {
        self.focused_stop(focus)
            .is_some_and(|stop| stop.control_keys().is_some())
    }

    fn apply_press(&mut self, ctx: &Context, press: KeyPress, focus: &mut Option<Id>) -> Delivery {
        let own_keys = self
            .focused_stop(*focus)
            .map_or(OwnKeys::default(), Stop::own_keys);
        if press.key == Key::Tab && press.modifiers.shift_only() {
            return self.apply_tab(ctx, Step::Previous, focus);
        }
        if press.modifiers != Modifiers::NONE {
            return Delivery::ToControls;
        }
        match press.key {
            Key::Tab if !own_keys.uses_tab => self.apply_tab(ctx, Step::Next, focus),
            Key::ArrowDown | Key::ArrowRight => self.apply_arrow(ctx, Step::Next, focus),
            Key::ArrowUp | Key::ArrowLeft => self.apply_arrow(ctx, Step::Previous, focus),
            Key::Space if self.is_on_control(*focus) => {
                self.press_control(press, *focus, *focus);
                Delivery::Consumed
            }
            Key::Enter if !own_keys.uses_enter => {
                let target = self.enter_target(ctx, *focus);
                self.press_control(press, target, *focus);
                // For egui, `Enter` is a click on the control with the focus.
                if focus.is_none() && target.is_none() {
                    Delivery::ToControls
                } else {
                    Delivery::Consumed
                }
            }
            _ => Delivery::ToControls,
        }
    }

    fn apply_tab(&mut self, ctx: &Context, step: Step, focus: &mut Option<Id>) -> Delivery {
        match self.tab_target(ctx, step, *focus) {
            Some(target) => {
                self.move_focus(focus, target, Arrival::Tab);
                Delivery::Consumed
            }
            None => Delivery::ToControls,
        }
    }

    fn apply_arrow(&mut self, ctx: &Context, step: Step, focus: &mut Option<Id>) -> Delivery {
        let Some(member) = self
            .focused_stop(*focus)
            .filter(|stop| stop.group().is_some())
        else {
            return Delivery::ToControls;
        };
        if let Some(target) = self.neighbor_in_group(ctx, step, member) {
            self.move_focus(focus, target, Arrival::Arrow);
        }
        Delivery::Consumed
    }

    fn enter_target(&self, ctx: &Context, focus: Option<Id>) -> Option<Id> {
        self.focused_stop(focus)
            .filter(|stop| stop.has_enter_activation(EnterActivation::WithFocus))
            .or_else(|| {
                self.stops_in_keyboard_layer(ctx)
                    .find(|stop| stop.has_enter_activation(EnterActivation::AsPrimaryButton))
            })
            .map(|stop| stop.id)
    }

    fn press_control(&mut self, press: KeyPress, control: Option<Id>, focus: Option<Id>) {
        if let Some(control) = control
            && !press.is_repeat
        {
            self.held = Some(HeldKey {
                key: press.key,
                control,
                focus_at_press: focus,
            });
            self.pressed_controls.push(control);
        }
    }

    fn move_focus(&mut self, focus: &mut Option<Id>, target: Id, arrival: Arrival) {
        *focus = Some(target);
        self.arrived = Some((target, arrival));
        // The user cancels the action of the control that loses the focus.
        self.held = None;
    }

    fn tab_target(&self, ctx: &Context, step: Step, focus: Option<Id>) -> Option<Id> {
        let mut stops: Vec<&Stop> = self
            .reachable_stops(overlay)
            .filter(|stop| !stop.is_cut_off)
            .collect();
        let is_reachable = |id| stops.iter().any(|stop| stop.id == id);
        let reachable_focus = focus.filter(|focus| is_reachable(*focus));
        let last_focused = self
            .last_focused_stop_in_layers_of(&stops)
            .filter(|_| reachable_focus.is_none());
        // The keys cannot reach this stop now. We add it only to mark its place in
        // the order, and outside its group it has its own place.
        let marker = last_focused
            .filter(|last_focused| !is_reachable(last_focused.id))
            .map(|last_focused| {
                last_focused
                    .clone()
                    .without_group()
                    .moved_with_contents_of_scroll_area(&stops)
            });
        if let Some(marker) = &marker {
            // A different control can now have the place of this stop, for example
            // the next row of a list. That control comes after this stop.
            stops.insert(0, marker);
        }

        let origin = reachable_focus.or(last_focused.map(|last_focused| last_focused.id));
        let order = tab_order(ctx, &stops);
        let origin_index = origin.and_then(|origin| {
            order
                .iter()
                .position(|position| position.stops().any(|stop| stop.id == origin))
        });
        let last_index = order.len().checked_sub(1)?;
        let target_index = match (origin_index, step) {
            (Some(index), Step::Next) if index < last_index => index + 1,
            (_, Step::Next) => 0,
            (None | Some(0), Step::Previous) => last_index,
            (Some(index), Step::Previous) => index - 1,
        };
        // The order has one position, and the focus is already in it. Without this
        // condition, `Tab` moves the focus to the current member of a group.
        if origin_index == Some(target_index) && origin == focus {
            return None;
        }
        order.get(target_index).map(TabPosition::entry)
    }

    fn last_focused_stop_in_layers_of(&self, stops: &[&Stop]) -> Option<&Stop> {
        self.last_focused_stops
            .iter()
            .rev()
            .find(|last_focused| stops.iter().any(|stop| stop.layer == last_focused.layer))
    }

    fn neighbor_in_group(&self, ctx: &Context, step: Step, member: &Stop) -> Option<Id> {
        let members = self
            .shown_stops
            .iter()
            .filter(|stop| stop.group_id() == Some(group));
        let members = sort_members(ctx, members);
        let position = members.iter().position(|stop| stop.id == focus)?;
        let target = match step {
            Step::Next => position + 1,
            Step::Previous => position.checked_sub(1)?,
        };
        members.get(target_index).map(|stop| stop.id)
    }
}

struct TabPosition<'a> {
    first: &'a Stop,
    others: Vec<&'a Stop>,
}

impl<'a> TabPosition<'a> {
    fn from_members(ctx: &Context, members: Vec<&'a Stop>) -> Option<Self> {
        let mut members = in_reading_order(ctx, members).into_iter();
        Some(Self {
            first: members.next()?,
            others: members.collect(),
        })
    }

    fn stops(&self) -> impl Iterator<Item = &'a Stop> {
        iter::once(self.first).chain(self.others.iter().copied())
    }

    fn entry(&self) -> Id {
        self.stops()
            .find(|stop| stop.is_current_member())
            .unwrap_or(self.first)
            .id
    }
}

fn tab_order<'a>(ctx: &Context, stops: &[&'a Stop]) -> Vec<TabPosition<'a>> {
    let mut groups: Vec<(Option<Id>, Vec<&Stop>)> = Vec::new();
    for &stop in stops {
        let group = stop.group();
        let known_group = groups
            .iter_mut()
            .find(|(id, _)| group.is_some() && *id == group);
        match known_group {
            Some((_, members)) => members.push(stop),
            None => groups.push((group, vec![stop])),
        }
    }
    let positions = groups
        .into_iter()
        .filter_map(|(_, members)| TabPosition::from_members(ctx, members))
        .collect();
    in_reading_order(ctx, positions)
}

trait Placed {
    fn rect(&self) -> Rect;
    fn ui_stack(&self) -> &UiStack;
}

impl Placed for &Stop {
    fn rect(&self) -> Rect {
        self.rect
    }

    fn ui_stack(&self) -> &UiStack {
        &self.ui_stack
    }
}

impl Placed for TabPosition<'_> {
    fn rect(&self) -> Rect {
        self.stops()
            .fold(Rect::NOTHING, |rect, stop| rect.union(stop.rect))
    }

    fn ui_stack(&self) -> &UiStack {
        &self.first.ui_stack
    }
}

fn in_reading_order<T: Placed>(ctx: &Context, entries: Vec<T>) -> Vec<T> {
    // A scroll area or a panel, for example a sidebar, is one block at its place in
    // the view around it. Otherwise the order changes when the user scrolls.
    let mut window = View::new(Rect::EVERYTHING, Rect::EVERYTHING);
    for entry in entries {
        let mut views: Vec<&UiStack> = entry
            .ui_stack()
            .iter()
            .filter(|ui| is_scroll_area(ui) || ui.is_panel_ui())
            .collect();
        views.reverse();
        let innermost_view = views.into_iter().fold(&mut window, |outer, ui| {
            outer.find_or_add_inner_view(ctx, ui)
        });
        innermost_view.own_entries.push(entry);
    }
    window.into_reading_order()
}

struct View<T> {
    rect: Rect,
    visible_part: Rect,
    own_entries: Vec<T>,
    inner_views: Vec<(Id, Self)>,
}

impl<T: Placed> View<T> {
    const fn new(rect: Rect, visible_part: Rect) -> Self {
        Self {
            rect,
            visible_part,
            own_entries: Vec::new(),
            inner_views: Vec::new(),
        }
    }

    fn find_or_add_inner_view(&mut self, ctx: &Context, ui: &UiStack) -> &mut Self {
        let known = self
            .inner_views
            .iter()
            .position(|(id, _)| *id == ui.unique_id);
        let index = known.unwrap_or_else(|| {
            let view = self.new_inner_view(ctx, ui);
            self.inner_views.push((ui.unique_id, view));
            self.inner_views.len() - 1
        });
        &mut self.inner_views[index].1
    }

    fn new_inner_view(&self, ctx: &Context, ui: &UiStack) -> Self {
        let contents = ctx.viewport(|viewport| {
            let widgets = &viewport.prev_pass.widgets;
            widgets.get(ui.unique_id).copied()
        });
        let Some(contents) = contents else {
            // Only a stop from `ViewportKeys::last_focused_stops` can be in such a
            // view. The program removed the view, or egui gave it a new id.
            return Self::new(ui.max_rect, ui.max_rect);
        };
        let visible_part = contents.interact_rect;
        // The contents of a scroll area can be larger than the area. `max_rect`
        // has the size of the area, but it moves when the user scrolls.
        let size = contents.rect.size().min(ui.max_rect.size());
        let outer = self.visible_part;
        let rect = Rect::from_x_y_ranges(
            full_range(visible_part.x_range(), outer.x_range(), size.x),
            full_range(visible_part.y_range(), outer.y_range(), size.y),
        );
        Self::new(rect, visible_part)
    }

    fn into_reading_order(self) -> Vec<T> {
        let own_entries = self
            .own_entries
            .into_iter()
            .map(|entry| (entry.rect(), vec![entry]));
        let inner_views = self
            .inner_views
            .into_iter()
            .map(|(_, view)| (view.rect, view.into_reading_order()));
        let mut blocks: Vec<_> = own_entries.chain(inner_views).collect();
        sort_by_rows(&mut blocks);
        blocks.into_iter().flat_map(|(_, block)| block).collect()
    }
}

fn full_range(visible: Rangef, outer_visible: Rangef, size: f32) -> Rangef {
    // If the outer view hides the two ends of the view, we cannot find its place. Then
    // the range starts at the visible part.
    let is_only_min_hidden = visible.min <= outer_visible.min && visible.max < outer_visible.max;
    let min = if is_only_min_hidden {
        visible.max - size
    } else {
        visible.min
    };
    Rangef::new(min, min + size)
}

fn sort_by_rows<T>(entries: &mut [(Rect, T)]) {
    entries.sort_by(|(a, _), (b, _)| a.top().total_cmp(&b.top()));
    let mut rest = entries;
    while let Some((first, _)) = rest.first() {
        let mut row = first.y_range();
        let mut entry_count = 1;
        for (rect, _) in &rest[1..] {
            // The controls of one row can have different heights and top edges.
            // Thus a control is in the row if it shares half of its height, or half
            // of the height of the row, with all controls of the row.
            let shared = row.intersection(rect.y_range());
            if 2.0 * shared.span() < row.span().min(rect.height()) {
                break;
            }
            row = shared;
            entry_count += 1;
        }
        let (in_row, below) = rest.split_at_mut(entry_count);
        in_row.sort_by(|(a, _), (b, _)| a.left().total_cmp(&b.left()));
        rest = below;
    }
}

#[cfg(test)]
mod tests {
    use egui::{
        CentralPanel, Panel, PointerButton, ScrollArea, Sense, TextEdit, UiBuilder, Vec2, pos2,
        vec2,
    };

    use super::*;
    use crate::states::{Control, State};
    use crate::style::tests::{appearance_with, context, frame, window_input};

    const CONTROL_SIZE: Vec2 = vec2(80.0, 28.0);
    const INPUT_SIZE: Vec2 = vec2(200.0, 28.0);

    #[derive(Clone, Copy)]
    struct Item {
        name: &'static str,
        rect: Rect,
        is_enabled: bool,
        is_primary: bool,
        membership: Option<GroupMembership>,
    }

    fn control_rect(x: f32, y: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), CONTROL_SIZE)
    }

    fn item(name: &'static str, x: f32, y: f32) -> Item {
        Item {
            name,
            rect: control_rect(x, y),
            is_enabled: true,
            is_primary: false,
            membership: None,
        }
    }

    fn in_group(is_current: bool, item: Item) -> Item {
        Item {
            membership: Some(GroupMembership {
                group: Id::unique("group"),
                is_current,
            }),
            ..item
        }
    }

    fn add(ui: &Ui, item: Item) -> Option<&'static str> {
        let mut control = Control::new(Id::unique(item.name), item.rect).enabled(item.is_enabled);
        if item.is_primary {
            control = control.primary();
        }
        if let Some(GroupMembership { group, is_current }) = item.membership {
            control = control.in_group(group, is_current);
        }
        control.act_on_release(ui).is_activated.then_some(item.name)
    }

    fn activated_in_frame(ctx: &Context, items: &[Item], events: Vec<Event>) -> Vec<&'static str> {
        frame(ctx, window_input_with(events), |ui| {
            items.iter().filter_map(|item| add(ui, *item)).collect()
        })
    }

    fn new_window(items: &[Item]) -> Context {
        let ctx = context(appearance_with(""));
        activated_in_frame(&ctx, items, vec![]);
        ctx
    }

    fn press(key: Key) -> Event {
        key_event(key, true, Modifiers::NONE)
    }

    fn release(key: Key) -> Event {
        key_event(key, false, Modifiers::NONE)
    }

    fn shift_tab() -> Event {
        key_event(Key::Tab, true, Modifiers::SHIFT)
    }

    fn focused_id(ctx: &Context) -> Option<Id> {
        ctx.memory(|memory| memory.focused())
    }

    fn request_focus(ctx: &Context, control: Id) {
        ctx.memory_mut(|memory| memory.request_focus(control));
    }

    fn focused(ctx: &Context, items: &[Item]) -> Option<&'static str> {
        let focus = focused_id(ctx)?;
        items
            .iter()
            .map(|item| item.name)
            .find(|name| Id::unique(name) == focus)
    }

    fn focus_after_each_event(
        ctx: &Context,
        items: &[Item],
        events: impl IntoIterator<Item = Event>,
    ) -> Vec<Option<&'static str>> {
        events
            .into_iter()
            .map(|event| {
                activated_in_frame(ctx, items, vec![event]);
                focused(ctx, items)
            })
            .collect()
    }

    #[test]
    fn given_controls_in_other_order_when_tab_pressed_then_top_left_to_bottom_right() {
        let small = Item {
            // This control is in the first row, although its top edge is lower.
            rect: Rect::from_min_size(pos2(100.0, 16.0), vec2(16.0, 16.0)),
            ..item("small", 0.0, 0.0)
        };
        let disabled = Item {
            is_enabled: false,
            ..item("disabled", 100.0, 50.0)
        };
        let items = [
            item("below right", 200.0, 50.0),
            item("top right", 200.0, 10.0),
            disabled,
            item("below left", 10.0, 50.0),
            small,
            item("top left", 10.0, 10.0),
        ];
        let ctx = new_window(&items);
        let order = [
            "top left",
            "small",
            "top right",
            "below left",
            "below right",
        ];

        let forward = focus_after_each_event(&ctx, &items, vec![press(Key::Tab); 6]);
        let backward = focus_after_each_event(&ctx, &items, vec![shift_tab(); 5]);

        let expected = order.iter().chain(&order[..1]).copied().map(Some);
        assert_eq!(forward, expected.collect::<Vec<_>>());
        let expected = order.iter().rev().copied().map(Some);
        assert_eq!(backward, expected.collect::<Vec<_>>());
    }

    fn add_next(ui: &mut Ui, name: &'static str) -> Rect {
        let (_, rect) = ui.allocate_space(CONTROL_SIZE);
        Control::new(Id::unique(name), rect).act_on_release(ui);
        rect
    }

    fn focus_after_each_press(
        key: &Event,
        names: &[&'static str],
        mut show: impl FnMut(&mut Ui),
    ) -> Vec<&'static str> {
        let ctx = context(appearance_with(""));
        let mut run = |events| frame(&ctx, window_input_with(events), &mut show);
        run(vec![]);
        run(vec![]);
        names
            .iter()
            .map(|_| {
                run(vec![key.clone()]);
                // A scroll area can need two frames to move its contents.
                run(vec![]);
                run(vec![]);
                let focus = focused_id(&ctx);
                let name = names.iter().find(|name| focus == Some(Id::unique(name)));
                *name.unwrap()
            })
            .collect()
    }

    fn assert_tab_order(names: &[&'static str], mut show: impl FnMut(&mut Ui)) {
        assert_eq!(
            focus_after_each_press(&press(Key::Tab), names, &mut show),
            names
        );
        let mut backward = focus_after_each_press(&shift_tab(), names, &mut show);
        backward.reverse();
        assert_eq!(backward, names);
    }

    fn scroll_area(name: &'static str, height: f32) -> ScrollArea {
        ScrollArea::vertical()
            .id_salt(name)
            .max_height(height)
            .animated(false)
    }

    fn add_tall_column(ui: &mut Ui, names: &[&'static str]) {
        ui.vertical(|ui| {
            for name in names {
                add_next(ui, name);
            }
            ui.allocate_space(vec2(80.0, 500.0));
        });
    }

    #[test]
    fn given_panels_when_tab_pressed_then_controls_of_each_panel_come_together() {
        let names = [
            "toolbar",
            "sidebar 1",
            "sidebar 2",
            "content start",
            "inner 1",
            "inner 2",
            "content end",
        ];
        assert_tab_order(&names, |ui| {
            Panel::top("toolbar").show(ui, |ui| add_next(ui, "toolbar"));
            Panel::left("sidebar").show(ui, |ui| {
                add_next(ui, "sidebar 1");
                add_next(ui, "sidebar 2");
            });
            CentralPanel::default().show(ui, |ui| {
                add_next(ui, "content start");
                scroll_area("inner", 100.0).show(ui, |ui| {
                    add_tall_column(ui, &["inner 1", "inner 2"]);
                });
                add_next(ui, "content end");
            });
        });
    }

    #[test]
    fn given_scroll_area_beside_a_button_when_tab_pressed_then_left_to_right() {
        let names = ["left", "row 1", "row 2", "right"];
        assert_tab_order(&names, |ui| {
            ui.horizontal_top(|ui| {
                add_next(ui, "left");
                scroll_area("rows", 200.0).show(ui, |ui| add_tall_column(ui, &["row 1", "row 2"]));
                add_next(ui, "right");
            });
        });
    }

    #[test]
    fn given_horizontal_scroll_area_when_tab_pressed_then_between_its_neighbors() {
        let names = ["above", "column 1", "column 2", "below"];
        assert_tab_order(&names, |ui| {
            add_next(ui, "above");
            ScrollArea::horizontal().max_width(100.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    add_next(ui, "column 1");
                    add_next(ui, "column 2");
                });
            });
            add_next(ui, "below");
        });
    }

    #[test]
    fn given_scroll_areas_side_by_side_when_tab_pressed_then_one_after_the_other() {
        let names = ["left 1", "left 2", "right 1", "right 2"];
        for (scrolled_left, scrolled_right) in [(0.0, 0.0), (150.0, 0.0), (0.0, 150.0)] {
            assert_tab_order(&names, |ui| {
                ui.horizontal_top(|ui| {
                    scroll_area("left", 200.0)
                        .vertical_scroll_offset(scrolled_left)
                        .show(ui, |ui| add_tall_column(ui, &names[..2]));
                    scroll_area("right", 200.0)
                        .vertical_scroll_offset(scrolled_right)
                        .show(ui, |ui| add_tall_column(ui, &names[2..]));
                });
            });
        }
    }

    #[test]
    fn given_scroll_area_in_a_page_when_tab_pressed_then_order_stays_at_each_page_position() {
        let names = ["first", "inner 1", "inner 2", "beside", "last", "save"];
        let [below_visible_part, in_it, partly_above_it, above_it] = [0.0, 300.0, 370.0, 600.0];
        for page_position in [below_visible_part, in_it, partly_above_it, above_it] {
            for inner_position in [0.0, 400.0] {
                assert_tab_order(&names, |ui| {
                    scroll_area("page", 150.0)
                        .vertical_scroll_offset(page_position)
                        .show(ui, |ui| {
                            add_next(ui, "first");
                            ui.allocate_space(vec2(80.0, 300.0));
                            ui.horizontal_top(|ui| {
                                scroll_area("inner", 100.0)
                                    .vertical_scroll_offset(inner_position)
                                    .show(ui, |ui| add_tall_column(ui, &["inner 1", "inner 2"]));
                                add_next(ui, "beside");
                            });
                            add_next(ui, "last");
                            ui.allocate_space(vec2(80.0, 300.0));
                        });
                    add_next(ui, "save");
                });
            }
        }
    }

    #[test]
    fn given_group_when_keys_pressed_then_one_stop_and_arrows_inside() {
        let disabled = Item {
            is_enabled: false,
            ..in_group(false, item("disabled", 200.0, 50.0))
        };
        let items = [
            item("before", 10.0, 10.0),
            in_group(false, item("first", 10.0, 50.0)),
            in_group(true, item("current", 100.0, 50.0)),
            disabled,
            in_group(false, item("last", 300.0, 50.0)),
            item("after", 10.0, 90.0),
        ];
        let ctx = new_window(&items);

        let focus = focus_after_each_event(
            &ctx,
            &items,
            [
                press(Key::Tab),
                press(Key::ArrowDown),
                press(Key::Tab),
                press(Key::ArrowRight),
                press(Key::ArrowDown),
                press(Key::ArrowLeft),
                press(Key::ArrowUp),
                press(Key::ArrowUp),
                press(Key::Tab),
                shift_tab(),
            ],
        );

        assert_eq!(
            focus,
            [
                "before", "before", "current", "last", "last", "current", "first", "first",
                "after", "current",
            ]
            .map(Some)
        );
    }

    #[test]
    fn given_arrow_in_group_when_focus_moves_then_control_knows_the_key() {
        let ctx = new_window(&[]);
        let arrivals = |events| {
            frame(&ctx, window_input_with(events), |ui| {
                [0.0, 100.0].map(|x| {
                    Control::new(Id::unique(x as u32), control_rect(x, 0.0))
                        .in_group(Id::unique("group"), false)
                        .act_on_press(ui)
                        .arrival
                })
            })
        };
        arrivals(vec![]);

        assert_eq!(arrivals(vec![press(Key::Tab)]), [Some(Arrival::Tab), None]);
        assert_eq!(
            arrivals(vec![press(Key::ArrowRight)]),
            [None, Some(Arrival::Arrow)]
        );
        assert_eq!(arrivals(vec![]), [None, None]);
    }

    #[test]
    fn given_control_that_becomes_disabled_before_a_resize_when_tab_pressed_then_next_control() {
        let mut items = [
            item("a", 10.0, 10.0),
            item("b", 100.0, 10.0),
            item("c", 200.0, 10.0),
        ];
        let ctx = new_window(&items);
        focus_after_each_event(&ctx, &items, [press(Key::Tab), press(Key::Tab)]);
        assert_eq!(focused(&ctx, &items), Some("b"));

        items[1].is_enabled = false;
        activated_in_frame(&ctx, &items, vec![]);
        assert_eq!(focused(&ctx, &items), None);
        let larger_window = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0));
        for events in [vec![], vec![press(Key::Tab)]] {
            let input = RawInput {
                screen_rect: Some(larger_window),
                ..window_input_with(events)
            };
            frame(&ctx, input, |ui| {
                for item in items {
                    add(ui, item);
                }
            });
        }

        assert_eq!(focused(&ctx, &items), Some("c"));
    }

    #[test]
    fn given_removed_control_when_tab_pressed_then_control_at_its_place_or_the_previous_one() {
        let before = [
            item("row 1", 10.0, 10.0),
            item("row 2", 10.0, 50.0),
            item("row 3", 10.0, 90.0),
        ];
        let after = [item("row 1", 10.0, 10.0), item("row 3", 10.0, 50.0)];
        for (key, target) in [(press(Key::Tab), "row 3"), (shift_tab(), "row 1")] {
            let ctx = new_window(&before);
            focus_after_each_event(&ctx, &before, [press(Key::Tab), press(Key::Tab)]);
            assert_eq!(focused(&ctx, &before), Some("row 2"));

            activated_in_frame(&ctx, &after, vec![]);

            assert_eq!(focus_after_each_event(&ctx, &after, [key]), [Some(target)]);
        }
    }

    #[test]
    fn given_contents_that_move_after_a_control_is_gone_when_tab_pressed_then_its_neighbor() {
        const ROWS: [&str; 6] = ["row 0", "row 1", "row 2", "row 3", "row 4", "row 5"];
        for (gone, next, previous) in [
            ("row 3", "row 4", "row 2"),
            ("row 4", "row 5", "row 3"),
            ("row 5", "below", "row 4"),
        ] {
            for (key, target) in [(press(Key::Tab), next), (shift_tab(), previous)] {
                for is_removed in [true, false] {
                    let ctx = context(appearance_with(""));
                    let run = |is_gone: bool, offset: Option<f32>, events| {
                        frame(&ctx, window_input_with(events), |ui| {
                            let mut area = scroll_area("rows", 100.0);
                            if let Some(offset) = offset {
                                area = area.vertical_scroll_offset(offset);
                            }
                            area.show(ui, |ui| {
                                for row in ROWS {
                                    let is_row_gone = is_gone && row == gone;
                                    if is_row_gone && is_removed {
                                        continue;
                                    }
                                    let (_, rect) = ui.allocate_space(CONTROL_SIZE);
                                    Control::new(Id::unique(row), rect)
                                        .enabled(!is_row_gone)
                                        .act_on_release(ui);
                                }
                            });
                            add_next(ui, "below");
                        });
                    };
                    run(false, None, vec![]);
                    request_focus(&ctx, Id::unique(gone));
                    let end_of_area = Some(1000.0);
                    run(false, end_of_area, vec![]);
                    run(false, None, vec![]);

                    run(true, None, vec![]);
                    if !is_removed {
                        run(true, Some(0.0), vec![]);
                    }
                    run(true, None, vec![]);
                    run(true, None, vec![]);
                    run(true, None, vec![key.clone()]);

                    let case = format!("{gone}, removed: {is_removed}, {key:?}");
                    assert_eq!(focused_id(&ctx), Some(Id::unique(target)), "{case}");
                }
            }
        }
    }

    #[test]
    fn given_only_stop_that_lost_the_focus_when_tab_pressed_then_it_gets_the_focus() {
        let button = item("a", 10.0, 10.0);
        let member = item("b", 100.0, 10.0);
        let disabled = |item| Item {
            is_enabled: false,
            ..item
        };
        for (name, items, without_focus) in [
            ("disabled", vec![button], vec![disabled(button)]),
            ("removed", vec![button], vec![]),
            (
                "disabled member",
                vec![in_group(true, button), in_group(false, member)],
                vec![disabled(in_group(true, button)), in_group(false, member)],
            ),
            (
                "removed group",
                vec![in_group(true, button), in_group(false, member)],
                vec![],
            ),
        ] {
            for key in [press(Key::Tab), shift_tab()] {
                let ctx = new_window(&items);
                assert_eq!(
                    focus_after_each_event(&ctx, &items, [key.clone()]),
                    [Some("a")],
                    "{name}"
                );
                activated_in_frame(&ctx, &without_focus, vec![]);
                activated_in_frame(&ctx, &without_focus, vec![]);
                activated_in_frame(&ctx, &items, vec![]);
                assert_eq!(focused(&ctx, &items), None, "{name}");

                let keys = [key.clone(), key];
                assert_eq!(
                    focus_after_each_event(&ctx, &items, keys),
                    [Some("a"); 2],
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn given_group_member_that_becomes_disabled_when_tab_pressed_then_group_is_another_stop() {
        for (key, target) in [(shift_tab(), "first"), (press(Key::Tab), "after")] {
            let mut items = [
                item("before", 10.0, 10.0),
                in_group(false, item("first", 10.0, 50.0)),
                in_group(true, item("current", 100.0, 50.0)),
                in_group(false, item("last", 200.0, 50.0)),
                item("after", 10.0, 90.0),
            ];
            let ctx = new_window(&items);
            focus_after_each_event(&ctx, &items, [press(Key::Tab), press(Key::Tab)]);
            assert_eq!(focused(&ctx, &items), Some("current"));

            items[2].is_enabled = false;
            activated_in_frame(&ctx, &items, vec![]);

            assert_eq!(focus_after_each_event(&ctx, &items, [key]), [Some(target)]);
        }
    }

    #[test]
    fn given_escape_when_pressed_then_focus_stays() {
        let items = [item("a", 10.0, 10.0)];
        let ctx = new_window(&items);

        let focus = focus_after_each_event(&ctx, &items, [press(Key::Tab), press(Key::Escape)]);

        assert_eq!(focus, [Some("a"), Some("a")]);
    }

    #[test]
    fn given_primary_button_when_enter_pressed_then_only_primary_acts() {
        let primary = Item {
            is_primary: true,
            ..item("primary", 100.0, 10.0)
        };
        let items = [item("other", 10.0, 10.0), primary];
        let ctx = new_window(&items);
        focus_after_each_event(&ctx, &items, [press(Key::Tab)]);
        assert_eq!(focused(&ctx, &items), Some("other"));

        let enter = [press(Key::Enter), release(Key::Enter)]
            .map(|event| activated_in_frame(&ctx, &items, vec![event]));
        let space = [press(Key::Space), release(Key::Space)]
            .map(|event| activated_in_frame(&ctx, &items, vec![event]));

        assert_eq!(enter, [vec![], vec!["primary"]]);
        assert_eq!(space, [vec![], vec!["other"]]);
    }

    #[test]
    fn given_disabled_primary_button_when_enter_pressed_then_no_action() {
        let primary = Item {
            is_primary: true,
            is_enabled: false,
            ..item("primary", 100.0, 10.0)
        };
        let items = [item("other", 10.0, 10.0), primary];
        let ctx = new_window(&items);
        focus_after_each_event(&ctx, &items, [press(Key::Tab)]);

        let actions =
            activated_in_frame(&ctx, &items, vec![press(Key::Enter), release(Key::Enter)]);

        assert_eq!(actions, Vec::<&str>::new());
    }

    #[test]
    fn given_space_down_when_focus_moves_then_no_action() {
        let items = [item("a", 10.0, 10.0), item("b", 100.0, 10.0)];
        let ctx = new_window(&items);
        focus_after_each_event(&ctx, &items, [press(Key::Tab), press(Key::Space)]);

        activated_in_frame(&ctx, &items, vec![press(Key::Tab)]);
        let actions = activated_in_frame(&ctx, &items, vec![release(Key::Space)]);

        assert_eq!(actions, Vec::<&str>::new());
    }

    #[test]
    fn given_tab_and_space_in_one_frame_when_run_then_new_control_acts() {
        let items = [item("a", 10.0, 10.0), item("b", 100.0, 10.0)];
        let ctx = new_window(&items);
        let keys = || vec![press(Key::Tab), press(Key::Space), release(Key::Space)];

        let first = activated_in_frame(&ctx, &items, keys());
        let second = activated_in_frame(&ctx, &items, keys());

        assert_eq!((first, second), (vec!["a"], vec!["b"]));
    }

    #[derive(Debug, PartialEq)]
    struct ButtonActivity {
        is_pressed: bool,
        is_activated: bool,
    }

    const PRESSED: ButtonActivity = ButtonActivity {
        is_pressed: true,
        is_activated: false,
    };
    const NO_ACTIVITY: ButtonActivity = ButtonActivity {
        is_pressed: false,
        is_activated: false,
    };

    fn button_above_input(ctx: &Context, text: &mut String, events: Vec<Event>) -> ButtonActivity {
        frame(ctx, window_input_with(events), |ui| {
            let button = Control::new(Id::unique("button"), control_rect(10.0, 10.0))
                .primary()
                .act_on_release(ui);
            let place = Rect::from_min_size(pos2(10.0, 60.0), INPUT_SIZE);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(place));
            let response = ui.add(TextEdit::singleline(text).id(Id::unique("input")));
            add_stop(&ui, &response, OwnKeys::default());
            ButtonActivity {
                is_pressed: button.state == State::Pressed,
                is_activated: button.is_activated,
            }
        })
    }

    #[test]
    fn given_key_down_when_mouse_moves_the_focus_then_no_action() {
        for key in [Key::Space, Key::Enter] {
            let ctx = context(appearance_with(""));
            let mut text = String::new();
            let mut run = |events| button_above_input(&ctx, &mut text, events);
            run(vec![]);
            request_focus(&ctx, Id::unique("button"));
            run(vec![]);
            assert_eq!(run(vec![press(key)]), PRESSED);

            let on_input = pos2(50.0, 70.0);
            run(vec![
                Event::PointerMoved(on_input),
                Event::PointerButton {
                    pos: on_input,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ]);

            assert_eq!(focused_id(&ctx), Some(Id::unique("input")));
            assert_eq!(run(vec![]), NO_ACTIVITY, "{key:?}");
            assert_eq!(run(vec![release(key)]), NO_ACTIVITY, "{key:?}");
        }
    }

    #[test]
    fn given_key_down_when_program_moves_the_focus_then_no_action() {
        for key in [Key::Space, Key::Enter] {
            let ctx = context(appearance_with(""));
            let mut text = String::new();
            let mut run = |events| button_above_input(&ctx, &mut text, events);
            run(vec![]);
            request_focus(&ctx, Id::unique("button"));
            run(vec![]);
            assert_eq!(run(vec![press(key)]), PRESSED);

            request_focus(&ctx, Id::unique("input"));
            assert_eq!(run(vec![]), NO_ACTIVITY, "{key:?}");
            // The move of the focus canceled the press. The release does nothing
            // also after the focus comes back to the button.
            request_focus(&ctx, Id::unique("button"));
            assert_eq!(run(vec![release(key)]), NO_ACTIVITY, "{key:?}");
        }
    }

    #[test]
    fn given_key_down_when_window_loses_the_focus_without_a_release_then_no_action() {
        let ctx = context(appearance_with(""));
        let mut text = String::new();
        let mut run = |events| button_above_input(&ctx, &mut text, events);
        run(vec![]);
        assert_eq!(run(vec![press(Key::Enter)]), PRESSED);

        assert_eq!(run(vec![Event::WindowFocused(false)]), NO_ACTIVITY);
        run(vec![Event::WindowFocused(true)]);

        assert_eq!(run(vec![release(Key::Enter)]), NO_ACTIVITY);
    }

    #[test]
    fn given_enter_down_when_primary_button_was_disabled_then_no_action() {
        let mut items = [Item {
            is_primary: true,
            ..item("primary", 10.0, 10.0)
        }];
        let ctx = new_window(&items);
        activated_in_frame(&ctx, &items, vec![press(Key::Enter)]);

        for is_enabled in [false, true] {
            items[0].is_enabled = is_enabled;
            activated_in_frame(&ctx, &items, vec![]);
        }
        let actions = activated_in_frame(&ctx, &items, vec![release(Key::Enter)]);

        assert_eq!(actions, Vec::<&str>::new());
    }

    fn two_text_inputs(
        ctx: &Context,
        texts: &mut [String; 2],
        own_keys: OwnKeys,
        events: Vec<Event>,
    ) {
        frame(ctx, window_input_with(events), |ui| {
            let lower_first = [(1, 60.0), (0, 10.0)];
            for (index, y) in lower_first {
                let place = Rect::from_min_size(pos2(10.0, y), INPUT_SIZE);
                let mut text = TextEdit::singleline(&mut texts[index]).id(Id::unique(index));
                if own_keys.uses_enter {
                    text = text.return_key(None);
                }
                let mut ui = ui.new_child(UiBuilder::new().max_rect(place));
                let response = ui.add(text);
                add_stop(&ui, &response, own_keys);
            }
        });
    }

    fn is_enter_visible(ctx: &Context) -> bool {
        ctx.input(|input| input.key_pressed(Key::Enter))
    }

    fn typed(text: &str) -> Event {
        Event::Text(text.to_owned())
    }

    #[test]
    fn given_text_before_and_after_tab_when_typed_then_each_input_gets_its_text() {
        let ctx = context(appearance_with(""));
        let mut texts = [String::new(), String::new()];

        for events in [
            vec![],
            vec![press(Key::Tab), typed("a")],
            vec![press(Key::Tab), typed("b")],
        ] {
            two_text_inputs(&ctx, &mut texts, OwnKeys::default(), events);
        }

        assert_eq!(texts, ["a", "b"]);
    }

    #[test]
    fn given_input_with_own_enter_when_text_follows_enter_then_input_gets_it() {
        let ctx = context(appearance_with(""));
        let mut texts = [String::new(), String::new()];
        let own_keys = OwnKeys {
            uses_enter: true,
            uses_tab: false,
        };

        let sees_enter = [
            vec![],
            vec![press(Key::Tab), typed("a"), press(Key::Enter)],
            vec![typed("b")],
        ]
        .map(|events| {
            two_text_inputs(&ctx, &mut texts, own_keys, events);
            is_enter_visible(&ctx)
        });

        assert_eq!(sees_enter, [false, true, false]);
        assert_eq!(texts, ["ab", ""]);
    }

    #[test]
    fn given_own_keys_when_pressed_then_control_gets_them_and_focus_stays() {
        let ctx = context(appearance_with(""));
        let mut texts = [String::new(), String::new()];
        for (own_keys, gets_enter, tab_target) in [
            (OwnKeys::default(), false, 1),
            (
                OwnKeys {
                    uses_enter: true,
                    uses_tab: true,
                },
                true,
                0,
            ),
        ] {
            two_text_inputs(&ctx, &mut texts, own_keys, vec![]);
            let mut focus_after = |events| {
                request_focus(&ctx, Id::unique(0));
                two_text_inputs(&ctx, &mut texts, own_keys, events);
                focused_id(&ctx)
            };

            assert_eq!(
                focus_after(vec![press(Key::Tab)]),
                Some(Id::unique(tab_target))
            );
            assert_eq!(focus_after(vec![shift_tab()]), Some(Id::unique(1)));
            request_focus(&ctx, Id::unique(0));
            two_text_inputs(&ctx, &mut texts, own_keys, vec![press(Key::Enter)]);
            assert_eq!(is_enter_visible(&ctx), gets_enter);
            let all_keys_up = vec![release(Key::Enter), release(Key::Tab)];
            two_text_inputs(&ctx, &mut texts, own_keys, all_keys_up);
        }
    }

    fn terminal(ctx: &Context, text: &mut String, has_button: bool, key: Option<Event>) {
        let own_keys = OwnKeys {
            uses_enter: true,
            uses_tab: true,
        };
        frame(ctx, window_input_with(Vec::from_iter(key)), |ui| {
            if has_button {
                add(ui, item("button", 10.0, 10.0));
            }
            let place = Rect::from_min_size(pos2(10.0, 60.0), vec2(200.0, 100.0));
            let mut ui = ui.new_child(UiBuilder::new().max_rect(place));
            let text = TextEdit::multiline(text)
                .id(Id::unique("terminal"))
                .lock_focus(true);
            let response = ui.add(text);
            add_stop(&ui, &response, own_keys);
        });
    }

    #[test]
    fn given_tab_that_moves_the_focus_when_pressed_then_new_control_does_not_get_it() {
        let ctx = context(appearance_with(""));
        let mut text = String::new();
        terminal(&ctx, &mut text, true, None);

        for (key, focus, expected) in [
            (press(Key::Tab), "button", ""),
            (press(Key::Tab), "terminal", ""),
            (press(Key::Tab), "terminal", "\t"),
            (shift_tab(), "button", "\t"),
            (shift_tab(), "terminal", "\t"),
        ] {
            terminal(&ctx, &mut text, true, Some(key));

            assert_eq!(focused_id(&ctx), Some(Id::unique(focus)));
            assert_eq!(text, expected, "{focus}");
        }
    }

    #[test]
    fn given_one_stop_with_own_tab_when_shift_tab_pressed_then_control_gets_it() {
        let ctx = context(appearance_with(""));
        let mut text = String::new();
        request_focus(&ctx, Id::unique("terminal"));
        terminal(&ctx, &mut text, false, None);
        terminal(&ctx, &mut text, false, Some(press(Key::Tab)));
        assert_eq!(text, "\t");

        // `TextEdit` removes the tab at the start of the line.
        terminal(&ctx, &mut text, false, Some(shift_tab()));

        assert_eq!(text, "");
    }

    #[test]
    fn given_button_that_moves_the_focus_when_space_pressed_then_input_gets_no_space() {
        let ctx = context(appearance_with(""));
        let mut text = String::new();
        let mut run = |events| {
            frame(&ctx, window_input_with(events), |ui| {
                let button =
                    Control::new(Id::unique("button"), control_rect(10.0, 10.0)).act_on_press(ui);
                if button.is_activated {
                    request_focus(ui.ctx(), Id::unique("input"));
                }
                let response = ui.add(TextEdit::singleline(&mut text).id(Id::unique("input")));
                add_stop(ui, &response, OwnKeys::default());
                (button.is_activated, button.response.clicked())
            })
        };
        run(vec![]);
        request_focus(&ctx, Id::unique("button"));
        run(vec![]);

        let (is_activated, is_egui_click) = run(vec![press(Key::Space), typed(" ")]);
        run(vec![release(Key::Space)]);
        run(vec![typed("a"), press(Key::Space), typed(" "), typed("b")]);

        assert!(is_activated && !is_egui_click);
        assert_eq!(text, "a b");
    }

    #[test]
    fn given_arrow_key_when_focus_in_group_then_no_control_gets_it() {
        let items = [
            item("alone", 10.0, 10.0),
            in_group(true, item("first", 10.0, 50.0)),
            in_group(false, item("last", 100.0, 50.0)),
        ];
        let ctx = new_window(&items);

        for (focus, key, is_visible) in [
            ("alone", Key::ArrowRight, true),
            ("first", Key::ArrowRight, false),
            ("last", Key::ArrowLeft, false),
            ("last", Key::ArrowDown, false),
        ] {
            request_focus(&ctx, Id::unique(focus));
            activated_in_frame(&ctx, &items, vec![press(key)]);

            assert_eq!(
                ctx.input(|input| input.key_pressed(key)),
                is_visible,
                "{focus}"
            );
        }
    }

    #[test]
    fn given_control_below_the_visible_part_when_tab_pressed_then_view_shows_it() {
        let ctx = context(appearance_with(""));
        let run = |events| {
            frame(&ctx, window_input_with(events), |ui| {
                let view = ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                    ui.allocate_space(vec2(100.0, 500.0));
                    let (rect, _) = ui.allocate_exact_size(CONTROL_SIZE, Sense::hover());
                    Control::new(Id::unique("control"), rect).act_on_release(ui);
                    ui.allocate_space(vec2(100.0, 500.0));
                    rect
                });
                view.inner_rect.contains_rect(view.inner)
            })
        };
        run(vec![]);
        assert!(!run(vec![]));

        run(vec![press(Key::Tab)]);
        // The scroll area shows its new position two frames after the key press.
        run(vec![]);

        assert!(run(vec![]));
    }
}
