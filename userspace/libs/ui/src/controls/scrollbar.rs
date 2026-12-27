//! The scrollbar of `docs/design/components/scrollbar.md`, and the view that
//! scrolls its contents.
//!
//! ```ignore
//! ScrollView::vertical("notes").show(ui, |ui| {
//!     for note in &notes {
//!         ui.label(note);
//!     }
//! });
//! ```
//!
//! A control that moves its contents itself, for example the list of a select,
//! uses [`Scrollbar`] alone.

use std::mem;
use std::ops::Index;

use egui::scroll_area::{ScrollBarVisibility, ScrollSource};
use egui::{
    Align, Context, Event, Id, Key, LayerId, Layout, Modifiers, Pos2, Rangef, Rect, Response,
    ScrollArea, Sense, Ui, UiBuilder, Vec2, vec2,
};
use muffin_theme::{Length, Role};

use crate::focus_ring;
use crate::keys::{self, OwnKeys};
use crate::overlay::OverlayHost;
use crate::scale::GlobalScale;
use crate::states::{self, Element, PointerChange, PointerEvent, State};
use crate::style::{self, Appearance};

// The theme has no tokens for the sizes of the thumb in
// `docs/design/components/scrollbar.md`.
const THUMB_WIDTH_AT_REST: f32 = 4.0;
const MIN_THUMB_LENGTH: f32 = 32.0;

const GAP_AROUND_THUMB: Length = Length::Space2;

const ROWS_PER_WHEEL_STEP: f32 = 3.0;

pub(super) fn set_wheel_step(ctx: &Context) {
    let row_height = style::appearance(ctx).length(Length::SizeRow);
    ctx.options_mut(|options| {
        options.input_options.line_scroll_speed = ROWS_PER_WHEEL_STEP * row_height;
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    const ALL: [Self; 2] = [Self::Horizontal, Self::Vertical];

    const fn index(self) -> usize {
        match self {
            Self::Horizontal => 0,
            Self::Vertical => 1,
        }
    }

    const fn other(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }

    fn range_of(self, rect: Rect) -> Rangef {
        match self {
            Self::Horizontal => rect.x_range(),
            Self::Vertical => rect.y_range(),
        }
    }

    fn rect(self, along: Rangef, across: Rangef) -> Rect {
        match self {
            Self::Horizontal => Rect::from_x_y_ranges(along, across),
            Self::Vertical => Rect::from_x_y_ranges(across, along),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct PerAxis<T> {
    horizontal: T,
    vertical: T,
}

impl<T> PerAxis<T> {
    fn from_fn(mut value_of: impl FnMut(Axis) -> T) -> Self {
        Self {
            horizontal: value_of(Axis::Horizontal),
            vertical: value_of(Axis::Vertical),
        }
    }
}

impl<T> Index<Axis> for PerAxis<T> {
    type Output = T;

    fn index(&self, axis: Axis) -> &T {
        match axis {
            Axis::Horizontal => &self.horizontal,
            Axis::Vertical => &self.vertical,
        }
    }
}

impl From<PerAxis<f32>> for Vec2 {
    fn from(lengths: PerAxis<f32>) -> Self {
        vec2(lengths.horizontal, lengths.vertical)
    }
}

/// A scrollbar for contents that the program moves itself.
///
/// The two lengths and the offset can have any unit, for example points or rows
/// of text, but the three have the same unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scrollbar {
    pub id: Id,
    pub axis: Axis,
    /// The design puts the track at the right edge or at the bottom edge of the
    /// view, with the width `Length::SizeScrollbar`.
    pub track: Rect,
    pub view_length: f32,
    pub content_length: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarOutput {
    pub track: Rect,
    pub thumb: Rect,
    pub state: State,
}

struct ThumbPlace {
    min_start: f32,
    travel_length: f32,
    start: f32,
    length: f32,
}

impl ThumbPlace {
    fn painted_range(&self, scale: GlobalScale) -> Rangef {
        let start = scale.round(self.start);
        Rangef::new(start, start + self.length)
    }

    fn scrolled_fraction_at(&self, start: f32) -> Option<f32> {
        (self.travel_length > 0.0)
            .then(|| ((start - self.min_start) / self.travel_length).clamp(0.0, 1.0))
    }
}

#[derive(Debug, Clone, Copy)]
enum Grip {
    Thumb { distance_from_start: f32 },
    Track,
}

impl Scrollbar {
    /// Shows the scrollbar, and changes `offset` when the user moves the thumb or
    /// presses the track. `offset` is the length of the contents before the
    /// visible part.
    ///
    /// Returns `None` when all contents fit in the view. The scrollbar is then not
    /// visible, and `offset` is zero.
    pub fn show(&self, ui: &Ui, offset: &mut f32) -> Option<ScrollbarOutput> {
        *offset = offset.clamp(0.0, self.max_offset());
        if self.max_offset() == 0.0 {
            return None;
        }
        let is_held = self.move_while_held(ui, offset);
        Some(self.add(ui, *offset, is_held))
    }

    fn max_offset(&self) -> f32 {
        (self.content_length - self.view_length).max(0.0)
    }

    fn move_while_held(&self, ui: &Ui, offset: &mut f32) -> bool {
        let appearance = style::appearance(ui.ctx());
        let max_offset = self.max_offset();
        follow_primary_drag(ui, self.id, |grip, position| {
            let cursor = position[self.axis.index()];
            let thumb = self.thumb_place(&appearance, *offset);
            let painted_thumb = thumb.painted_range(appearance.scale());
            match grip {
                None if cursor < painted_thumb.min => {
                    *offset = (*offset - self.view_length).max(0.0);
                    Grip::Track
                }
                None if cursor >= painted_thumb.max => {
                    *offset = (*offset + self.view_length).min(max_offset);
                    Grip::Track
                }
                None => Grip::Thumb {
                    distance_from_start: cursor - thumb.start,
                },
                Some(Grip::Thumb {
                    distance_from_start,
                }) => {
                    if let Some(fraction) = thumb.scrolled_fraction_at(cursor - distance_from_start)
                    {
                        *offset = fraction * max_offset;
                    }
                    Grip::Thumb {
                        distance_from_start,
                    }
                }
                Some(Grip::Track) => Grip::Track,
            }
        })
    }

    fn thumb_place(&self, appearance: &Appearance, offset: f32) -> ThumbPlace {
        let scale = appearance.scale();
        let track = self
            .axis
            .range_of(self.track)
            .shrink(appearance.length(GAP_AROUND_THUMB));
        let track_length = track.span().max(0.0);
        let min_length = scale.round(MIN_THUMB_LENGTH).min(track_length);
        let length = scale
            .round(track_length * self.view_length / self.content_length)
            .clamp(min_length, track_length);
        let travel_length = track_length - length;
        ThumbPlace {
            min_start: track.min,
            travel_length,
            start: track.min + travel_length * offset / self.max_offset(),
            length,
        }
    }

    fn add(&self, ui: &Ui, offset: f32, is_held: bool) -> ScrollbarOutput {
        self.add_mouse_target(ui);
        self.paint(ui, offset, mouse_state(ui, self.id, is_held))
    }

    fn add_mouse_target(&self, ui: &Ui) {
        // `Sense::click_and_drag` also lets a widget have the focus, but the focus belongs
        // to the view or to the control that the scrollbar moves.
        ui.interact(self.track, self.id, Sense::CLICK | Sense::DRAG);
    }

    fn paint(&self, ui: &Ui, offset: f32, state: State) -> ScrollbarOutput {
        let appearance = style::appearance(ui.ctx());
        let gap = appearance.length(GAP_AROUND_THUMB);
        let across = self.axis.other().range_of(self.track);
        let width = match state {
            State::Default | State::Disabled => appearance.scale().round(THUMB_WIDTH_AT_REST),
            State::Hover | State::Pressed => across.span() - 2.0 * gap,
        };
        let role = match state {
            State::Default | State::Disabled | State::Hover => Role::BorderStrong,
            State::Pressed => Role::AccentBorder,
        };
        let thumb = self.axis.rect(
            self.thumb_place(&appearance, offset)
                .painted_range(appearance.scale()),
            Rangef::new(across.max - gap - width, across.max - gap),
        );
        ui.painter().rect_filled(
            thumb,
            appearance.corner_radius(),
            style::color(ui.ctx(), role),
        );
        ScrollbarOutput {
            track: self.track,
            thumb,
            state,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScrollAxes {
    Horizontal,
    Vertical,
    Both,
}

impl ScrollAxes {
    const fn contains(self, axis: Axis) -> bool {
        matches!(
            (self, axis),
            (Self::Both, _)
                | (Self::Horizontal, Axis::Horizontal)
                | (Self::Vertical, Axis::Vertical)
        )
    }

    const fn paging_axis(self) -> Axis {
        match self {
            Self::Horizontal => Axis::Horizontal,
            Self::Vertical | Self::Both => Axis::Vertical,
        }
    }

    const fn axis_moved_by_wheel(self, wheel_axis: Axis) -> Option<Axis> {
        match (self, wheel_axis) {
            (Self::Both, axis) => Some(axis),
            (Self::Vertical, Axis::Vertical) => Some(Axis::Vertical),
            (Self::Vertical, Axis::Horizontal) => None,
            // Most mice have only a vertical wheel.
            (Self::Horizontal, _) => Some(Axis::Horizontal),
        }
    }
}

/// A view with contents that can be longer than the view.
///
/// The view fills the available space. The contents are in one column. When they
/// are longer than the view, the view has a scrollbar. Without [`Self::part_of`],
/// `Tab` then stops at the view. While the view has the focus, these keys move the
/// contents:
///
/// - `Page Up` and `Page Down` move them by the length of the view.
/// - `Home` and `End` move them to the start and to the end.
/// - An arrow key moves them by one row.
///
/// The view shows the focus ring inside its edge, so the contents need a margin.
/// The views in one `Ui` need different names.
#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the view to the window"]
pub struct ScrollView<'a> {
    name: &'a str,
    axes: ScrollAxes,
    max_size: Vec2,
    shrinks_to_contents: bool,
    focus_owner: Option<Id>,
}

#[derive(Debug, Clone)]
pub struct ScrollViewOutput<R> {
    pub inner: R,
    /// The response of the view with its scrollbars.
    pub response: Response,
    /// The distance from the start of the contents to the start of the view, in
    /// points.
    pub offset: Vec2,
    pub horizontal: Option<ScrollbarOutput>,
    pub vertical: Option<ScrollbarOutput>,
}

impl<'a> ScrollView<'a> {
    pub const fn vertical(name: &'a str) -> Self {
        Self::new(name, ScrollAxes::Vertical)
    }

    pub const fn horizontal(name: &'a str) -> Self {
        Self::new(name, ScrollAxes::Horizontal)
    }

    pub const fn both(name: &'a str) -> Self {
        Self::new(name, ScrollAxes::Both)
    }

    const fn new(name: &'a str, axes: ScrollAxes) -> Self {
        Self {
            name,
            axes,
            max_size: Vec2::INFINITY,
            shrinks_to_contents: false,
            focus_owner: None,
        }
    }

    pub const fn max_width(mut self, points: f32) -> Self {
        self.max_size.x = points;
        self
    }

    pub const fn max_height(mut self, points: f32) -> Self {
        self.max_size.y = points;
        self
    }

    /// Makes the view as short as its contents when they do not fill the available
    /// space. The other side of a view with one scroll direction still fills that
    /// space. This is for a dialog.
    pub const fn shrink_to_contents(mut self) -> Self {
        self.shrinks_to_contents = true;
        self
    }

    /// Makes the view a part of `control`, for example of a list that is one stop
    /// for `Tab`. The view is then not a stop and shows no focus ring. `Page Up`,
    /// `Page Down`, `Home`, and `End` move the contents while `control` has the
    /// focus. The arrow keys belong to `control`.
    pub const fn part_of(mut self, control: Id) -> Self {
        self.focus_owner = Some(control);
        self
    }

    /// egui can call the code of the program two times for one frame, for example
    /// when the scrollbar appears. The user sees only the second result.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> ScrollViewOutput<R> {
        let ctx = ui.ctx().clone();
        set_wheel_step(&ctx);
        let id = ui.make_persistent_id(self.name);
        let previous = ctx
            .data(|data| data.get_temp::<ViewState>(id))
            .unwrap_or_default();
        let AfterInput { offset, held_bars } = self.apply_input(ui, id, &previous);

        let space = self.space_in(ui);
        let previous_bars = previous.visible_bars();
        let contents = Contents::add(ui, self.axes, &space, previous_bars, offset, add_contents);
        let layout = self.lay_out(id, &space, previous_bars, contents.size);
        let state = ViewState::new(contents.next_offset(layout.view), layout.bars);
        ctx.data_mut(|data| data.insert_temp(id, state));
        if contents.is_invisible || state.offset != offset || state.visible_bars() != previous_bars
        {
            ctx.request_discard("the contents of a scroll view moved");
            if !ctx.will_discard() {
                ctx.request_repaint();
            }
        }

        let layer = ui.layer_id();
        ScrollViews::with(&ctx, |views| {
            if ui.is_enabled() {
                views.wheel_targets.push(WheelTarget {
                    id,
                    layer,
                    visible_rect: layout.outer.intersect(ui.clip_rect()),
                    axes: self.axes,
                    state,
                });
            }
            // The view around this one scrolls to the part of the target that this view
            // shows.
            let visible_target = contents
                .scroll_target
                .map(|rect| rect.translate(offset - state.offset))
                .map(|rect| rect.intersect(layout.outer))
                .filter(Rect::is_positive);
            if let Some(rect) = visible_target {
                views.scroll_target = Some(ScrollTarget { layer, rect });
            }
        });

        ui.advance_cursor_after_rect(layout.outer);
        let bars = PerAxis::from_fn(|axis| {
            layout.bars[axis].map(|bar| bar.add(ui, state.offset[axis.index()], held_bars[axis]))
        });
        let has_focus = self.focus_owner.is_none() && keys::has_focus(&ctx, id);
        // The view keeps the focus when its contents become shorter, so that the
        // screen still shows the focus.
        let is_stop = has_focus || self.focus_owner.is_none() && state.is_scrollable();
        let response = if is_stop {
            add_stop(ui, id, layout.outer)
        } else {
            ui.interact(layout.outer, id, Sense::hover())
        };
        if has_focus {
            focus_ring::inside(ui.painter(), layout.outer, Element::NoFill);
        }
        ScrollViewOutput {
            inner: contents.inner,
            response,
            offset: state.offset,
            horizontal: bars.horizontal,
            vertical: bars.vertical,
        }
    }

    fn apply_input(&self, ui: &Ui, id: Id, previous: &ViewState) -> AfterInput {
        let wheel_distance = ScrollViews::with(ui.ctx(), |views| views.take_wheel_distance(id));
        let mut offset = previous.offset;
        if !ui.is_enabled() {
            return AfterInput {
                offset,
                held_bars: PerAxis::default(),
            };
        }
        offset = (offset + wheel_distance).clamp(Vec2::ZERO, previous.max_offset());
        self.apply_keys(ui, id, previous, &mut offset);
        // The user aimed at the scrollbars of the previous pass. If we use the ones of this
        // pass, the contents move only in the next frame.
        let held_bars = PerAxis::from_fn(|axis| {
            previous.bars[axis]
                .is_some_and(|bar| bar.move_while_held(ui, &mut offset[axis.index()]))
        });
        AfterInput { offset, held_bars }
    }

    fn apply_keys(&self, ui: &Ui, id: Id, previous: &ViewState, offset: &mut Vec2) {
        let ctx = ui.ctx();
        if !keys::has_focus(ctx, self.focus_owner.unwrap_or(id)) {
            return;
        }
        let paging_axis = self.axes.paging_axis();
        let page = previous.bars[paging_axis].map_or(0.0, |bar| bar.view_length);
        let row = style::appearance(ctx).length(Length::SizeRow);
        let has_arrow_keys = self.focus_owner.is_none();
        let max_offset = previous.max_offset();
        ui.input(|input| {
            for event in &input.events {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = *event
                else {
                    continue;
                };
                if modifiers != Modifiers::NONE {
                    continue;
                }
                let (axis, distance) = match key {
                    Key::PageUp => (paging_axis, -page),
                    Key::PageDown => (paging_axis, page),
                    Key::Home => (paging_axis, f32::NEG_INFINITY),
                    Key::End => (paging_axis, f32::INFINITY),
                    Key::ArrowUp if has_arrow_keys => (Axis::Vertical, -row),
                    Key::ArrowDown if has_arrow_keys => (Axis::Vertical, row),
                    Key::ArrowLeft if has_arrow_keys => (Axis::Horizontal, -row),
                    Key::ArrowRight if has_arrow_keys => (Axis::Horizontal, row),
                    _ => continue,
                };
                let index = axis.index();
                offset[index] = (offset[index] + distance).clamp(0.0, max_offset[index]);
            }
        });
    }

    fn space_in(&self, ui: &Ui) -> Space {
        let appearance = style::appearance(ui.ctx());
        let scale = appearance.scale();
        let available = ui.available_rect_before_wrap();
        let size = available.size().min(self.max_size).max(Vec2::ZERO);
        Space {
            rect: scale.round_rect(Rect::from_min_size(available.min, size)),
            bar_width: appearance.length(Length::SizeScrollbar),
            scale,
        }
    }

    fn lay_out(
        &self,
        id: Id,
        space: &Space,
        bars_beside_contents: PerAxis<bool>,
        contents_size: Vec2,
    ) -> ViewLayout {
        let visible_bars = space.needed_bars(self.axes, contents_size, bars_beside_contents);
        let mut view = space.view_beside(visible_bars);
        if self.shrinks_to_contents {
            for axis in Axis::ALL
                .into_iter()
                .filter(|axis| self.axes.contains(*axis))
            {
                let index = axis.index();
                view.max[index] = view.max[index].min(view.min[index] + contents_size[index]);
            }
        }
        let outer = Rect::from_min_size(view.min, view.size() + space.size_of_bars(visible_bars));
        let bar_on = |axis: Axis| {
            let across = axis.other();
            Scrollbar {
                id: id.with(("scrollbar", axis.index())),
                axis,
                track: axis.rect(
                    axis.range_of(view),
                    Rangef::new(across.range_of(view).max, across.range_of(outer).max),
                ),
                view_length: view.size()[axis.index()],
                content_length: contents_size[axis.index()],
            }
        };
        ViewLayout {
            view,
            outer,
            bars: PerAxis::from_fn(|axis| visible_bars[axis].then(|| bar_on(axis))),
        }
    }
}

fn add_stop(ui: &Ui, id: Id, rect: Rect) -> Response {
    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    keys::add_stop(ui, &response, OwnKeys::default());
    response
}

struct AfterInput {
    offset: Vec2,
    held_bars: PerAxis<bool>,
}

struct Space {
    rect: Rect,
    bar_width: f32,
    scale: GlobalScale,
}

impl Space {
    fn size_of_bars(&self, visible_bars: PerAxis<bool>) -> Vec2 {
        let width_if = |is_visible| if is_visible { self.bar_width } else { 0.0 };
        PerAxis::from_fn(|axis| width_if(visible_bars[axis.other()])).into()
    }

    fn view_beside(&self, visible_bars: PerAxis<bool>) -> Rect {
        let size = (self.rect.size() - self.size_of_bars(visible_bars)).max(Vec2::ZERO);
        Rect::from_min_size(self.rect.min, size)
    }

    fn needed_bars(
        &self,
        axes: ScrollAxes,
        contents_size: Vec2,
        bars_beside_contents: PerAxis<bool>,
    ) -> PerAxis<bool> {
        let axes_longer_than = |view_size: Vec2| {
            PerAxis::from_fn(|axis| {
                let index = axis.index();
                axes.contains(axis) && !self.scale.fits(contents_size[index], view_size[index])
            })
        };
        let size = self.rect.size();
        // Without this condition, each of two scrollbars can keep the other one, and
        // the contents fit without the two.
        if axes_longer_than(size) == PerAxis::default() {
            return PerAxis::default();
        }
        axes_longer_than(size - self.size_of_bars(bars_beside_contents))
    }
}

struct ViewLayout {
    view: Rect,
    outer: Rect,
    bars: PerAxis<Option<Scrollbar>>,
}

#[derive(Debug, Clone, Copy, Default)]
struct ViewState {
    offset: Vec2,
    bars: PerAxis<Option<Scrollbar>>,
}

impl ViewState {
    fn new(offset: Vec2, bars: PerAxis<Option<Scrollbar>>) -> Self {
        let unlimited = Self { offset, bars };
        Self {
            offset: offset.clamp(Vec2::ZERO, unlimited.max_offset()),
            bars,
        }
    }

    fn max_offset(&self) -> Vec2 {
        PerAxis::from_fn(|axis| self.bars[axis].map_or(0.0, |bar| bar.max_offset())).into()
    }

    fn can_move(&self, axis: Axis, distance: f32) -> bool {
        let index = axis.index();
        if distance < 0.0 {
            self.offset[index] > 0.0
        } else {
            self.offset[index] < self.max_offset()[index]
        }
    }

    fn visible_bars(&self) -> PerAxis<bool> {
        PerAxis::from_fn(|axis| self.bars[axis].is_some())
    }

    fn is_scrollable(&self) -> bool {
        self.visible_bars() != PerAxis::default()
    }
}

struct Contents<R> {
    inner: R,
    painted_min: Pos2,
    size: Vec2,
    offset: Vec2,
    offset_after_egui_requests: Vec2,
    scroll_target: Option<Rect>,
    is_invisible: bool,
}

impl<R> Contents<R> {
    fn add(
        ui: &mut Ui,
        axes: ScrollAxes,
        space: &Space,
        bars_beside_contents: PerAxis<bool>,
        offset: Vec2,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> Self {
        let view = space.view_beside(bars_beside_contents);
        let builder = UiBuilder::new()
            .max_rect(view)
            .layout(Layout::top_down(Align::Min));
        let mut view_ui = ui.new_child(builder);
        // To scroll to a control, egui uses the part of the view that the user sees.
        // If the view around this one hides a part, the control could go to a place
        // outside this view. Thus we use the full view when a key moves the focus,
        // and paint nothing in that pass.
        let is_invisible =
            control_focused_by_key(ui.ctx()).is_some() && !ui.clip_rect().contains_rect(view);
        if is_invisible {
            view_ui.set_clip_rect(view);
            view_ui.set_opacity(0.0);
        }
        view_ui.shrink_clip_rect(area_before_bars(view, bars_beside_contents));
        let output = ScrollArea::new([
            axes.contains(Axis::Horizontal),
            axes.contains(Axis::Vertical),
        ])
        .id_salt("contents")
        .max_width(view.width())
        .max_height(view.height())
        .min_scrolled_width(0.0)
        .min_scrolled_height(0.0)
        .auto_shrink(false)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .scroll_source(ScrollSource::NONE)
        .animated(false)
        .scroll_offset(offset)
        .show(&mut view_ui, |ui| {
            let painted_min = ui.max_rect().min;
            let (inner, scroll_target) = add_and_find_scroll_target(ui, add_contents);
            (painted_min, inner, scroll_target)
        });
        let (painted_min, inner, scroll_target) = output.inner;
        Self {
            inner,
            painted_min,
            size: output.content_size,
            offset,
            offset_after_egui_requests: output.state.clamped_offset(),
            scroll_target,
            is_invisible,
        }
    }

    fn next_offset(&self, view: Rect) -> Vec2 {
        let Some(target) = self.scroll_target else {
            return self.offset_after_egui_requests;
        };
        // egui moved the contents only to a place that is directly in them, and it adds
        // the space between two controls to the distance. In a low view, a part of the
        // target is then hidden. Thus we move the contents by the rest of the distance.
        let egui_distance = self.offset_after_egui_requests - self.offset;
        let distance =
            egui_distance + scroll_distance_to_show(target.translate(-egui_distance), view);
        if distance == Vec2::ZERO {
            return self.offset;
        }
        // The offset can be between two display pixels, but egui puts the contents on full
        // ones.
        view.min - self.painted_min + distance
    }
}

fn area_before_bars(view: Rect, visible_bars: PerAxis<bool>) -> Rect {
    // Contents that do not scroll on an axis can be longer than the view. They
    // must not cover the scrollbar.
    let end = PerAxis::from_fn(|axis| {
        if visible_bars[axis.other()] {
            axis.range_of(view).max
        } else {
            f32::INFINITY
        }
    });
    Rect::from_min_max(
        Rect::EVERYTHING.min,
        Pos2::new(end.horizontal, end.vertical),
    )
}

fn control_focused_by_key(ctx: &Context) -> Option<Id> {
    ctx.memory(|memory| memory.focused())
        .filter(|focus| keys::arrival(ctx, *focus).is_some())
}

/// Moves the contents of each [`ScrollView`] around `ui` until the user sees `place`. If
/// `place` is longer than the view, it fills the view.
///
/// `Ui::scroll_to_rect` of egui moves only the contents of the inner view. When the offset
/// of that view is between two display pixels, for example after a drag of the scrollbar, it
/// can also leave one display pixel of `place` hidden.
pub fn scroll_to(ui: &Ui, place: Rect) {
    ui.scroll_to_rect(place, None);
    ScrollViews::with(ui.ctx(), |views| {
        views.scroll_target = Some(ScrollTarget {
            layer: ui.layer_id(),
            rect: place,
        });
    });
}

fn add_and_find_scroll_target<R>(
    ui: &mut Ui,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> (R, Option<Rect>) {
    let ctx = ui.ctx().clone();
    let layer = ui.layer_id();
    let focused_control = control_focused_by_key(&ctx);
    let focused_rect = || {
        ctx.viewport(|viewport| {
            let widget = viewport.this_pass.widgets.get(focused_control?)?;
            (widget.layer_id == layer).then_some(widget.rect)
        })
    };
    let is_focus_before_contents = focused_rect().is_some();
    let target_before_contents = ScrollViews::with(&ctx, |views| views.scroll_target.take());
    let inner = add_contents(ui);
    let requested_target = ScrollViews::with(&ctx, |views| {
        mem::replace(&mut views.scroll_target, target_before_contents)
    })
    // The contents can add an overlay that has its own views.
    .filter(|target| target.layer == layer)
    .map(|target| target.rect);
    let focused_target = focused_rect()
        .filter(|_| !is_focus_before_contents)
        .map(|control| control.expand(focus_ring::outset(&ctx)));
    (inner, requested_target.or(focused_target))
}

fn scroll_distance_to_show(target: Rect, view: Rect) -> Vec2 {
    PerAxis::from_fn(|axis| {
        let (target, view) = (axis.range_of(target), axis.range_of(view));
        let to_start = target.min - view.min;
        let to_end = target.max - view.max;
        if to_start < 0.0 && to_end < 0.0 {
            to_start.max(to_end)
        } else if to_start > 0.0 && to_end > 0.0 {
            to_start.min(to_end)
        } else {
            0.0
        }
    })
    .into()
}

#[derive(Debug, Clone)]
struct WheelTarget {
    id: Id,
    layer: LayerId,
    visible_rect: Rect,
    axes: ScrollAxes,
    state: ViewState,
}

impl WheelTarget {
    fn is_below_cursor(&self, ctx: &Context) -> bool {
        ctx.rect_contains_pointer(self.layer, self.visible_rect)
    }

    fn wheel_scroll(&self, wheel_axis: Axis, distance: f32) -> Option<WheelScroll> {
        let axis = self.axes.axis_moved_by_wheel(wheel_axis)?;
        self.state.can_move(axis, distance).then_some(WheelScroll {
            view: self.id,
            axis,
            distance,
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct WheelScroll {
    view: Id,
    axis: Axis,
    distance: f32,
}

#[derive(Debug, Clone, Copy)]
struct ScrollTarget {
    layer: LayerId,
    rect: Rect,
}

// Views can be inside other views, so the views of a viewport share the mouse wheel and
// the scroll target.
#[derive(Debug, Clone, Default)]
struct ScrollViews {
    pass: u64,
    wheel_targets: Vec<WheelTarget>,
    wheel_scrolls: Vec<WheelScroll>,
    scroll_target: Option<ScrollTarget>,
}

impl ScrollViews {
    fn with<R>(ctx: &Context, use_views: impl FnOnce(&mut Self) -> R) -> R {
        let id = Id::unique("muffin_ui scroll views").with(ctx.viewport_id());
        let pass = ctx.cumulative_pass_nr();
        // A function that uses the context inside `Context::data_mut` is a deadlock, so we
        // take the views out of the context.
        let mut views = ctx
            .data_mut(|data| data.remove_temp::<Self>(id))
            .unwrap_or_default();
        if views.pass != pass {
            views = views.begin_pass(ctx, pass);
        }
        let result = use_views(&mut views);
        ctx.data_mut(|data| data.insert_temp(id, views));
        result
    }

    fn begin_pass(self, ctx: &Context, pass: u64) -> Self {
        let are_targets_on_screen = self.pass + 1 == pass;
        Self {
            pass,
            wheel_scrolls: if are_targets_on_screen {
                take_wheel(ctx, &self.wheel_targets)
            } else {
                Vec::new()
            },
            ..Self::default()
        }
    }

    fn take_wheel_distance(&mut self, view: Id) -> Vec2 {
        let mut distance = Vec2::ZERO;
        for scroll in self
            .wheel_scrolls
            .extract_if(.., |scroll| scroll.view == view)
        {
            distance[scroll.axis.index()] += scroll.distance;
        }
        distance
    }
}

fn take_wheel(ctx: &Context, targets: &[WheelTarget]) -> Vec<WheelScroll> {
    let wheel = ctx.input(|input| input.smooth_scroll_delta);
    let mut scrolls = Vec::new();
    for wheel_axis in Axis::ALL {
        let distance = -wheel[wheel_axis.index()];
        if distance == 0.0 {
            continue;
        }
        // An inner view is before the view around it, because the program finishes it first.
        // Thus the outer view gets the wheel only when the inner view is at its end.
        let scroll = targets
            .iter()
            .filter(|target| target.is_below_cursor(ctx))
            .find_map(|target| target.wheel_scroll(wheel_axis, distance));
        if let Some(scroll) = scroll {
            scrolls.push(scroll);
            // We take the distance out of the input, so that a scroll area of egui does not
            // also move by it.
            ctx.input_mut(|input| input.smooth_scroll_delta[wheel_axis.index()] = 0.0);
        }
    }
    scrolls
}

#[derive(Clone, Copy)]
struct Drag<T> {
    grip: T,
    cursor: Pos2,
    last_pass: u64,
}

/// Follows a drag of the widget `id` with the primary mouse button, also outside
/// the widget. The function returns `true` while the drag continues. The drag ends at
/// the release, after a pass that does not call this function, when `ui` is
/// disabled, and when a menu or a dialog opens above it.
///
/// `follow` gets the position of the cursor and the grip that it returned before.
/// At the press, that grip is `None`.
pub(super) fn follow_primary_drag<T: Copy + Send + Sync + 'static>(
    ui: &Ui,
    id: Id,
    mut follow: impl FnMut(Option<T>, Pos2) -> T,
) -> bool {
    let ctx = ui.ctx();
    let pass = ctx.cumulative_pass_nr();
    let mut drag = ctx
        .data(|data| data.get_temp::<Drag<T>>(id))
        .filter(|drag| drag.last_pass + 1 == pass)
        .filter(|_| ui.is_enabled() && !OverlayHost::takes_mouse_from(ctx, ui.layer_id()));
    for PointerEvent { change, position } in PointerEvent::moves_and_primary_button_in_pass(ctx) {
        if change == PointerChange::PrimaryPress {
            drag = is_mouse_target_at(ui, id, position).then(|| Drag {
                grip: follow(None, position),
                cursor: position,
                last_pass: pass,
            });
            continue;
        }
        if let Some(drag) = &mut drag
            && drag.cursor != position
        {
            drag.grip = follow(Some(drag.grip), position);
            drag.cursor = position;
        }
        if change == PointerChange::PrimaryRelease {
            drag = None;
        }
    }
    if let Some(drag) = drag {
        let drag = Drag {
            last_pass: pass,
            ..drag
        };
        ctx.data_mut(|data| data.insert_temp(id, drag));
    }
    drag.is_some()
}

pub(super) fn mouse_state(ui: &Ui, id: Id, is_held: bool) -> State {
    if is_held {
        State::Pressed
    } else if is_below_cursor(ui, id) && !ui.input(|input| input.pointer.primary_down()) {
        State::Hover
    } else {
        State::Default
    }
}

fn is_below_cursor(ui: &Ui, id: Id) -> bool {
    ui.input(|input| input.pointer.latest_pos())
        .is_some_and(|position| is_mouse_target_at(ui, id, position))
}

fn is_mouse_target_at(ui: &Ui, id: Id, position: Pos2) -> bool {
    ui.is_enabled()
        && states::mouse_target_at(ui.ctx(), position).is_some_and(|widget| widget.id == id)
}

#[cfg(test)]
pub(super) mod tests {
    use egui::{
        Color32, MouseWheelSource, MouseWheelUnit, PointerButton, RawInput, Shape, TouchPhase, pos2,
    };
    use muffin_settings::{Choice, Scale};
    use muffin_theme::Focus;

    use super::*;
    use crate::overlay::{Overlay, OverlayKind, OverlayPlace};
    use crate::states::Control;
    use crate::states::tests::{button, down, moved, up};
    use crate::style::tests::{appearance_with, context, frame, window_input};

    const VIEW: Rect = Rect::from_min_max(pos2(20.0, 20.0), pos2(220.0, 120.0));
    const OUTSIDE: Pos2 = pos2(400.0, 300.0);
    const ON_CONTENTS: Pos2 = pos2(50.0, 50.0);
    const POINTS_PER_WHEEL_STEP: f32 = 84.0;
    const FOCUS_RING_OUTSET: f32 = 4.0;

    fn run<T>(ctx: &Context, events: Vec<Event>, show: impl FnMut(&mut Ui) -> T) -> T {
        let input = RawInput {
            events,
            ..window_input()
        };
        frame(ctx, input, show)
    }

    pub(in crate::controls) fn fills_without_focus(
        ctx: &Context,
        events: Vec<Event>,
        mut show: impl FnMut(&mut Ui),
    ) -> Vec<(Rect, Color32)> {
        let input = RawInput {
            focused: false,
            events,
            ..window_input()
        };
        let output = ctx.run_ui(input, |ui| show(ui));
        let fills = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) => Some((rect.rect, rect.fill)),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        fills
    }

    fn part_of_window(ui: &mut Ui, rect: Rect) -> Ui {
        ui.new_child(UiBuilder::new().max_rect(rect))
    }

    struct Window {
        ctx: Context,
        view: ScrollView<'static>,
        contents: Vec2,
        is_enabled: bool,
        has_dialog: bool,
    }

    impl Window {
        fn new(view: ScrollView<'static>, contents: Vec2) -> Self {
            let window = Self {
                ctx: context(appearance_with("")),
                view,
                contents,
                is_enabled: true,
                has_dialog: false,
            };
            window.run(vec![]);
            window
        }

        fn run(&self, events: Vec<Event>) -> ScrollViewOutput<()> {
            run(&self.ctx, events, |ui| {
                if self.has_dialog {
                    OverlayHost::show(ui, dialog(), |_| {});
                }
                let mut ui = part_of_window(ui, VIEW);
                if !self.is_enabled {
                    ui.disable();
                }
                self.view.show(&mut ui, |ui| {
                    ui.allocate_space(self.contents);
                })
            })
        }

        fn vertical_offsets_after_each(&self, events: impl IntoIterator<Item = Event>) -> Vec<f32> {
            events
                .into_iter()
                .map(|event| self.run(vec![event]).offset.y)
                .collect()
        }

        fn focus(&self) -> Option<Id> {
            self.ctx.memory(|memory| memory.focused())
        }
    }

    fn dialog() -> Overlay {
        Overlay {
            id: Id::unique("dialog"),
            name: "dialog",
            kind: OverlayKind::Dialog,
            place: OverlayPlace::Below {
                control: VIEW,
                gap: 100.0,
            },
            size: vec2(20.0, 20.0),
        }
    }

    fn long_view() -> Window {
        Window::new(ScrollView::vertical("view"), vec2(50.0, 400.0))
    }

    fn vertical(output: &ScrollViewOutput<()>) -> ScrollbarOutput {
        output.vertical.unwrap()
    }

    fn key(key: Key) -> Event {
        key_with(key, Modifiers::NONE)
    }

    fn key_with(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn wheel_up(steps: f32) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, steps),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }
    }

    fn wheel_down(steps: f32) -> Event {
        wheel_up(-steps)
    }

    #[test]
    fn given_long_contents_when_shown_then_thumb_has_sizes_of_the_design() {
        let window = Window::new(ScrollView::vertical("view"), vec2(50.0, 200.0));

        let bar = vertical(&window.run(vec![]));

        assert_eq!(bar.state, State::Default);
        assert_eq!(
            bar.track,
            Rect::from_min_max(pos2(208.0, 20.0), pos2(220.0, 120.0))
        );
        let track_length_between_gaps = 100.0 - 2.0 * 2.0;
        let visible_fraction = 100.0 / 200.0;
        let thumb_length = track_length_between_gaps * visible_fraction;
        assert_eq!(
            bar.thumb,
            Rect::from_min_size(pos2(214.0, 22.0), vec2(4.0, thumb_length))
        );
    }

    #[test]
    fn given_very_long_contents_when_at_the_end_then_thumb_is_32_pixels_and_at_the_end() {
        let window = Window::new(ScrollView::vertical("view"), vec2(50.0, 9000.0));
        window.run(vec![key(Key::Tab)]);

        let output = window.run(vec![key(Key::End)]);

        assert_eq!(output.offset.y, 8900.0);
        assert_eq!(
            vertical(&output).thumb.y_range(),
            Rangef::new(118.0 - 32.0, 118.0)
        );
    }

    #[test]
    fn given_horizontal_view_when_shown_then_scrollbar_at_the_bottom_edge() {
        let window = Window::new(ScrollView::horizontal("view"), vec2(400.0, 30.0));

        let output = window.run(vec![moved(pos2(100.0, 109.0))]);

        let bar = output.horizontal.unwrap();
        assert_eq!(output.vertical, None);
        assert_eq!(
            bar.track,
            Rect::from_min_max(pos2(20.0, 108.0), pos2(220.0, 120.0))
        );
        assert_eq!(
            bar.thumb,
            Rect::from_min_size(pos2(22.0, 110.0), vec2(98.0, 8.0))
        );
    }

    #[test]
    fn given_each_scale_when_thumb_moves_then_full_display_pixels() {
        for scale in ["1", "1.25", "1.5", "2"] {
            let window = Window {
                ctx: context(appearance_with(&format!("scale: {scale}"))),
                ..Window::new(ScrollView::vertical("view"), vec2(50.0, 333.0))
            };
            window.run(vec![]);
            let factor = window.ctx.pixels_per_point();
            window.run(vec![moved(pos2(50.0, 50.0) * factor)]);
            let first = vertical(&window.run(vec![])).thumb;
            for _ in 0..3 {
                let thumb = vertical(&window.run(vec![wheel_down(1.0)])).thumb;
                let length_change = (thumb.height() - first.height()).abs();
                assert!(length_change < 1e-3, "{scale}: {length_change}");
                for edge in [thumb.left(), thumb.right(), thumb.top(), thumb.bottom()] {
                    let pixels = edge * factor;
                    assert!((pixels - pixels.round()).abs() < 1e-3, "{scale}: {pixels}");
                }
            }
        }
    }

    #[test]
    fn given_cursor_on_the_track_when_shown_then_thumb_is_8_pixels_wide() {
        let window = long_view();

        let on_track_below_thumb = pos2(209.0, 110.0);
        let hover = vertical(&window.run(vec![moved(on_track_below_thumb)]));
        let left = vertical(&window.run(vec![moved(pos2(207.0, 110.0))]));
        window.run(vec![moved(on_track_below_thumb)]);
        let gone = vertical(&window.run(vec![Event::PointerGone]));

        assert_eq!(hover.state, State::Hover);
        assert_eq!(hover.thumb.x_range(), Rangef::new(210.0, 218.0));
        for bar in [left, gone] {
            assert_eq!(bar.state, State::Default);
            assert_eq!(bar.thumb.x_range(), Rangef::new(214.0, 218.0));
        }
    }

    #[test]
    fn given_press_on_the_thumb_when_cursor_moves_then_thumb_follows_to_the_release() {
        let window = long_view();
        window.run(vec![moved(pos2(214.0, 30.0))]);

        let pressed = window.run(vec![down(pos2(214.0, 30.0))]);
        let half = window.run(vec![moved(pos2(214.0, 62.0))]);
        let outside = window.run(vec![moved(OUTSIDE)]);
        let back = window.run(vec![moved(pos2(0.0, 30.0))]);
        let end = window.run(vec![moved(pos2(0.0, 46.0))]);
        let released = window.run(vec![up(pos2(0.0, 46.0))]);
        let after = window.run(vec![moved(pos2(214.0, 100.0))]);

        assert_eq!(vertical(&pressed).state, State::Pressed);
        assert_eq!(
            vertical(&pressed).thumb.x_range(),
            Rangef::new(210.0, 218.0)
        );
        let offsets = [&pressed, &half, &outside, &back, &end, &released, &after]
            .map(|output| output.offset.y);
        let max_offset = 400.0 - 100.0;
        let thumb_travel = 96.0 - 32.0;
        let offset_per_pixel = max_offset / thumb_travel;
        let end_offset = 16.0 * offset_per_pixel;
        assert_eq!(
            offsets,
            [
                0.0,
                32.0 * offset_per_pixel,
                max_offset,
                0.0,
                end_offset,
                end_offset,
                end_offset
            ]
        );
        assert_eq!(vertical(&half).thumb.top(), 22.0 + 32.0);
        assert_eq!(vertical(&outside).state, State::Pressed);
        assert_eq!(vertical(&released).state, State::Default);
        assert_eq!(vertical(&after).state, State::Hover);
    }

    #[test]
    fn given_window_without_focus_when_thumb_pressed_then_gray_thumb() {
        let ctx = context(appearance_with(""));
        let gray = appearance_with("").color(Role::BorderStrong, Focus::Focused);
        let mut thumb = None;
        let mut show = |events| {
            fills_without_focus(&ctx, events, |ui| {
                let mut ui = part_of_window(ui, VIEW);
                let view = ScrollView::vertical("view").show(&mut ui, |ui| {
                    ui.allocate_space(vec2(50.0, 400.0));
                });
                thumb = view.vertical;
            })
        };
        show(vec![]);
        show(vec![moved(pos2(214.0, 30.0))]);

        let fills = show(vec![down(pos2(214.0, 30.0))]);

        let thumb = thumb.unwrap();
        assert_eq!(thumb.state, State::Pressed);
        assert!(fills.contains(&(thumb.thumb, gray)), "{fills:?}");
    }

    #[test]
    fn given_press_on_the_track_when_held_and_moved_then_one_page() {
        let window = long_view();
        let below = pos2(214.0, 110.0);
        let above = pos2(214.0, 24.0);

        let offsets = window.vertical_offsets_after_each([
            moved(below),
            down(below),
            moved(pos2(214.0, 80.0)),
            moved(pos2(214.0, 90.0)),
            up(pos2(214.0, 90.0)),
            down(pos2(214.0, 110.0)),
            up(pos2(214.0, 110.0)),
            moved(above),
            down(above),
            up(above),
        ]);

        let expected = [
            0.0, 100.0, 100.0, 100.0, 100.0, 200.0, 200.0, 200.0, 100.0, 100.0,
        ];
        assert_eq!(offsets, expected);
    }

    #[test]
    fn given_other_button_when_pressed_on_the_scrollbar_then_no_effect() {
        let window = long_view();
        let below = pos2(214.0, 110.0);

        let offsets = window.vertical_offsets_after_each([
            moved(below),
            button(PointerButton::Secondary, below, true),
            button(PointerButton::Secondary, below, false),
        ]);

        assert_eq!(offsets, [0.0; 3]);
    }

    #[test]
    fn given_press_beside_the_scrollbar_when_cursor_moves_to_it_then_no_effect() {
        let window = long_view();
        window.run(vec![moved(OUTSIDE)]);
        window.run(vec![down(OUTSIDE)]);

        let output = window.run(vec![moved(pos2(214.0, 110.0))]);

        assert_eq!(output.offset.y, 0.0);
        assert_eq!(vertical(&output).state, State::Default);
    }

    #[test]
    fn given_press_and_move_in_one_frame_when_run_then_place_of_the_press_counts() {
        let on_thumb = pos2(214.0, 30.0);
        let on_track = pos2(214.0, 110.0);

        let window = long_view();
        window.run(vec![moved(on_thumb)]);
        let left = window.run(vec![down(on_thumb), moved(pos2(100.0, 62.0))]);
        assert_eq!(vertical(&left).state, State::Pressed);
        assert_eq!(left.offset.y, 150.0);

        let window = long_view();
        window.run(vec![moved(OUTSIDE)]);
        let entered = window.run(vec![down(OUTSIDE), moved(on_track)]);
        assert_eq!(vertical(&entered).state, State::Default);
        assert_eq!(entered.offset.y, 0.0);
    }

    #[test]
    fn given_held_thumb_when_view_disabled_or_covered_then_drag_ends() {
        let changes: [fn(&mut Window, bool); 2] = [
            |window, is_on| window.is_enabled = !is_on,
            |window, is_on| window.has_dialog = is_on,
        ];
        for change in changes {
            let mut window = long_view();
            window.vertical_offsets_after_each([moved(pos2(214.0, 30.0)), down(pos2(214.0, 30.0))]);

            change(&mut window, true);
            window.run(vec![]);
            let during = window.run(vec![moved(pos2(214.0, 62.0))]);
            change(&mut window, false);
            window.run(vec![]);
            let after = window.run(vec![moved(pos2(214.0, 78.0))]);

            assert_eq!(during.offset.y, 0.0);
            assert_eq!(after.offset.y, 0.0);
            assert_ne!(vertical(&after).state, State::Pressed);
        }
    }

    #[test]
    fn given_wheel_when_turned_then_84_pixels_for_each_step_in_the_same_frame() {
        let window = long_view();
        window.run(vec![moved(ON_CONTENTS)]);

        let offsets = window.vertical_offsets_after_each([
            wheel_down(1.0),
            wheel_down(2.0),
            wheel_up(1.0),
            wheel_down(9.0),
        ]);
        let on_track = pos2(214.0, 50.0);
        window.run(vec![moved(on_track)]);
        let on_scrollbar = window.vertical_offsets_after_each([wheel_up(1.0)]);
        window.run(vec![moved(OUTSIDE)]);
        let outside = window.vertical_offsets_after_each([wheel_up(1.0)]);

        assert_eq!(offsets, [84.0, 252.0, 168.0, 300.0]);
        assert_eq!(on_scrollbar, [216.0]);
        assert_eq!(outside, [216.0]);
    }

    #[test]
    fn given_touchpad_when_fingers_move_then_contents_move_by_the_same_distance() {
        let window = long_view();
        window.run(vec![moved(ON_CONTENTS)]);
        let fingers = |distance: f32| Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -distance),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Trackpad,
            modifiers: Modifiers::NONE,
        };

        assert_eq!(
            window.vertical_offsets_after_each([fingers(5.0), fingers(-2.0)]),
            [5.0, 3.0]
        );
    }

    #[test]
    fn given_horizontal_view_when_wheel_turned_then_contents_move_horizontally() {
        let window = Window::new(ScrollView::horizontal("view"), vec2(400.0, 30.0));
        window.run(vec![moved(ON_CONTENTS)]);

        let output = window.run(vec![wheel_down(1.0)]);

        assert_eq!(output.offset, vec2(84.0, 0.0));
    }

    #[test]
    fn given_dialog_above_when_wheel_turned_then_contents_stay() {
        let mut window = long_view();
        window.run(vec![moved(ON_CONTENTS)]);
        window.has_dialog = true;
        window.run(vec![]);

        assert_eq!(window.vertical_offsets_after_each([wheel_down(1.0)]), [0.0]);
    }

    #[test]
    fn given_view_with_focus_when_keys_pressed_then_contents_move() {
        let window = long_view();
        let without_focus = window.vertical_offsets_after_each([key(Key::PageDown), key(Key::End)]);
        window.run(vec![key(Key::Tab)]);

        let offsets = window.vertical_offsets_after_each([
            key(Key::PageDown),
            key(Key::PageDown),
            key(Key::PageUp),
            key(Key::End),
            key(Key::PageDown),
            key(Key::Home),
            key(Key::PageUp),
            key(Key::ArrowDown),
            key(Key::ArrowDown),
            key(Key::ArrowUp),
            key_with(Key::End, Modifiers::CTRL),
        ]);

        assert_eq!(without_focus, [0.0; 2]);
        let expected = [
            100.0, 200.0, 100.0, 300.0, 300.0, 0.0, 0.0, 28.0, 56.0, 28.0, 28.0,
        ];
        assert_eq!(offsets, expected);
    }

    #[test]
    fn given_two_directions_when_keys_pressed_then_arrows_move_each_and_end_only_vertically() {
        let window = Window::new(ScrollView::both("view"), vec2(500.0, 400.0));
        window.run(vec![key(Key::Tab)]);

        window.run(vec![key(Key::ArrowRight)]);
        window.run(vec![key(Key::ArrowRight)]);
        window.run(vec![key(Key::ArrowLeft)]);
        window.run(vec![key(Key::ArrowDown)]);
        let arrows = window.run(vec![]).offset;
        let end = window.run(vec![key(Key::End)]).offset;

        assert_eq!(arrows, vec2(28.0, 28.0));
        let height_above_horizontal_bar = 100.0 - 12.0;
        assert_eq!(end, vec2(28.0, 400.0 - height_above_horizontal_bar));
    }

    #[test]
    fn given_part_of_a_list_when_page_keys_pressed_then_only_the_list_is_a_stop() {
        let list = Id::unique("list");
        let ctx = context(appearance_with(""));
        let show = |events| {
            run(&ctx, events, |ui| {
                let mut ui = part_of_window(ui, VIEW);
                let view = ScrollView::vertical("rows").part_of(list);
                let output = view.show(&mut ui, |ui| {
                    ui.allocate_space(vec2(50.0, 400.0));
                });
                let list = ui.interact(VIEW, list, Sense::click());
                keys::add_stop(&ui, &list, OwnKeys::default());
                output.offset.y
            })
        };
        show(vec![]);
        show(vec![]);
        let mut offsets = vec![show(vec![key(Key::Tab)])];
        let first_focus = ctx.memory(|memory| memory.focused());
        offsets.extend([Key::PageDown, Key::ArrowDown, Key::End].map(|name| show(vec![key(name)])));
        show(vec![key(Key::Tab)]);

        assert_eq!(offsets, [0.0, 100.0, 100.0, 300.0]);
        assert_eq!(first_focus, Some(list));
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(list));
    }

    struct ShownRow {
        row: Rangef,
        visible_part: Rangef,
    }

    impl ShownRow {
        #[track_caller]
        fn assert_visible(&self) {
            assert_shows(self.visible_part, self.row);
        }
    }

    #[track_caller]
    fn assert_shows(view: Rangef, target: Rangef) {
        assert!(
            view.min <= target.min && target.max <= view.max,
            "{target:?} is not in {view:?}"
        );
    }

    fn add_list(ui: &mut Ui, list: Id, current_row: u8) -> ShownRow {
        const ROW_COUNT: u8 = 20;
        const ROW_HEIGHT: f32 = 28.0;
        let height = ROW_HEIGHT * f32::from(ROW_COUNT);
        let (_, rect) = ui.allocate_space(vec2(100.0, height));
        let response = ui.interact(rect, list, Sense::click());
        keys::add_stop(ui, &response, OwnKeys::default());
        let top = rect.top() + ROW_HEIGHT * f32::from(current_row);
        let row = Rect::from_x_y_ranges(rect.x_range(), top..=top + ROW_HEIGHT);
        if keys::arrival(ui.ctx(), list).is_some() {
            ui.scroll_to_rect(row, None);
        }
        ShownRow {
            row: row.y_range(),
            visible_part: ui.clip_rect().y_range(),
        }
    }

    #[test]
    fn given_list_longer_than_its_view_when_tab_reaches_it_then_current_row_is_visible() {
        for (current_row, wheel_steps) in [(0, 0.0), (15, 0.0), (15, 4.0), (19, 9.0), (2, 9.0)] {
            let list = Id::unique("list");
            let ctx = context(appearance_with(""));
            let show = |events| {
                run(&ctx, events, |ui| {
                    let mut ui = part_of_window(ui, VIEW);
                    ScrollView::vertical("rows")
                        .part_of(list)
                        .show(&mut ui, |ui| add_list(ui, list, current_row))
                        .inner
                })
            };
            show(vec![]);
            show(vec![moved(ON_CONTENTS)]);
            show(vec![wheel_down(wheel_steps)]);

            show(vec![key(Key::Tab)]).assert_visible();
            show(vec![]).assert_visible();
        }
    }

    #[test]
    fn given_list_in_a_hidden_view_when_tab_reaches_it_then_current_row_is_visible() {
        let steps_that_hide_a_part = 0.7;
        let steps_that_hide_all = 9.0;
        for wheel_steps in [steps_that_hide_a_part, steps_that_hide_all] {
            let list = Id::unique("list");
            let ctx = context(appearance_with(""));
            let show = |events| {
                run(&ctx, events, |ui| {
                    let mut ui = part_of_window(ui, VIEW);
                    let outer = ScrollView::vertical("outer").show(&mut ui, |ui| {
                        let inner = ScrollView::vertical("inner")
                            .max_height(70.0)
                            .part_of(list)
                            .show(ui, |ui| add_list(ui, list, 15));
                        ui.allocate_space(vec2(50.0, 300.0));
                        inner.inner
                    });
                    outer.inner
                })
            };
            show(vec![]);
            show(vec![key(Key::Tab)]);
            show(vec![moved(pos2(50.0, 110.0))]);
            show(vec![wheel_down(wheel_steps)]);

            show(vec![key(Key::Tab)]).assert_visible();
            assert_eq!(ctx.memory(|memory| memory.focused()), Some(list));
        }
    }

    #[test]
    fn given_partly_hidden_view_when_tab_reaches_a_control_then_contents_are_painted() {
        let ctx = context(appearance_with(""));
        let color = Color32::from_rgb(1, 2, 3);
        let show = |events| {
            fills_without_focus(&ctx, events, |ui| {
                let mut ui = part_of_window(ui, VIEW);
                ScrollView::vertical("outer").show(&mut ui, |ui| {
                    ScrollView::vertical("inner")
                        .max_height(150.0)
                        .show(ui, |ui| {
                            let (_, rect) = ui.allocate_space(vec2(50.0, 20.0));
                            ui.painter().rect_filled(rect, 0.0, color);
                        });
                    ui.allocate_space(vec2(50.0, 300.0));
                });
                let button = Rect::from_min_size(pos2(20.0, 200.0), vec2(50.0, 28.0));
                Control::new(Id::unique("button"), button).act_on_release(&ui);
            })
        };
        show(vec![]);
        show(vec![moved(ON_CONTENTS)]);
        show(vec![wheel_down(0.1)]);

        for _ in 0..2 {
            let fills = show(vec![key(Key::Tab)]);
            assert!(fills.iter().any(|(_, fill)| *fill == color), "{fills:?}");
        }
    }

    #[test]
    fn given_offset_between_two_pixels_when_view_scrolls_to_a_row_then_full_row_visible() {
        for &scale in Scale::ALL {
            let mut appearance = appearance_with("");
            appearance.settings.scale = scale;
            let ctx = context(appearance);
            let show = |events, target_index: Option<usize>| {
                run(&ctx, events, |ui| {
                    let mut ui = part_of_window(ui, VIEW.translate(vec2(0.0, 40.0)));
                    let view_of_one_row = ScrollView::vertical("rows").max_height(32.0);
                    view_of_one_row
                        .show(&mut ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let height = style::appearance(ui.ctx()).length(Length::SizeRow);
                            let rows = [(); 10].map(|()| ui.allocate_space(vec2(50.0, height)).1);
                            let target = target_index.map(|index| rows[index]);
                            if let Some(target) = target {
                                scroll_to(ui, target);
                            }
                            (ui.clip_rect(), target)
                        })
                        .inner
                })
            };
            show(vec![moved(pos2(50.0, 70.0) * scale.factor())], None);
            for (full_pixels, target_index) in
                (0..220).flat_map(|pixels| [0, 1, 2, 4, 9].map(|index| (pixels, index)))
            {
                show(vec![], Some(0));
                let points = (full_pixels as f32 + 0.5) / scale.factor();
                show(vec![wheel_down(points / POINTS_PER_WHEEL_STEP)], None);
                let (view, target) = show(vec![], Some(target_index));
                let target = target.unwrap();
                assert!(
                    view.expand(0.05).contains_rect(target),
                    "{scale:?}, {full_pixels}, {target_index}: {target:?} is not in {view:?}"
                );
            }
        }
    }

    #[test]
    fn given_small_movements_of_the_wheel_when_scale_is_not_1_then_their_sum_is_exact() {
        let window = Window {
            ctx: context(appearance_with("scale: 1.5")),
            ..Window::new(ScrollView::vertical("view"), vec2(50.0, 400.0))
        };
        window.run(vec![moved(pos2(75.0, 75.0))]);
        let steps_below_one_pixel = 0.005;
        let offsets =
            window.vertical_offsets_after_each([(); 8].map(|()| wheel_down(steps_below_one_pixel)));
        let sum = 8.0 * steps_below_one_pixel * POINTS_PER_WHEEL_STEP;
        assert!(
            (offsets[7] - sum).abs() < 0.05,
            "{offsets:?} does not end at {sum}"
        );
    }

    #[test]
    fn given_short_contents_when_shown_then_no_scrollbar_and_no_stop() {
        let window = Window::new(ScrollView::both("view"), vec2(200.0, 100.0));

        let output = window.run(vec![key(Key::Tab)]);

        assert_eq!((output.horizontal, output.vertical), (None, None));
        assert_eq!(window.focus(), None);
    }

    #[test]
    fn given_high_contents_when_shown_then_second_scrollbar_only_if_the_first_covers_them() {
        let width_beside_vertical_bar = 200.0 - 12.0;
        let contents = vec2(width_beside_vertical_bar, 101.0);
        let window = Window::new(ScrollView::both("view"), contents);
        let output = window.run(vec![]);
        assert!(output.horizontal.is_none() && output.vertical.is_some());

        let contents = vec2(width_beside_vertical_bar + 1.0, 101.0);
        let window = Window::new(ScrollView::both("view"), contents);
        let output = window.run(vec![]);
        assert!(output.horizontal.is_some() && output.vertical.is_some());
    }

    #[test]
    fn given_two_scrollbars_when_contents_fit_without_them_then_no_scrollbar() {
        let mut window = Window::new(ScrollView::both("view"), vec2(300.0, 300.0));
        window.contents = vec2(200.0, 100.0);

        let output = window.run(vec![]);

        assert_eq!((output.horizontal, output.vertical), (None, None));
    }

    #[test]
    fn given_view_at_the_end_when_contents_become_shorter_then_offset_and_focus_stay_valid() {
        let mut window = long_view();
        window.run(vec![key(Key::Tab)]);
        let view = window.focus();
        window.run(vec![key(Key::End)]);

        window.contents.y = 150.0;
        let shorter = window.run(vec![]);
        window.contents.y = 50.0;
        let short = window.run(vec![]);

        assert_eq!(shorter.offset.y, 50.0);
        assert_eq!((short.offset.y, short.vertical), (0.0, None));
        assert!(view.is_some());
        assert_eq!(window.focus(), view);
    }

    #[test]
    fn given_first_frame_when_contents_are_long_then_scrollbar_and_narrow_contents() {
        let ctx = context(appearance_with(""));

        let (width, output) = run(&ctx, vec![], |ui| {
            let mut ui = part_of_window(ui, VIEW);
            let output = ScrollView::vertical("view").show(&mut ui, |ui| {
                ui.allocate_space(vec2(50.0, 400.0));
                ui.available_width()
            });
            (output.inner, output.vertical)
        });

        assert_eq!(width, 188.0);
        assert!(output.is_some());
    }

    #[test]
    fn given_shrinking_view_when_contents_are_short_then_height_of_the_contents() {
        let view = ScrollView::vertical("view")
            .max_height(80.0)
            .shrink_to_contents();

        let sizes = [30.0, 300.0].map(|height| {
            let window = Window::new(view, vec2(50.0, height));
            window.run(vec![]).response.rect.size()
        });

        assert_eq!(sizes, [vec2(200.0, 30.0), vec2(200.0, 80.0)]);
    }

    const NESTED_VIEW_HEIGHT: f32 = 70.0;
    const NESTED_CONTENTS_HEIGHT: f32 = 180.0 + 8.0 + 20.0 + 8.0 + 12.0;

    struct NestedViews {
        outer_offset: f32,
        inner_offset: f32,
        visible_part: Rangef,
        button: Rangef,
    }

    fn run_nested_views(ctx: &Context, events: Vec<Event>) -> NestedViews {
        run(ctx, events, |ui| {
            let mut ui = part_of_window(ui, VIEW);
            let outer = ScrollView::vertical("outer").show(&mut ui, |ui| {
                let inner = ScrollView::vertical("inner")
                    .max_height(NESTED_VIEW_HEIGHT)
                    .show(ui, |ui| {
                        ui.allocate_space(vec2(50.0, 180.0));
                        let (_, rect) = ui.allocate_space(vec2(50.0, 20.0));
                        Control::new(Id::unique("button"), rect).act_on_release(ui);
                        ui.allocate_space(vec2(50.0, 12.0));
                        (ui.clip_rect().y_range(), rect.y_range())
                    });
                ui.allocate_space(vec2(50.0, 300.0));
                (inner.offset.y, inner.inner)
            });
            let (inner_offset, (visible_part, button)) = outer.inner;
            NestedViews {
                outer_offset: outer.offset.y,
                inner_offset,
                visible_part,
                button,
            }
        })
    }

    #[test]
    fn given_nested_views_when_wheel_turned_then_inner_view_first() {
        let ctx = context(appearance_with(""));
        run_nested_views(&ctx, vec![]);
        run_nested_views(&ctx, vec![moved(pos2(50.0, 30.0))]);

        let wheel_turns = [
            wheel_down(1.0),
            wheel_down(1.0),
            wheel_down(1.0),
            wheel_up(1.0),
        ];
        let offsets = wheel_turns.map(|turn| {
            let views = run_nested_views(&ctx, vec![turn]);
            (views.outer_offset, views.inner_offset)
        });

        let inner_end = NESTED_CONTENTS_HEIGHT - NESTED_VIEW_HEIGHT;
        assert_eq!(
            offsets,
            [
                (0.0, POINTS_PER_WHEEL_STEP),
                (0.0, inner_end),
                (POINTS_PER_WHEEL_STEP, inner_end),
                (0.0, inner_end)
            ]
        );
    }

    #[test]
    fn given_nested_views_when_tab_reaches_a_button_then_the_two_views_scroll_to_it() {
        let ctx = context(appearance_with(""));
        let outer_contents_below_inner_view = pos2(50.0, 110.0);
        let steps_that_hide_the_inner_view = 9.0;
        run_nested_views(&ctx, vec![]);
        run_nested_views(&ctx, vec![key(Key::Tab)]);
        run_nested_views(&ctx, vec![key(Key::Tab)]);
        run_nested_views(&ctx, vec![moved(outer_contents_below_inner_view)]);
        run_nested_views(&ctx, vec![wheel_down(steps_that_hide_the_inner_view)]);

        run_nested_views(&ctx, vec![key(Key::Tab)]);
        let views = run_nested_views(&ctx, vec![]);

        let focus = ctx.memory(|memory| memory.focused());
        assert_eq!(focus, Some(Id::unique("button")));
        assert_shows(views.visible_part, views.button.expand(FOCUS_RING_OUTSET));
    }

    #[test]
    fn given_view_in_a_dialog_when_it_scrolls_to_a_place_then_view_below_the_dialog_stays() {
        let ctx = context(appearance_with(""));
        let show = || {
            run(&ctx, vec![], |ui| {
                let mut ui = part_of_window(ui, VIEW);
                let page = ScrollView::vertical("page").show(&mut ui, |ui| {
                    ui.allocate_space(vec2(50.0, 400.0));
                    let view = OverlayHost::show(ui, dialog(), |ui| {
                        ScrollView::vertical("rows").show(ui, |ui| {
                            let (_, rows) = ui.allocate_space(vec2(5.0, 100.0));
                            scroll_to(ui, rows.with_min_y(rows.bottom() - 10.0));
                        })
                    });
                    view.map(|view| view.offset.y)
                });
                (page.offset.y, page.inner)
            })
        };
        show();
        show();

        assert_eq!(show(), (0.0, Some(80.0)));
    }

    #[test]
    fn given_two_views_in_a_page_when_the_first_scrolls_to_a_place_then_page_shows_it() {
        let ctx = context(appearance_with(""));
        let show = || {
            run(&ctx, vec![], |ui| {
                let mut ui = part_of_window(ui, VIEW);
                let page = ScrollView::vertical("page").show(&mut ui, |ui| {
                    ui.allocate_space(vec2(50.0, 200.0));
                    let [first, _] = ["first", "second"].map(|name| {
                        let (_, place) = ui.allocate_space(vec2(100.0, 40.0));
                        let mut ui = part_of_window(ui, place);
                        ScrollView::vertical(name).show(&mut ui, |ui| {
                            let (_, rows) = ui.allocate_space(vec2(50.0, 100.0));
                            if name == "first" {
                                scroll_to(ui, rows.with_min_y(rows.bottom() - 10.0));
                            }
                        });
                        place
                    });
                    ui.allocate_space(vec2(50.0, 400.0));
                    first
                });
                page.inner
            })
        };
        show();
        show();

        let first_view = show();
        assert_eq!(first_view.bottom(), VIEW.bottom());
    }

    #[test]
    fn given_view_that_is_as_high_as_a_control_with_its_ring_when_tab_pressed_then_ring_visible() {
        for height in [36.0, 40.0, 44.0, 60.0] {
            for key in [key(Key::Tab), key_with(Key::Tab, Modifiers::SHIFT)] {
                let ctx = context(appearance_with(""));
                let names = ["first", "second", "third"];
                let show = |events| {
                    run(&ctx, events, |ui| {
                        let mut ui = part_of_window(ui, VIEW);
                        let view = ScrollView::vertical("view").max_height(height);
                        let output = view.show(&mut ui, |ui| {
                            ui.allocate_space(vec2(50.0, 100.0));
                            let places = names.map(|name| {
                                let (_, rect) = ui.allocate_space(vec2(50.0, 28.0));
                                Control::new(Id::unique(name), rect).act_on_release(ui);
                                rect
                            });
                            ui.allocate_space(vec2(50.0, 100.0));
                            places
                        });
                        let view = Rect::from_min_size(VIEW.min, vec2(VIEW.width(), height));
                        (output.response.id, view.y_range(), output.inner)
                    })
                };
                show(vec![]);
                show(vec![]);
                let mut reached_control_count = 0;
                for _ in 0..4 {
                    let (view_id, view, controls) = show(vec![key.clone()]);
                    let focus = ctx.memory(|memory| memory.focused());
                    let focused_control = names
                        .iter()
                        .zip(controls)
                        .find(|(name, _)| focus == Some(Id::unique(name)));
                    let Some((_, control)) = focused_control else {
                        assert_eq!(focus, Some(view_id));
                        continue;
                    };
                    reached_control_count += 1;
                    assert_shows(view, control.y_range().expand(FOCUS_RING_OUTSET));
                }
                assert_eq!(reached_control_count, names.len());
            }
        }
    }

    #[test]
    fn given_view_between_two_display_pixels_when_tab_pressed_then_view_before_its_contents() {
        let ctx = context(appearance_with("scale: 1.25"));
        let show = |events| {
            run(&ctx, events, |ui| {
                let mut ui = part_of_window(ui, VIEW.translate(vec2(0.3, 0.3)));
                ScrollView::vertical("view")
                    .show(&mut ui, |ui| {
                        let (_, rect) = ui.allocate_space(vec2(50.0, 20.0));
                        Control::new(Id::unique("button"), rect).act_on_release(ui);
                        ui.allocate_space(vec2(50.0, 300.0));
                    })
                    .response
                    .id
            })
        };
        show(vec![]);
        let view = show(vec![]);

        let order = [(); 3].map(|()| {
            show(vec![key(Key::Tab)]);
            ctx.memory(|memory| memory.focused()).unwrap()
        });

        assert_eq!(order, [view, Id::unique("button"), view]);
    }

    #[test]
    fn given_offset_in_rows_when_scrollbar_used_then_rows_move() {
        let ctx = context(appearance_with(""));
        let offset_after_the_program_removed_rows = 90.0;
        let mut offset = offset_after_the_program_removed_rows;
        let mut show = |events| {
            run(&ctx, events, |ui| {
                let scrollbar = Scrollbar {
                    id: Id::unique("rows"),
                    axis: Axis::Vertical,
                    track: Rect::from_min_max(pos2(208.0, 20.0), pos2(220.0, 120.0)),
                    view_length: 10.0,
                    content_length: 50.0,
                };
                let output = scrollbar.show(ui, &mut offset);
                (offset, output.unwrap().thumb.bottom())
            })
        };

        let first = show(vec![]);
        show(vec![moved(pos2(214.0, 30.0))]);
        let page = show(vec![down(pos2(214.0, 30.0))]);

        let max_offset = 50.0 - 10.0;
        assert_eq!(first, (max_offset, 118.0));
        assert_eq!(page.0, max_offset - 10.0);
    }
}
