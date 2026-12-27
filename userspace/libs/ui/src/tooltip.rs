//! The tooltip of a control. It gives the name of the control and its shortcut,
//! or the reason why the control is disabled.
//!
//! The tooltip appears when the cursor rests on the control for the time
//! `time.tooltip-delay`, or immediately when the keyboard gives the focus to
//! the control. It disappears when the cursor leaves the control or when a key
//! goes down.
//!
//! ```ignore
//! let search = Control::new(id, rect).act_on_release(ui);
//! Tooltip::new("Search  Ctrl+F").show(ui, &search.response);
//! ```

use std::sync::Arc;
use std::time::Duration;

use egui::{
    Context, Event, Galley, Id, Modifiers, Painter, Pos2, Rect, Response, Stroke, StrokeKind, Ui,
    Vec2, ViewportId, vec2,
};
use muffin_theme::{Length, Role, TextStyle};

use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace, PerViewport};
use crate::{keys, style, text};

const PROBE_NAME: &str = "tooltip";

/// Writes the text of a tooltip that has more than one part, for example the name of a
/// control and its shortcut.
#[must_use]
pub fn join_parts(parts: &[&str]) -> String {
    parts.join("  ")
}

#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the tooltip to the window"]
pub struct Tooltip<'a> {
    text: &'a str,
    anchor: Anchor,
    has_cursor: bool,
}

#[derive(Debug, Clone, Copy)]
enum Anchor {
    Control,
    MenuTitle(MenuTitleState),
    MenuItem { is_reached_by_key: bool },
}

impl Anchor {
    fn place(self, control: Rect, tooltip_height: f32, gap: f32) -> OverlayPlace {
        match self {
            Self::Control | Self::MenuTitle(_) => OverlayPlace::Below { control, gap },
            Self::MenuItem { .. } => {
                let size = vec2(control.width(), tooltip_height);
                OverlayPlace::Beside {
                    item: Rect::from_center_size(control.center(), size),
                    gap,
                }
            }
        }
    }

    fn is_reached_by_key(self, control: &Response) -> bool {
        let has_arrival = || keys::arrival(&control.ctx, control.id).is_some();
        match self {
            Self::Control => has_arrival(),
            Self::MenuTitle(title) => !title.is_tooltip_hidden_on_arrival && has_arrival(),
            Self::MenuItem { is_reached_by_key } => is_reached_by_key,
        }
    }

    fn is_hovered(self, control: &Response) -> bool {
        let is_hovered_below_menu =
            matches!(self, Self::MenuTitle(title) if title.is_hovered_below_menu);
        let has_pointer = || control.ctx.input(|input| input.pointer.has_pointer());
        is_hovered_below_menu || control.contains_pointer() && has_pointer()
    }
}

impl<'a> Tooltip<'a> {
    /// The tooltip is below the control. It cuts the end of a text that is wider than the
    /// screen. A tooltip that is inside the window cuts a text that is wider than the
    /// window.
    pub const fn new(text: &'a str) -> Self {
        Self {
            text,
            anchor: Anchor::Control,
            has_cursor: false,
        }
    }

    /// Puts the tooltip beside a menu item. A menu item does not have the focus of egui,
    /// so the menu tells if a key made it the current item in this frame.
    pub const fn for_menu_item(mut self, is_reached_by_key: bool) -> Self {
        self.anchor = Anchor::MenuItem { is_reached_by_key };
        self
    }

    /// Sets if the cursor is on the control while an open menu, or a menu that closed
    /// in the last pass, takes the cursor from the controls of the window. The owner
    /// of the menu then finds the control below the cursor itself.
    pub(crate) const fn has_cursor(mut self, has_cursor: bool) -> Self {
        self.has_cursor = has_cursor;
        self
    }

    /// Sets if the tooltip ignores a key that moves the focus to the control in this
    /// frame. The owner of a group uses this for a frame in which it gives the focus
    /// back.
    pub(crate) const fn ignores_arrival(mut self, ignores_arrival: bool) -> Self {
        self.ignores_arrival = ignores_arrival;
        self
    }

    /// Call this function in each frame that has the control. The tooltip appears when it
    /// is time for it, also for a disabled control.
    pub fn show(self, ui: &Ui, control: &Response) {
        let ctx = ui.ctx();
        let is_visible = ctx
            .plugin_or_default::<Tooltips>()
            .lock()
            .viewports
            .get(ctx.viewport_id())
            .is_visible(ctx, control, self.anchor, self.has_cursor);
        if !is_visible {
            return;
        }

        let max_width = OverlayHost::max_tooltip_width(ctx);
        let caption = Caption::with_max_width(ctx, self.text, Length::SizeTooltip, max_width);
        let gap = style::appearance(ctx).length(Length::Space4);
        let overlay = Overlay {
            id: Self::id_for(control.id),
            name: PROBE_NAME,
            kind: OverlayKind::Tooltip,
            place: self.anchor.place(control.rect, caption.size().y, gap),
            size: caption.size(),
        };
        OverlayHost::show(ui, overlay, |ui| {
            caption.paint(ui.painter(), ui.max_rect().min);
        });
    }
}

/// One line of small text on `Role::SurfaceSunken` with an outline, which is the look of a
/// tooltip and of a key cap. A program shows them with [`Tooltip`] and
/// [`crate::controls::key_cap`]. This type is for a tooltip whose control is not in egui.
pub struct Caption {
    text: Arc<Galley>,
    size: Vec2,
}

impl Caption {
    const SIDE_PADDING: Length = Length::Space8;

    /// The caption cuts the end of a text that is wider than the window.
    #[must_use]
    pub fn new(ctx: &Context, text: &str, height: Length) -> Self {
        Self::with_max_width(ctx, text, height, ctx.content_rect().width())
    }

    /// The size includes the outline. Each side is a full number of display pixels.
    #[must_use]
    pub const fn size(&self) -> Vec2 {
        self.size
    }

    fn with_max_width(ctx: &Context, text: &str, height: Length, max_width: f32) -> Self {
        let appearance = style::appearance(ctx);
        let padding = 2.0 * appearance.length(Self::SIDE_PADDING);
        let max_text_width = max_width - padding;
        let text = text::cut_end(ctx, text, TextStyle::Caption, Role::Text, max_text_width);
        // With `GlobalScale::round`, the padding could be smaller than the design.
        let text_width = appearance.scale().round_up(text.size().x);
        Self {
            size: vec2(text_width + padding, appearance.length(height)),
            text,
        }
    }

    pub fn paint(self, painter: &Painter, top_left: Pos2) {
        let ctx = painter.ctx();
        let appearance = style::appearance(ctx);
        painter.rect(
            Rect::from_min_size(top_left, self.size),
            appearance.corner_radius(),
            style::color(ctx, Role::SurfaceSunken),
            Stroke::new(
                appearance.length(Length::LineWidth),
                style::color(ctx, Role::BorderStrong),
            ),
            StrokeKind::Inside,
        );
        let space_above = appearance
            .scale()
            .round((self.size.y - self.text.size().y) / 2.0);
        painter.galley(
            top_left + vec2(appearance.length(Self::SIDE_PADDING), space_above),
            self.text,
            style::color(ctx, Role::Text),
        );
    }
}

#[derive(Default)]
pub(crate) struct Tooltips {
    viewports: PerViewport<ViewportTooltip>,
}

#[derive(Default)]
struct ViewportTooltip {
    hover: Option<Hover>,
    top_control_at_cursor: Option<Id>,
    top_control_at_cursor_in_prev_pass: Option<Id>,
    reached_by_key: Option<ReachedByKey>,
    cursor: Option<Pos2>,
    pressed_modifiers: Modifiers,
    has_key_press_in_pass: bool,
}

struct ReachedByKey {
    control: Id,
    is_menu_item: bool,
    is_still_current: bool,
}

struct Hover {
    control: Id,
    tooltip: HoverTooltip,
    this_pass: HoverInPass,
}

enum HoverInPass {
    NotAddedYet { control_below_it: Option<Id> },
    BelowCursor,
}

#[derive(Clone, Copy, PartialEq)]
enum HoverTooltip {
    Delayed { cursor_still_since_secs: f64 },
    Visible,
    HiddenUntilCursorLeaves,
}

impl ViewportTooltip {
    /// `has_cursor` is the value of [`Tooltip::has_cursor`].
    fn is_visible(
        &mut self,
        ctx: &Context,
        control: &Response,
        anchor: Anchor,
        has_cursor: bool,
    ) -> bool {
        let id = control.id;
        let (is_menu_item, is_reached_by_key) = match anchor {
            Anchor::Control => (false, keys::arrival(ctx, id).is_some()),
            Anchor::MenuItem { is_reached_by_key } => (true, is_reached_by_key),
        };
        let is_menu_item = matches!(anchor, Anchor::MenuItem { .. });
        if anchor.is_reached_by_key(control) {
            self.reached_by_key = Some(ReachedByKey {
                control: control.id,
                is_menu_item,
                is_still_current: true,
            });
        } else if let Some(reached) = &mut self.reached_by_key
            && reached.control == control.id
        {
            // A menu item does not have the focus of egui.
            reached.is_still_current = is_menu_item || keys::has_focus(&control.ctx, control.id);
        }
    }

    fn follow_cursor(&mut self, control: &Response, anchor: Anchor) {
        let ctx = &control.ctx;
        let id = control.id;
        if let Some(cursor) = self.cursor
            && control.interact_rect.contains(cursor)
            && ctx.layer_id_at(cursor) == Some(control.layer_id)
        {
            self.top_control_at_cursor = Some(id);
        }

        let has_pointer = ctx.input(|input| input.pointer.has_pointer());
        if is_hovered_below_menu || control.contains_pointer() && has_pointer {
            self.rest_on(ctx, id);
        } else if let Some(hover) = self.hover.take_if(|hover| hover.control == id) {
            self.reached_by_key.take_if(|reached| reached.control == id);
            self.rest_on_control_below(ctx, &hover);
        }
    }

    fn is_visible_for(&self, control: &Response) -> bool {
        let is_visible_for_cursor = self.hover.as_ref().is_some_and(|hover| {
            hover.control == control.id && hover.tooltip == HoverTooltip::Visible
        });
        let is_reached_by_key = self
            .reached_by_key
            .as_ref()
            .is_some_and(|reached| reached.control == control.id && reached.is_still_current);
        is_visible_for_cursor
            || is_reached_by_key
                && control.interact_rect.is_positive()
                && control.ctx.input(|input| input.focused)
    }

    fn rest_on(&mut self, ctx: &Context, control: Id) {
        let hover = match &mut self.hover {
            Some(hover) if hover.control == control => hover,
            // The control of `hover` can come later in this pass, and then it is above this
            // one. If it does not come, this control gets the hover.
            Some(Hover {
                this_pass: HoverInPass::NotAddedYet { control_below_it },
                ..
            }) => {
                *control_below_it = Some(control);
                return;
            }
            hover => hover.insert(Hover {
                control,
                tooltip: HoverTooltip::Delayed {
                    cursor_still_since_secs: ctx.input(|input| input.time),
                },
                this_pass: HoverInPass::BelowCursor,
            }),
        };
        hover.this_pass = HoverInPass::BelowCursor;
        if let HoverTooltip::Delayed {
            cursor_still_since_secs,
        } = hover.tooltip
        {
            ctx.request_repaint_after(remaining_delay(ctx, cursor_still_since_secs));
        }
    }

    fn rest_on_control_below(&mut self, ctx: &Context, ended_hover: &Hover) {
        if let HoverInPass::NotAddedYet {
            control_below_it: Some(control),
        } = ended_hover.this_pass
        {
            self.rest_on(ctx, control);
        }
    }

    fn note_key_press(&mut self, event: &Event) {
        match event {
            Event::Key { pressed: true, .. } => self.has_key_press_in_pass = true,
            // egui has no key event for a modifier key.
            Event::ModifiersChanged(modifiers) => {
                self.has_key_press_in_pass |= !self.pressed_modifiers.contains(*modifiers);
                self.pressed_modifiers = *modifiers;
            }
            Event::WindowFocused(false) => self.pressed_modifiers = Modifiers::NONE,
            _ => {}
        }
    }

    fn begin_pass(&mut self, ctx: &Context) {
        // The mouse or the program can move the focus, and the program can remove the
        // control.
        self.reached_by_key
            .take_if(|reached| !reached.is_still_current);

        self.has_key_press_in_pass = false;
        let (has_lost_window_focus, cursor, now_secs) = ctx.input(|input| {
            // The other parts of the toolkit remove some keys from `InputState::events`.
            let events = &input.raw.events;
            for event in events {
                self.note_key_press(event);
            }
            (
                events.contains(&Event::WindowFocused(false)),
                input.pointer.hover_pos(),
                input.time,
            )
        });
        let is_cursor_moved = self.cursor != cursor;
        let is_dismissed = self.has_key_press_in_pass || has_lost_window_focus;
        self.reached_by_key.take_if(|reached| {
            reached.is_still_current = false;
            // A move of the cursor in a menu can make a different item the current item.
            is_dismissed || is_cursor_moved && reached.is_menu_item
        });
        self.cursor = cursor;
        if self.has_key_press_in_pass {
            self.hide_until_cursor_leaves();
        }
        if let Some(hover) = &mut self.hover {
            hover.this_pass = HoverInPass::NotAddedYet {
                control_below_it: None,
            };
            if let HoverTooltip::Delayed {
                cursor_still_since_secs,
            } = &mut hover.tooltip
            {
                if is_cursor_moved {
                    *cursor_still_since_secs = now_secs;
                } else if remaining_delay(ctx, *cursor_still_since_secs).is_zero() {
                    // We do this before the program adds its controls, so that the tooltips
                    // of two controls do not show in one frame.
                    hover.phase = Phase::Visible;
                    self.reached_by_key = None;
                }
            }
        }
    }

    fn hide_until_cursor_leaves(&mut self) {
        if let Some(hover) = &mut self.hover {
            hover.tooltip = HoverTooltip::HiddenUntilCursorLeaves;
        }
    }

    fn end_pass(&mut self, ctx: &Context) {
        // The cursor can leave a control that the program removes.
        let is_not_added =
            |hover: &mut Hover| matches!(hover.this_pass, HoverInPass::NotAddedYet { .. });
        if let Some(hover) = self.hover.take_if(is_not_added) {
            self.rest_on_control_below(ctx, &hover);
        }

        // egui finds the control below the cursor in the places of the last pass. If a
        // control appears at a cursor that rests, or moves to it or away from it, `hover`
        // thus follows only in the next frame, and no event causes that frame. The plugin
        // `Mouse` asks for it only if the top enabled widget at the cursor is different, but
        // a disabled control can also have a tooltip. We ask for a frame only after a
        // change, so that the frames end.
        let top_control = self.top_control_at_cursor.take();
        if self.top_control_at_cursor_in_prev_pass != top_control {
            self.top_control_at_cursor_in_prev_pass = top_control;
            ctx.request_repaint();
        }
    }
}

fn remaining_delay(ctx: &Context, cursor_still_since_secs: f64) -> Duration {
    let delay = style::appearance(ctx).times().tooltip_delay;
    let now_secs = ctx.input(|input| input.time);
    let remaining_secs = cursor_still_since_secs + delay.as_secs_f64() - now_secs;
    Duration::from_secs_f64(remaining_secs.max(0.0))
}

impl egui::Plugin for Tooltips {
    fn debug_name(&self) -> &'static str {
        "muffin_ui tooltips"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let viewport = ctx.viewport_id();
        let tooltip = self.viewports.begin_pass(viewport);
        tooltip.begin_pass(ctx);
        if tooltip.has_key_press_in_pass && viewport != ViewportId::ROOT {
            // A menu in a popup has the keyboard. The cursor can rest on a control of the
            // window.
            self.viewports
                .get_or_default(ViewportId::ROOT)
                .hide_until_cursor_leaves();
        }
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
    use std::mem;

    use egui::{FullOutput, Key, RawInput, ScrollArea, Shape, pos2};
    use muffin_theme::Focus;

    use super::*;
    use crate::overlay::popup_tests::key_event;
    use crate::states::Control;
    use crate::style::tests::{appearance_with, context, window_input};

    const CONTROL: Rect = Rect::from_min_max(pos2(40.0, 40.0), pos2(120.0, 68.0));
    const NEIGHBOR: Rect = Rect::from_min_max(pos2(140.0, 40.0), pos2(220.0, 68.0));
    const OUTSIDE: Pos2 = pos2(300.0, 300.0);
    const REASON: &str = "Select a note first.";
    pub(crate) const TOOLTIP_HEIGHT: f32 = 24.0;
    pub(crate) const TOOLTIP_GAP: f32 = 4.0;

    struct Window {
        ctx: Context,
        is_enabled: bool,
        is_menu_item: bool,
        has_window_focus: bool,
    }

    impl Window {
        fn new() -> Self {
            let window = Self {
                ctx: context(appearance_with("")),
                is_enabled: true,
                is_menu_item: false,
                has_window_focus: true,
            };
            window.run(0.0, vec![]);
            window
        }

        fn run(&self, time_ms: f64, events: Vec<Event>) -> Option<Rect> {
            let input = RawInput {
                focused: self.has_window_focus,
                ..input_at(time_ms, events)
            };
            let output = self.ctx.run_ui(input, |ui| {
                for (name, rect) in [("control", CONTROL), ("neighbor", NEIGHBOR)] {
                    let control = Control::new(Id::unique(name), rect)
                        .enabled(self.is_enabled)
                        .act_on_release(ui);
                    let mut tooltip = Tooltip::new(REASON);
                    if self.is_menu_item {
                        tooltip = tooltip.for_menu_item(false);
                    }
                    tooltip.show(ui, &control.response);
                }
            });
            visible_tooltip(output)
        }

        fn open_with_cursor(&self) {
            self.run(1000.0, vec![moved(CONTROL.center())]);
            assert!(self.run(1300.0, vec![]).is_some());
        }
    }

    fn input_at(time_ms: f64, events: Vec<Event>) -> RawInput {
        RawInput {
            time: Some(time_ms / 1000.0),
            events,
            ..window_input()
        }
    }

    fn painted_rects(mut output: FullOutput) -> Vec<Rect> {
        let shapes = mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                Shape::Rect(rect) => Some(rect.rect),
                _ => None,
            })
            .collect()
    }

    fn visible_tooltip(output: FullOutput) -> Option<Rect> {
        let outlines = painted_rects(output);
        assert!(outlines.len() <= 1, "{outlines:?}");
        outlines.first().copied()
    }

    fn context_with_tooltips() -> Context {
        let ctx = context(appearance_with(""));
        // Without this call, the plugin starts at the first control with a tooltip, and it
        // does not see the frame in which that control appears.
        ctx.plugin_or_default::<Tooltips>();
        ctx
    }

    fn tooltip_after_all_requested_frames(
        ctx: &Context,
        mut input: RawInput,
        show: impl Fn(&mut Ui),
    ) -> Option<Rect> {
        for _ in 0..50 {
            let output = ctx.run_ui(input.clone(), |ui| show(ui));
            let delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
            let tooltip = visible_tooltip(output);
            if delay == Duration::MAX {
                return tooltip;
            }
            input.events.clear();
            input.time = input
                .time
                .map(|time_secs| time_secs + delay.as_secs_f64().max(1.0 / 60.0));
        }
        panic!("the frames do not end");
    }

    fn add_with_tooltip(ui: &Ui, name: &str, rect: Rect, is_enabled: bool) {
        let control = Control::new(Id::unique(name), rect)
            .enabled(is_enabled)
            .act_on_release(ui);
        Tooltip::new(REASON).show(ui, &control.response);
    }

    fn tooltips_before_and_after_change(show: impl Fn(&mut Ui, bool)) -> [Option<Rect>; 2] {
        let ctx = context_with_tooltips();
        let before = input_at(1000.0, vec![moved(CONTROL.center())]);
        let after = input_at(10_000.0, vec![]);
        [
            tooltip_after_all_requested_frames(&ctx, before, |ui| show(ui, false)),
            tooltip_after_all_requested_frames(&ctx, after, |ui| show(ui, true)),
        ]
    }

    fn tooltip_corner_below(control: Rect) -> Pos2 {
        control.left_bottom() + vec2(0.0, TOOLTIP_GAP)
    }

    fn is_below_control(tooltip: Option<Rect>) -> bool {
        tooltip.is_some_and(|outline| outline.min == tooltip_corner_below(CONTROL))
    }

    fn moved(position: Pos2) -> Event {
        Event::PointerMoved(position)
    }

    fn press(key: Key) -> Event {
        key_event(key, true)
    }

    #[test]
    fn given_cursor_that_rests_when_delay_ends_then_tooltip_until_the_cursor_leaves() {
        for is_enabled in [true, false] {
            let mut window = Window::new();
            window.is_enabled = is_enabled;
            let center = CONTROL.center();

            assert_eq!(window.run(1000.0, vec![moved(center)]), None);
            assert_eq!(window.run(1200.0, vec![]), None);
            let move_that_restarts_delay = vec![moved(center + vec2(3.0, 0.0))];
            assert_eq!(window.run(1250.0, move_that_restarts_delay), None);
            assert_eq!(window.run(1549.0, vec![]), None);
            assert!(window.run(1550.0, vec![]).is_some());
            assert!(window.run(1560.0, vec![moved(center)]).is_some());
            assert_eq!(window.run(1570.0, vec![moved(OUTSIDE)]), None);
            assert_eq!(window.run(2000.0, vec![]), None);
        }
    }

    #[test]
    fn given_resting_cursor_when_frame_ends_then_next_frame_at_the_end_of_the_delay() {
        let window = Window::new();
        window.run(1000.0, vec![moved(CONTROL.center())]);
        let run = |time_ms| {
            let output = window.ctx.run_ui(input_at(time_ms, vec![]), |ui| {
                add_with_tooltip(ui, "control", CONTROL, true);
            });
            let delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
            output.drop_without_applying_deltas();
            delay
        };

        // egui runs one more frame after each event.
        run(1100.0);
        let delay = run(1200.0);

        assert!(
            delay.abs_diff(Duration::from_millis(100)) < Duration::from_millis(1),
            "{delay:?}"
        );
    }

    #[test]
    fn given_resting_cursor_when_controls_change_then_tooltip_of_the_control_below_it() {
        for is_enabled in [true, false] {
            let add = |ui: &Ui, name, rect| add_with_tooltip(ui, name, rect, is_enabled);

            let appears = tooltips_before_and_after_change(|ui, is_changed| {
                if is_changed {
                    add(ui, "control", CONTROL);
                }
            });
            let moves_away = tooltips_before_and_after_change(|ui, is_changed| {
                add(ui, "control", if is_changed { NEIGHBOR } else { CONTROL });
            });
            let is_replaced = tooltips_before_and_after_change(|ui, is_changed| {
                add(ui, if is_changed { "new" } else { "old" }, CONTROL);
            });

            assert_eq!(appears.map(is_below_control), [false, true]);
            assert!(is_below_control(moves_away[0]));
            assert_eq!([appears[0], moves_away[1]], [None, None]);
            assert_eq!(is_replaced.map(is_below_control), [true, true]);
        }
    }

    #[test]
    fn given_resting_cursor_when_window_size_moves_a_control_then_tooltip_follows() {
        for is_enabled in [true, false] {
            let ctx = context_with_tooltips();
            let tooltip = |time_ms, width: f32, events| {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 400.0))),
                    ..input_at(time_ms, events)
                };
                tooltip_after_all_requested_frames(&ctx, input, |ui| {
                    let right = ui.ctx().content_rect().right();
                    let rect_at_right_edge = CONTROL.translate(vec2(right - CONTROL.right(), 0.0));
                    add_with_tooltip(ui, "control", rect_at_right_edge, is_enabled);
                })
            };
            let width_with_control_below_cursor = CONTROL.right();

            assert_eq!(tooltip(1000.0, 640.0, vec![moved(CONTROL.center())]), None);
            assert!(tooltip(10_000.0, width_with_control_below_cursor, vec![]).is_some());
            assert_eq!(tooltip(20_000.0, 640.0, vec![]), None);
        }
    }

    #[test]
    fn given_open_menu_when_disabled_item_appears_below_resting_cursor_then_its_tooltip() {
        let tooltips = tooltips_before_and_after_change(|ui, is_changed| {
            let menu = Overlay {
                id: Id::unique("menu"),
                name: "menu",
                kind: OverlayKind::Menu,
                place: OverlayPlace::TopLeftAt(CONTROL.min),
                size: CONTROL.size(),
            };
            OverlayHost::show(ui, menu, |ui| {
                if is_changed {
                    add_with_tooltip(ui, "item", CONTROL, false);
                }
            });
            add_with_tooltip(ui, "covered by menu", CONTROL, false);
        });

        assert_eq!(tooltips.map(is_below_control), [false, true]);
    }

    #[test]
    fn given_control_inside_a_control_when_cursor_rests_then_tooltip_of_the_top_one() {
        let ctx = context(appearance_with(""));
        let inner = Rect::from_min_size(CONTROL.min + vec2(50.0, 0.0), vec2(20.0, 28.0));
        let tooltip_corners = |time_ms, has_inner: bool, events| -> Vec<Pos2> {
            let output = ctx.run_ui(input_at(time_ms, events), |ui| {
                add_with_tooltip(ui, "outer", CONTROL, true);
                if has_inner {
                    add_with_tooltip(ui, "inner", inner, true);
                }
            });
            let outlines = painted_rects(output);
            outlines.into_iter().map(|outline| outline.min).collect()
        };
        let below = |rect: Rect| vec![tooltip_corner_below(rect)];
        let on_inner = inner.center();
        let on_outer = CONTROL.left_center() + vec2(10.0, 0.0);
        tooltip_corners(0.0, true, vec![]);

        tooltip_corners(1000.0, true, vec![moved(on_inner)]);
        tooltip_corners(1200.0, true, vec![]);
        assert_eq!(tooltip_corners(1300.0, true, vec![]), below(inner));
        assert_eq!(tooltip_corners(1400.0, true, vec![]), below(inner));

        assert_eq!(tooltip_corners(2000.0, true, vec![moved(on_outer)]), []);
        assert_eq!(tooltip_corners(2299.0, true, vec![]), []);
        assert_eq!(tooltip_corners(2300.0, true, vec![]), below(CONTROL));

        tooltip_corners(3000.0, true, vec![moved(on_inner)]);
        tooltip_corners(3300.0, true, vec![]);
        assert_eq!(tooltip_corners(4000.0, false, vec![]), []);
        assert_eq!(tooltip_corners(4300.0, false, vec![]), below(CONTROL));
    }

    #[test]
    fn given_visible_tooltip_when_key_goes_down_then_hidden_until_the_cursor_comes_back() {
        for event in [press(Key::A), Event::ModifiersChanged(Modifiers::SHIFT)] {
            let window = Window::new();
            window.open_with_cursor();

            assert_eq!(window.run(1400.0, vec![event]), None);
            assert_eq!(window.run(3000.0, vec![]), None);
            window.run(3100.0, vec![moved(OUTSIDE)]);
            window.run(3200.0, vec![moved(CONTROL.center())]);
            assert!(window.run(3500.0, vec![]).is_some());
        }
    }

    #[test]
    fn given_modifier_key_when_it_goes_up_then_tooltip_stays() {
        let window = Window::new();
        window.run(500.0, vec![Event::ModifiersChanged(Modifiers::SHIFT)]);
        window.open_with_cursor();

        let up = vec![Event::ModifiersChanged(Modifiers::NONE)];

        assert!(window.run(1400.0, up).is_some());
    }

    #[test]
    fn given_focus_from_tab_when_frame_runs_then_tooltip_immediately_until_the_next_key() {
        let mut window = Window::new();
        let first = window.run(100.0, vec![press(Key::Tab)]).unwrap();
        assert_eq!(first.min, tooltip_corner_below(CONTROL));
        assert!(window.run(5000.0, vec![]).is_some());

        let second = window.run(5100.0, vec![press(Key::Tab)]).unwrap();
        assert_eq!(second.min, tooltip_corner_below(NEIGHBOR));
        assert_eq!(window.run(5200.0, vec![press(Key::Space)]), None);

        window.run(5300.0, vec![press(Key::Tab)]);
        window.has_window_focus = false;
        assert_eq!(window.run(5400.0, vec![]), None);
    }

    #[test]
    fn given_tooltip_from_tab_when_focus_leaves_then_no_tooltip_also_after_it_returns() {
        let focus = |window: &Window, name: &str| {
            window
                .ctx
                .memory_mut(|memory| memory.request_focus(Id::unique(name)));
        };
        let mut window = Window::new();
        assert!(window.run(100.0, vec![press(Key::Tab)]).is_some());
        focus(&window, "neighbor");
        assert_eq!(window.run(200.0, vec![]), None);
        focus(&window, "control");
        assert_eq!(window.run(300.0, vec![]), None);

        window.run(400.0, vec![press(Key::Tab)]);
        assert!(window.run(500.0, vec![]).is_some());
        window.has_window_focus = false;
        assert_eq!(window.run(600.0, vec![Event::WindowFocused(false)]), None);
        window.has_window_focus = true;
        assert_eq!(window.run(700.0, vec![Event::WindowFocused(true)]), None);
    }

    #[test]
    fn given_menu_item_reached_by_key_when_menu_closes_or_cursor_moves_then_no_tooltip() {
        let ctx = context(appearance_with(""));
        let run = |is_open: bool, is_reached: bool, events| {
            let output = ctx.run_ui(input_at(0.0, events), |ui| {
                if is_open {
                    let item = Control::new(Id::unique("item"), CONTROL).act_on_release(ui);
                    Tooltip::new(REASON)
                        .for_menu_item(is_reached)
                        .show(ui, &item.response);
                }
            });
            visible_tooltip(output).is_some()
        };

        assert!(run(true, true, vec![]));
        assert!(run(true, false, vec![]));
        run(false, false, vec![]);
        run(false, false, vec![]);
        assert!(!run(true, false, vec![]));

        assert!(run(true, true, vec![]));
        assert!(!run(true, false, vec![moved(OUTSIDE)]));
    }

    #[test]
    fn given_tooltip_from_tab_when_cursor_rests_on_a_control_then_never_two_tooltips() {
        let after_focus = (1, NEIGHBOR);
        let before_focus = (2, CONTROL);
        for (tab_count, target) in [after_focus, before_focus] {
            let window = Window::new();
            for _ in 0..tab_count {
                window.run(100.0, vec![press(Key::Tab)]);
            }
            let from_key = window.run(200.0, vec![moved(target.center())]).unwrap();
            assert_eq!(window.run(499.0, vec![]), Some(from_key));

            let from_cursor = window.run(500.0, vec![]).unwrap();

            assert_eq!(from_cursor.min, tooltip_corner_below(target));
        }
    }

    #[test]
    fn given_tooltip_from_tab_when_control_scrolls_out_of_view_then_hidden() {
        let ctx = context(appearance_with(""));
        let is_visible_at_scroll_offset = |offset: f32, events| {
            let output = ctx.run_ui(input_at(0.0, events), |ui| {
                ScrollArea::vertical()
                    .max_height(100.0)
                    .vertical_scroll_offset(offset)
                    .animated(false)
                    .show(ui, |ui| {
                        let (id, rect) = ui.allocate_space(CONTROL.size());
                        let control = Control::new(id, rect).act_on_release(ui);
                        Tooltip::new(REASON).show(ui, &control.response);
                        ui.allocate_space(vec2(80.0, 500.0));
                    });
            });
            painted_rects(output)
                .iter()
                .any(|outline| outline.height() == TOOLTIP_HEIGHT)
        };
        is_visible_at_scroll_offset(0.0, vec![]);

        assert!(is_visible_at_scroll_offset(0.0, vec![press(Key::Tab)]));
        assert!(!is_visible_at_scroll_offset(200.0, vec![]));
        assert!(is_visible_at_scroll_offset(0.0, vec![]));
    }

    #[test]
    fn given_focus_from_the_program_when_frame_runs_then_no_tooltip() {
        let window = Window::new();
        window
            .ctx
            .memory_mut(|memory| memory.request_focus(Id::unique("control")));

        assert_eq!(window.run(100.0, vec![]), None);
    }

    #[test]
    fn given_tooltip_when_shown_then_size_and_place_of_the_design() {
        let mut window = Window::new();
        window.open_with_cursor();
        let below = window.run(1400.0, vec![]).unwrap();
        window.is_menu_item = true;
        let beside = window.run(1500.0, vec![]).unwrap();

        assert_eq!(below.min, pos2(40.0, 72.0));
        assert_eq!(below.height(), TOOLTIP_HEIGHT);
        assert_eq!(beside.left(), CONTROL.right() + TOOLTIP_GAP);
        assert_eq!(beside.center().y, CONTROL.center().y);
        assert_eq!(beside.size(), below.size());
    }

    #[test]
    fn given_caption_when_painted_then_text_has_its_padding_and_colors() {
        let appearance = appearance_with("");
        let color = |role| appearance.color(role, Focus::Focused);
        let expected = [Role::SurfaceSunken, Role::BorderStrong, Role::Text].map(color);
        let ctx = context(appearance);
        let mut size = Vec2::ZERO;

        let mut output = ctx.run_ui(window_input(), |ui| {
            let caption = Caption::new(ui.ctx(), "Super", Length::SizeKeyCap);
            size = caption.size();
            caption.paint(ui.painter(), pos2(10.0, 10.0));
        });
        let shapes = mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();

        let shapes: Vec<Shape> = shapes.into_iter().map(|shape| shape.shape).collect();
        let [Shape::Rect(frame), Shape::Text(text)] = shapes.as_slice() else {
            panic!("{shapes:?}");
        };
        let text_color = text.galley.job.sections[0].format.color;
        assert_eq!([frame.fill, frame.stroke.color, text_color], expected);
        assert_eq!(frame.stroke.width, 1.0);
        assert_eq!(size.y, 20.0);
        assert_eq!(text.pos, pos2(18.0, 12.0));
        let right_padding = size.x - 8.0 - text.galley.size().x;
        assert!((8.0..9.0).contains(&right_padding), "{right_padding}");
    }

    #[test]
    fn given_text_wider_than_the_window_when_shown_then_tooltip_fits() {
        let ctx = context(appearance_with(""));
        let mut caption_size = Vec2::ZERO;

        ctx.run_ui(window_input(), |ui| {
            let text = "Select a note first. ".repeat(20);
            caption_size = Caption::new(ui.ctx(), &text, Length::SizeTooltip).size();
        })
        .drop_without_applying_deltas();

        let window_width = window_input().screen_rect.unwrap().width();
        assert!(caption_size.x <= window_width, "{caption_size:?}");
        assert_eq!(caption_size.y, TOOLTIP_HEIGHT);
    }

    #[test]
    fn given_clock_before_the_last_move_when_delay_computed_then_delay_ends_after_the_move() {
        let ctx = context(appearance_with(""));
        ctx.run_ui(input_at(1000.0, vec![]), |_| {})
            .drop_without_applying_deltas();

        let last_move_secs = 2.0;
        assert_eq!(
            remaining_delay(&ctx, last_move_secs),
            Duration::from_millis(1300)
        );
    }
}
