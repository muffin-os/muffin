//! The host for the overlays of a window: menus, lists, dialogs, and tooltips.
//! The rules are in `docs/design/behaviors/overlays.md`.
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
    Align2, AreaState, Context, Event, Id, Key, LayerId, Modifiers, Order, Pos2, Rect, Sense, Ui,
    UiBuilder, Vec2, pos2,
};

use crate::{probe, style};

mod popup;
#[cfg(test)]
pub(crate) mod popup_tests;

pub(crate) use popup::PerViewport;
use popup::{Compositor, PopupPlace};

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

    const fn takes_input(self) -> bool {
        !matches!(self, Self::Tooltip)
    }
}

/// The place of an overlay. If the overlay does not fit there, it moves the
/// smallest distance that puts it fully into the window.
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

/// The host draws the overlays inside the window.
///
/// The host keeps the last focus of the window and of each open menu and dialog.
/// It gives the focus of egui only to a control of the top one of these.
#[derive(Default)]
pub struct OverlayHost {
    /// The overlays of this pass. An overlay comes after the overlay that
    /// contains its owner.
    open: Vec<OpenOverlay>,
    /// The overlays that the user sees when an event occurs.
    shown: Vec<OpenOverlay>,
    /// The overlays that the user closes in this pass.
    closing: Vec<Id>,
    /// The control of the window that has the focus, or that gets it when no
    /// menu and no dialog is open.
    window_focus: Option<Id>,
}

struct OpenOverlay {
    id: Id,
    kind: OverlayKind,
    layer: LayerId,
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

impl OverlayHost {
    /// Shows an overlay above the window, or above the overlay of `ui`.
    /// `contents` draws the full overlay, with its fill and its outline, in
    /// `Ui::max_rect`.
    ///
    /// Returns `None` in the frame in which the user closes the overlay with
    /// `Esc` or with a press outside. The host then draws nothing, and the
    /// owner stops the calls. The control that had the focus before gets the
    /// focus again.
    ///
    /// A new menu or dialog takes the focus from the window, and `contents` can request it
    /// for one of its controls. If the program requests the focus for a control below the
    /// overlay, that control gets it when the overlay closes. Add that control before you
    /// request the focus for it. In the other sequence, the control can get the text of
    /// that frame and show the focus ring until the next frame.
    pub fn show<R>(ui: &Ui, overlay: Overlay, contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let Overlay {
            id,
            name,
            kind,
            place,
            size,
        } = overlay;
        let ctx = ui.ctx();
        let window = ctx.content_rect();
        let layer = LayerId::new(kind.order(), id);
        let rect = place.rect(size, window);
        let rect = style::appearance(ctx).scale().round_rect(rect);

        let host = ctx.plugin_or_default::<Self>();
        let is_submenu = {
            let mut host = host.lock();
            if host.closing.contains(&id) {
                return None;
            }
            host.open(ctx, &overlay, rect, ui.layer_id());
            kind == OverlayKind::Menu && host.is_in_menu(ui.layer_id())
        };

        // The parent menu of a submenu still gets the mouse.
        let blocks_window = kind.takes_input() && !is_submenu;
        ctx.memory_mut(|memory| {
            let area = if blocks_window { window } else { rect };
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
        ui.set_clip_rect(window);
        if blocks_window {
            ui.interact(window, id.with("window"), Sense::CLICK | Sense::DRAG);
        }
        probe::widget(ctx, name, rect);
        let result = contents(&mut ui);
        // We note the focus only if it is in this overlay. If `contents` requests
        // the focus for a control below the overlay, the user did not move it.
        if focused_control(ctx).is_some_and(|(_, focus_layer)| focus_layer == layer) {
            Self::note_focus(ctx);
        }
        Some(result)
    }

    pub(crate) fn note_focus(ctx: &Context) {
        let host = ctx.plugin_or_default::<Self>();
        let mut host = host.lock();
        if let Some((focus, layer)) = focused_control(ctx)
            && let Some(last_focus) = host.last_focus_mut(layer)
        {
            *last_focus = Some(focus);
        }
    }

    fn open(&mut self, ctx: &Context, overlay: &Overlay, rect: Rect, parent: LayerId) {
        let Overlay { id, kind, .. } = *overlay;
        let layer = overlay.layer();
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

    /// Applies one event. Returns `false` if the controls do not get the event.
    fn apply(&mut self, event: &Event) -> bool {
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
            // The user presses in a different window or goes to it.
            Event::WindowFocused(false) => {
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

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        self.finish_first_pass();
        self.closing.clear();
        ui.input_mut(|input| input.events.retain(|event| self.apply(event)));
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        self.settle_focus(ui.ctx());
        self.finish_pass();
    }
}

#[cfg(test)]
mod tests {
    use egui::{MouseWheelSource, MouseWheelUnit, RawInput, ScrollArea, TouchPhase, vec2};

    use super::popup_tests::{
        COVERED_BY_OVERLAY, FAR, TITLE, button_event, control, first_item_rect, key_event, overlay,
    };
    use super::*;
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

    fn overlay(name: &'static str, kind: OverlayKind, place: OverlayPlace) -> Overlay {
        Overlay {
            id: Id::unique(name),
            name,
            kind,
            place,
            size: vec2(200.0, 100.0),
        }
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
}
