//! The program draws the view of the selected tab directly below the strip.
//!
//! ```ignore
//! let tabs = [
//!     Tab::new(View::Recent, "Recent"),
//!     Tab::new(View::Shared, "Shared").disabled("The computer is offline."),
//! ];
//! TabStrip::new("files", &tabs).show(ui, &mut view);
//! match view {
//!     View::Recent => show_recent_files(ui),
//!     View::Shared => show_shared_files(ui),
//! }
//! ```
//!
//! # The keyboard
//!
//! The strip is one stop for `Tab`: the selected tab, or the first enabled tab
//! if the selected tab is disabled. The arrow keys move the focus along the
//! strip and select the tab that gets it. The close buttons and the `more` icon
//! are a part of this sequence, so the user can also reach them. `Space`
//! activates them.
//!
//! `Ctrl`+`Tab` selects the next enabled tab in the sequence of the program, also
//! if the tab is hidden. After the last tab, it selects the first one. The focus
//! does not have to be on the strip.

use std::fmt::Debug;
use std::hash::Hash;
use std::sync::Arc;

use egui::{
    AsIdSalt, Context, CornerRadius, Event, Id, IdSalt, Key, Modifiers, Painter, Rect, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};
use muffin_theme::{Length, Role, TextStyle};

use super::Look;
use super::menu::{Command, MenuOutput, menu_below};
use super::placement::{allocate_on_full_pixels, left_center_rect};
use crate::audit::{self, Availability, ControlName, ControlRecord, Record};
use crate::icons::{self, Icon};
use crate::overlay::OverlayHost;
use crate::states::{Control, Element, Interaction, State};
use crate::style::Appearance;
use crate::tooltip::Tooltip;
use crate::writing::TextKind;
use crate::{dashed, focus_ring, keys, probe, style, text};

// The theme has no tokens for these sizes of `docs/design/components/tabs.md`.
const MIN_TAB_WIDTH: u16 = 64;
const MAX_TAB_WIDTH: u16 = 240;

const CLOSE_TOOLTIP: &str = "Close";
const MORE_TOOLTIP: &str = "More";

#[derive(Debug, Clone, Copy)]
pub struct Tab<'a, T> {
    value: T,
    label: &'a str,
    disabled_reason: Option<&'a str>,
    is_closable: bool,
}

impl<'a, T> Tab<'a, T> {
    /// If the label is too long, the tab cuts it at the end.
    pub const fn new(value: T, label: &'a str) -> Self {
        Self {
            value,
            label,
            disabled_reason: None,
            is_closable: false,
        }
    }

    /// The user can neither select nor close the tab. A tooltip shows the reason.
    #[must_use]
    pub fn disabled(mut self, reason: &'a str) -> Self {
        self.disabled_reason = Some(reason);
        self
    }

    #[must_use]
    pub fn closable(mut self) -> Self {
        self.is_closable = true;
        self
    }

    /// Shows a tab that does not react to the user, for a page that shows how a
    /// control looks. The result is the place of the tab without the part of the
    /// strip around it.
    pub fn show_picture(&self, ui: &mut Ui, is_selected: bool, look: Look) -> Rect {
        let appearance = style::appearance(ui.ctx());
        let beside_tab = appearance.length(Length::Space16);
        let width = self.natural_width(ui) + 2.0 * beside_tab;
        let (_, strip) =
            allocate_on_full_pixels(ui, vec2(width, appearance.length(Length::SizeRow)));
        let place = strip.shrink2(vec2(beside_tab, 0.0));
        paint_strip(ui.painter(), strip);
        self.paint(ui.painter(), place, is_selected, look, None);
        place
    }

    const fn is_enabled(&self) -> bool {
        self.disabled_reason.is_none()
    }

    fn natural_width(&self, ui: &Ui) -> f32 {
        let ctx = ui.ctx();
        let appearance = style::appearance(ctx);
        let scale = appearance.scale();
        // The label of the selected tab has a different weight, and each of the two
        // weights can be the wider one. We use the larger width, so that no tab moves
        // when the selection changes.
        let max_label_width = [TextStyle::Body, TextStyle::BodyStrong]
            .map(|style| text::cut_end(ctx, self.label, style, Role::Text, f32::INFINITY))
            .iter()
            .map(|label| scale.round_up(label.size().x))
            .fold(0.0, f32::max);
        let close_width = if self.is_closable {
            appearance.length(Length::SizeRow)
        } else {
            0.0
        };
        let width = max_label_width + 2.0 * appearance.length(Length::Space12) + close_width;
        width.clamp(scale.round(MIN_TAB_WIDTH), scale.round(MAX_TAB_WIDTH))
    }

    fn close_target(&self, appearance: &Appearance, place: Rect) -> Option<Rect> {
        self.is_closable
            .then(|| icon_button_target(appearance, place))
    }

    fn paint(
        &self,
        painter: &Painter,
        place: Rect,
        is_selected: bool,
        look: Look,
        active_close_button: Option<&Interaction>,
    ) {
        paint_tab_fill(painter, place, is_selected, look.state());
        let appearance = style::appearance(painter.ctx());
        let close_target = self.close_target(&appearance, place);
        let label_area = close_target
            .map_or(place, |target| place.with_max_x(target.left()))
            .shrink2(vec2(appearance.length(Length::Space12), 0.0));
        self.paint_label(painter, label_area, is_selected, look.state());
        if let Some(target) = close_target {
            let close_look = close_button_look(painter.ctx(), look.state(), active_close_button);
            paint_icon_button(painter, target, Icon::Close, close_look);
        }
        if look.has_focus() {
            focus_ring::inside(painter, place, Element::NoFill);
        }
    }

    fn paint_label(&self, painter: &Painter, area: Rect, is_selected: bool, state: State) {
        let ctx = painter.ctx();
        let style = if is_selected {
            TextStyle::BodyStrong
        } else {
            TextStyle::Body
        };
        let role = Element::NoFill.text_role(state);
        let max_width = area.width().max(0.0);
        let label = text::cut_end(ctx, self.label, style, role, max_width);
        let size = label.size();
        let min = pos2(
            centered_left(painter, area, size.x).max(area.left()),
            left_center_rect(painter, area, size).top(),
        );
        let label_rect = Rect::from_min_size(min, size);
        painter.galley(min, label, style::color(ctx, role));
        if state == State::Disabled {
            dashed::below_label(painter, label_rect);
        }
    }

    fn availability(&self) -> Availability {
        match self.disabled_reason {
            Some(reason) => Availability::Disabled {
                reason: Some(reason.to_owned()),
            },
            None => Availability::Enabled,
        }
    }

    fn record_for_audit(&self, ctx: &Context, is_visible: bool) {
        audit::record(ctx, || Record::Label {
            kind: TextKind::Tab,
            text: self.label.to_owned(),
        });
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: ControlName::VisibleLabel(self.label.to_owned()),
                availability: self.availability(),
                shortcut: None,
                tooltip: self.disabled_reason.map(str::to_owned),
            })
        });
        if self.is_closable && is_visible {
            let tooltip = self.disabled_reason.unwrap_or(CLOSE_TOOLTIP);
            record_icon_for_audit(ctx, Icon::Close, tooltip, || self.availability());
        }
    }
}

fn look_of(ctx: &Context, control: Id, state: State) -> Look {
    Look::new(state, keys::has_focus(ctx, control))
}

fn close_button_look(
    ctx: &Context,
    tab_state: State,
    active_close_button: Option<&Interaction>,
) -> Look {
    match active_close_button {
        Some(button) => look_of(ctx, button.response.id, button.state),
        // The strip does not add the close button of a disabled tab, so egui keeps the
        // focus on that button until the end of the pass.
        None => {
            let state = match tab_state {
                State::Disabled => State::Disabled,
                State::Default | State::Hover | State::Pressed => State::Default,
            };
            Look::new(state, false)
        }
    }
}

fn centered_left(painter: &Painter, target: Rect, width: f32) -> f32 {
    let scale = style::appearance(painter.ctx()).scale();
    target.left() + scale.round((target.width() - width) / 2.0)
}

fn icon_button_target(appearance: &Appearance, area: Rect) -> Rect {
    let width = appearance.length(Length::SizeRow).min(area.width());
    area.with_min_x(area.right() - width)
}

fn paint_strip(painter: &Painter, strip: Rect) {
    let ctx = painter.ctx();
    let line_width = style::appearance(ctx).length(Length::LineWidth);
    painter.rect_filled(strip, 0.0, style::color(ctx, Role::SurfaceRaised));
    let line = strip.with_min_y(strip.bottom() - line_width);
    painter.rect_filled(line, 0.0, style::color(ctx, Role::Border));
}

fn paint_tab_fill(painter: &Painter, place: Rect, is_selected: bool, state: State) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    if is_selected {
        // The tab and the view below it look like one area, so the tab has no round
        // corners at its bottom.
        let corners = CornerRadius {
            sw: 0,
            se: 0,
            ..appearance.corner_radius()
        };
        painter.rect_filled(place, corners, style::color(ctx, Role::Surface));
        let line = place.with_max_y(place.top() + appearance.length(Length::Space2));
        painter
            .with_clip_rect(line.intersect(painter.clip_rect()))
            .rect_filled(place, corners, style::color(ctx, Role::AccentBorder));
    } else if let Some(fill) = Element::NoFill.fill(ctx, state) {
        painter.rect_filled(place, appearance.corner_radius(), fill);
    }
}

fn paint_icon_button(painter: &Painter, target: Rect, icon: Icon, look: Look) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    if let Some(fill) = Element::NoFill.fill(ctx, look.state()) {
        painter.rect_filled(target, appearance.corner_radius(), fill);
    }
    let size = Vec2::splat(appearance.length(Length::SizeIcon));
    let min = pos2(
        centered_left(painter, target, size.x),
        left_center_rect(painter, target, size).top(),
    );
    let color = style::color(ctx, Element::NoFill.text_role(look.state()));
    icons::paint(painter, Rect::from_min_size(min, size), icon, color);
    if look.has_focus() {
        // The target is as high as the strip, which would cut off a ring around the
        // target.
        focus_ring::inside(painter, target, Element::NoFill);
    }
}

/// If the tabs do not fit, the strip puts the last ones into a menu below a `more`
/// icon. The selected tab stays in the strip, and it becomes narrower if it does
/// not fit alone.
///
/// A press on a tab does not give the focus to the strip. If the strip has the
/// focus and the user or the program selects an enabled tab, the focus moves to
/// that tab. Only the `more` icon keeps the focus when the user selects a tab in
/// its menu.
#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the tab strip to the window"]
pub struct TabStrip<'a, T> {
    id_salt: IdSalt,
    tabs: &'a [Tab<'a, T>],
}

#[derive(Debug, Clone, PartialEq)]
pub struct TabStripOutput<T> {
    pub is_selection_changed: bool,
    /// The value of the tab with the close button that the user activated. The
    /// strip does not remove the tab, so the program decides if it closes.
    pub close_request: Option<T>,
    pub rect: Rect,
}

impl<'a, T: PartialEq + Clone + Hash + Debug> TabStrip<'a, T> {
    /// The value of a tab is its identity in the strip, so each tab needs a
    /// different value.
    pub fn new(id_salt: impl AsIdSalt, tabs: &'a [Tab<'a, T>]) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            tabs,
        }
    }

    /// Draw the view after this call, so that it changes in the frame of the press.
    ///
    /// If no tab has the value `selected`, the strip selects the first enabled tab
    /// at or after the place of the tab that was selected in the last frame. In the
    /// first frame, that place is the start of the strip. If there is no such tab,
    /// the strip selects the last enabled tab before that place, or the first tab if
    /// all tabs are disabled. A strip without tabs does not change `selected`.
    ///
    /// While the strip can react to the user, it takes `Ctrl`+`Tab` from the input,
    /// so a control that the program adds after the strip does not get this key.
    pub fn show(self, ui: &mut Ui, selected: &mut T) -> TabStripOutput<T> {
        let ctx = &ui.ctx().clone();
        let height = style::appearance(ctx).length(Length::SizeRow);
        let id = ui.make_persistent_id(self.id_salt);
        let (_, rect) = allocate_on_full_pixels(ui, vec2(ui.available_width(), height));
        paint_strip(ui.painter(), rect);
        probe::widget(ctx, "tab-strip", rect);
        if self.tabs.is_empty() {
            return TabStripOutput {
                is_selection_changed: false,
                close_request: None,
                rect,
            };
        }

        let pass = ctx.cumulative_pass_nr();
        // A strip that was not in the last pass starts again.
        let last = ctx
            .data_mut(|data| data.remove_temp::<StripState>(id))
            .filter(|state| state.pass + 1 == pass)
            .unwrap_or_default();
        let strip = Strip {
            tabs: self.tabs,
            id,
            rect,
            widths: self.tabs.iter().map(|tab| tab.width(ctx)).collect(),
            more_width: height.min(rect.width()),
        };

        let known = self.tabs.iter().position(|tab| tab.value == *selected);
        let index = known.unwrap_or_else(|| strip.replacement(last.selected_index));
        let index = (0..take_next_tab_presses(ui)).fold(index, |index, _| strip.next(index));
        // While an overlay has the keyboard, the host keeps the focus of the window.
        let focus = if has_keyboard(ui) {
            ctx.memory(|memory| memory.focused())
        } else {
            // An open overlay has the focus. When the overlay closes, it gives the focus
            // back to the control that had it before, so we keep that control.
            previous.as_ref().and_then(|state| state.window_focus)
        };
        let layout = strip.layout(selected_index);
        let controls = strip.add_controls(ui, &layout);
        if let Some(index) = controls.index_selected_by_user() {
            selected_index = index;
        }
        let selected_tab = &strip.tabs[selected_index];
        let is_selection_changed = selected_tab.tab.value != *selected;
        if is_selection_changed {
            *selected = selected_tab.tab.value.clone();
        }

        let mut state = StripState {
            pass,
            members: controls.members(),
            focus,
            selected_index: index,
            selected: Some(strip.tab_id(index)),
        };
        if let Some(target) = state.focus_target(&last, |id| strip.is_tab(id)) {
            ctx.memory_mut(|memory| memory.request_focus(target));
            state.window_focus = Some(target);
        }
        ctx.data_mut(|data| data.insert_temp(id, state));

        let new_layout = strip.layout(selected_index);
        if !new_layout.has_same_places(&layout) {
            // This frame shows the new places. The next frame puts the targets of
            // the mouse there.
            ctx.request_repaint();
        }
        strip.paint(ui, &new_layout, &controls);
        strip.record_for_audit(ctx, &new_layout);
        TabStripOutput {
            is_selection_changed,
            close_request: controls
                .index_with_close_request()
                .map(|index| self.tabs[index].value.clone()),
            rect,
        }
    }
}

fn has_keyboard(ui: &Ui) -> bool {
    OverlayHost::keyboard_layer(ui.ctx()).is_none_or(|layer| layer == ui.layer_id())
}

fn take_ctrl_tab_press_count(ui: &Ui) -> usize {
    if !has_keyboard(ui) || !ui.is_enabled() {
        return 0;
    }
    let is_ctrl_tab_press = |event: &Event| {
        matches!(
            event,
            Event::Key { key: Key::Tab, pressed: true, modifiers, .. }
                if modifiers.matches_exact(Modifiers::CTRL)
        )
    };
    ui.input_mut(|input| {
        let event_count = input.events.len();
        input.events.retain(|event| !is_ctrl_tab_press(event));
        event_count - input.events.len()
    })
}

#[derive(Clone)]
struct StripState {
    pass: u64,
    controls: Vec<(Id, State)>,
    window_focus: Option<Id>,
    selected_index: usize,
    /// The control of the selected tab.
    selected: Option<Id>,
}

impl StripState {
    /// The control that gets the focus in this frame, if the focus must move. It is
    /// the stop for `Tab`. The focus moves only if it is on the strip, and only in
    /// these cases: the control with the focus is gone or disabled, a tab with the
    /// focus is not the selected one, or the selected tab changed. `is_tab` tells
    /// if a control is a tab of the strip.
    ///
    /// After a choice in the menu, the selected tab has no control in this frame,
    /// because it was hidden. Thus the `more` icon keeps the focus.
    fn focus_target(&self, last: &Self, is_tab: impl Fn(Id) -> bool) -> Option<Id> {
        let focus = self.focus?;
        let is_member = |id: &Id| self.members.contains(id);
        // The selected tab is not a member if it is disabled or if it has no
        // control in this frame.
        let selected = self.selected.filter(is_member);
        let is_lost = last.members.contains(&focus) && !is_member(&focus);
        let is_selection_new = last.selected.is_some() && last.selected != self.selected;
        let follows = is_member(&focus)
            && selected.is_some_and(|selected| selected != focus)
            && (is_tab(focus) || is_selection_new);
        if is_lost || follows {
            selected.or(self.members.first().copied())
        } else {
            None
        }
        if focus == self.selected_tab_id || !is_selected_tab_enabled {
            return None;
        }
        let is_selection_new =
            previous.is_some_and(|previous| previous.selected_tab_id != self.selected_tab_id);
        // A tab that the user selects in the menu gets its control one frame later, so
        // the focus can follow only then.
        let is_control_new = previous.is_some_and(Self::is_selected_tab_waiting_for_control);
        let must_follow = strip.is_tab(focus)
            || is_selection_new
            || (is_control_new && focus != more_icon_id(strip.id));
        must_follow.then_some(self.selected_tab_id)
    }
}

struct Strip<'a, T> {
    id: Id,
    rect: Rect,
    /// The width of each tab, if there is space for it.
    widths: Vec<f32>,
    more_width: f32,
}

#[derive(Debug)]
struct Layout {
    selected_index: usize,
    visible: Vec<VisibleTab>,
    overflow: Option<Overflow>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct VisibleTab {
    index: usize,
    place: Rect,
}

#[derive(Debug, Clone, PartialEq)]
struct Overflow {
    more_icon: Rect,
    hidden_indices: Vec<usize>,
}

impl Layout {
    fn is_visible(&self, index: usize) -> bool {
        self.visible.iter().any(|visible| visible.index == index)
    }

    fn has_same_places(&self, other: &Self) -> bool {
        self.visible == other.visible && self.overflow == other.overflow
    }
}

struct Controls {
    tabs: Vec<TabControls>,
    more: Option<MoreControls>,
}

struct TabControls {
    index: usize,
    tab: Interaction,
    active_close_button: Option<Interaction>,
}

struct MoreControls {
    icon: Interaction,
    menu: HiddenTabsMenu,
}

enum HiddenTabsMenu {
    Closed,
    Open,
    TabSelected { index: usize },
}

impl MoreControls {
    fn icon_look(&self, ctx: &Context) -> Look {
        let state = match self.menu {
            HiddenTabsMenu::Open => State::Pressed,
            HiddenTabsMenu::Closed | HiddenTabsMenu::TabSelected { .. } => self.icon.state,
        };
        look_of(ctx, self.icon.response.id, state)
    }
}

impl TabControls {
    fn has_close_request(&self) -> bool {
        self.active_close_button
            .as_ref()
            .is_some_and(|button| button.is_activated)
    }
}

impl Controls {
    fn index_selected_by_user(&self) -> Option<usize> {
        self.tabs
            .iter()
            .find(|controls| controls.tab.is_selected_by_user())
            .map(|controls| controls.index)
            .or_else(|| match self.more.as_ref()?.menu {
                HiddenTabsMenu::TabSelected { index } => Some(index),
                HiddenTabsMenu::Closed | HiddenTabsMenu::Open => None,
            })
    }

    fn index_with_close_request(&self) -> Option<usize> {
        self.tabs
            .iter()
            .find(|controls| controls.has_close_request())
            .map(|controls| controls.index)
    }

    fn ids_and_states(&self) -> Vec<(Id, State)> {
        self.tabs
            .iter()
            .flat_map(|controls| [Some(&controls.tab), controls.active_close_button.as_ref()])
            .chain([self.more.as_ref().map(|more| &more.icon)])
            .flatten()
            .map(|control| (control.response.id, control.state))
            .collect()
    }

    fn of_tab(&self, index: usize) -> Option<&TabControls> {
        self.tabs.iter().find(|controls| controls.index == index)
    }
}

impl<'a, T: Hash + Debug> Strip<'a, T> {
    fn new(ui: &Ui, id: Id, rect: Rect, tabs: &'a [Tab<'a, T>]) -> Self {
        let tabs = tabs.iter().map(|tab| StripTab {
            tab,
            id: tab_id(id, &tab.value),
            natural_width: tab.natural_width(ui),
        });
        Self {
            id,
            rect,
            tabs: tabs.collect(),
            appearance: style::appearance(ui.ctx()),
        }
    }
}

    fn more_id(&self) -> Id {
        self.id.with("more")
    }

    fn is_tab(&self, control: Id) -> bool {
        self.tabs.iter().any(|tab| tab.id == control)
    }

    fn replacement_for_removed(&self, removed_index: usize) -> usize {
        let after_begin = removed_index.min(self.tabs.len());
        let (before, after) = self.tabs.split_at(after_begin);
        let is_enabled = |tab: &StripTab<'_, T>| tab.tab.is_enabled();
        after
            .iter()
            .position(is_enabled)
            .map(|index_in_after| after_begin + index_in_after)
            .or_else(|| before.iter().rposition(is_enabled))
            .unwrap_or(0)
    }

    fn next_enabled(&self, index: usize) -> usize {
        let tab_count = self.tabs.len();
        (1..tab_count)
            .map(|distance| (index + distance) % tab_count)
            .find(|&next| self.tabs[next].tab.is_enabled())
            .unwrap_or(index)
    }

    /// The first tabs that fit are visible, and also the selected tab. The places
    /// of the first tabs do not depend on the selected tab. Thus a tab does not
    /// move away from the cursor when the user presses it.
    fn layout(&self, selected: usize) -> Layout {
        let count = self.tabs.len();
        let all_width: f32 = self.widths.iter().sum();
        let has_more = count > 1 && all_width > self.rect.width();
        let more = has_more.then(|| self.rect.with_min_x(self.rect.right() - self.more_width));
        let end = more.map_or(self.rect.right(), |more| more.left());
        let first_count = if has_more {
            let mut width = 0.0;
            (1..count)
                .take_while(|&first_count| {
                    width += self.widths[first_count - 1];
                    let selected_width = if selected < first_count {
                        0.0
                    } else {
                        self.widths[selected]
                    };
                    width + selected_width <= end - self.rect.left()
                })
                .last()
                .unwrap_or(0)
        } else {
            count
        };

        // The selected tab comes after the first tabs that fit. Thus a first tab does
        // not move away from the cursor when the user presses it.
        let first_tab_count = if more_icon.is_some() {
            self.first_tab_count(selected_index, tab_area.width())
        } else {
            tab_count
        };
        let (visible_indices, hidden_indices): (Vec<_>, Vec<_>) =
            (0..tab_count).partition(|&index| index < first_tab_count || index == selected_index);

        let mut left = tab_area.left();
        let visible = visible_indices
            .into_iter()
            .map(|index| {
                // A tab that is the only visible tab can be wider than the area.
                let right = (left + self.tabs[index].natural_width).min(tab_area.right());
                let place = tab_area.with_min_x(left).with_max_x(right);
                left = right;
                VisibleTab { index, place }
            })
            .collect();
        Layout {
            selected_index,
            visible,
            overflow: more_icon.map(|more_icon| Overflow {
                more_icon,
                hidden_indices,
            }),
        }
    }

    fn first_tab_count(&self, selected_index: usize, area_width: f32) -> usize {
        let scale = self.appearance.scale();
        let mut first_tabs_width = 0.0;
        (1..self.tabs.len())
            .take_while(|&count| {
                first_tabs_width += self.tabs[count - 1].natural_width;
                let selected_width = if selected_index < count {
                    0.0
                } else {
                    self.tabs[selected_index].natural_width
                };
                scale.fits(first_tabs_width + selected_width, area_width)
            })
            .collect();

        let more = layout.overflow.as_ref().map(|overflow| {
            let icon = Control::new(self.id.with("more"), overflow.icon)
                .in_group(group, false)
                .act_on_press(ui);
            Tooltip::new(MORE_TOOLTIP).show(ui, &icon.response);
            let menu = menu_below(ui, &icon, "hidden-tabs", || {
                let commands = overflow.hidden.iter().map(|&index| {
                    let tab = &self.tabs[index];
                    let command = Command::new(tab_name(index), tab.label).view();
                    match tab.disabled_reason {
                        Some(reason) => command.disabled(reason).into(),
                        None => command.into(),
                    }
                });
                commands.collect()
            });
            let chosen = menu.selected_command().and_then(|command| {
                let mut hidden = overflow.hidden.iter().copied();
                hidden.find(|&index| tab_name(index) == command.as_str())
            });
            MoreControls {
                icon,
                is_menu_open: menu.is_open(),
                chosen,
            }
        });
        Controls { tabs, more }
    }

    fn add_controls(&self, ui: &Ui, layout: &Layout) -> Controls {
        let group = self.id.with("group");
        let tabs = layout.visible.iter();
        Controls {
            tabs: tabs
                .map(|&visible| {
                    let is_selected = visible.index == layout.selected_index;
                    self.add_tab(ui, group, visible, is_selected)
                })
                .collect(),
            more: layout
                .overflow
                .as_ref()
                .map(|overflow| self.add_more_icon(ui, group, overflow)),
        }
    }

    fn add_tab(&self, ui: &Ui, group: Id, visible: VisibleTab, is_selected: bool) -> TabControls {
        let VisibleTab { index, place } = visible;
        let strip_tab = &self.tabs[index];
        let tab = strip_tab.tab;
        let control = Control::new(strip_tab.id, place)
            .enabled(tab.is_enabled())
            .in_group(group, is_selected)
            .act_on_press(ui);
        if let Some(reason) = tab.disabled_reason {
            Tooltip::new(reason).show(ui, &control.response);
        }
        control.response.widget_info(|| {
            let is_enabled = control.state != State::Disabled;
            WidgetInfo::selected(egui::Role::Tab, is_enabled, is_selected, tab.label)
        });
        // The close button comes after the tab, so it is above the tab and gets each
        // press on it.
        let active_close_button = tab
            .close_target(&self.appearance, place)
            .filter(|_| tab.is_enabled())
            .map(|target| {
                let button = Control::new(close_button_id(strip_tab.id), target)
                    .in_group(group, false)
                    .act_on_release(ui);
                Tooltip::new(CLOSE_TOOLTIP).show(ui, &button.response);
                button
            });
        TabControls {
            index,
            tab: control,
            active_close_button,
        }
    }

    fn add_more_icon(&self, ui: &Ui, group: Id, overflow: &Overflow) -> MoreControls {
        let icon = Control::new(more_icon_id(self.id), overflow.more_icon)
            .in_group(group, false)
            .act_on_press(ui);
        Tooltip::new(MORE_TOOLTIP).show(ui, &icon.response);
        let hidden_indices = overflow.hidden_indices.iter().copied();
        let menu_output = menu_below(ui, &icon, "hidden-tabs", || {
            let commands = hidden_indices.clone().map(|index| {
                let tab = self.tabs[index].tab;
                let command = Command::new(probe_name(index), tab.label).view();
                match tab.disabled_reason {
                    Some(reason) => command.disabled(reason).into(),
                    None => command.into(),
                }
            });
            commands.collect()
        });
        let menu = match menu_output {
            MenuOutput::Closed => HiddenTabsMenu::Closed,
            MenuOutput::Open => HiddenTabsMenu::Open,
            MenuOutput::Selected(command) => hidden_indices
                .clone()
                .find(|&index| probe_name(index) == command.as_str())
                .map_or(HiddenTabsMenu::Closed, |index| {
                    HiddenTabsMenu::TabSelected { index }
                }),
        };
        MoreControls { icon, menu }
    }

    fn paint(&self, ui: &Ui, layout: &Layout, controls: &Controls) {
        let ctx = ui.ctx();
        let painter = ui.painter_at(self.rect);
        for &VisibleTab { index, place } in &layout.visible {
            let strip_tab = &self.tabs[index];
            let tab = strip_tab.tab;
            // A tab that becomes visible in this frame has no control yet.
            let tab_controls = controls.of_tab(index);
            let state = if tab.is_enabled() && ui.is_enabled() {
                tab_controls.map_or(State::Default, |controls| controls.tab.state)
            } else {
                State::Disabled
            };
            tab.paint(
                &painter,
                place,
                index == layout.selected_index,
                look_of(ctx, strip_tab.id, state),
                tab_controls.and_then(|controls| controls.active_close_button.as_ref()),
            );
            let name = probe_name(index);
            probe::widget(ctx, &name, place);
            if let Some(target) = tab.close_target(&self.appearance, place) {
                probe::widget(ctx, &format!("{name}-close"), target);
            }
        }
        if let (Some(overflow), Some(more)) = (&layout.overflow, &controls.more) {
            let look = more.icon_look(ctx);
            paint_icon_button(&painter, overflow.more_icon, Icon::More, look);
            probe::widget(ctx, "more-tabs", overflow.more_icon);
        }
    }

    fn record_for_audit(&self, ctx: &Context, layout: &Layout) {
        for (index, tab) in self.tabs.iter().enumerate() {
            tab.tab.record_for_audit(ctx, layout.is_visible(index));
        }
        if layout.overflow.is_some() {
            record_icon_for_audit(ctx, Icon::More, MORE_TOOLTIP, || Availability::Enabled);
        }
    }
}

fn probe_name(tab_index: usize) -> String {
    format!("tab-{tab_index}")
}

fn tab_id(strip: Id, value: &(impl Hash + Debug)) -> Id {
    strip.with(("tab", value))
}

fn close_button_id(tab: Id) -> Id {
    tab.with("close")
}

fn more_icon_id(strip: Id) -> Id {
    strip.with("more")
}

fn record_icon_for_audit(
    ctx: &Context,
    icon: Icon,
    tooltip: &str,
    availability: impl FnOnce() -> Availability,
) {
    audit::record(ctx, || {
        Record::Control(ControlRecord {
            name: ControlName::ActionIcon(icon),
            availability: availability(),
            shortcut: None,
            tooltip: Some(tooltip.to_owned()),
        })
    });
}

#[cfg(test)]
mod tests {
    use egui::epaint::ClippedShape;
    use egui::{Color32, PointerButton, Pos2, RawInput, Shape, Stroke, UiBuilder, ViewportId};
    use muffin_settings::{Choice, Scale};
    use muffin_theme::Focus;

    use super::super::testing::{context_with_scale, key, key_down, key_up, mouse};
    use super::*;
    use crate::overlay::popup_tests::TestCompositor;
    use crate::overlay::{Overlay, OverlayKind, OverlayPlace};
    use crate::runtime;
    use crate::style::tests::{WINDOW, appearance_with, context, window_input};

    const REASON: &str = "The computer is offline.";
    const LABEL_WIDER_THAN_MAX_TAB: &str = "Attachments of the notes about the vegetable garden";
    const ONE_LETTER_TAB_WIDTH: f32 = 64.0;
    const STRIP_HEIGHT: f32 = 28.0;
    const MORE_ICON_WIDTH: f32 = 28.0;
    const WIDTH_OF_FOUR_TABS_AND_MORE_ICON: f32 = 4.0 * ONE_LETTER_TAB_WIDTH + MORE_ICON_WIDTH;
    const MENU_ROW_HEIGHT: f32 = 28.0;
    const BUTTON_BELOW_STRIP: Rect = Rect::from_min_max(pos2(500.0, 300.0), pos2(600.0, 328.0));
    const WINDOW_ORIGIN_ON_SCREEN: Pos2 = pos2(100.0, 50.0);
    const CTRL: Modifiers = Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };

    type TestTab = Tab<'static, char>;

    fn one_letter_tabs(count: usize) -> Vec<TestTab> {
        [
            ('A', "A"),
            ('B', "B"),
            ('C', "C"),
            ('D', "D"),
            ('E', "E"),
            ('F', "F"),
            ('G', "G"),
        ]
        .map(|(value, label)| Tab::new(value, label))[..count]
            .to_vec()
    }

    struct Window {
        ctx: Context,
        tabs: Vec<TestTab>,
        selected: char,
        width: f32,
        strip_id: Id,
        selection_change_count: usize,
        close_requests: Vec<char>,
        keeps_closed_tabs: bool,
        has_banner: bool,
        has_dialog: bool,
        ctrl_event_count_after_strip: usize,
        popup_compositor: Option<TestCompositor>,
        shapes: Vec<ClippedShape>,
        is_focused: bool,
        time_secs: f64,
    }

    impl Window {
        fn new(tabs: Vec<TestTab>, selected: char) -> Self {
            Self::with(context(appearance_with("")), tabs, selected, WINDOW.x)
        }

        fn narrow(tabs: Vec<TestTab>, selected: char) -> Self {
            Self::with(
                context(appearance_with("")),
                tabs,
                selected,
                WIDTH_OF_FOUR_TABS_AND_MORE_ICON,
            )
        }

        fn with(ctx: Context, tabs: Vec<TestTab>, selected: char, width: f32) -> Self {
            runtime::prepare_input(&ctx);
            let mut window = Self {
                ctx,
                tabs,
                selected,
                width,
                strip_id: Id::NULL,
                selection_change_count: 0,
                close_requests: Vec::new(),
                keeps_closed_tabs: false,
                has_banner: false,
                has_dialog: false,
                ctrl_event_count_after_strip: 0,
                popup_compositor: None,
                shapes: Vec::new(),
                is_focused: true,
                time_secs: 1.0,
            };
            window.settle();
            window
        }

        fn use_popups(&mut self) {
            let compositor = TestCompositor::install(&self.ctx);
            compositor.use_for_overlays(&self.ctx);
            self.popup_compositor = Some(compositor);
            self.settle();
        }

        fn popup_compositor(&self) -> &TestCompositor {
            self.popup_compositor
                .as_ref()
                .expect("the window has popups")
        }

        fn run(&mut self, events: Vec<Event>) {
            self.run_after(1.0 / 60.0, events);
        }

        fn run_after(&mut self, elapsed_secs: f64, events: Vec<Event>) {
            self.time_secs += elapsed_secs;
            let mut input = RawInput {
                time: Some(self.time_secs),
                focused: self.is_focused,
                events,
                ..window_input()
            };
            if let Some(compositor) = &self.popup_compositor {
                let viewport = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
                viewport.inner_rect = Some(Rect::from_min_size(WINDOW_ORIGIN_ON_SCREEN, WINDOW));
                compositor.begin_frame();
            }
            let ctx = self.ctx.clone();
            let mut output = ctx.run_ui(input, |ui| self.show(ui));
            self.shapes = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            if let Some(compositor) = &self.popup_compositor {
                compositor.close_popups_not_shown();
            }
        }

        fn show(&mut self, ui: &mut Ui) {
            let area = Rect::from_min_size(Pos2::ZERO, vec2(self.width, WINDOW.y));
            let mut strip_ui = ui.new_child(UiBuilder::new().max_rect(area));
            if self.has_banner {
                strip_ui.allocate_space(vec2(10.0, 10.0));
            }
            self.strip_id = strip_ui.make_persistent_id(IdSalt::new("tabs"));
            let previously_selected = self.selected;
            let output = TabStrip::new("tabs", &self.tabs).show(&mut strip_ui, &mut self.selected);
            assert_eq!(
                output.is_selection_changed,
                previously_selected != self.selected
            );
            self.selection_change_count += usize::from(output.is_selection_changed);
            self.ctrl_event_count_after_strip += ui.input(|input| {
                let events = input.events.iter();
                events
                    .filter(|event| matches!(event, Event::Key { modifiers, .. } if modifiers.ctrl))
                    .count()
            });
            if let Some(value) = output.close_request {
                self.close_requests.push(value);
                if !self.keeps_closed_tabs {
                    self.tabs.retain(|tab| tab.value != value);
                }
            }
            let _ = Control::new(button_below_strip_id(), BUTTON_BELOW_STRIP).act_on_release(ui);
            if self.has_dialog {
                let dialog = Overlay {
                    id: Id::unique("dialog"),
                    name: "dialog",
                    kind: OverlayKind::Dialog,
                    place: OverlayPlace::TopLeftAt(pos2(100.0, 100.0)),
                    size: vec2(100.0, 100.0),
                };
                self.has_dialog = OverlayHost::show(ui, dialog, |_| ()).is_some();
            }
        }

        fn settle(&mut self) {
            for _ in 0..3 {
                self.run(vec![]);
            }
        }

        fn press(&mut self, position: Pos2) {
            self.run(vec![Event::PointerMoved(position)]);
            self.settle();
            self.run(mouse(position, true));
        }

        fn release(&mut self, position: Pos2) {
            self.run(mouse(position, false));
            self.settle();
        }

        fn click(&mut self, position: Pos2) {
            self.press(position);
            self.settle();
            self.release(position);
        }

        fn key(&mut self, name: Key) {
            self.run(key_down(name));
            self.settle();
            self.run(key_up(name));
            self.settle();
        }

        fn ctrl_tab(&mut self) {
            self.run(vec![key(Key::Tab, true, CTRL)]);
            self.run(vec![key(Key::Tab, false, CTRL)]);
            self.settle();
        }

        fn run_with_event_in_menu(&mut self, event: Event) {
            let mut popups = self.popup_compositor().popups();
            let popup = popups.last_mut().expect("a popup is open");
            popup.events_in_pixels = vec![event];
            drop(popups);
            self.run(vec![]);
        }

        fn key_in_menu(&mut self, name: Key) {
            for is_pressed in [true, false] {
                let is_open = self.is_menu_open();
                let event = key(name, is_pressed, Modifiers::NONE);
                if is_open {
                    self.run_with_event_in_menu(event);
                } else {
                    self.run(vec![event]);
                }
                self.settle();
            }
        }

        fn click_menu_item(&mut self, item_index: u8) {
            let position = pos2(60.0, 4.0 + MENU_ROW_HEIGHT * (f32::from(item_index) + 0.5));
            self.run_with_event_in_menu(Event::PointerMoved(position + vec2(5.0, 0.0)));
            self.run_with_event_in_menu(Event::PointerMoved(position));
            for pressed in [true, false] {
                self.run_with_event_in_menu(Event::PointerButton {
                    pos: position,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            self.settle();
        }

        fn is_menu_open(&self) -> bool {
            !self.popup_compositor().popups().is_empty()
        }

        fn has_menu_in_window(&self) -> bool {
            texts(&self.shapes).iter().any(|text| text.label == "E")
        }

        fn menu_labels(&self) -> Vec<String> {
            let popups = self.popup_compositor().popups();
            texts(&popups.last().expect("a popup is open").shapes_in_points)
                .into_iter()
                .map(|text| text.label)
                .collect()
        }

        fn tab_id(&self, value: char) -> Id {
            tab_id(self.strip_id, &value)
        }

        fn close_button_id(&self, value: char) -> Id {
            close_button_id(self.tab_id(value))
        }

        fn rect(&self, id: Id) -> Rect {
            self.ctx.read_response(id).expect("it is visible").rect
        }

        fn has_control(&self, id: Id) -> bool {
            self.ctx.read_response(id).is_some()
        }

        fn tab(&self, value: char) -> Rect {
            self.rect(self.tab_id(value))
        }

        fn close_button(&self, value: char) -> Rect {
            self.rect(self.close_button_id(value))
        }

        fn more_icon(&self) -> Rect {
            self.rect(more_icon_id(self.strip_id))
        }

        fn labels_from_left(&self) -> String {
            let mut texts = texts(&self.shapes);
            texts.retain(|text| text.rect.top() < STRIP_HEIGHT);
            texts.sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
            texts.into_iter().map(|text| text.label).collect()
        }

        fn focused_control(&self) -> String {
            let Some(focus) = self.ctx.memory(|memory| memory.focused()) else {
                return "none".to_owned();
            };
            if focus == button_below_strip_id() {
                return "button below strip".to_owned();
            }
            if focus == more_icon_id(self.strip_id) {
                return "more".to_owned();
            }
            ('A'..='G')
                .find_map(|value| {
                    if focus == self.tab_id(value) {
                        Some(format!("tab {value}"))
                    } else if focus == self.close_button_id(value) {
                        Some(format!("close {value}"))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "unknown".to_owned())
        }

        fn focus_button_below_strip(&mut self) {
            self.ctx
                .memory_mut(|memory| memory.request_focus(button_below_strip_id()));
            self.settle();
        }

        fn color(&self, role: Role) -> Color32 {
            style::appearance(&self.ctx).color(role, Focus::Focused)
        }

        fn top_fill_at(&self, position: Pos2) -> Color32 {
            top_fill_at(&self.shapes, position)
        }
    }

    fn button_below_strip_id() -> Id {
        Id::unique("button below strip")
    }

    fn top_fill_at(shapes: &[ClippedShape], position: Pos2) -> Color32 {
        fills(shapes)
            .into_iter()
            .rfind(|fill| fill.visible_part.contains(position))
            .map(|fill| fill.color)
            .expect("a fill covers the position")
    }

    #[derive(Debug, PartialEq)]
    struct Fill {
        visible_part: Rect,
        color: Color32,
        corners: CornerRadius,
    }

    fn fills(shapes: &[ClippedShape]) -> Vec<Fill> {
        shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) if rect.fill != Color32::TRANSPARENT => Some(Fill {
                    visible_part: rect.rect.intersect(shape.clip_rect),
                    color: rect.fill,
                    corners: rect.corner_radius,
                }),
                _ => None,
            })
            .collect()
    }

    fn rings(shapes: &[ClippedShape]) -> Vec<(Rect, Stroke)> {
        shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) if rect.stroke != Stroke::NONE => Some((rect.rect, rect.stroke)),
                _ => None,
            })
            .collect()
    }

    struct Text {
        label: String,
        is_cut: bool,
        rect: Rect,
        format: egui::TextFormat,
    }

    fn texts(shapes: &[ClippedShape]) -> Vec<Text> {
        shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(Text {
                    label: text.galley.job.text.clone(),
                    is_cut: text.galley.elided,
                    rect: Rect::from_min_size(text.pos, text.galley.size()),
                    format: text.galley.job.sections[0].format.clone(),
                }),
                _ => None,
            })
            .collect()
    }

    fn picture(
        ctx: &Context,
        tab: &TestTab,
        is_selected: bool,
        look: Look,
    ) -> (Vec<ClippedShape>, Rect) {
        let mut place = Rect::NOTHING;
        let mut output = ctx.run_ui(window_input(), |ui| {
            place = tab.show_picture(ui, is_selected, look);
        });
        let shapes = std::mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        (shapes, place)
    }

    const fn look(state: State) -> Look {
        Look::new(state, false)
    }

    #[test]
    fn given_labels_when_drawn_then_tabs_have_the_widths_of_the_design() {
        let mut tabs = one_letter_tabs(3);
        tabs[1].label = "Attachments";
        tabs[2].label = LABEL_WIDER_THAN_MAX_TAB;
        let window = Window::new(tabs, 'A');
        let strong = text::format(&window.ctx, TextStyle::BodyStrong, Role::Text);
        let label_width = window.ctx.fonts_mut(|fonts| {
            let galley =
                fonts.layout_no_wrap("Attachments".to_owned(), strong.font_id, Color32::BLACK);
            galley.size().x
        });

        let [a, b, c] = ['A', 'B', 'C'].map(|value| window.tab(value));
        assert_eq!(
            a,
            Rect::from_min_size(Pos2::ZERO, vec2(ONE_LETTER_TAB_WIDTH, STRIP_HEIGHT))
        );
        assert_eq!(b.left(), a.right());
        assert_eq!(b.width(), label_width.ceil() + 24.0);
        assert_eq!(c.left(), b.right());
        assert_eq!(c.width(), 240.0);
        let texts = texts(&window.shapes);
        assert_eq!(texts.iter().filter(|text| text.is_cut).count(), 1);
        let long = texts.iter().find(|text| text.is_cut).unwrap();
        assert!(long.rect.left() >= c.left() + 12.0, "{}", long.rect);
        assert!(long.rect.right() <= c.right() - 12.0, "{}", long.rect);
        assert!(long.rect.width() > 200.0, "{}", long.rect);
    }

    #[test]
    fn given_strip_when_drawn_then_full_width_with_a_line_at_the_bottom() {
        let window = Window::new(one_letter_tabs(2), 'A');
        let fills = fills(&window.shapes);

        let strip = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW.x, STRIP_HEIGHT));
        let surface = window.color(Role::SurfaceRaised);
        assert!(fills.contains(&Fill {
            visible_part: strip,
            color: surface,
            corners: CornerRadius::ZERO,
        }));
        assert_eq!(
            window.top_fill_at(pos2(400.0, 27.5)),
            window.color(Role::Border)
        );
        assert_eq!(window.top_fill_at(pos2(400.0, 26.5)), surface);
        let bottom_of_selected_tab = pos2(2.0, 27.5);
        let bottom_of_other_tab = pos2(66.0, 27.5);
        assert_eq!(
            window.top_fill_at(bottom_of_selected_tab),
            window.color(Role::Surface)
        );
        assert_eq!(
            window.top_fill_at(bottom_of_other_tab),
            window.color(Role::Border)
        );
    }

    #[test]
    fn given_each_state_when_drawn_then_fill_of_the_design() {
        let ctx = context(appearance_with(""));
        let color = |role| style::color(&ctx, role);
        for (state, role) in [
            (State::Default, Role::SurfaceRaised),
            (State::Hover, Role::Fill),
            (State::Pressed, Role::FillHover),
            (State::Disabled, Role::SurfaceRaised),
        ] {
            let tab = Tab::new('A', "Recent");
            let (shapes, place) = picture(&ctx, &tab, false, look(state));
            let near_corner = place.left_top() + vec2(3.0, 3.0);
            assert_eq!(top_fill_at(&shapes, near_corner), color(role), "{state:?}");

            let (shapes, place) = picture(&ctx, &tab, true, look(state));
            let line = Rect::from_min_size(place.min, vec2(place.width(), 2.0));
            let expected = [(place, Role::Surface), (line, Role::AccentBorder)];
            assert_eq!(
                fills(&shapes)[2..],
                expected.map(|(visible_part, role)| Fill {
                    visible_part,
                    color: color(role),
                    corners: CornerRadius::ZERO,
                }),
                "{state:?}"
            );
        }
    }

    #[test]
    fn given_label_when_drawn_then_text_style_of_the_design() {
        let ctx = context(appearance_with(""));
        for (is_selected, state, style, role) in [
            (false, State::Default, TextStyle::Body, Role::Text),
            (false, State::Hover, TextStyle::Body, Role::Text),
            (false, State::Disabled, TextStyle::Body, Role::TextDisabled),
            (true, State::Default, TextStyle::BodyStrong, Role::Text),
            (
                true,
                State::Disabled,
                TextStyle::BodyStrong,
                Role::TextDisabled,
            ),
        ] {
            let tab = Tab::new('A', "Recent");
            let (shapes, place) = picture(&ctx, &tab, is_selected, look(state));
            let texts = texts(&shapes);
            let [label] = &texts[..] else {
                panic!("the tab has one label");
            };

            assert_eq!(label.format, text::format(&ctx, style, role));
            assert_eq!(label.format.font_id.size, 14.0);
            assert_eq!(label.format.line_height, Some(20.0));
            assert_eq!(label.rect.top(), place.top() + 4.0);
            assert!((label.rect.center().x - place.center().x).abs() <= 0.5);
        }
    }

    #[test]
    fn given_disabled_tab_when_drawn_then_dashed_line_below_the_label() {
        let ctx = context(appearance_with(""));
        let dashes = |state| {
            let (shapes, _) = picture(&ctx, &Tab::new('A', "Recent"), false, look(state));
            let label = texts(&shapes)[0].rect;
            let mesh = shapes.iter().find_map(|shape| match &shape.shape {
                Shape::Mesh(mesh) => Some((mesh.calc_bounds(), mesh.vertices[0].color)),
                _ => None,
            });
            (label, mesh)
        };

        let (label, Some((line, color))) = dashes(State::Disabled) else {
            panic!("the disabled tab has a dashed line");
        };
        assert_eq!(color, style::color(&ctx, Role::BorderStrong));
        assert_eq!(line.y_range(), label.bottom() - 1.0..=label.bottom());
        assert!((line.left() - label.left()).abs() <= 0.5);
        assert!((line.width() - label.width()).abs() <= 2.0);
        assert_eq!(dashes(State::Default).1, None);
    }

    #[test]
    fn given_round_corners_when_drawn_then_selected_tab_has_no_corners_at_the_bottom() {
        let ctx = context(appearance_with("radius: 6"));
        let tab = Tab::new('A', "Recent");
        let round = CornerRadius::same(6);

        let (shapes, _) = picture(&ctx, &tab, false, look(State::Hover));
        assert_eq!(fills(&shapes)[2].corners, round);
        let (shapes, _) = picture(&ctx, &tab, true, look(State::Default));
        let top = CornerRadius {
            sw: 0,
            se: 0,
            ..round
        };
        let corners = |index: usize| fills(&shapes)[index].corners;
        assert_eq!((corners(2), corners(3)), (top, top));
    }

    #[test]
    fn given_scale_when_drawn_then_full_display_pixels() {
        for (scale, tab_pixels, row_pixels, line_pixels) in [
            (Scale::Percent100, 64.0, 28.0, 2.0),
            (Scale::Percent125, 80.0, 35.0, 3.0),
            (Scale::Percent150, 96.0, 42.0, 3.0),
            (Scale::Percent200, 128.0, 56.0, 4.0),
        ] {
            let mut tabs = one_letter_tabs(3);
            tabs[1] = tabs[1].closable();
            tabs[2].label = LABEL_WIDER_THAN_MAX_TAB;
            let window = Window::with(context_with_scale(scale), tabs, 'A', 600.0);
            let assert_pixels = |points: f32, expected_pixels: f32| {
                let pixels = points * scale.factor();
                assert!(
                    (pixels - expected_pixels).abs() < 0.01,
                    "{scale:?}: {pixels} is not {expected_pixels}"
                );
            };
            let assert_full_pixels =
                |points: f32| assert_pixels(points, (points * scale.factor()).round());

            assert_pixels(window.tab('A').width(), tab_pixels);
            assert_pixels(window.tab('A').height(), row_pixels);
            assert_pixels(window.tab('C').width(), 240.0 * scale.factor());
            assert_pixels(window.close_button('B').width(), row_pixels);
            assert_pixels(window.close_button('B').height(), row_pixels);
            let accent = window.color(Role::AccentBorder);
            let top_line = fills(&window.shapes)
                .into_iter()
                .find(|fill| fill.color == accent)
                .unwrap();
            assert_pixels(top_line.visible_part.height(), line_pixels);
            assert_full_pixels(window.tab('B').right());
            assert_full_pixels(window.close_button('B').left());
            for text in texts(&window.shapes) {
                assert_full_pixels(text.rect.left());
                assert_full_pixels(text.rect.top());
            }
        }
    }

    #[test]
    fn given_closable_tab_when_drawn_then_target_at_the_right_end() {
        let mut tabs = one_letter_tabs(2);
        tabs[0].label = "Attachments";
        let without_button = Window::new(tabs.clone(), 'A').tab('A');
        tabs[0] = tabs[0].closable();
        let window = Window::new(tabs, 'A');

        let (tab, close) = (window.tab('A'), window.close_button('A'));
        assert_eq!(close.size(), Vec2::splat(STRIP_HEIGHT));
        assert_eq!(close.right_top(), tab.right_top());
        assert_eq!(tab.width(), without_button.width() + STRIP_HEIGHT);
        let label = texts(&window.shapes)[0].rect;
        assert!(label.left() >= tab.left() + 12.0);
        assert!(label.right() <= close.left() - 12.0);
        assert_eq!(window.tab('B').left(), tab.right());
    }

    #[test]
    fn given_icon_buttons_when_drawn_then_icon_of_16_points_in_the_center() {
        let ctx = context(appearance_with(""));
        let target = Rect::from_min_size(pos2(40.0, 0.0), Vec2::splat(STRIP_HEIGHT));
        for (state, fill, role) in [
            (State::Default, None, Role::Text),
            (State::Hover, Some(Role::Fill), Role::Text),
            (State::Pressed, Some(Role::FillHover), Role::Text),
            (State::Disabled, None, Role::TextDisabled),
        ] {
            let shapes_of = |paint: &dyn Fn(&Painter)| -> Vec<Shape> {
                let mut output = ctx.run_ui(window_input(), |ui| paint(ui.painter()));
                let shapes = std::mem::take(&mut output.shapes);
                output.drop_without_applying_deltas();
                shapes.into_iter().map(|shape| shape.shape).collect()
            };
            let painted =
                shapes_of(&|painter| paint_icon_button(painter, target, Icon::Close, look(state)));
            let expected = shapes_of(&|painter| {
                if let Some(fill) = fill {
                    painter.rect_filled(target, 0.0, style::color(&ctx, fill));
                }
                let square = Rect::from_min_size(pos2(46.0, 6.0), Vec2::splat(16.0));
                icons::paint(painter, square, Icon::Close, style::color(&ctx, role));
            });
            assert_eq!(painted, expected, "{state:?}");
        }
    }

    #[test]
    fn given_cursor_when_above_a_tab_then_only_a_tab_that_is_not_selected_changes() {
        let mut tabs = one_letter_tabs(3);
        tabs[2] = tabs[2].disabled(REASON);
        let mut window = Window::new(tabs, 'A');
        for (value, role) in [
            ('A', Role::Surface),
            ('B', Role::Fill),
            ('C', Role::SurfaceRaised),
        ] {
            let position = window.tab(value).center();
            window.run(vec![Event::PointerMoved(position)]);
            window.settle();
            let near_corner = window.tab(value).min + vec2(3.0, 4.0);
            assert_eq!(
                window.top_fill_at(near_corner),
                window.color(role),
                "{value}"
            );
        }
    }

    #[test]
    fn given_press_on_tab_when_button_goes_down_then_view_changes_in_this_frame() {
        let mut window = Window::new(one_letter_tabs(3), 'A');
        let position = window.tab('B').center();

        window.press(position);
        assert_eq!((window.selected, window.selection_change_count), ('B', 1));
        let near_corner = window.tab('B').min + vec2(3.0, 4.0);
        assert_eq!(window.top_fill_at(near_corner), window.color(Role::Surface));
        window.release(position);
        window.click(position);
        assert_eq!((window.selected, window.selection_change_count), ('B', 1));
        assert_eq!(window.focused_control(), "none");
    }

    #[test]
    fn given_press_at_the_edge_when_cursor_moves_in_the_same_frame_then_neighbor_stays() {
        let mut window = Window::new(one_letter_tabs(3), 'A');
        let edge = window.tab('B').right();
        let mut events = mouse(pos2(edge - 1.0, 10.0), true);
        events.push(Event::PointerMoved(pos2(edge + 1.0, 10.0)));

        window.run(events);
        assert_eq!(window.selected, 'B');
        window.release(pos2(edge + 1.0, 10.0));
        assert_eq!(window.selected, 'B');
    }

    #[test]
    fn given_disabled_tab_when_used_then_not_selected_and_tooltip_with_the_reason() {
        let mut tabs = one_letter_tabs(3);
        tabs[1] = tabs[1].disabled(REASON).closable();
        let mut window = Window::new(tabs, 'A');
        let tab = window.tab('B');

        window.click(tab.left_center() + vec2(10.0, 0.0));
        window.click(tab.right_center() - vec2(10.0, 0.0));
        assert_eq!(window.selected, 'A');
        assert_eq!(window.close_requests, []);
        window.run(vec![Event::PointerMoved(tab.center())]);
        window.run_after(0.4, vec![]);
        window.settle();
        let tooltip = texts(&window.shapes).pop().unwrap();
        assert_eq!(tooltip.label, REASON);

        window.key(Key::Tab);
        assert_eq!(window.focused_control(), "tab A");
        window.key(Key::ArrowRight);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('C', "tab C".into())
        );
    }

    #[test]
    fn given_icons_when_cursor_rests_then_tooltip_with_the_name() {
        let mut tabs = one_letter_tabs(6);
        tabs[0] = tabs[0].closable();
        let mut window = Window::narrow(tabs, 'A');
        for (target, name) in [
            (window.close_button('A'), "Close"),
            (window.more_icon(), "More"),
        ] {
            window.run(vec![Event::PointerMoved(target.center())]);
            window.run_after(0.4, vec![]);
            window.settle();
            assert_eq!(texts(&window.shapes).pop().unwrap().label, name);
        }
    }

    #[test]
    fn given_strip_when_tab_then_one_stop_at_the_selected_tab() {
        let mut window = Window::new(one_letter_tabs(3), 'B');

        for focus in ["tab B", "button below strip", "tab B"] {
            window.key(Key::Tab);
            assert_eq!(window.focused_control(), focus);
        }
        window.run(vec![key(Key::Tab, true, Modifiers::SHIFT)]);
        assert_eq!(window.focused_control(), "button below strip");
        assert_eq!((window.selected, window.selection_change_count), ('B', 0));
    }

    #[test]
    fn given_focus_when_arrow_keys_then_selection_moves_and_stops_at_the_ends() {
        let mut window = Window::new(one_letter_tabs(3), 'B');
        window.key(Key::Tab);

        for (key, value) in [
            (Key::ArrowRight, 'C'),
            (Key::ArrowRight, 'C'),
            (Key::ArrowLeft, 'B'),
            (Key::ArrowLeft, 'A'),
            (Key::ArrowLeft, 'A'),
        ] {
            window.run(key_down(key));
            assert_eq!(window.selected, value);
            window.run(key_up(key));
            assert_eq!(window.focused_control(), format!("tab {value}"));
        }
        assert_eq!(window.selection_change_count, 3);
    }

    #[test]
    fn given_focus_when_drawn_then_ring_inside_the_edge() {
        let mut window = Window::new(one_letter_tabs(2), 'A');
        assert_eq!(rings(&window.shapes), []);
        window.key(Key::Tab);
        window.key(Key::ArrowRight);

        let ring = |role| Stroke::new(2.0, window.color(role));
        let place = window.tab('B');
        assert_eq!(rings(&window.shapes), [(place, ring(Role::AccentBorder))]);

        let gray = ring(Role::BorderStrong);
        window.is_focused = false;
        window.run(vec![Event::WindowFocused(false)]);
        window.settle();
        assert_eq!(rings(&window.shapes), [(place, gray)]);
        assert_eq!(window.top_fill_at(place.min + vec2(3.0, 1.0)), gray.color);
    }

    #[test]
    fn given_focus_in_the_strip_when_other_tab_pressed_then_focus_follows() {
        let mut window = Window::new(one_letter_tabs(3), 'A');
        window.key(Key::Tab);

        window.click(window.tab('C').center());
        assert_eq!(
            (window.selected, window.focused_control()),
            ('C', "tab C".into())
        );
        window.key(Key::ArrowLeft);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "tab B".into())
        );
        window.selected = 'A';
        window.settle();
        assert_eq!(window.focused_control(), "tab A");
    }

    #[test]
    fn given_focus_outside_when_tab_pressed_then_focus_stays() {
        let mut window = Window::new(one_letter_tabs(3), 'A');
        window.focus_button_below_strip();

        window.click(window.tab('C').center());
        assert_eq!(
            (window.selected, window.focused_control()),
            ('C', "button below strip".into())
        );
    }

    #[test]
    fn given_selected_tab_disabled_when_tab_and_space_then_first_enabled_tab() {
        let mut tabs = one_letter_tabs(3);
        tabs[1] = tabs[1].disabled(REASON);
        let mut window = Window::new(tabs, 'B');

        window.key(Key::Tab);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "tab A".into())
        );
        window.key(Key::Space);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('A', "tab A".into())
        );
    }

    #[test]
    fn given_focus_on_a_tab_when_tab_becomes_disabled_then_focus_stays_in_the_strip() {
        let mut window = Window::new(one_letter_tabs(3), 'B');
        window.key(Key::Tab);

        window.tabs[1] = window.tabs[1].disabled(REASON);
        window.settle();
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "tab A".into())
        );
    }

    #[test]
    fn given_focus_on_close_button_when_its_only_tab_becomes_disabled_then_no_ring() {
        let mut window = Window::new(vec![Tab::new('A', "A").closable()], 'A');
        window.key(Key::Tab);
        window.key(Key::ArrowRight);
        assert_eq!(window.focused_control(), "close A");

        window.tabs[0] = window.tabs[0].disabled(REASON);
        window.run(vec![]);
        assert_eq!(rings(&window.shapes), []);
    }

    #[test]
    fn given_ctrl_tab_when_focus_is_at_each_place_then_next_enabled_tab() {
        let mut tabs = one_letter_tabs(4);
        tabs[2] = tabs[2].disabled(REASON);
        let mut window = Window::new(tabs, 'A');

        for value in ['B', 'D', 'A'] {
            window.ctrl_tab();
            assert_eq!(
                (window.selected, window.focused_control()),
                (value, "none".into())
            );
        }
        window.focus_button_below_strip();
        window.ctrl_tab();
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "button below strip".into())
        );
        window.key(Key::Tab);
        window.ctrl_tab();
        assert_eq!(
            (window.selected, window.focused_control()),
            ('D', "tab D".into())
        );
        let key_release_count = 5;
        assert_eq!(window.ctrl_event_count_after_strip, key_release_count);
    }

    #[test]
    fn given_dialog_when_ctrl_tab_then_tab_below_it_stays() {
        let mut window = Window::new(one_letter_tabs(3), 'A');
        window.has_dialog = true;
        window.settle();

        window.ctrl_tab();
        assert_eq!(window.selected, 'A');
        window.key(Key::Escape);
        assert!(!window.has_dialog);
        window.ctrl_tab();
        assert_eq!(window.selected, 'B');
    }

    #[test]
    fn given_close_button_when_clicked_then_only_this_tab_closes() {
        let tabs = one_letter_tabs(3).into_iter().map(Tab::closable).collect();
        let mut window = Window::new(tabs, 'A');
        let close = window.close_button('B').center();

        window.press(close);
        assert_eq!(
            (window.selected, &window.close_requests[..]),
            ('A', &[][..])
        );
        window.release(BUTTON_BELOW_STRIP.center());
        assert_eq!(window.close_requests, []);

        window.click(close);
        assert_eq!(
            (window.selected, &window.close_requests[..]),
            ('A', &['B'][..])
        );
        assert_eq!(window.labels_from_left(), "AC");
        assert_eq!(window.focused_control(), "none");
    }

    #[test]
    fn given_selected_tab_when_closed_then_tab_at_its_place_or_before_it() {
        let mut tabs: Vec<_> = one_letter_tabs(5).into_iter().map(Tab::closable).collect();
        tabs[3] = tabs[3].disabled(REASON);
        let mut window = Window::new(tabs, 'C');

        for (closed, selected, labels) in [
            ('C', 'E', "ABDE"),
            ('E', 'B', "ABD"),
            ('B', 'A', "AD"),
            ('A', 'D', "D"),
        ] {
            window.click(window.close_button(closed).center());
            assert_eq!(
                (window.selected, window.labels_from_left()),
                (selected, labels.into())
            );
        }
    }

    #[test]
    fn given_last_tab_when_closed_then_strip_is_empty() {
        let mut window = Window::new(vec![Tab::new('A', "A").closable()], 'A');

        window.click(window.close_button('A').center());
        window.ctrl_tab();
        assert_eq!(
            (window.labels_from_left(), window.selection_change_count),
            (String::new(), 0)
        );
        assert_eq!(
            window.top_fill_at(pos2(5.0, 27.5)),
            window.color(Role::Border)
        );
    }

    #[test]
    fn given_close_buttons_when_arrow_keys_and_space_then_keyboard_closes_a_tab() {
        let tabs = one_letter_tabs(3).into_iter().map(Tab::closable).collect();
        let mut window = Window::new(tabs, 'A');
        window.key(Key::Tab);

        window.key(Key::ArrowRight);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('A', "close A".into())
        );
        assert_eq!(rings(&window.shapes)[0].0, window.close_button('A'));
        window.key(Key::ArrowRight);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "tab B".into())
        );
        window.key(Key::ArrowLeft);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "close A".into())
        );

        window.run(key_down(Key::Space));
        assert_eq!(window.close_requests, []);
        window.run(key_up(Key::Space));
        assert_eq!(window.close_requests, ['A']);
        window.settle();
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "tab B".into())
        );
    }

    #[test]
    fn given_focus_on_close_button_when_program_keeps_the_tab_then_focus_stays() {
        let tabs = one_letter_tabs(2).into_iter().map(Tab::closable).collect();
        let mut window = Window::new(tabs, 'A');
        window.keeps_closed_tabs = true;
        window.key(Key::Tab);
        window.key(Key::ArrowRight);
        window.key(Key::Space);

        assert_eq!(
            (&window.close_requests[..], window.focused_control()),
            (&['A'][..], "close A".into())
        );
        window.ctrl_tab();
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "tab B".into())
        );
    }

    #[test]
    fn given_dialog_of_a_close_button_when_it_closes_with_the_tab_then_selected_tab_has_the_focus()
    {
        let tabs = one_letter_tabs(3).into_iter().map(Tab::closable).collect();
        let mut window = Window::new(tabs, 'C');
        window.keeps_closed_tabs = true;
        window.key(Key::Tab);
        window.key(Key::ArrowLeft);
        assert_eq!(window.focused_control(), "close B");
        window.key(Key::Space);
        window.has_dialog = true;
        window.settle();
        assert_eq!(window.focused_control(), "none");

        window.tabs.remove(1);
        window.has_dialog = false;
        window.settle();
        assert_eq!(
            (window.selected, window.focused_control()),
            ('C', "tab C".into())
        );
    }

    #[test]
    fn given_dialog_when_program_selects_a_tab_then_this_tab_gets_the_focus_after_it() {
        let mut window = Window::new(one_letter_tabs(3), 'A');
        window.key(Key::Tab);
        window.has_dialog = true;
        window.settle();

        window.selected = 'B';
        window.settle();
        assert_eq!(window.focused_control(), "none");
        assert!(!window.ctx.has_requested_repaint());
        window.key(Key::Escape);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "tab B".into())
        );
    }

    #[test]
    fn given_dialog_when_program_moves_the_focus_after_the_selection_then_focus_stays_there() {
        let mut window = Window::new(one_letter_tabs(3), 'A');
        window.key(Key::Tab);
        window.has_dialog = true;
        window.settle();

        window.selected = 'C';
        window.settle();
        window.focus_button_below_strip();
        window.key(Key::Escape);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('C', "button below strip".into())
        );
    }

    #[test]
    fn given_banner_when_it_appears_before_the_strip_then_focus_stays() {
        let mut window = Window::new(one_letter_tabs(3), 'B');
        window.key(Key::Tab);

        window.has_banner = true;
        window.settle();
        assert_eq!(
            (window.selected, window.focused_control()),
            ('B', "tab B".into())
        );
        assert!(window.tab('B').top() > 0.0);
    }

    #[test]
    fn given_narrow_strip_when_drawn_then_first_tabs_the_selected_tab_and_more() {
        for (selected, labels) in [('A', "ABCD"), ('D', "ABCD"), ('E', "ABCE"), ('G', "ABCG")] {
            let window = Window::narrow(one_letter_tabs(7), selected);

            assert_eq!(window.labels_from_left(), labels);
            let more = Rect::from_min_size(
                pos2(4.0 * ONE_LETTER_TAB_WIDTH, 0.0),
                vec2(MORE_ICON_WIDTH, STRIP_HEIGHT),
            );
            assert_eq!(window.more_icon(), more);
            assert_eq!(window.tab(selected).width(), ONE_LETTER_TAB_WIDTH);
        }
        let width = 4.0 * ONE_LETTER_TAB_WIDTH;
        let window = Window::with(context(appearance_with("")), one_letter_tabs(4), 'A', width);
        assert_eq!(window.labels_from_left(), "ABCD");
        assert!(!window.has_control(more_icon_id(window.strip_id)));
    }

    #[test]
    fn given_strip_without_space_for_a_tab_when_drawn_then_selected_tab_is_cut() {
        let mut tabs = one_letter_tabs(3);
        tabs[1].label = LABEL_WIDER_THAN_MAX_TAB;
        let window = Window::with(context(appearance_with("")), tabs, 'B', 150.0);

        assert_eq!(
            window.tab('B'),
            Rect::from_min_max(Pos2::ZERO, pos2(122.0, STRIP_HEIGHT))
        );
        assert_eq!(window.more_icon().left(), 122.0);
        assert!(texts(&window.shapes)[0].is_cut);

        let window = Window::with(context(appearance_with("")), one_letter_tabs(3), 'B', 20.0);
        assert_eq!(window.more_icon().width(), 20.0);
    }

    #[test]
    fn given_hidden_tab_was_selected_when_first_tab_pressed_then_it_does_not_move() {
        let mut window = Window::narrow(one_letter_tabs(7), 'G');
        let position = window.tab('B').center();
        let place = window.tab('B');

        window.press(position);
        assert_eq!(
            (window.selected, window.labels_from_left()),
            ('B', "ABCD".into())
        );
        window.release(position);
        assert_eq!(window.tab('B'), place);
        window.click(window.tab('D').center());
        assert_eq!(window.selected, 'D');
    }

    #[test]
    fn given_ctrl_tab_when_next_tab_is_hidden_then_visible_in_this_frame() {
        let mut window = Window::narrow(one_letter_tabs(6), 'D');
        window.key(Key::Tab);

        window.run(vec![key(Key::Tab, true, CTRL)]);
        assert_eq!(
            (window.selected, window.labels_from_left()),
            ('E', "ABCE".into())
        );
        window.settle();
        assert_eq!(window.focused_control(), "tab E");
    }

    #[test]
    fn given_more_icon_when_clicked_then_menu_with_the_hidden_tabs() {
        let mut tabs = one_letter_tabs(7);
        tabs[5] = tabs[5].disabled(REASON);
        let mut window = Window::narrow(tabs, 'A');
        window.use_popups();
        let more = window.more_icon().center();

        window.press(more);
        window.settle();
        assert_eq!(window.menu_labels(), ["E", "F", "G"]);
        let near_corner = window.more_icon().min + vec2(1.0, 1.0);
        assert_eq!(
            window.top_fill_at(near_corner),
            window.color(Role::FillHover)
        );
        window.release(more);
        assert_eq!(window.selected, 'A');

        let (disabled_item, enabled_item) = (1, 2);
        window.click_menu_item(disabled_item);
        assert_eq!(window.selected, 'A');
        window.click_menu_item(enabled_item);
        assert_eq!(
            (window.selected, window.labels_from_left()),
            ('G', "ABCG".into())
        );
        assert!(!window.is_menu_open());
        assert_eq!(window.focused_control(), "none");
        assert_eq!(window.selection_change_count, 1);
    }

    #[test]
    fn given_open_menu_when_more_icon_pressed_then_menu_closes_and_stays_closed() {
        let mut window = Window::narrow(one_letter_tabs(6), 'A');
        let more = window.more_icon().center();

        window.click(more);
        assert!(window.has_menu_in_window());
        window.click(more);
        assert!(!window.has_menu_in_window());
    }

    #[test]
    fn given_open_menu_when_tab_pressed_then_only_the_menu_closes() {
        let mut window = Window::narrow(one_letter_tabs(6), 'A');

        window.click(window.more_icon().center());
        assert!(window.has_menu_in_window());
        window.click(window.tab('C').center());
        assert!(!window.has_menu_in_window());
        assert_eq!(window.selected, 'A');
    }

    #[test]
    fn given_menu_when_opened_and_used_with_keys_then_focus_goes_back_to_more() {
        let mut window = Window::narrow(one_letter_tabs(6), 'D');
        window.use_popups();
        window.key(Key::Tab);
        window.key(Key::ArrowRight);
        assert_eq!(
            (window.selected, window.focused_control()),
            ('D', "more".into())
        );

        window.key(Key::Space);
        assert_eq!(window.menu_labels(), ["E", "F"]);
        window.key_in_menu(Key::Escape);
        assert!(!window.is_menu_open());
        assert_eq!(
            (window.selected, window.focused_control()),
            ('D', "more".into())
        );

        window.key(Key::Space);
        window.key_in_menu(Key::ArrowDown);
        for is_pressed in [true, false] {
            window.run_with_event_in_menu(key(Key::Enter, is_pressed, Modifiers::NONE));
        }
        assert_eq!(
            rings(&window.shapes),
            [],
            "no other control shows the focus"
        );
        window.settle();
        assert_eq!(
            (window.selected, window.labels_from_left()),
            ('F', "ABCF".into())
        );
        assert_eq!(window.focused_control(), "more");
        window.key(Key::ArrowLeft);
        assert_eq!(window.focused_control(), "tab F");
    }

    #[test]
    fn given_focus_on_a_tab_when_other_tab_chosen_in_the_menu_then_focus_follows() {
        let mut window = Window::narrow(one_letter_tabs(6), 'A');
        window.use_popups();
        window.key(Key::Tab);

        window.click(window.more_icon().center());
        window.click_menu_item(1);
        assert_eq!(
            (window.selected, window.labels_from_left()),
            ('F', "ABCF".into())
        );
        assert_eq!(window.focused_control(), "tab F");
    }

    #[test]
    fn given_open_menu_when_ctrl_tab_then_selected_tab_stays() {
        let mut window = Window::narrow(one_letter_tabs(6), 'A');
        window.click(window.more_icon().center());

        window.ctrl_tab();
        assert_eq!(window.selected, 'A');
    }

    #[test]
    fn given_focus_on_more_when_strip_becomes_wide_then_selected_tab_has_the_focus() {
        let mut window = Window::narrow(one_letter_tabs(6), 'D');
        window.key(Key::Tab);
        window.key(Key::ArrowRight);
        assert_eq!(window.focused_control(), "more");

        window.width = WINDOW.x;
        window.settle();
        assert_eq!(
            (window.selected, window.focused_control()),
            ('D', "tab D".into())
        );
    }
}
