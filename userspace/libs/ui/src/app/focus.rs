use std::mem;

use egui::{Context, Id, Rect, Ui, WidgetRect};

use super::page::{Page, View};
use super::search::SearchTitle;
use crate::keys;
use crate::overlay::OverlayHost;

// A change of one of these facts can remove the control with the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ShownParts {
    pub is_window_narrow: bool,
    pub has_sidebar: bool,
    pub has_menu_row: bool,
}

#[derive(Clone)]
enum LastView {
    Document {
        focus_before_page: Option<Id>,
    },
    Page {
        page: Page,
        focus_before_page: Option<Id>,
        needs_focus: bool,
    },
}

impl Default for LastView {
    fn default() -> Self {
        Self::Document {
            focus_before_page: None,
        }
    }
}

impl LastView {
    const fn view(&self) -> View {
        match self {
            Self::Document { .. } => View::Document,
            Self::Page { page, .. } => View::Page(*page),
        }
    }

    fn change_to(&mut self, view: View) {
        if self.view() == view {
            return;
        }
        let focus_before_page = match self {
            Self::Document { .. } => None,
            Self::Page {
                focus_before_page, ..
            } => *focus_before_page,
        };
        *self = match view {
            View::Document => Self::Document { focus_before_page },
            View::Page(page) => Self::Page {
                page,
                focus_before_page,
                needs_focus: true,
            },
        };
    }

    const fn does_page_need_focus(&self) -> bool {
        matches!(
            self,
            Self::Page {
                needs_focus: true,
                ..
            }
        )
    }

    const fn record_focus_in_page(&mut self) {
        if let Self::Page { needs_focus, .. } = self {
            *needs_focus = false;
        }
    }

    const fn take_focus_of_document(&mut self) -> Option<Id> {
        match self {
            Self::Document { focus_before_page } => focus_before_page.take(),
            Self::Page { .. } => None,
        }
    }

    fn record_hidden_control(&mut self, control: Id) {
        if let Self::Page {
            focus_before_page, ..
        } = self
        {
            focus_before_page.get_or_insert(control);
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct FocusKeeper {
    last_parts: Option<ShownParts>,
    last_view: LastView,
    last_focus_below_overlays: Option<Id>,
    last_hidden_focus: Option<Id>,
    is_check_postponed: bool,
}

impl FocusKeeper {
    pub fn begin_frame(&mut self, ctx: &Context) {
        let was_check_postponed = mem::take(&mut self.is_check_postponed);
        if OverlayHost::keyboard_layer(ctx).is_none() && !was_check_postponed {
            self.last_focus_below_overlays = ctx.memory(|memory| memory.focused());
        }
    }

    pub fn keep_focus_visible(
        &mut self,
        ui: &Ui,
        view: View,
        parts: ShownParts,
        main_area: Rect,
        area_below_menu_row: Rect,
    ) {
        let ctx = ui.ctx();
        let is_view_changed = self.last_view.view() != view;
        let is_layout_changed = self
            .last_parts
            .is_some_and(|last| last != parts || is_view_changed);
        if is_layout_changed && ctx.will_discard() {
            // The controls do not always have their final places in this pass. For example,
            // the user opens a different document from the sidebar of a narrow window. The
            // scroll view of the content then still has the offset of the old document, and
            // the first control can be outside the view.
            self.is_check_postponed = true;
            return;
        }
        self.last_parts = Some(parts);
        self.last_view.change_to(view);
        let has_document_come_back = is_view_changed && view == View::Document;

        let focused = focused_control_of_window(ui).or(self.last_focus_below_overlays);
        let target = match focused {
            Some(control) => {
                let is_cut_off = keys::is_cut_off(ctx, control);
                if let Some(widget) = widget_in_this_pass(ctx, control).filter(|_| !is_cut_off) {
                    let is_in_menu_row = widget.rect.top() < area_below_menu_row.top();
                    if !is_in_menu_row {
                        self.last_view.record_focus_in_page();
                    }
                    return;
                }
                if !is_layout_changed && !is_cut_off {
                    // We do not move the focus after a change that the program makes to its own
                    // controls, because only the program knows which control is next. But a menu,
                    // a dialog, or a visit to the menu row can also give the focus back to a
                    // control that is gone together with its area.
                    let is_removed_by_program =
                        ctx.viewport(|viewport| viewport.prev_pass.widgets.get(control).is_some());
                    let can_appear_in_next_frame = self.last_focus_below_overlays != Some(control);
                    if is_removed_by_program || can_appear_in_next_frame {
                        return;
                    }
                }
                self.record_hidden_and_find_replacement(ui, control, main_area)
            }
            // No control has the focus if the program disabled the control of the page that
            // had it.
            None if has_document_come_back => self
                .last_view
                .take_focus_of_document()
                .filter(|control| can_get_focus_now(ctx, *control))
                .or_else(|| first_control_in(ui, main_area)),
            None if self.last_view.does_page_need_focus() => first_control_in(ui, main_area),
            None => return,
        }
        .or_else(|| first_control_in(ui, area_below_menu_row));

        // A menu can open in this frame, and `begin_frame` does not read the focus while it is
        // open.
        self.last_focus_below_overlays = target;
        if let Some(target) = target {
            ctx.memory_mut(|memory| memory.request_focus(target));
            // The control is already on the screen without its focus ring. The change that
            // removed the old control can come without an event, for example a new size of
            // the window, and then egui does not draw the next frame itself.
            ctx.request_repaint();
        }
    }

    fn record_hidden_and_find_replacement(
        &mut self,
        ui: &Ui,
        hidden: Id,
        main_area: Rect,
    ) -> Option<Id> {
        let focus_before_page = self.last_view.take_focus_of_document();
        self.last_view.record_hidden_control(hidden);
        if hidden == SearchTitle::id() {
            // `Tab` moved the focus from the menu titles to the title of the command search,
            // and the row disappeared. The user expects the first control below the row next.
            return None;
        }
        [self.last_hidden_focus.replace(hidden), focus_before_page]
            .into_iter()
            .flatten()
            .find(|control| can_get_focus_now(ui.ctx(), *control))
            .or_else(|| first_control_in(ui, main_area))
    }
}

fn focused_control_of_window(ui: &Ui) -> Option<Id> {
    let ctx = ui.ctx();
    // The command search still has the focus in the frame in which it closes.
    let is_in_window = |control: &Id| {
        widget_in_this_pass(ctx, *control).is_none_or(|widget| widget.layer_id == ui.layer_id())
    };
    ctx.memory(|memory| memory.focused()).filter(is_in_window)
}

fn widget_in_this_pass(ctx: &Context, control: Id) -> Option<WidgetRect> {
    ctx.viewport(|viewport| viewport.this_pass.widgets.get(control).copied())
}

fn can_get_focus_now(ctx: &Context, control: Id) -> bool {
    widget_in_this_pass(ctx, control).is_some_and(|widget| is_enabled_and_focusable(&widget))
        && !keys::is_cut_off(ctx, control)
}

fn first_control_in(ui: &Ui, area: Rect) -> Option<Id> {
    ui.ctx().viewport(|viewport| {
        viewport
            .this_pass
            .widgets
            .get_layer(ui.layer_id())
            .find(|widget| {
                is_enabled_and_focusable(widget)
                    && widget.interact_rect.intersect(area).is_positive()
            })
            .map(|widget| widget.id)
    })
}

pub(super) fn is_enabled_and_focusable(widget: &WidgetRect) -> bool {
    widget.enabled && widget.sense.is_focusable()
}
