use std::mem;

use egui::{Align, Id, Rangef, Rect, Response, Ui, Vec2, pos2, vec2};
use muffin_ui::focus_ring;

use crate::{Gallery, focused_id, has_key_press, is_scroll_blocked_by_press, notes};

const MAX_SAME_PLACE_DISTANCE_POINTS: f32 = 0.5;
const MAX_ROUNDING_ERROR_POINTS: f32 = 0.1;

// After a change, the contents can move again, for example when a scrollbar appears and makes
// the page narrower.
const CHECKED_PASSES_AFTER_CHANGE: u8 = 3;

#[derive(Clone, Copy)]
struct RingPlacement {
    y_range_in_page: Rangef,
    view_height: f32,
}

#[derive(Clone, Copy)]
enum Visibility {
    Hidden,
    Visible { passes_to_check: u8 },
}

#[derive(Clone, Copy)]
struct FocusedControl {
    id: Id,
    ring: RingPlacement,
    visibility: Visibility,
}

// `ScrollView` keeps its offset when the contents of the page get new places, for example after a
// new size of the window or a new scale. The control with the focus can then be out of the view.
#[derive(Default)]
pub struct PageScroll {
    last_focused: Option<FocusedControl>,
    must_show_start: bool,
}

impl Gallery {
    pub(crate) fn show_with_visible_focus(
        &mut self,
        ui: &mut Ui,
        contents: impl FnOnce(&mut Self, &mut Ui),
    ) {
        contents(self, ui);
        self.page_scroll.keep_focus_visible(ui);
    }
}

impl PageScroll {
    pub const fn for_new_page() -> Self {
        Self {
            last_focused: None,
            must_show_start: true,
        }
    }

    pub const fn request_scroll_to_focus(&mut self) {
        self.last_focused = None;
    }

    pub fn show_start_of_new_page(&mut self, ui: &Ui) {
        if !mem::take(&mut self.must_show_start) {
            return;
        }
        // The view also has a padding above `ui`, whose size only the toolkit knows. A scroll to
        // a place above all contents stops at the start of that padding.
        let above_contents = pos2(ui.max_rect().left(), f32::NEG_INFINITY);
        ui.scroll_to_rect(Rect::from_min_size(above_contents, Vec2::ZERO), None);
    }

    fn keep_focus_visible(&mut self, ui: &Ui) {
        if is_scroll_blocked_by_press(ui) {
            return;
        }
        let Some(control) = focused_control(ui) else {
            self.last_focused = None;
            return;
        };
        let ring = RingPlacement::new(ui, &control);
        let last = self.last_focused.filter(|last| last.id == control.id);
        // A key can act on the control, so it also brings back a control that the user scrolled
        // out of the view.
        let passes_to_check = if has_key_press(ui, |_| true) {
            Some(CHECKED_PASSES_AFTER_CHANGE)
        } else {
            last.map_or(Some(CHECKED_PASSES_AFTER_CHANGE), |last| {
                last.passes_to_check_with(ring)
            })
        };
        let visibility = if let Some(passes_to_check) = passes_to_check {
            scroll_to_ring(ui, &control);
            // Without this request, the next passes run only with the next event.
            ui.ctx().request_repaint();
            Visibility::Visible { passes_to_check }
        } else if ui.clip_rect().intersect(control.rect).is_positive() {
            Visibility::Visible { passes_to_check: 0 }
        } else {
            Visibility::Hidden
        };
        self.last_focused = Some(FocusedControl {
            id: control.id,
            ring,
            visibility,
        });
    }
}

impl FocusedControl {
    fn passes_to_check_with(&self, new_ring: RingPlacement) -> Option<u8> {
        match self.visibility {
            Visibility::Hidden => None,
            Visibility::Visible { .. } if !self.ring.is_at_same_place(new_ring) => {
                Some(CHECKED_PASSES_AFTER_CHANGE)
            }
            Visibility::Visible { passes_to_check } => passes_to_check.checked_sub(1),
        }
    }
}

impl RingPlacement {
    fn new(ui: &Ui, control: &Response) -> Self {
        let page_top = ui.max_rect().top();
        let ring = rect_with_focus_ring(ui, control);
        Self {
            y_range_in_page: Rangef::new(ring.top() - page_top, ring.bottom() - page_top),
            view_height: ui.clip_rect().height(),
        }
    }

    fn is_at_same_place(self, other: Self) -> bool {
        let is_near = |a: f32, b: f32| (a - b).abs() <= MAX_SAME_PLACE_DISTANCE_POINTS;
        is_near(self.y_range_in_page.min, other.y_range_in_page.min)
            && is_near(self.y_range_in_page.max, other.y_range_in_page.max)
            && is_near(self.view_height, other.view_height)
    }
}

fn focused_control(ui: &Ui) -> Option<Response> {
    let id = focused_id(ui)?;
    // These lists scroll to their current rows themselves. A scroll of the page can move the
    // current row of the table out of the view: the header row stays at the top of the view, and
    // the response of the table is only the part below that row.
    if id == notes::table_id() || id == notes::bin_list_id() {
        return None;
    }
    let control = ui.ctx().read_response(id)?;
    // A control of the menu row, of the toolbar, or of the sidebar is visible outside the view.
    let is_visible_outside =
        control.interact_rect.is_positive() && !ui.clip_rect().intersects(control.interact_rect);
    let is_in_page = control.layer_id == ui.layer_id()
        && !is_visible_outside
        && ui.min_rect().intersects(control.rect);
    is_in_page.then_some(control)
}

fn rect_with_focus_ring(ui: &Ui, control: &Response) -> Rect {
    // The toolkit paints the ring of a scroll view inside its edge. A scroll view does not react
    // to the mouse.
    let is_scroll_view = !control.sense.interactive();
    // On the page with the table, the other controls are the titles of its columns, which also
    // have their rings inside.
    let is_column_title = || {
        let ctx = ui.ctx();
        ctx.viewport(|viewport| viewport.this_pass.widgets.contains(notes::table_id()))
    };
    if is_scroll_view || is_column_title() {
        return control.rect;
    }
    control.rect.expand(focus_ring::outset(ui.ctx()))
}

fn scroll_to_ring(ui: &Ui, control: &Response) {
    let view = ui.clip_rect();
    let ring = rect_with_focus_ring(ui, control);
    let target = if ring.height() <= view.height() {
        ring
    } else if control.rect.height() <= view.height() {
        // A checkbox, a slider, and some other controls draw a ring that is smaller than `ring`.
        // Its center is at about the height of the center of the control, so we show that center.
        Rect::from_center_size(control.rect.center(), vec2(ring.width(), view.height()))
    } else {
        nearest_part_that_fills(view, ring)
    };
    let is_in_view = view.top() <= target.top() + MAX_ROUNDING_ERROR_POINTS
        && target.bottom() <= view.bottom() + MAX_ROUNDING_ERROR_POINTS;
    if is_in_view {
        return;
    }
    // egui adds the space between two controls to the distance of the scroll. In a low view,
    // that moves a part of the target out of the view. `Align::Center` adds no space.
    let height_with_spacing = target.height() + ui.spacing().item_spacing.y;
    let align = (height_with_spacing > view.height()).then_some(Align::Center);
    ui.scroll_to_rect(target, align);
}

fn nearest_part_that_fills(view: Rect, ring: Rect) -> Rect {
    let max_top = ring.bottom() - view.height();
    let top = view.top().min(max_top).max(ring.top());
    Rect::from_x_y_ranges(ring.x_range(), top..=top + view.height())
}
