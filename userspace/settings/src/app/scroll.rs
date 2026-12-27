//! The scroll view of a page keeps its offset when the rows get new places, for example
//! after a new scale, a new size of the window, or a new message. The control with the
//! focus can then leave the view, so [`PageScroll`] scrolls to its new place. If the user
//! moves the control out of the view with the wheel, the page stays there until the next
//! key, command, or message.

use std::mem;
use std::num::NonZeroU8;

use egui::{Align, Event, Id, Rangef, Rect, Response, Ui};
use muffin_ui::focus_ring;

const MAX_ROUNDING_ERROR: f32 = 0.5;

// After a change, the rows can move again: a scrollbar appears, the page gets narrower,
// and the labels go above the controls. Thus the page examines the places again.
const FOLLOW_UP_PASSES: u8 = 3;

#[derive(Clone, Copy)]
struct FollowUp {
    passes_left: NonZeroU8,
    includes_message: bool,
}

#[derive(Clone, Copy)]
struct TrackedControl {
    id: Id,
    rect: Rect,
    row_rect: Rect,
}

impl TrackedControl {
    fn rect_with_focus_ring(&self, ui: &Ui) -> Rect {
        self.rect.expand(focus_ring::outset(ui.ctx()))
    }
}

#[derive(Clone, Copy)]
struct PositionInPage {
    y_range: Rangef,
    view_height: f32,
}

impl PositionInPage {
    fn of(control: &TrackedControl, ui: &Ui) -> Self {
        let page_top = ui.max_rect().top();
        let rect = control.rect;
        Self {
            y_range: Rangef::new(rect.top() - page_top, rect.bottom() - page_top),
            view_height: ui.clip_rect().height(),
        }
    }

    fn is_same_as(&self, other: &Self) -> bool {
        let is_near = |a: f32, b: f32| (a - b).abs() <= MAX_ROUNDING_ERROR;
        is_near(self.y_range.min, other.y_range.min)
            && is_near(self.y_range.max, other.y_range.max)
            && is_near(self.view_height, other.view_height)
    }
}

// The page keeps track of the control while the menu row, a menu, or a dialog has the focus,
// because the focus comes back to it.
#[derive(Clone, Copy)]
struct LastTracked {
    id: Id,
    position: PositionInPage,
    was_visible: bool,
}

#[derive(Default)]
struct Pass {
    initial_focus: Option<Id>,
    is_mouse_button_down: bool,
    has_key_press: bool,
    tracked: Option<TrackedControl>,
    message: Option<Rect>,
}

#[derive(Default)]
pub struct PageScroll {
    pass: Pass,
    last_tracked: Option<LastTracked>,
    must_show_tracked: bool,
    has_new_message: bool,
    follow_up: Option<FollowUp>,
}

impl PageScroll {
    pub fn begin_pass(&mut self, ui: &Ui) {
        // We read the focus and the keys before the first control, because a control can
        // take the key events, and a select gives the focus to its list.
        let initial_focus = ui.memory(|memory| memory.focused());
        self.pass = ui.input(|input| Pass {
            initial_focus,
            is_mouse_button_down: input.pointer.any_down(),
            has_key_press: input
                .events
                .iter()
                .any(|event| matches!(event, Event::Key { pressed: true, .. })),
            ..Pass::default()
        });
    }

    pub fn record_control(&mut self, control: &Response, row_rect: Rect) {
        // A key can use a control and change nothing, for example `Home` on a slider at its
        // first value. A select that opens its list does not have the focus any more.
        let is_used = self.pass.has_key_press || control.changed() || !control.has_focus();
        // The page must not move below the mouse while the user holds a button of it down.
        self.must_show_tracked |= is_used
            && self.pass.initial_focus == Some(control.id)
            && !self.pass.is_mouse_button_down;

        let was_tracked = self.last_tracked.is_some_and(|last| last.id == control.id);
        let is_tracked = match &self.pass.tracked {
            Some(tracked) => tracked.id != control.id && control.has_focus(),
            None => control.has_focus() || was_tracked,
        };
        if is_tracked {
            self.pass.tracked = Some(TrackedControl {
                id: control.id,
                rect: control.rect,
                row_rect,
            });
        }
    }

    pub const fn show_tracked_control(&mut self) {
        self.must_show_tracked = true;
    }

    pub const fn set_has_new_message(&mut self, has_new_message: bool) {
        self.has_new_message = has_new_message;
    }

    pub const fn record_message(&mut self, rect: Rect) {
        self.pass.message = Some(rect);
    }

    pub const fn forget_tracked_control(&mut self) {
        self.last_tracked = None;
        self.follow_up = None;
    }

    pub fn end_pass(&mut self, ui: &Ui) {
        let pass = mem::take(&mut self.pass);
        let follow_up = self.follow_up.take();
        let must_show_tracked = mem::take(&mut self.must_show_tracked);
        let is_message_new = pass.message.is_some() && mem::take(&mut self.has_new_message);
        let message = pass.message.filter(|_| {
            is_message_new || follow_up.is_some_and(|follow_up| follow_up.includes_message)
        });
        let mut has_change = must_show_tracked || is_message_new;
        let mut shown_control = None;
        if let Some(tracked) = pass.tracked {
            let position = PositionInPage::of(&tracked, ui);
            let last = self.last_tracked.filter(|last| last.id == tracked.id);
            // The frame can give the focus to a control that the user does not see, for example
            // when a narrow window shows the page again.
            let has_new_focus = last.is_none();
            let has_moved = last.is_some_and(|last| !last.position.is_same_as(&position));
            let was_visible = last.is_some_and(|last| last.was_visible);
            has_change |= has_new_focus || has_moved;
            let must_be_visible = must_show_tracked
                || has_new_focus
                || was_visible && (has_moved || follow_up.is_some());
            let is_visible = ui.clip_rect().intersect(tracked.rect).is_positive();
            if is_visible || must_be_visible {
                shown_control = Some(tracked);
            }
            self.last_tracked = Some(LastTracked {
                id: tracked.id,
                position,
                was_visible: shown_control.is_some(),
            });
        }
        let passes_left = match follow_up {
            _ if has_change => FOLLOW_UP_PASSES,
            Some(follow_up) => follow_up.passes_left.get() - 1,
            None => return,
        };

        let by_priority = [
            shown_control.map(|control| control.rect_with_focus_ring(ui)),
            message,
            shown_control.map(|control| control.row_rect),
        ];
        let max_height = ui.clip_rect().height();
        let Some(wanted) = union_within_height(by_priority.into_iter().flatten(), max_height)
        else {
            return;
        };
        scroll_into_view(ui, wanted);
        self.follow_up = NonZeroU8::new(passes_left).map(|passes_left| FollowUp {
            passes_left,
            includes_message: message.is_some(),
        });
        // Without this request, the next passes run only with the next event. If that is a turn
        // of the wheel, they move the page back.
        ui.ctx().request_repaint();
    }
}

fn union_within_height(rects: impl Iterator<Item = Rect>, max_height: f32) -> Option<Rect> {
    rects.reduce(|union, rect| {
        let larger = union.union(rect);
        if larger.height() <= max_height {
            larger
        } else {
            union
        }
    })
}

fn scroll_into_view(ui: &Ui, rect: Rect) {
    let view = ui.clip_rect();
    let is_in_view = view.top() <= rect.top() + MAX_ROUNDING_ERROR
        && rect.bottom() <= view.bottom() + MAX_ROUNDING_ERROR;
    if is_in_view {
        return;
    }
    // egui adds the space between two controls to the distance of the scroll. In a low
    // view, that moves a part of the rectangle out of the view, so the rectangle goes to the
    // center.
    let needed_height = rect.height() + ui.spacing().item_spacing.y;
    let align = (needed_height > view.height()).then_some(Align::Center);
    ui.scroll_to_rect(rect, align);
}
