//! The host for the overlays of a window: menus, lists, dialogs, and tooltips.
//! The rules are in `docs/design/behaviors/overlays.md`.
//!
//! On muffin, a menu, a list, and a tooltip are popup surfaces of the compositor,
//! so they can extend out of the window. A dialog is always inside its window. In
//! a build for the host, all overlays are inside the window.
//!
//! On muffin, a menu, a list, and a tooltip are popup surfaces of the compositor,
//! so they can extend out of the window. A dialog is always inside its window. In
//! a build for the host, all overlays are inside the window.
//!
//! ```ignore
//! if self.is_open {
//!     let menu = Overlay {
//!         id: ui.id().with("menu"),
//!         name: "menu",
//!         kind: OverlayKind::Menu,
//!         place: OverlayPlace::Below { control: title.rect, gap: 0.0 },
//!         size: vec2(200.0, 120.0),
//!     };
//!     self.is_open = OverlayHost::show(ui, menu, |ui| self.show_items(ui)).is_some();
//! }
//! ```

use std::collections::HashMap;
use std::mem;

use egui::{
    Align2, AreaState, Context, Event, Id, Key, LayerId, Modifiers, Order, PointerButton, Pos2,
    Rangef, RawInput, Rect, Sense, Ui, UiBuilder, Vec2, ViewportId, pos2,
};
use egui_muffin::PopupKind;

use crate::{probe, style};

mod per_viewport;
mod popup;
#[cfg(test)]
pub(crate) mod popup_tests;

pub(crate) use popup::PerViewport;
use popup::{Compositor, PopupRequest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayKind {
    /// A press outside a dialog has no effect on the dialog or on the window.
    Dialog,
    /// A submenu, a context menu, and a select list are also of this kind. A press
    /// outside closes the overlay and has no other effect.
    Menu,
    /// The controls below a tooltip get the keyboard and the mouse.
    Tooltip,
}

impl OverlayKind {
    const fn order(self) -> Order {
        match self {
            Self::Dialog => Order::Middle,
            Self::Menu => Order::Foreground,
            Self::Tooltip => Order::Tooltip,
        }
    }

    fn layer(self, id: Id) -> LayerId {
        LayerId::new(self.order(), id)
    }

    const fn popup_kind(self) -> Option<PopupKind> {
        match self {
            Self::Dialog => None,
            Self::Menu => Some(PopupKind::Menu),
            Self::Tooltip => Some(PopupKind::Tooltip),
        }
    }

    const fn takes_input(self) -> bool {
        !matches!(self, Self::Tooltip)
    }
}

/// If the overlay does not fit at this place, it moves the smallest distance that puts it
/// fully on the screen, or fully in the window if it is not a popup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OverlayPlace {
    /// The left edges align. If there is no space below `control`, the overlay is above
    /// it.
    Below {
        control: Rect,
        gap: f32,
    },
    /// The overlay is at the right of `item`, and the top edges align. If there is no
    /// space at the right, the overlay is at the left.
    Beside {
        item: Rect,
        gap: f32,
    },
    TopLeftAt(Pos2),
}

impl OverlayPlace {
    fn rect(self, size: Vec2, window: Rect) -> Rect {
        let min = match self {
            Self::Below { control, gap } => {
                let below = control.bottom() + gap;
                let above = control.top() - gap - size.y;
                let top = start_with_space(below, above, size.y, window.y_range());
                pos2(control.left(), top)
            }
            Self::Beside { item, gap } => {
                let right = item.right() + gap;
                let left = item.left() - gap - size.x;
                let left = start_with_space(right, left, size.x, window.x_range());
                pos2(left, item.top())
            }
            Self::TopLeftAt(position) => position,
        };
        // The limit for the top left corner is the last one. Thus an overlay that is
        // larger than the window shows its top left part.
        let min = min.min(window.max - size).max(window.min);
        Rect::from_min_size(min, size)
    }
}

fn start_with_space(preferred: f32, opposite: f32, length: f32, window: Rangef) -> f32 {
    let fits_at_preferred = preferred + length <= window.max;
    let fits_at_opposite = opposite >= window.min;
    if !fits_at_preferred && fits_at_opposite {
        opposite
    } else {
        preferred
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Overlay {
    /// The id is the same in each frame in which the overlay is open.
    pub id: Id,
    /// This is the name of the widget line that [`probe::widget`] prints for the overlay.
    pub name: &'static str,
    pub kind: OverlayKind,
    pub place: OverlayPlace,
    pub size: Vec2,
}

impl Overlay {
    fn layer(&self) -> LayerId {
        self.kind.layer(self.id)
    }

    fn rect_in(&self, window: Rect) -> Rect {
        self.place.rect(self.size, window)
    }
}

#[derive(Default)]
pub struct OverlayHost {
    viewports: PerViewport<ViewportOverlays>,
    press: Option<Press>,
}

// The compositor gives the mouse to the viewport of a press until the release. But the
// user can press on a menu title, which opens the menu, and release on an item to start
// its command. We thus give the moves and the release also to the viewport below the
// cursor.
struct Press {
    owner: ViewportId,
    button: PointerButton,
    viewport_below_cursor: Option<ViewportId>,
}

impl Press {
    fn ends_with(&self, event: &Event) -> bool {
        match event {
            Event::PointerButton {
                button, pressed, ..
            } => !pressed && *button == self.button,
            Event::PointerGone => true,
            _ => false,
        }
    }
}

fn pointer_position(event: &Event) -> Option<Pos2> {
    match *event {
        Event::PointerMoved(pos) | Event::PointerButton { pos, .. } => Some(pos),
        _ => None,
    }
}

fn translate_pointer(mut event: Event, offset: Vec2) -> Event {
    if let Event::PointerMoved(pos) | Event::PointerButton { pos, .. } = &mut event {
        *pos += offset;
    }
    event
}

// An overlay in a popup is in two values of this type. The value of the popup is for the
// contents of the overlay. The value of its owner is necessary because a menu takes the
// keyboard from the controls there, and a menu that is not a submenu also takes the mouse.
#[derive(Default)]
struct ViewportOverlays {
    this_pass: Vec<OpenOverlay>,
    prev_pass: Vec<OpenOverlay>,
    closed_by_user: Vec<Id>,
    last_focus: HashMap<LayerId, Id>,
    focus_after_pass: Option<Id>,
    screen_rect_points: Option<Rect>,
    // The window starts its pass before its menus, so it gets an event of a menu only in
    // the next frame. egui asks for that frame after each event.
    events_from_other_viewports: Vec<Event>,
}

struct OpenOverlay {
    id: Id,
    kind: OverlayKind,
    layer: LayerId,
    /// For a popup, this is the place in the viewport of its owner. It can be
    /// outside that viewport.
    rect: Rect,
    /// The layer of the owner.
    parent: LayerId,
    /// The control of the overlay that has the focus, or that gets it when this
    /// overlay is the top one. It is always `None` for a tooltip.
    focus: Option<Id>,
}

fn top_overlay<'a>(overlays: impl Iterator<Item = &'a OpenOverlay>) -> Option<&'a OpenOverlay> {
    // For equal orders, `max_by_key` gives the last overlay. That is the submenu, because
    // the program shows a menu before its submenu.
    overlays
        .filter(|open| open.overlay.kind.takes_input())
        .max_by_key(|open| open.overlay.kind.order())
}

fn top_layer(overlays: &[OpenOverlay]) -> LayerId {
    top_overlay(overlays.iter()).map_or(LayerId::background(), |open| open.overlay.layer())
}

fn is_submenu(overlays: &[OpenOverlay], kind: OverlayKind, parent_layer: LayerId) -> bool {
    let is_parent_menu = |open: &OpenOverlay| {
        open.overlay.kind == OverlayKind::Menu && open.overlay.layer() == parent_layer
    };
    kind == OverlayKind::Menu && overlays.iter().any(is_parent_menu)
}

struct FocusedControl {
    id: Id,
    layer: ControlLayer,
}

impl FocusedControl {
    fn is_in(&self, layer: LayerId) -> bool {
        matches!(self.layer, ControlLayer::Known(known) if known == layer)
    }
}

enum ControlLayer {
    Known(LayerId),
    NotInLastTwoPasses,
}

fn focused_control(ctx: &Context) -> Option<FocusedControl> {
    let id = ctx.memory(|memory| memory.focused())?;
    let layer = ctx
        .read_response(id)
        .map_or(ControlLayer::NotInLastTwoPasses, |response| {
            ControlLayer::Known(response.layer_id)
        });
    Some(FocusedControl { id, layer })
}

fn take_focus_request_for_parent(ctx: &Context, parent: ViewportId) -> Option<Id> {
    let focus = ctx.memory(|memory| memory.focused())?;
    let has_control = |viewport| {
        ctx.viewport_for(viewport, |viewport| {
            [&viewport.this_pass, &viewport.prev_pass]
                .into_iter()
                .any(|pass| pass.widgets.get(focus).is_some())
        })
    };
    let is_in_parent_or_window = has_control(parent) || has_control(ViewportId::ROOT);
    if has_control(ctx.viewport_id()) || !is_in_parent_or_window {
        return None;
    }
    ctx.memory_mut(|memory| memory.surrender_focus(focus));
    Some(focus)
}

struct PopupContents<R> {
    result_unless_closed: Option<R>,
    focus_request_for_parent: Option<Id>,
}

impl OverlayHost {
    /// Call this function in each frame in which the overlay is open. `contents` draws the
    /// full overlay, with its fill and its outline, in `Ui::max_rect`. In a popup, the
    /// positions in `contents` start at the top left corner of the popup.
    ///
    /// Returns `None` when the overlay closed, for example after `Esc`, after a press
    /// outside, or because the compositor closed the popup. The owner then stops the
    /// calls, and the control that had the focus before gets it again. The function can
    /// still call `contents` in that frame, and it then drops the result.
    ///
    /// The user can press the mouse button on the control that opens a menu, and release
    /// it on the menu. `contents` then gets the moves and the release, but not the press.
    /// Compare the position of the release with each item, because a
    /// [`Control`](crate::states::Control) also needs the press.
    ///
    /// A new menu or dialog takes the focus from the window, and `contents` can request it
    /// for one of its controls. If the program requests the focus for a control below the
    /// overlay, that control gets it when the overlay closes. Add that control before you
    /// request the focus for it. In the other sequence, the control can get the text of
    /// that frame and show the focus ring until the next frame.
    pub fn show<R>(ui: &Ui, overlay: Overlay, contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let ctx = ui.ctx();
        if Self::is_closed_by_user(ctx, overlay.id) {
            return None;
        }
        if let Some(compositor) = Compositor::of(ctx)
            && let Some(request) = PopupRequest::from_overlay(&overlay, ctx.pixels_per_point())
        {
            Self::open_popup(ui, &overlay);
            let parent = ctx.viewport_id();
            let popup = compositor.show(ctx, request, |ui| {
                Self::show_popup_contents(ui, &overlay, parent, contents)
            });
            return Self::finish_popup(ctx, overlay.id, popup);
        }
        let rect = overlay.rect_in(ctx.content_rect());
        let rect = style::appearance(ctx).scale().round_rect(rect);
        Some(Self::show_contents(ui, &overlay, rect, contents))
    }

    fn is_closed_by_user(ctx: &Context, id: Id) -> bool {
        Self::with_current_viewport(ctx, |overlays| overlays.closed_by_user.contains(&id))
    }

    fn open(ui: &Ui, overlay: &Overlay, rect_in_viewport: Option<Rect>) {
        let ctx = ui.ctx();
        Self::with_current_viewport(ctx, |overlays| {
            let open = OpenOverlay {
                overlay: *overlay,
                rect_in_viewport,
                parent_layer: ui.layer_id(),
            };
            overlays.open(ctx, open);
        });
    }

    fn open_popup(ui: &Ui, overlay: &Overlay) {
        // The compositor decides the place while it shows the popup.
        Self::open(ui, overlay, None);
        if Self::takes_mouse_from_viewport(ui, overlay) {
            // The compositor gives the window the mouse beside the popup. This layer keeps
            // that mouse from the controls of the window.
            let window = ui.ctx().content_rect();
            Self::add_layer(ui.ctx(), overlay, window, window);
        }
    }

    fn show_popup_contents<R>(
        ui: &Ui,
        overlay: &Overlay,
        parent: ViewportId,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> PopupContents<R> {
        let ctx = ui.ctx();
        let result = Self::show_contents(ui, overlay, ctx.content_rect(), contents);
        // The popup gets `Esc`, so only the overlays of the popup know that the user
        // closes it.
        let is_closed = Self::is_closed_by_user(ctx, overlay.id);
        PopupContents {
            result_unless_closed: (!is_closed).then_some(result),
            focus_request_for_parent: take_focus_request_for_parent(ctx, parent),
        }
    }

    fn finish_popup<R>(ctx: &Context, id: Id, popup: Option<PopupContents<R>>) -> Option<R> {
        let rect_in_viewport = Self::popup_rect_in_viewport(ctx, id);
        let focus_request = popup
            .as_ref()
            .and_then(|popup| popup.focus_request_for_parent);
        let result = popup.and_then(|popup| popup.result_unless_closed);
        Self::with_current_viewport(ctx, |overlays| {
            overlays.set_rect_in_viewport(id, rect_in_viewport);
            if let Some(control) = focus_request {
                overlays.request_focus_below_popup(ctx, control);
            }
            if result.is_none() {
                overlays.remove(id);
            }
        });
        result
    }

    fn popup_rect_in_viewport(ctx: &Context, id: Id) -> Option<Rect> {
        let popup = Self::screen_rect_points(ctx, ViewportId(id))?;
        let viewport = Self::screen_rect_points(ctx, ctx.viewport_id())?;
        Some(popup.translate(-viewport.min.to_vec2()))
    }

    fn show_contents<R>(
        ui: &Ui,
        overlay: &Overlay,
        rect: Rect,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let ctx = ui.ctx();
        Self::open(ui, overlay, Some(rect));
        let mouse_area = if Self::takes_mouse_from_viewport(ui, overlay) {
            ctx.content_rect()
        } else {
            rect
        };
        let mut ui = Self::add_layer(ctx, overlay, mouse_area, rect);
        probe::widget(ctx, overlay.name, rect);
        let result = contents(&mut ui);
        // If `contents` requests the focus for a control below the overlay, the user did
        // not move it. We then note nothing.
        if focused_control(ctx).is_some_and(|focused| focused.is_in(overlay.layer())) {
            Self::note_focus(ctx);
        }
        result
    }

    fn takes_mouse_from_viewport(ui: &Ui, overlay: &Overlay) -> bool {
        Self::with_current_viewport(ui.ctx(), |overlays| {
            overlays.gives_mouse_to(overlay, ui.layer_id())
        })
    }

    fn add_layer(ctx: &Context, overlay: &Overlay, mouse_area: Rect, contents_rect: Rect) -> Ui {
        let Overlay { id, kind, .. } = *overlay;
        let layer = overlay.layer();
        ctx.memory_mut(|memory| {
            memory.areas_mut().set_state(
                layer,
                AreaState {
                    pivot_pos: Some(mouse_area.min),
                    pivot: Align2::LEFT_TOP,
                    size: Some(mouse_area.size()),
                    interactable: kind.takes_input(),
                    last_became_visible_at: None,
                },
            );
        });
        let builder = UiBuilder::new().layer_id(layer).max_rect(contents_rect);
        let mut ui = Ui::new(ctx.clone(), id, builder);
        ui.set_clip_rect(ctx.content_rect());
        if kind.takes_input() {
            // Without this widget, a control below an empty part of the overlay gets the
            // mouse. A submenu can cover an item of its menu.
            let sense = Sense::CLICK | Sense::DRAG;
            ui.interact(mouse_area, id.with("background"), sense);
        }
        ui
    }

    pub(crate) fn max_tooltip_width(ctx: &Context) -> f32 {
        Compositor::of(ctx)
            .and_then(|compositor| compositor.screen_width_pixels())
            .map_or(ctx.content_rect().width(), |width_pixels| {
                let scale = style::appearance(ctx).scale();
                scale.pixels_to_points(width_pixels)
            })
    }

    /// Call this function after [`Self::show`] when a command closes the overlay, and do
    /// not show the overlay in the next frame. Without this call, no control gets the keys
    /// of the next frame, because the host learns only in that frame that the overlay is
    /// closed.
    pub fn close(ctx: &Context, id: Id) {
        let host = ctx.plugin_or_default::<Self>();
        for overlays in host.lock().viewports.values_mut() {
            overlays.remove(id);
        }
    }

    fn screen_rect_points(ctx: &Context, viewport: ViewportId) -> Option<Rect> {
        let host = ctx.plugin_or_default::<Self>();
        let host = host.lock();
        host.viewports.peek(viewport)?.screen_rect_points
    }

    /// The viewport at `position` on the screen: a menu that `viewport` contains, or
    /// `viewport` itself. A submenu is above its menu. `position` is the center of
    /// a display pixel, as [`GlobalScale::pixel_center`] gives it.
    fn viewport_at(&self, viewport: ViewportId, position: Pos2) -> Option<ViewportId> {
        let overlays = self.viewports.peek(viewport)?;
        let mut menus = overlays
            .menus()
            .map(|menu| ViewportId(menu.overlay.id))
            // The viewport of a menu also has the menu itself. Without this filter, the
            // search goes into the same viewport again and does not end.
            .filter(|menu| *menu != viewport);
        menus
            .find_map(|menu| self.viewport_at(menu, pixel_center))
            .or_else(|| {
                overlays
                    .contains_on_screen(pixel_center)
                    .then_some(viewport)
            })
    }

    fn share_press(&mut self, viewport: ViewportId, events: &[Event], scale: GlobalScale) {
        let overlays = self.viewports.get_or_default(viewport);
        let Some(offset) = overlays.offset_on_screen() else {
            return;
        };
        for event in events {
            match *event {
                Event::PointerButton {
                    button,
                    pressed: true,
                    ..
                } => self.begin_press(viewport, button),
                Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone => {
                    let screen_event = translate_pointer(event.clone(), offset);
                    self.share_event(viewport, screen_event, scale);
                }
                Event::PointerGone => None,
                _ => continue,
            };
            let below_cursor = position.and_then(|position| {
                self.viewport_at(ViewportId::ROOT, scale.pixel_center(position))
            });
            let Some(press) = self.press.as_mut().filter(|press| press.owner == viewport) else {
                continue;
            };
            let last = mem::replace(&mut press.below_cursor, below_cursor);
            let is_end = match *event {
                Event::PointerButton { button, .. } => button == press.button,
                Event::PointerGone => true,
                _ => false,
            };
            if is_end {
                self.press = None;
            }
            if let Some(last) = last.filter(|last| *last != viewport)
                && below_cursor != Some(last)
            {
                self.viewports
                    .get(last)
                    .shared_events
                    .push(Event::PointerGone);
            }
            if let (Some(position), Some(target)) = (position, below_cursor)
                && target != viewport
            {
                self.viewports.get(target).share(event, position);
            }
        }
    }

    fn begin_press(&mut self, viewport: ViewportId, button: PointerButton) {
        let is_other_button_down = self
            .press
            .as_ref()
            .is_some_and(|press| press.owner == viewport);
        if !is_other_button_down {
            self.press = Some(Press {
                owner: viewport,
                button,
                viewport_below_cursor: Some(viewport),
            });
        }
    }

    fn share_event(&mut self, owner: ViewportId, screen_event: Event, scale: GlobalScale) {
        let below_cursor = pointer_position(&screen_event)
            .and_then(|position| self.viewport_at(ViewportId::ROOT, scale.pixel_center(position)));
        let Some(press) = self.press.as_mut().filter(|press| press.owner == owner) else {
            return;
        };
        let last_below_cursor = mem::replace(&mut press.viewport_below_cursor, below_cursor);
        if press.ends_with(&screen_event) {
            self.press = None;
        }
        if let Some(left) = last_below_cursor
            && left != owner
            && below_cursor != Some(left)
        {
            self.viewports
                .get_or_default(left)
                .events_from_other_viewports
                .push(Event::PointerGone);
        }
        if let Some(target) = below_cursor
            && target != owner
        {
            self.viewports
                .get_or_default(target)
                .add_screen_event(screen_event);
        }
    }

    fn with_current_viewport<R>(ctx: &Context, run: impl FnOnce(&mut ViewportOverlays) -> R) -> R {
        let host = ctx.plugin_or_default::<Self>();
        run(host.lock().viewports.get_or_default(ctx.viewport_id()))
    }

    pub(crate) fn note_focus(ctx: &Context) {
        Self::with_current_viewport(ctx, |overlays| overlays.note_focus(ctx));
    }

    // The program can request the focus for a control below the top overlay between two
    // frames. Without this call, that control gets the keys of the next frame.
    pub(crate) fn hold_focus_in_top_overlay(ctx: &Context) {
        Self::with_current_viewport(ctx, |overlays| overlays.hold_focus_in_top_overlay(ctx));
    }

    pub(crate) fn focus_after_last_pass(ctx: &Context, viewport: ViewportId) -> Option<Id> {
        let host = ctx.plugin_or_default::<Self>();
        let host = host.lock();
        host.viewports.peek(viewport)?.focus_after_last_pass
    }

    pub(crate) fn keyboard_layer(ctx: &Context) -> Option<LayerId> {
        Self::with_current_viewport(ctx, |overlays| overlays.keyboard_layer())
    }

    pub(crate) fn is_shown(ctx: &Context, layer: LayerId) -> bool {
        Self::with_current_viewport(ctx, |overlays| overlays.is_shown(layer))
    }

    pub(crate) fn takes_mouse_from(ctx: &Context, layer: LayerId) -> bool {
        Self::with_current_viewport(ctx, |overlays| overlays.takes_mouse_from(layer))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Delivery {
    ToControls,
    HandledByHost,
}

impl ViewportOverlays {
    fn begin_pass(&mut self, ctx: &Context) {
        self.finish_first_pass();
        self.closed_by_user.clear();
        let viewport = ctx.viewport_id();
        let scale = style::appearance(ctx).scale();
        ctx.input_mut(|input| {
            input
                .events
                .retain(|event| self.handle(viewport, event, scale) == Delivery::ToControls);
        });
    }

    fn end_pass(&mut self, ctx: &Context) {
        self.settle_focus(ctx);
        self.finish_pass();
        self.focus_after_last_pass = ctx.memory(|memory| memory.focused());
    }

    fn keyboard_layer(&self) -> Option<LayerId> {
        top_overlay(self.prev_pass.iter()).map(|open| open.overlay.layer())
    }

    fn is_top(&self, layer: LayerId) -> bool {
        top_layer(&self.prev_pass) == layer && top_layer(&self.this_pass) == layer
    }

    fn is_shown(&self, layer: LayerId) -> bool {
        self.prev_pass
            .iter()
            .any(|open| open.overlay.layer() == layer)
    }

    fn takes_mouse_from(&self, layer: LayerId) -> bool {
        let is_top_level = |open: &&OpenOverlay| !self.is_submenu(open);
        top_overlay(self.prev_pass.iter().filter(is_top_level))
            .is_some_and(|top| !self.is_in_menu_tree(top, layer))
    }

    fn gives_mouse_to(&self, overlay: &Overlay, parent_layer: LayerId) -> bool {
        overlay.kind.takes_input() && !is_submenu(&self.this_pass, overlay.kind, parent_layer)
    }

    fn menus(&self) -> impl Iterator<Item = &OpenOverlay> {
        self.prev_pass
            .iter()
            .filter(|open| open.overlay.kind == OverlayKind::Menu)
    }

    fn contains_on_screen(&self, pixel_center: Pos2) -> bool {
        self.screen_rect_points
            .is_some_and(|rect| rect.contains(pixel_center))
    }

    fn offset_on_screen(&self) -> Option<Vec2> {
        self.screen_rect_points.map(|rect| rect.min.to_vec2())
    }

    fn add_screen_event(&mut self, screen_event: Event) {
        let Some(offset) = self.offset_on_screen() else {
            return;
        };
        self.events_from_other_viewports
            .push(translate_pointer(screen_event, -offset));
    }

    fn set_rect_in_viewport(&mut self, id: Id, rect_in_viewport: Option<Rect>) {
        let mut this_pass = self.this_pass.iter_mut();
        if let Some(open) = this_pass.find(|open| open.overlay.id == id) {
            open.rect_in_viewport = rect_in_viewport;
        }
    }

    fn remove(&mut self, id: Id) {
        let Some(index) = self.this_pass.iter().position(|open| open.overlay.id == id) else {
            return;
        };
        let removed_layer = self.this_pass.remove(index).overlay.layer();
        let is_child = |open: &&OpenOverlay| open.parent_layer == removed_layer;
        while let Some(child) = self.this_pass.iter().find(is_child) {
            let child = child.overlay.id;
            self.remove(child);
        }
    }

    fn is_in_menu_tree(&self, menu: &OpenOverlay, layer: LayerId) -> bool {
        menu.overlay.layer() == layer
            || self
                .submenus(menu)
                .any(|submenu| self.is_in_menu_tree(submenu, layer))
    }

    fn open(&mut self, ctx: &Context, open: OpenOverlay) {
        let Overlay { id, kind, .. } = open.overlay;
        let layer = open.overlay.layer();
        let parent_layer = open.parent_layer;
        let is_new = self.prev_pass.iter().all(|prev| prev.overlay.id != id);
        let is_top = kind.takes_input()
            && top_overlay(self.prev_pass.iter()).is_none_or(|top| {
                top.overlay.id == id || is_new && top.overlay.kind.order() <= kind.order()
            });
        if is_new {
            ctx.memory_mut(|memory| memory.areas_mut().move_to_top(layer));
            // The controls below a new overlay lose their hover state.
            ctx.request_repaint();
        }
        self.this_pass.push(open);
        // A command of a menu can open a dialog. The menu is still in `prev_pass`, so the
        // dialog is not the top overlay, and the menu can give the focus back to a control
        // of the window in this pass. The dialog must take that focus. It must also take
        // the focus of a control that is gone, because the contents of the dialog did not
        // request a focus yet.
        let is_focus_below = || {
            focused_control(ctx).is_some_and(|focused| match focused.layer {
                ControlLayer::Known(below) => below.order < layer.order,
                ControlLayer::NotInLastTwoPasses => true,
            })
        };
        if is_new && (is_top || kind.takes_input() && is_focus_below()) {
            self.take_focus(ctx, parent_layer);
        } else if is_top {
            // The program can request the focus for a control below earlier in this frame.
            // The contents still get the text of this frame.
            self.hold_focus_in(ctx, layer);
        }
    }

    fn note_focus(&mut self, ctx: &Context) {
        if let Some(focused) = focused_control(ctx)
            && let ControlLayer::Known(layer) = focused.layer
            && self.can_have_focus(layer)
        {
            self.last_focus.insert(layer, focused.id);
        }
    }

    fn request_focus_below_popup(&mut self, ctx: &Context, control: Id) {
        ctx.memory_mut(|memory| memory.request_focus(control));
        self.hold_focus_in(ctx, top_layer(&self.this_pass));
    }

    fn hold_focus_in_top_overlay(&mut self, ctx: &Context) {
        self.finish_first_pass();
        self.hold_focus_in(ctx, top_layer(&self.prev_pass));
    }

    fn can_have_focus(&self, layer: LayerId) -> bool {
        layer == LayerId::background()
            || [&self.this_pass, &self.prev_pass]
                .into_iter()
                .flatten()
                .any(|open| open.takes_input_in(layer))
    }

    fn take_focus(&mut self, ctx: &Context, parent_layer: LayerId) {
        let Some(FocusedControl { id, layer }) = focused_control(ctx) else {
            return;
        };
        let layer = match layer {
            ControlLayer::Known(layer) => layer,
            ControlLayer::NotInLastTwoPasses => parent_layer,
        };
        // The host does not know a layer that the program adds itself. A control of such a
        // layer gets the focus again together with the controls of the window.
        let layer = if self.can_have_focus(layer) {
            layer
        } else {
            LayerId::background()
        };
        self.last_focus.insert(layer, id);
        ctx.memory_mut(|memory| memory.surrender_focus(id));
    }

    fn hold_focus_in(&mut self, ctx: &Context, top: LayerId) {
        let Some(FocusedControl {
            id,
            layer: ControlLayer::Known(layer),
        }) = focused_control(ctx)
        else {
            return;
        };
        if !self.can_have_focus(layer) {
            return;
        }
        let is_first_request = self.last_focus.insert(layer, id) != Some(id);
        if layer == top {
            return;
        }
        // The control can show the focus ring in this frame, so we draw one more frame. We
        // do this only for a new request. A program can request the focus in each frame, and
        // with a repaint for each request, the frames would never stop.
        if is_first_request {
            ctx.request_repaint();
        }
        let top_focus = self.last_focus.get(&top).copied();
        ctx.memory_mut(|memory| match top_focus {
            Some(top_focus) => memory.request_focus(top_focus),
            None => memory.surrender_focus(id),
        });
    }

    fn settle_focus(&mut self, ctx: &Context) {
        let is_closed = |prev: &OpenOverlay| {
            let id = prev.overlay.id;
            prev.overlay.kind.takes_input()
                && self.this_pass.iter().all(|open| open.overlay.id != id)
        };
        if self.prev_pass.iter().any(is_closed) {
            // The controls below the overlay can get the hover state again.
            ctx.request_repaint();
        }
        let top = top_layer(&self.this_pass);
        let is_new_top = top != top_layer(&self.prev_pass);
        self.hold_focus_in(ctx, top);
        // The focus can belong to a control that the program adds only in the next frame,
        // for example an editor that a command of a dialog opens. If we gave the focus back
        // to the control from before the overlay, the editor would not get the focus.
        let has_focus = ctx.memory(|memory| memory.focused().is_some());
        if has_focus {
            return;
        }
        if !is_new_top {
            // The control lost the focus, for example because it became disabled or
            // disappeared. It must not get the focus again when an overlay above its layer
            // closes.
            self.last_focus.remove(&top);
        } else if let Some(focus) = self.last_focus.get(&top) {
            ctx.memory_mut(|memory| memory.request_focus(*focus));
        }
    }

    fn finish_pass(&mut self) {
        mem::swap(&mut self.this_pass, &mut self.prev_pass);
        self.this_pass.clear();
        let mut last_focus = mem::take(&mut self.last_focus);
        last_focus.retain(|layer, _| self.can_have_focus(*layer));
        self.last_focus = last_focus;
    }

    // If the program adds the plugin in the middle of a pass, egui does not call
    // `on_end_pass` for that pass.
    fn finish_first_pass(&mut self) {
        if !self.this_pass.is_empty() {
            self.finish_pass();
        }
    }

    fn close_top(&mut self) {
        let stays_open = |open: &&OpenOverlay| !self.closed_by_user.contains(&open.overlay.id);
        let top = top_overlay(self.prev_pass.iter().filter(stays_open)).map(|top| top.overlay.id);
        self.closed_by_user.extend(top);
    }

    fn close_menus(&mut self, should_close: impl Fn(&Self, &OpenOverlay) -> bool) {
        let menus: Vec<Id> = self
            .menus()
            .filter(|menu| !self.is_submenu(menu))
            .filter(|menu| should_close(self, menu))
            .map(|menu| menu.overlay.id)
            .collect();
        self.closed_by_user.extend(menus);
    }

    fn is_submenu(&self, open: &OpenOverlay) -> bool {
        is_submenu(&self.prev_pass, open.overlay.kind, open.parent_layer)
    }

    fn submenus(&self, menu: &OpenOverlay) -> impl Iterator<Item = &OpenOverlay> {
        let menu_layer = menu.overlay.layer();
        self.menus()
            .filter(move |child| child.parent_layer == menu_layer)
    }

    /// Tells if `position` is on a menu or on one of its submenus.
    fn is_on_menu(&self, menu: &OpenOverlay, position: Pos2) -> bool {
        menu.rect.contains(position)
            || self
                .submenus(menu)
                .any(|submenu| self.is_on_menu(submenu, pixel_center))
    }

    /// Applies one event of `viewport`. Returns `false` if the controls do not get
    /// the event.
    fn apply(&mut self, viewport: ViewportId, event: &Event) -> bool {
        match *event {
            Event::Key {
                key: Key::Escape,
                pressed: true,
                repeat,
                modifiers: Modifiers::NONE,
                ..
            } => {
                if top_overlay(self.prev_pass.iter()).is_none() {
                    return Delivery::ToControls;
                }
                if !repeat {
                    self.close_top();
                }
                Delivery::HandledByHost
            }
            Event::PointerButton {
                pos, pressed: true, ..
            } => {
                self.close_menus(|host, menu| !host.is_on_menu(menu, pos));
                true
            }
            // The user presses in a different window or goes to it. A menu in a popup stays
            // open, because the keyboard can come back to it a moment after its submenu
            // closed. The compositor closes it at a press outside.
            Event::WindowFocused(false) if viewport == ViewportId::ROOT => {
                self.close_menus(|_, _| true);
                Delivery::ToControls
            }
            _ => Delivery::ToControls,
        }
    }
}

impl egui::Plugin for OverlayHost {
    fn debug_name(&self) -> &'static str {
        "muffin_ui overlays"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let viewport = input.viewport_id;
        // The plugin of `crate::style` already converted the events to points, but
        // `inner_rect` is still in display pixels.
        let scale = style::appearance(ctx).scale();
        let screen_rect_points = input
            .viewport()
            .inner_rect
            .map(|rect| rect * (1.0 / scale.factor()));
        self.share_press(viewport, &input.events, scale);
        let overlays = self.viewports.get_or_default(viewport);
        let events = mem::take(&mut overlays.events_from_other_viewports);
        input.events.splice(..0, events);
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let viewport = ui.ctx().viewport_id();
        self.viewports.begin_pass(viewport);
        // If a popup closes while its button is down, it gets no release.
        self.press
            .take_if(|press| self.viewports.peek(press.owner).is_none());
        let overlays = self.viewports.get_or_default(viewport);
        overlays.finish_first_pass();
        overlays.closed_by_user.clear();
        let scale = style::appearance(ui.ctx()).scale();
        ui.input_mut(|input| {
            let events = &mut input.events;
            events.retain(|event| overlays.apply(viewport, event, scale));
        });
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        self.viewports
            .get_or_default(ctx.viewport_id())
            .end_pass(ctx);
    }
}

#[cfg(test)]
mod tests {
    use egui::{
        MouseWheelSource, MouseWheelUnit, RawInput, ScrollArea, TextEdit, TouchPhase, vec2,
    };

    use super::popup_tests::{
        COVERED_BY_OVERLAY, FAR, TITLE, button_event, control, first_item_rect, key_event, overlay,
    };
    use super::*;
    use crate::keys::{OwnKeys, add_stop};
    use crate::states::{Interaction, State};
    use crate::style::tests::{WINDOW, appearance_with, context, frame, window_input};

    fn rect(x: f32, y: f32, size: Vec2) -> Rect {
        Rect::from_min_size(pos2(x, y), size)
    }

    fn window() -> Rect {
        Rect::from_min_size(Pos2::ZERO, WINDOW)
    }

    #[test]
    fn given_control_when_overlay_placed_then_below_it_or_above_it_and_in_the_window() {
        let size = vec2(100.0, 80.0);
        let place = |x, y, gap| {
            let control = rect(x, y, vec2(60.0, 28.0));
            OverlayPlace::Below { control, gap }.rect(size, window())
        };

        let with_space_below = place(20.0, 10.0, 4.0);
        let without_space_below = place(20.0, 300.0, 4.0);
        let past_right_edge = place(600.0, 10.0, 0.0);
        let past_left_edge = place(-30.0, 10.0, 0.0);

        assert_eq!(with_space_below, rect(20.0, 42.0, size));
        assert_eq!(without_space_below, rect(20.0, 216.0, size));
        assert_eq!(past_right_edge, rect(540.0, 38.0, size));
        assert_eq!(past_left_edge, rect(0.0, 38.0, size));
    }

    #[test]
    fn given_no_space_on_the_two_sides_when_overlay_placed_then_smallest_move() {
        let size = vec2(100.0, 300.0);
        let control = rect(20.0, 200.0, vec2(60.0, 28.0));

        let place = OverlayPlace::Below { control, gap: 0.0 }.rect(size, window());

        assert_eq!(place, rect(20.0, 100.0, size));
        let at_corner = OverlayPlace::TopLeftAt(pos2(20.0, 20.0));
        let too_large = at_corner.rect(vec2(900.0, 900.0), window());
        assert_eq!(too_large.min, Pos2::ZERO);
    }

    #[test]
    fn given_item_when_submenu_placed_then_at_the_right_or_at_the_left() {
        let size = vec2(200.0, 80.0);
        let place = |x| {
            let item = rect(x, 50.0, vec2(200.0, 28.0));
            OverlayPlace::Beside { item, gap: 0.0 }.rect(size, window())
        };

        assert_eq!(place(10.0), rect(210.0, 50.0, size));
        assert_eq!(place(300.0), rect(100.0, 50.0, size));
    }

    struct TestWindow {
        ctx: Context,
        kind: OverlayKind,
        is_open: bool,
        has_inner_menu: bool,
        item: Option<Interaction>,
        covered: Option<Interaction>,
        far: Option<Interaction>,
    }

    impl TestWindow {
        fn new(kind: OverlayKind) -> Self {
            let mut window = Self {
                ctx: context(appearance_with("")),
                kind,
                is_open: false,
                has_inner_menu: false,
                item: None,
                covered: None,
                far: None,
            };
            window.run(vec![]);
            window.focus("title");
            window.run(vec![]);
            window
        }

        fn focus(&self, name: &'static str) {
            self.ctx
                .memory_mut(|memory| memory.request_focus(Id::unique(name)));
        }

        fn has_focus(&self, name: &'static str) -> bool {
            self.ctx
                .memory(|memory| memory.focused() == Some(Id::unique(name)))
        }

        fn run(&mut self, events: Vec<Event>) {
            let ctx = self.ctx.clone();
            frame_with_events(&ctx, events, |ui| self.show(ui));
        }

        fn show(&mut self, ui: &Ui) {
            control("title", TITLE).act_on_press(ui);
            self.covered = Some(control("covered", COVERED_BY_OVERLAY).act_on_release(ui));
            self.far = Some(control("far", FAR).act_on_release(ui));
            self.item = None;
            if !self.is_open {
                return;
            }
            let place = OverlayPlace::Below {
                control: TITLE,
                gap: 0.0,
            };
            let item = OverlayHost::show(ui, overlay("overlay", self.kind, place), |ui| {
                let item = first_item_rect(ui);
                if self.has_inner_menu {
                    let place = OverlayPlace::Beside { item, gap: 0.0 };
                    let inner_menu = overlay("inner-menu", OverlayKind::Menu, place);
                    self.has_inner_menu = OverlayHost::show(ui, inner_menu, |_| ()).is_some();
                }
                control("item", item).act_on_release(ui)
            });
            self.is_open = item.is_some();
            self.item = item;
        }

        fn open(&mut self) {
            self.is_open = true;
            self.run(vec![]);
            self.run(vec![]);
        }

        fn click(&mut self, position: Pos2) {
            self.run(vec![Event::PointerMoved(position)]);
            for pressed in [true, false] {
                self.run(vec![button_event(position, pressed)]);
            }
        }

        fn press_key(&mut self, key: Key) {
            for pressed in [true, false] {
                self.run(vec![key_event(key, pressed)]);
            }
        }
    }

    fn frame_with_events<T>(
        ctx: &Context,
        events: Vec<Event>,
        run_ui: impl FnMut(&mut Ui) -> T,
    ) -> T {
        let input = RawInput {
            events,
            ..window_input()
        };
        frame(ctx, input, run_ui)
    }

    fn dialog() -> Overlay {
        let place = OverlayPlace::TopLeftAt(pos2(100.0, 60.0));
        overlay("dialog", OverlayKind::Dialog, place)
    }

    #[test]
    fn given_open_menu_when_pressed_outside_then_it_closes_without_other_effect() {
        let mut window = TestWindow::new(OverlayKind::Menu);
        window.open();
        assert!(!window.has_focus("title"));

        window.run(vec![Event::PointerMoved(FAR.center())]);
        assert_eq!(window.far.as_ref().unwrap().state, State::Default);
        window.run(vec![button_event(FAR.center(), true)]);

        assert!(!window.is_open);
        assert_eq!(window.far.as_ref().unwrap().state, State::Default);
        assert!(window.has_focus("title"));
        window.run(vec![button_event(FAR.center(), false)]);
        let far = window.far.as_ref().unwrap();
        assert_eq!((far.state, far.is_activated), (State::Hover, false));
    }

    #[test]
    fn given_overlay_above_a_control_when_cursor_on_it_then_only_the_overlay_reacts() {
        for (kind, item, covered) in [
            (OverlayKind::Menu, State::Hover, State::Default),
            (OverlayKind::Dialog, State::Hover, State::Default),
            (OverlayKind::Tooltip, State::Default, State::Hover),
        ] {
            let mut window = TestWindow::new(kind);
            window.open();
            window.run(vec![Event::PointerMoved(COVERED_BY_OVERLAY.left_top())]);

            assert_eq!(window.item.as_ref().unwrap().state, item, "{kind:?}");
            let state = window.covered.as_ref().unwrap().state;
            assert_eq!(state, covered, "{kind:?}");
        }
    }

    #[test]
    fn given_dialog_when_pressed_outside_then_it_stays_and_the_window_gets_nothing() {
        let mut window = TestWindow::new(OverlayKind::Dialog);
        window.open();

        window.click(FAR.center());

        assert!(window.is_open);
        assert_eq!(window.far.as_ref().unwrap().state, State::Default);
    }

    #[test]
    fn given_overlay_above_a_view_when_wheel_turned_then_view_does_not_scroll() {
        for (kind, is_scrolled) in [
            (OverlayKind::Menu, false),
            (OverlayKind::Dialog, false),
            (OverlayKind::Tooltip, true),
        ] {
            let ctx = context(appearance_with(""));
            let run = |events| {
                frame_with_events(&ctx, events, |ui| {
                    let place = OverlayPlace::TopLeftAt(pos2(10.0, 10.0));
                    let overlay = overlay("overlay", kind, place);
                    OverlayHost::show(ui, overlay, |_| ());
                    let view = ScrollArea::vertical().show(ui, |ui| {
                        ui.allocate_space(vec2(100.0, 5000.0));
                    });
                    view.state.clamped_offset().y
                })
            };
            let on_view_beside_overlay = pos2(50.0, 300.0);
            run(vec![Event::PointerMoved(on_view_beside_overlay)]);
            run(vec![]);
            run(vec![Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, -3.0),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            }]);

            assert_eq!(run(vec![]) > 0.0, is_scrolled, "{kind:?}");
        }
    }

    #[test]
    fn given_dialog_when_keys_pressed_then_focus_stays_in_it_until_escape() {
        let mut window = TestWindow::new(OverlayKind::Dialog);
        window.open();

        for _ in 0..2 {
            window.press_key(Key::Tab);
            assert!(window.has_focus("item"));
        }
        window.press_key(Key::Escape);

        assert!(!window.is_open);
        assert!(window.has_focus("title"));
    }

    #[test]
    fn given_space_down_when_dialog_opens_then_release_does_nothing_below_it() {
        let mut window = TestWindow::new(OverlayKind::Dialog);
        window.focus("covered");
        window.run(vec![]);
        window.run(vec![key_event(Key::Space, true)]);
        assert_eq!(window.covered.as_ref().unwrap().state, State::Pressed);
        window.open();

        window.run(vec![key_event(Key::Space, false)]);

        assert!(!window.covered.as_ref().unwrap().is_activated);
    }

    #[test]
    fn given_escape_when_it_closes_an_overlay_then_no_control_gets_it() {
        let mut window = TestWindow::new(OverlayKind::Dialog);
        window.open();

        for (was_open, is_visible) in [(true, false), (false, true)] {
            assert_eq!(window.is_open, was_open);
            window.run(vec![key_event(Key::Escape, true)]);

            let ctx = &window.ctx;
            assert_eq!(
                ctx.input(|input| input.key_pressed(Key::Escape)),
                is_visible
            );
        }
    }

    #[test]
    fn given_mouse_button_down_when_overlay_opens_then_release_does_nothing_below_it() {
        for (kind, is_activated) in [
            (OverlayKind::Menu, false),
            (OverlayKind::Dialog, false),
            (OverlayKind::Tooltip, true),
        ] {
            let mut window = TestWindow::new(kind);
            let button = |pressed| button_event(FAR.center(), pressed);
            window.run(vec![Event::PointerMoved(FAR.center())]);
            window.run(vec![button(true)]);
            assert_eq!(window.far.as_ref().unwrap().state, State::Pressed);
            window.open();

            window.run(vec![button(false)]);

            let far = window.far.as_ref().unwrap();
            assert_eq!(far.is_activated, is_activated, "{kind:?}");
        }
    }

    #[test]
    fn given_open_dialog_when_program_focuses_a_control_below_it_then_focus_after_the_dialog() {
        let mut window = TestWindow::new(OverlayKind::Dialog);
        window.open();

        window.focus("far");
        window.run(vec![]);
        assert!(!window.has_focus("far"));
        window.press_key(Key::Space);
        assert!(!window.far.as_ref().unwrap().is_activated);
        window.press_key(Key::Escape);

        assert!(!window.is_open);
        assert!(window.has_focus("far"));
    }

    #[test]
    fn given_focus_in_dialog_when_program_focuses_a_control_below_it_then_focus_stays() {
        let mut window = TestWindow::new(OverlayKind::Dialog);
        window.open();
        window.focus("item");
        window.run(vec![]);

        window.focus("far");
        window.run(vec![key_event(Key::Space, true)]);

        assert!(window.has_focus("item"));
        assert_eq!(window.item.as_ref().unwrap().state, State::Pressed);
        assert_eq!(window.far.as_ref().unwrap().state, State::Default);
        window.run(vec![key_event(Key::Space, false)]);
        assert!(window.item.as_ref().unwrap().is_activated);
        window.press_key(Key::Escape);
        assert!(window.has_focus("far"));
    }

    #[test]
    fn given_menu_above_dialog_when_program_focuses_a_control_below_both_then_focus_goes_down() {
        let mut window = TestWindow::new(OverlayKind::Dialog);
        window.open();
        window.focus("item");
        window.run(vec![]);
        window.has_inner_menu = true;
        window.run(vec![]);
        window.run(vec![]);
        assert!(!window.has_focus("item"));

        window.focus("far");
        window.run(vec![]);
        assert!(!window.has_focus("far"));

        window.press_key(Key::Escape);
        assert_eq!((window.is_open, window.has_inner_menu), (true, false));
        assert!(window.has_focus("item"));
        window.press_key(Key::Escape);
        assert!(!window.is_open);
        assert!(window.has_focus("far"));
    }

    #[test]
    fn given_request_below_from_the_contents_when_dialog_loses_its_ring_then_new_frame() {
        let ctx = context(appearance_with(""));
        let run = |has_request: bool, events| {
            let has_ring = frame_with_events(&ctx, events, |ui| {
                let title = control("title", TITLE).act_on_release(ui).response;
                OverlayHost::show(ui, dialog(), |ui| {
                    if has_request {
                        title.request_focus();
                    }
                    control("item", ui.max_rect()).act_on_release(ui).has_focus
                })
            });
            (has_ring, ctx.has_requested_repaint())
        };
        run(false, vec![]);
        run(false, vec![key_event(Key::Tab, true)]);
        for _ in 0..5 {
            run(false, vec![]);
        }
        assert_eq!(run(false, vec![]), (Some(true), false));

        assert_eq!(run(true, vec![]), (Some(false), true));

        assert_eq!(run(false, vec![]).0, Some(true));
    }

    #[test]
    fn given_only_control_of_dialog_that_was_disabled_when_tab_pressed_then_it_gets_the_focus() {
        let ctx = context(appearance_with(""));
        let run = |is_enabled: bool, events| {
            frame_with_events(&ctx, events, |ui| {
                control("title", TITLE).act_on_release(ui);
                OverlayHost::show(ui, dialog(), |ui| {
                    control("item", ui.max_rect())
                        .enabled(is_enabled)
                        .act_on_release(ui);
                });
            });
            ctx.memory(|memory| memory.focused())
        };
        let item = Some(Id::unique("item"));
        run(true, vec![]);
        run(true, vec![]);
        assert_eq!(run(true, vec![key_event(Key::Tab, true)]), item);
        run(false, vec![]);
        assert_eq!(run(true, vec![]), None);

        assert_eq!(run(true, vec![key_event(Key::Tab, true)]), item);
    }

    #[test]
    fn given_request_for_a_control_of_the_next_frame_when_dialog_closes_then_it_gets_the_focus() {
        let ctx = context(appearance_with(""));
        let run = |is_open: bool, has_editor: bool, focus: Option<&'static str>| {
            frame(&ctx, window_input(), |ui| {
                control("opener", TITLE).act_on_release(ui);
                if has_editor {
                    control("editor", FAR).act_on_release(ui);
                }
                if is_open {
                    OverlayHost::show(ui, dialog(), |ui| {
                        control("item", ui.max_rect()).act_on_release(ui);
                    });
                }
                if let Some(focus) = focus {
                    ui.memory_mut(|memory| memory.request_focus(Id::unique(focus)));
                }
            });
            ctx.memory(|memory| memory.focused())
        };
        run(false, false, Some("opener"));
        run(true, false, None);
        assert_eq!(run(true, false, Some("item")), Some(Id::unique("item")));

        run(false, false, Some("editor"));

        for _ in 0..2 {
            assert_eq!(run(false, true, None), Some(Id::unique("editor")));
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum RequestMoment {
        BetweenFrames,
        BeforeDialog,
        AfterDialog,
    }

    const REQUEST_MOMENTS: [RequestMoment; 3] = [
        RequestMoment::BetweenFrames,
        RequestMoment::BeforeDialog,
        RequestMoment::AfterDialog,
    ];

    struct FormWindow {
        ctx: Context,
        is_open: bool,
        text: String,
    }

    impl FormWindow {
        const POINT_ON_INPUT: Pos2 = pos2(110.0, 70.0);

        fn new() -> Self {
            let mut window = Self {
                ctx: context(appearance_with("")),
                is_open: true,
                text: String::new(),
            };
            window.run(None, vec![]);
            window.run(None, vec![]);
            window
        }

        fn run(&mut self, request_moment: Option<RequestMoment>, events: Vec<Event>) {
            let ctx = self.ctx.clone();
            let request_at = |moment| {
                if request_moment == Some(moment) {
                    ctx.memory_mut(|memory| memory.request_focus(Id::unique("far")));
                }
            };
            request_at(RequestMoment::BetweenFrames);
            frame_with_events(&ctx, events, |ui| {
                control("far", FAR).act_on_release(ui);
                request_at(RequestMoment::BeforeDialog);
                if self.is_open {
                    let shown = OverlayHost::show(ui, dialog(), |ui| {
                        let text_edit =
                            TextEdit::singleline(&mut self.text).id(Id::unique("input"));
                        let response = ui.add(text_edit);
                        add_stop(ui, &response, OwnKeys::default());
                        control("button", rect(110.0, 120.0, vec2(80.0, 28.0))).act_on_release(ui);
                    });
                    self.is_open = shown.is_some();
                }
                request_at(RequestMoment::AfterDialog);
            });
        }

        fn focus(&self) -> Option<Id> {
            self.ctx.memory(|memory| memory.focused())
        }
    }

    #[test]
    fn given_text_after_the_key_that_opens_or_closes_a_dialog_when_typed_then_new_focus_gets_it() {
        let ctx = context(appearance_with(""));
        let [mut window_text, mut dialog_text] = [String::new(), String::new()];
        let mut is_open = false;
        let typed = |key, text: &str| vec![key_event(key, true), Event::Text(text.to_owned())];
        // `egui_muffin` makes each press and each release the first event of a
        // frame.
        for events in [
            vec![],
            vec![key_event(Key::Tab, true)],
            typed(Key::A, "a"),
            vec![key_event(Key::Enter, true)],
            vec![key_event(Key::Enter, false)],
            typed(Key::B, "b"),
            vec![key_event(Key::Escape, true)],
            typed(Key::C, "c"),
        ] {
            frame_with_events(&ctx, events, |ui| {
                let response = ui.add(TextEdit::singleline(&mut window_text));
                add_stop(ui, &response, OwnKeys::default());
                let open = control("open", FAR).primary().act_on_release(ui);
                if !is_open && !open.is_activated {
                    return;
                }
                let shown = OverlayHost::show(ui, dialog(), |ui| {
                    let response = ui.add(TextEdit::singleline(&mut dialog_text));
                    add_stop(ui, &response, OwnKeys::default());
                    if open.is_activated {
                        response.request_focus();
                    }
                });
                is_open = shown.is_some();
            });
        }

        assert_eq!([window_text, dialog_text], ["ac", "b"]);
    }

    #[test]
    fn given_command_that_closes_its_dialog_when_text_typed_in_the_next_frame_then_window_gets_it()
    {
        let ctx = context(appearance_with(""));
        let mut window_text = String::new();
        let mut is_open = false;
        for events in [
            vec![],
            vec![key_event(Key::Tab, true)],
            vec![key_event(Key::F1, true)],
            vec![key_event(Key::Enter, true)],
            vec![key_event(Key::Enter, false)],
            vec![key_event(Key::A, true), Event::Text("a".to_owned())],
        ] {
            is_open |= events == [key_event(Key::F1, true)];
            frame_with_events(&ctx, events, |ui| {
                let response = ui.add(TextEdit::singleline(&mut window_text));
                add_stop(ui, &response, OwnKeys::default());
                if !is_open {
                    return;
                }
                let save = OverlayHost::show(ui, dialog(), |ui| {
                    control("save", FAR).primary().act_on_release(ui)
                });
                if save.unwrap().is_activated {
                    is_open = false;
                    OverlayHost::close(&ctx, dialog().id);
                }
            });
        }

        assert!(!is_open);
        assert_eq!(window_text, "a");
    }

    #[test]
    fn given_input_in_dialog_when_program_focuses_a_control_below_it_then_input_gets_the_text() {
        for moment in REQUEST_MOMENTS {
            let mut window = FormWindow::new();
            window.run(None, vec![key_event(Key::Tab, true)]);
            let typed = |text: &str| vec![Event::Text(text.to_owned())];

            window.run(None, typed("a"));
            window.run(Some(moment), typed("b"));
            window.run(None, typed("c"));

            assert_eq!(window.text, "abc", "{moment:?}");
            window.run(None, vec![key_event(Key::Escape, true)]);
            assert_eq!(window.focus(), Some(Id::unique("far")), "{moment:?}");
        }
    }

    #[test]
    fn given_move_of_the_focus_in_dialog_when_program_focuses_a_control_below_then_move_stays() {
        for moment in REQUEST_MOMENTS {
            let mut window = FormWindow::new();
            window.run(None, vec![key_event(Key::Tab, true)]);
            assert_eq!(window.focus(), Some(Id::unique("input")));

            window.run(Some(moment), vec![key_event(Key::Tab, true)]);
            assert_eq!(window.focus(), Some(Id::unique("button")), "{moment:?}");

            let press = button_event(FormWindow::POINT_ON_INPUT, true);
            window.run(None, vec![Event::PointerMoved(FormWindow::POINT_ON_INPUT)]);
            window.run(Some(moment), vec![press]);
            assert_eq!(window.focus(), Some(Id::unique("input")), "{moment:?}");
        }
    }

    #[test]
    fn given_dialog_that_opens_again_when_tab_pressed_then_first_control() {
        let mut window = FormWindow::new();
        window.run(None, vec![key_event(Key::Tab, true)]);
        assert_eq!(window.focus(), Some(Id::unique("input")));
        window.run(None, vec![key_event(Key::Escape, true)]);
        window.run(None, vec![]);
        assert!(!window.is_open);
        assert_eq!(window.focus(), None);
        window.is_open = true;
        window.run(None, vec![]);
        window.run(None, vec![]);

        window.run(None, vec![key_event(Key::Tab, true)]);

        assert_eq!(window.focus(), Some(Id::unique("input")));
    }

    #[test]
    fn given_disabled_opener_when_dialog_closes_then_tab_continues_from_its_place() {
        let ctx = context(appearance_with(""));
        let run = |is_open: bool, is_opener_enabled: bool, events| {
            frame_with_events(&ctx, events, |ui| {
                for (name, x) in [("first", 10.0), ("opener", 110.0), ("last", 210.0)] {
                    let place = rect(x, 10.0, vec2(80.0, 28.0));
                    control(name, place)
                        .enabled(name != "opener" || is_opener_enabled)
                        .act_on_release(ui);
                }
                if is_open {
                    OverlayHost::show(ui, dialog(), |ui| {
                        control("item", ui.max_rect()).act_on_release(ui);
                    });
                }
            });
            ctx.memory(|memory| memory.focused())
        };
        let tab = || vec![key_event(Key::Tab, true)];
        ctx.memory_mut(|memory| memory.request_focus(Id::unique("opener")));
        run(false, true, vec![]);
        run(false, true, vec![]);
        run(true, true, vec![]);
        run(true, true, vec![]);
        assert_eq!(run(true, true, tab()), Some(Id::unique("item")));

        run(false, false, vec![]);
        assert_eq!(run(false, false, vec![]), None);

        assert_eq!(run(false, false, tab()), Some(Id::unique("last")));
    }

    #[test]
    fn given_submenu_when_escape_pressed_then_one_level_closes() {
        let mut window = TestWindow::new(OverlayKind::Menu);
        window.has_inner_menu = true;
        window.open();

        window.press_key(Key::Escape);
        assert_eq!((window.is_open, window.has_inner_menu), (true, false));
        window.press_key(Key::Escape);

        assert!(!window.is_open);
        assert!(window.has_focus("title"));
    }

    #[test]
    fn given_submenu_when_pressed_then_only_a_press_outside_the_two_closes() {
        let mut window = TestWindow::new(OverlayKind::Menu);
        window.has_inner_menu = true;
        window.open();

        let on_submenu = pos2(300.0, 50.0);
        let on_item = pos2(50.0, 50.0);
        window.click(on_submenu);
        assert!(window.is_open && window.has_inner_menu);
        window.run(vec![Event::PointerMoved(on_item)]);
        assert_eq!(window.item.as_ref().unwrap().state, State::Hover);
        window.click(on_item);
        assert!(window.is_open && window.has_inner_menu);

        window.click(FAR.center());
        assert!(!window.is_open);
    }

    #[test]
    fn given_submenu_that_covers_an_item_when_cursor_on_an_empty_part_then_item_has_no_hover() {
        let ctx = context(appearance_with(""));
        let run = |cursor: Pos2| {
            let events = vec![Event::PointerMoved(cursor)];
            frame_with_events(&ctx, events, |ui| {
                let place = OverlayPlace::TopLeftAt(TITLE.min);
                let menu = overlay("menu", OverlayKind::Menu, place);
                OverlayHost::show(ui, menu, |ui| {
                    let place = OverlayPlace::TopLeftAt(TITLE.min + vec2(50.0, 0.0));
                    OverlayHost::show(ui, overlay("submenu", OverlayKind::Menu, place), |_| ());
                    control("item", first_item_rect(ui))
                        .act_on_release(ui)
                        .state
                })
            })
        };
        let not_covered = TITLE.min + vec2(20.0, 10.0);
        let covered = TITLE.min + vec2(60.0, 10.0);
        for (cursor, state) in [(not_covered, State::Hover), (covered, State::Default)] {
            run(cursor);
            run(cursor);

            assert_eq!(run(cursor), Some(state), "{cursor:?}");
        }
    }

    #[test]
    fn given_open_menu_when_window_loses_focus_then_it_closes() {
        for (kind, stays_open) in [(OverlayKind::Menu, false), (OverlayKind::Dialog, true)] {
            let mut window = TestWindow::new(kind);
            window.open();

            window.run(vec![Event::WindowFocused(false)]);

            assert_eq!(window.is_open, stays_open, "{kind:?}");
        }
    }

    #[test]
    fn given_menu_command_that_opens_a_dialog_when_dialog_closes_then_first_focus() {
        let mut window = TestWindow::new(OverlayKind::Menu);
        window.open();
        let ctx = window.ctx.clone();
        let show_dialog = |events| {
            frame_with_events(&ctx, events, |ui| {
                control("title", TITLE).act_on_press(ui);
                OverlayHost::show(ui, dialog(), |_| ()).is_some()
            })
        };

        assert!(show_dialog(vec![]));
        assert!(!window.has_focus("title"));
        assert!(show_dialog(vec![]));
        window.is_open = false;
        window.run(vec![]);

        assert!(window.has_focus("title"));
    }

    #[test]
    fn given_owner_that_moves_the_focus_when_menu_closes_then_host_keeps_it() {
        let mut window = TestWindow::new(OverlayKind::Menu);
        window.open();

        window.is_open = false;
        window.focus("far");
        window.run(vec![]);

        assert!(window.has_focus("far"));
    }
}
