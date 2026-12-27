use egui::{
    Align, Context, Id, Key, Layout, Modifiers, Rect, Response, Stroke, Ui, UiBuilder, Vec2, vec2,
};
use muffin_notify::NotificationId;
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::scrollbar::{self, ScrollView};
use muffin_ui::controls::toggle::Toggle;
use muffin_ui::style::{self, Appearance};
use muffin_ui::writing::TextKind;
use muffin_ui::{keys, probe, text};

use crate::card::{Card, CardKind, Choice, Clock, paint_raised_surface};
use crate::center::Center;

const EMPTY_LIST_TEXT: &str = "There are no notifications until an application sends one.";
const EMPTY_LIST_TEXT_ROWS: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListChoice {
    Notification(NotificationId, Choice),
    SetQuietMode(bool),
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    QuietModeToggle,
    // This index can be after the last row until the next frame, because rows can close.
    Row(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Requested(Target),
    On(Target),
}

impl Focus {
    const fn target(self) -> Target {
        match self {
            Self::Requested(target) | Self::On(target) => target,
        }
    }

    const fn target_mut(&mut self) -> &mut Target {
        match self {
            Self::Requested(target) | Self::On(target) => target,
        }
    }
}

#[derive(Debug)]
pub struct List {
    // A notification that arrives while the list is open gets the last row, so it does not move the
    // row below the cursor.
    rows: Vec<NotificationId>,
    focus: Focus,
}

struct RowsOutput {
    focused_row: Option<usize>,
    choice: Option<ListChoice>,
}

impl List {
    #[must_use]
    pub fn new(center: &Center) -> Self {
        let newest_first = center.entries().iter().rev();
        Self {
            rows: newest_first.map(|entry| entry.id).collect(),
            focus: Focus::Requested(Target::Row(0)),
        }
    }

    /// Fills the full surface of `ui`.
    pub fn show(&mut self, ui: &mut Ui, center: &Center, clock: Clock) -> Option<ListChoice> {
        self.update_rows(center);
        let appearance = style::appearance(ui.ctx());
        let surface = ui.max_rect();
        let line_width = appearance.length(Length::LineWidth);
        let outline = Stroke::new(line_width, style::color(ui.ctx(), Role::BorderStrong));
        paint_raised_surface(ui, surface, outline);
        probe::widget(ui.ctx(), "list", surface);
        let content = surface.shrink(line_width);
        let (header, rows_rect) =
            content.split_top_bottom_at_y(content.top() + header_height(&appearance));

        let requested = self.requested_target(ui);
        let mut should_be_quiet = center.rules().is_quiet_mode_on;
        let toggle = show_header(ui, header, &mut should_be_quiet);
        if requested == Some(Target::QuietModeToggle) {
            toggle.request_focus();
        }

        if self.rows.is_empty() {
            show_empty_list_text(ui, rows_rect);
        }
        // The focus ring of the first row must cover this line, so we paint the line first.
        paint_line_at_top(ui, rows_rect);
        let rows = self.show_rows(ui, rows_rect, toggle.id, center, clock, requested);

        let focused = rows
            .focused_row
            .map(Target::Row)
            .or_else(|| keys::has_focus(ui.ctx(), toggle.id).then_some(Target::QuietModeToggle));
        self.update_focus(ui.ctx(), requested, focused);
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            return Some(ListChoice::Hide);
        }
        if toggle.changed() {
            return Some(ListChoice::SetQuietMode(should_be_quiet));
        }
        rows.choice
    }

    fn update_rows(&mut self, center: &Center) {
        let focused_id = match self.focus.target() {
            Target::Row(row) => self.rows.get(row).copied(),
            Target::QuietModeToggle => None,
        };
        // Each notification of the last update has a row, and a new one has a higher id than all of
        // them.
        let last_known = self.rows.iter().max().copied();
        self.rows.retain(|id| center.entry(*id).is_some());
        let ids = center.entries().iter().map(|entry| entry.id);
        self.rows.extend(ids.filter(|id| Some(*id) > last_known));
        // The focus stays on its notification. When that one closed, the focus stays at the place
        // of the row, so the next notification gets it.
        if let Some(row) = self.rows.iter().position(|id| Some(*id) == focused_id) {
            *self.focus.target_mut() = Target::Row(row);
        }
    }

    fn requested_target(&self, ui: &Ui) -> Option<Target> {
        let take_key = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let target = match self.focus {
            Focus::Requested(target) => target,
            Focus::On(target) if take_key(Key::ArrowDown) => match target {
                Target::Row(row) => Target::Row(row + 1),
                Target::QuietModeToggle => Target::Row(0),
            },
            Focus::On(target) if take_key(Key::ArrowUp) => match target {
                Target::Row(row) if row > 0 => Target::Row(row - 1),
                Target::Row(_) | Target::QuietModeToggle => Target::QuietModeToggle,
            },
            Focus::On(_) => return None,
        };
        let Target::Row(row) = target else {
            return Some(Target::QuietModeToggle);
        };
        let last_row = self.rows.len().checked_sub(1);
        Some(last_row.map_or(Target::QuietModeToggle, |last_row| {
            Target::Row(row.min(last_row))
        }))
    }

    fn update_focus(&mut self, ctx: &Context, requested: Option<Target>, focused: Option<Target>) {
        if requested.is_some() {
            // `focused` had the focus at the start of this frame. Without a second pass, the frame
            // shows the ring at that place.
            ctx.request_discard("the focus moved in the list of the notifications");
        }
        self.focus = if let Some(target) = requested.or(focused) {
            Focus::On(target)
        } else {
            // The control with the focus closed, or it is disabled.
            ctx.request_repaint();
            Focus::Requested(self.focus.target())
        };
    }

    fn can_get_focus_with_next_key(&self, row: usize) -> bool {
        // `Tab` and `Shift`+`Tab` move the focus from the toggle to these two rows.
        let is_first_or_last = row == 0 || row + 1 == self.rows.len();
        let is_near_focus = match self.focus.target() {
            Target::Row(focused_row) => row.abs_diff(focused_row) <= 1,
            Target::QuietModeToggle => false,
        };
        is_first_or_last || is_near_focus
    }

    fn show_rows(
        &self,
        ui: &mut Ui,
        rect: Rect,
        toggle: Id,
        center: &Center,
        clock: Clock,
        requested: Option<Target>,
    ) -> RowsOutput {
        let mut ui = ui.new_child(UiBuilder::new().id_salt("rows").max_rect(rect));
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        // `Page Up` and `Page Down` move the rows only while the control of the view has the focus.
        // They must work for each control of the list.
        let control = ui.ctx().memory(|memory| memory.focused()).unwrap_or(toggle);
        ScrollView::vertical("notifications")
            .part_of(control)
            .show(&mut ui, |ui| self.add_rows(ui, center, clock, requested))
            .inner
    }

    fn add_rows(
        &self,
        ui: &mut Ui,
        center: &Center,
        clock: Clock,
        requested: Option<Target>,
    ) -> RowsOutput {
        let notification_height =
            style::appearance(ui.ctx()).length(Length::SizeNotificationHeight);
        let mut output = RowsOutput {
            focused_row: None,
            choice: None,
        };
        let entries = self.rows.iter().filter_map(|id| center.entry(*id));
        for (row, entry) in entries.enumerate() {
            let (_, rect) = ui.allocate_space(vec2(ui.available_width(), notification_height));
            // A frame that adds each row of a long list is slow. A key can move the focus only to a
            // row that the frame adds, so we also add the hidden rows that the next key can reach.
            let is_visible = ui.clip_rect().intersects(rect);
            if !is_visible && !self.can_get_focus_with_next_key(row) {
                continue;
            }
            if row > 0 {
                paint_line_at_top(ui, rect);
            }
            let card = Card {
                entry,
                kind: CardKind::ListRow,
                clock,
            };
            let card = card.show(ui, rect);
            if requested == Some(Target::Row(row)) {
                card.body.request_focus();
                scrollbar::scroll_to(ui, rect);
            }
            if card.contains_focus {
                output.focused_row = Some(row);
            }
            if let Some(choice) = card.choice {
                output.choice = Some(ListChoice::Notification(entry.id, choice));
            }
        }
        output
    }
}

#[must_use]
pub fn height_points(appearance: &Appearance, notification_count: usize) -> f32 {
    let row_count = notification_count.max(EMPTY_LIST_TEXT_ROWS);
    let rows_height = row_count as f32 * appearance.length(Length::SizeNotificationHeight);
    header_height(appearance) + rows_height + 2.0 * appearance.length(Length::LineWidth)
}

fn header_height(appearance: &Appearance) -> f32 {
    appearance.length(Length::SizeRow) + 2.0 * appearance.length(Length::Space8)
}

fn show_header(ui: &mut Ui, rect: Rect, is_quiet_mode_on: &mut bool) -> Response {
    let appearance = style::appearance(ui.ctx());
    let padding = vec2(
        appearance.length(Length::Space12),
        appearance.length(Length::Space8),
    );
    let builder = UiBuilder::new()
        .id_salt("header")
        .max_rect(rect.shrink2(padding));
    let toggle = Toggle::new("Quiet mode")
        .full_width()
        .show(&mut ui.new_child(builder), is_quiet_mode_on);
    probe::widget(ui.ctx(), "quiet-mode", toggle.rect);
    toggle
}

fn paint_line_at_top(ui: &Ui, rect: Rect) {
    let ctx = ui.ctx();
    let width = style::appearance(ctx).length(Length::LineWidth);
    let color = style::color(ctx, Role::Border);
    ui.painter().hline(
        rect.x_range(),
        rect.top() + width / 2.0,
        Stroke::new(width, color),
    );
}

fn show_empty_list_text(ui: &mut Ui, rect: Rect) {
    audit::record(ui.ctx(), || Record::Label {
        kind: TextKind::Message,
        text: EMPTY_LIST_TEXT.to_owned(),
    });
    let margin = style::appearance(ui.ctx()).length(Length::Space12);
    let text = text::job(ui.ctx(), EMPTY_LIST_TEXT, TextStyle::Body, Role::TextMuted);
    let builder = UiBuilder::new()
        .id_salt("empty")
        .max_rect(rect.shrink(margin))
        .layout(Layout::top_down(Align::Min));
    let label = ui.new_child(builder).label(text);
    probe::widget(ui.ctx(), "empty", label.rect);
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use egui::{Event, MouseWheelSource, MouseWheelUnit, Pos2, Shape, TouchPhase, pos2};
    use muffin_settings::{Choice as _, Scale};
    use muffin_theme::Base;

    use super::*;
    use crate::center::tests::{CONNECTION, RULES, add, notification};
    use crate::testing::{CLOCK, Surface, appearance, key_event, painted_texts};

    const OUTLINE_WIDTH: f32 = 1.0;
    const HEADER_HEIGHT: f32 = 44.0;
    const ROW_HEIGHT: f32 = 80.0;
    const TITLE_MARGIN: f32 = 12.0;
    const FIRST_ROW_TOP: f32 = OUTLINE_WIDTH + HEADER_HEIGHT;
    const FOCUS_STOPS_PER_ROW: usize = 3;
    const FIRST_ROW_MIDDLE: f32 = FIRST_ROW_TOP + ROW_HEIGHT / 2.0;

    #[derive(Debug, Clone, PartialEq)]
    struct ShownRow {
        title: String,
        top: f32,
    }

    struct OpenList {
        surface: Surface,
        center: Center,
        list: List,
        rows_in_view: usize,
    }

    impl OpenList {
        fn new(titles: &[&str], rows_in_view: usize) -> Self {
            let appearance = appearance(Base::Light, Scale::Percent100);
            Self::with_appearance(appearance, titles, rows_in_view)
        }

        fn with_appearance(appearance: Appearance, titles: &[&str], rows_in_view: usize) -> Self {
            let mut center = Center::new(RULES);
            for title in titles {
                add(&mut center, notification(title));
            }
            let size = vec2(356.0, height_points(&appearance, rows_in_view));
            let mut open = Self {
                surface: Surface::new(appearance, size),
                list: List::new(&center),
                center,
                rows_in_view,
            };
            open.run_frame();
            open
        }

        fn with_notification_count(count: usize, rows_in_view: usize) -> Self {
            let titles = titles_from_newest(count);
            let from_oldest: Vec<&str> = titles.iter().rev().map(String::as_str).collect();
            Self::new(&from_oldest, rows_in_view)
        }

        fn show(
            &mut self,
            run: impl FnOnce(
                &Surface,
                &mut dyn FnMut(&mut Ui) -> Option<ListChoice>,
            ) -> Option<ListChoice>,
        ) -> Option<ListChoice> {
            let Self {
                surface,
                center,
                list,
                ..
            } = self;
            run(surface, &mut |ui| list.show(ui, center, CLOCK))
        }

        fn press_key(&mut self, key: Key) -> Option<ListChoice> {
            self.show(|surface, show| surface.press_key(key, show))
        }

        fn click(&mut self, pos: Pos2) -> Option<ListChoice> {
            self.show(|surface, show| surface.drag(pos, pos, show))
        }

        fn run_frame(&mut self) -> Vec<Shape> {
            let mut shapes = Vec::new();
            self.show(|surface, show| {
                let (choice, painted) = surface.frame(vec![], show);
                shapes = painted;
                choice
            });
            shapes
        }

        fn run_frames_until_focus_moved(&mut self) {
            // The first frame finds that no control has the focus, and the second one moves it.
            self.run_frame();
            self.run_frame();
        }

        fn shown_rows(&mut self) -> Vec<ShownRow> {
            let shapes = self.run_frame();
            let is_title = |text: &str| {
                let mut entries = self.center.entries().iter();
                entries.any(|entry| entry.notification.title == text)
            };
            painted_texts(&shapes)
                .into_iter()
                .filter(|painted| is_title(&painted.text))
                .map(|painted| ShownRow {
                    title: painted.text,
                    top: painted.rect.top() - TITLE_MARGIN,
                })
                .collect()
        }

        fn view(&self) -> Range<f32> {
            FIRST_ROW_TOP..FIRST_ROW_TOP + ROW_HEIGHT * self.rows_in_view as f32
        }

        fn fully_visible_titles(&mut self) -> Vec<String> {
            let view = self.view();
            self.shown_rows()
                .into_iter()
                .filter(|row| row.top >= view.start && row.top + ROW_HEIGHT <= view.end)
                .map(|row| row.title)
                .collect()
        }

        #[track_caller]
        fn assert_visible_row_has_focus(&mut self, title: &str) {
            assert_eq!(self.focused_title(), Some(title));
            let rows = self.shown_rows();
            let row = rows.iter().find(|row| row.title == title).unwrap();
            // The view moves only until the button with the focus is visible, so it can hide an
            // edge of the row.
            let middle = row.top + ROW_HEIGHT / 2.0;
            assert!(self.view().contains(&middle), "{title}: {rows:?}");
        }

        #[track_caller]
        fn assert_toggle_has_focus(&self) {
            assert_eq!(self.list.focus, Focus::On(Target::QuietModeToggle));
        }

        fn press_tab(&mut self, modifiers: Modifiers) {
            for pressed in [true, false] {
                let mut event = key_event(Key::Tab, pressed);
                if let Event::Key {
                    modifiers: held, ..
                } = &mut event
                {
                    *held = modifiers;
                }
                self.show(|surface, show| surface.frame(vec![event], show).0);
            }
        }

        fn turn_wheel_up(&mut self, steps: f32) {
            let wheel = Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, steps),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            };
            for event in [Event::PointerMoved(pos2(100.0, FIRST_ROW_MIDDLE)), wheel] {
                self.show(|surface, show| surface.frame(vec![event], show).0);
            }
        }

        fn turn_wheel_down(&mut self, steps: f32) {
            self.turn_wheel_up(-steps);
        }

        fn focused_title(&self) -> Option<&str> {
            let Focus::On(Target::Row(row)) = self.list.focus else {
                return None;
            };
            let entry = self.center.entry(self.list.rows[row])?;
            Some(&entry.notification.title)
        }

        fn id(&self, title: &str) -> NotificationId {
            let mut entries = self.center.entries().iter();
            let entry = entries.find(|entry| entry.notification.title == title);
            entry.unwrap().id
        }
    }

    fn titles_from_newest(count: usize) -> Vec<String> {
        (0..count).rev().map(|index| index.to_string()).collect()
    }

    fn rows_from_the_top(titles: &[&str]) -> Vec<ShownRow> {
        let row = |(index, title): (usize, &&str)| ShownRow {
            title: (*title).to_owned(),
            top: FIRST_ROW_TOP + ROW_HEIGHT * index as f32,
        };
        titles.iter().enumerate().map(row).collect()
    }

    #[test]
    fn given_open_list_when_notification_arrives_then_at_the_end_until_the_list_opens_again() {
        let mut open = OpenList::new(&["a", "b"], 3);
        assert_eq!(open.shown_rows(), rows_from_the_top(&["b", "a"]));

        add(&mut open.center, notification("c"));
        assert_eq!(open.shown_rows(), rows_from_the_top(&["b", "a", "c"]));

        open.list = List::new(&open.center);
        assert_eq!(open.shown_rows(), rows_from_the_top(&["c", "b", "a"]));
    }

    #[test]
    fn given_arrow_keys_when_pressed_then_focus_moves_between_the_toggle_and_the_rows() {
        let mut open = OpenList::new(&["a", "b"], 2);
        assert_eq!(open.focused_title(), Some("b"));

        for (key, expected) in [
            (Key::ArrowDown, Some("a")),
            (Key::ArrowDown, Some("a")),
            (Key::ArrowUp, Some("b")),
            (Key::ArrowUp, None),
            (Key::ArrowUp, None),
            (Key::ArrowDown, Some("b")),
        ] {
            open.press_key(key);
            assert_eq!(open.focused_title(), expected, "{key:?}");
        }
    }

    #[test]
    fn given_focused_row_when_key_pressed_then_choice_for_that_row() {
        let mut open = OpenList::new(&["a", "b"], 2);
        let [a, b] = ["a", "b"].map(|title| open.id(title));

        let start = |id| Some(ListChoice::Notification(id, Choice::StartAction));
        assert_eq!(open.press_key(Key::Enter), start(b));
        open.press_key(Key::ArrowDown);
        assert_eq!(open.press_key(Key::Enter), start(a));
        let source = ListChoice::Notification(a, Choice::OpenSource);
        assert_eq!(open.press_key(Key::Space), Some(source));
        open.press_key(Key::Tab);
        let choice_at_close_button = open.press_key(Key::Enter);
        assert_eq!(choice_at_close_button, None);
        let close = ListChoice::Notification(a, Choice::Close);
        assert_eq!(open.press_key(Key::Space), Some(close));
        assert_eq!(open.press_key(Key::Escape), Some(ListChoice::Hide));
    }

    #[test]
    fn given_focused_row_when_closed_then_row_at_its_place_gets_the_focus() {
        let mut open = OpenList::new(&["a", "b", "c"], 3);
        open.press_key(Key::ArrowDown);
        assert_eq!(open.focused_title(), Some("b"));

        for (closed, expected) in [("b", Some("a")), ("a", Some("c")), ("c", None)] {
            open.center.close(open.id(closed));
            open.run_frames_until_focus_moved();
            assert_eq!(open.focused_title(), expected, "{closed}");
        }
        open.assert_toggle_has_focus();
    }

    #[test]
    fn given_requested_focus_when_row_above_closes_then_same_notification_gets_it() {
        let mut open = OpenList::new(&["a", "b", "c", "d"], 4);
        open.press_key(Key::ArrowDown);
        open.center.close(open.id("c"));
        open.run_frame();
        assert_eq!(open.list.focus, Focus::Requested(Target::Row(1)));

        open.center.close(open.id("d"));
        open.run_frame();

        assert_eq!(open.focused_title(), Some("b"));
    }

    #[test]
    fn given_row_that_is_not_visible_when_focused_then_it_scrolls_into_view() {
        let mut open = OpenList::new(&["a", "b", "c"], 1);
        assert_eq!(open.fully_visible_titles(), ["c"]);

        open.press_key(Key::ArrowDown);
        open.press_key(Key::ArrowDown);

        assert_eq!(open.fully_visible_titles(), ["a"]);
    }

    #[test]
    fn given_many_rows_when_shown_then_only_rows_in_the_view_and_near_the_focus() {
        let titles = titles_from_newest(102);
        let mut open = OpenList::with_notification_count(102, 4);
        let (row_below_view, last_row, rows_beside_focus) = (1, 1, 2);
        let max_count = 4 + row_below_view + last_row;
        let rows = open.shown_rows();
        assert!(rows.len() <= max_count, "{rows:?}");
        assert_eq!(open.fully_visible_titles(), titles[..4]);

        for _ in 0..50 {
            open.press_key(Key::ArrowDown);
        }
        assert_eq!(open.focused_title(), Some(titles[50].as_str()));
        assert_eq!(open.fully_visible_titles(), titles[47..51]);
        let first_row = 1;
        let max_count = 4 + first_row + last_row + rows_beside_focus;
        let rows = open.shown_rows();
        assert!(rows.len() <= max_count, "{rows:?}");

        open.turn_wheel_down(20.0);
        assert_eq!(open.fully_visible_titles(), titles[68..72]);
        assert_eq!(open.focused_title(), Some(titles[50].as_str()));
        open.press_key(Key::ArrowUp);
        assert_eq!(open.fully_visible_titles(), titles[49..53]);
        assert_eq!(open.focused_title(), Some(titles[49].as_str()));
    }

    #[test]
    fn given_many_rows_when_tab_pressed_then_each_row_in_its_order() {
        let count = 12;
        let titles = titles_from_newest(count);
        let mut open = OpenList::with_notification_count(count, 2);
        let stops: Vec<Target> = (0..count)
            .flat_map(|row| [Target::Row(row); FOCUS_STOPS_PER_ROW])
            .chain([Target::QuietModeToggle])
            .collect();
        let assert_focus = |open: &mut OpenList, step: usize| match stops[step % stops.len()] {
            Target::Row(row) => open.assert_visible_row_has_focus(&titles[row]),
            Target::QuietModeToggle => open.assert_toggle_has_focus(),
        };

        for step in 1..=2 * stops.len() {
            open.press_tab(Modifiers::NONE);
            assert_focus(&mut open, step);
        }
        for step in (0..2 * stops.len()).rev() {
            open.press_tab(Modifiers::SHIFT);
            assert_focus(&mut open, step);
        }
    }

    #[test]
    fn given_rows_moved_with_the_wheel_when_tab_pressed_then_next_place_after_the_focus() {
        let mut open = OpenList::with_notification_count(12, 2);
        open.turn_wheel_down(100.0);
        assert_eq!(open.fully_visible_titles(), ["1", "0"]);
        open.press_tab(Modifiers::NONE);
        open.assert_visible_row_has_focus("11");

        for _ in 0..FOCUS_STOPS_PER_ROW {
            open.press_tab(Modifiers::NONE);
        }
        open.assert_visible_row_has_focus("10");
        open.press_tab(Modifiers::NONE);
        open.turn_wheel_down(100.0);
        open.press_tab(Modifiers::NONE);
        open.assert_visible_row_has_focus("9");
        open.turn_wheel_down(100.0);
        open.press_tab(Modifiers::SHIFT);
        open.assert_visible_row_has_focus("10");

        for _ in 0..3 {
            open.press_key(Key::ArrowUp);
        }
        open.assert_toggle_has_focus();
        open.press_tab(Modifiers::SHIFT);
        open.assert_visible_row_has_focus("0");
        open.press_tab(Modifiers::NONE);
        open.assert_toggle_has_focus();
        open.press_tab(Modifiers::NONE);
        open.assert_visible_row_has_focus("11");
    }

    #[test]
    fn given_page_keys_when_pressed_then_rows_move_and_focus_stays() {
        let titles = titles_from_newest(12);
        let mut open = OpenList::with_notification_count(12, 4);
        let rows = open.shown_rows();
        open.press_key(Key::PageDown);
        assert!(!open.fully_visible_titles().contains(&titles[0]));
        assert_eq!(open.focused_title(), Some(titles[0].as_str()));
        open.press_key(Key::PageUp);
        assert_eq!(open.shown_rows(), rows);
    }

    #[test]
    fn given_dragged_scrollbar_when_arrow_key_pressed_then_full_row_visible() {
        let titles = titles_from_newest(20);
        let from_oldest: Vec<&str> = titles.iter().rev().map(String::as_str).collect();
        for &scale in Scale::ALL {
            let appearance = appearance(Base::Light, scale);
            let size = vec2(356.0, height_points(&appearance, 3));
            let outline = appearance.length(Length::LineWidth);
            let view = outline + header_height(&appearance)..size.y - outline;
            // Many of these distances put the rows between two display pixels.
            for drag_distance in (1..50).map(|half_points| half_points as f32 / 2.0) {
                for key in [Key::ArrowDown, Key::ArrowUp] {
                    let mut open = OpenList::with_appearance(appearance.clone(), &from_oldest, 3);
                    for _ in 0..6 {
                        open.press_key(Key::ArrowDown);
                    }
                    let thumb = pos2(size.x - outline - 4.0, 107.0);
                    let release = thumb + vec2(0.0, drag_distance);
                    let rows_before = open.shown_rows();
                    open.show(|surface, show| surface.drag(thumb, release, show));
                    assert_ne!(open.shown_rows(), rows_before, "the drag moves the rows");

                    open.press_key(key);
                    let title = open.focused_title().unwrap().to_owned();
                    let rows = open.shown_rows();
                    let row = rows.iter().find(|row| row.title == title).unwrap();
                    let hidden_points = (view.start - row.top).max(row.top + ROW_HEIGHT - view.end);
                    assert!(
                        hidden_points * scale.factor() < 0.3,
                        "{scale:?}, {drag_distance}, {key:?}: the view hides {hidden_points} of {title}"
                    );
                }
            }
        }
    }

    #[test]
    fn given_moved_rows_when_notifications_come_and_go_then_place_and_focus_stay() {
        let titles = titles_from_newest(20);
        let mut open = OpenList::with_notification_count(20, 4);
        for _ in 0..10 {
            open.press_key(Key::ArrowDown);
        }
        open.turn_wheel_up(20.0);
        assert_eq!(open.fully_visible_titles(), titles[..4]);
        add(&mut open.center, notification("new"));
        open.run_frame();
        assert_eq!(open.fully_visible_titles(), titles[..4]);
        assert_eq!(open.focused_title(), Some(titles[10].as_str()));

        for title in &titles[..3] {
            open.center.close(open.id(title));
        }
        open.run_frame();
        assert_eq!(open.fully_visible_titles(), titles[3..7]);
        assert_eq!(open.focused_title(), Some(titles[10].as_str()));
        open.press_key(Key::ArrowDown);
        assert_eq!(open.focused_title(), Some(titles[11].as_str()));

        for _ in 0..20 {
            open.press_key(Key::ArrowDown);
        }
        assert_eq!(open.focused_title(), Some("new"));
    }

    #[test]
    fn given_mouse_when_pressed_then_toggle_and_row_act() {
        let mut open = OpenList::new(&["a"], 1);
        let a = open.id("a");

        let quiet = Some(ListChoice::SetQuietMode(true));
        assert_eq!(open.click(pos2(20.0, 23.0)), quiet);
        let close = ListChoice::Notification(a, Choice::Close);
        assert_eq!(open.click(pos2(335.0, FIRST_ROW_TOP + 20.0)), Some(close));
        let source = ListChoice::Notification(a, Choice::OpenSource);
        assert_eq!(open.click(pos2(100.0, FIRST_ROW_MIDDLE)), Some(source));
    }

    #[test]
    fn given_focus_on_the_action_when_connection_ends_then_focus_on_the_row_and_no_action() {
        let mut open = OpenList::new(&["a"], 1);
        let a = open.id("a");
        open.press_key(Key::Tab);
        open.press_key(Key::Tab);
        let action = ListChoice::Notification(a, Choice::StartAction);
        assert_eq!(open.press_key(Key::Space), Some(action));

        open.center.disconnect(CONNECTION);
        open.run_frames_until_focus_moved();

        assert_eq!(open.click(pos2(300.0, FIRST_ROW_TOP + 60.0)), None);
        assert_eq!(open.press_key(Key::Enter), None);
        let source = ListChoice::Notification(a, Choice::OpenSource);
        assert_eq!(open.press_key(Key::Space), Some(source));
    }

    #[test]
    fn given_no_notifications_when_shown_then_one_sentence_and_focus_on_the_toggle() {
        let mut open = OpenList::new(&[], 0);

        let quiet = Some(ListChoice::SetQuietMode(true));
        assert_eq!(open.press_key(Key::Space), quiet);
        assert_eq!(open.press_key(Key::Enter), None);
        assert_eq!(open.click(pos2(100.0, FIRST_ROW_TOP + 20.0)), None);

        let texts = painted_texts(&open.run_frame());
        let has_text = texts.iter().any(|painted| painted.text == EMPTY_LIST_TEXT);
        assert!(has_text, "{texts:?}");
    }

    #[test]
    fn given_count_when_height_calculated_then_header_rows_and_outline() {
        let appearance = appearance(Base::Light, Scale::Percent100);
        for (count, expected) in [(0, 126.0), (1, 126.0), (4, 366.0)] {
            assert_eq!(height_points(&appearance, count), expected, "{count}");
        }
    }
}
