mod focus;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use egui::epaint::{ClippedShape, TextShape};
use egui::{
    Color32, Context, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2,
    RawInput, Shape, TouchPhase, pos2, vec2,
};
use muffin_settings::{Choice, Scale};
use muffin_theme::{Base, Length, Role, TextStyle, Theme};
use muffin_ui::style::Appearance;
use muffin_ui::writing::{TextKind, violations};
use muffin_ui::{runtime, text};

use super::*;

const WIDE_WINDOW_POINTS: Vec2 = vec2(1000.0, 1400.0);
const NARROW_WINDOW_POINTS: Vec2 = vec2(400.0, 700.0);
const ROW_HEIGHT_POINTS: f32 = 28.0;
const FOCUS_RING_OUTSET_POINTS: f32 = 4.0;
const MAX_PLACE_ERROR_POINTS: f32 = 0.6;
const MAX_TAB_PRESSES: usize = 40;
const REFUSED_OFFER_MESSAGE: &str =
    "The system did not show the notification. Restore the deleted notes here.";

#[derive(Default)]
struct FakeOffer {
    reply: Cell<Option<Reply>>,
    is_dropped: Cell<bool>,
}

struct OfferHandle(Rc<FakeOffer>);

impl UndoOffer for OfferHandle {
    fn take_reply(&mut self) -> Option<Reply> {
        self.0.reply.take()
    }
}

impl Drop for OfferHandle {
    fn drop(&mut self) {
        self.0.is_dropped.set(true);
    }
}

#[derive(Clone)]
struct SentOffer {
    notification: Notification,
    offer: Rc<FakeOffer>,
}

struct Press {
    start: Pos2,
    can_hide_focus: bool,
}

struct Window {
    ctx: Context,
    app: Gallery,
    sent_offers: Rc<RefCell<Vec<SentOffer>>>,
    size_pixels: Vec2,
    shapes: Vec<ClippedShape>,
    repaint_delay: Duration,
    time_secs: f64,
    has_focus: bool,
    last_press: Option<Press>,
}

const fn key_event(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

fn wheel_event(lines_up: f32) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, lines_up),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }
}

fn center_of_input_below(label: Rect) -> Pos2 {
    pos2(label.left() + 60.0, label.bottom() + 18.0)
}

fn appearance(base: Base, scale: Scale) -> Appearance {
    Appearance {
        settings: muffin_settings::Settings {
            scale,
            ..muffin_settings::Settings::default()
        },
        theme: Theme::built_in(base),
    }
}

impl Window {
    fn new(size_points: Vec2) -> Self {
        Self::with_scale(size_points, Scale::Percent100)
    }

    fn with_scale(size_points: Vec2, scale: Scale) -> Self {
        let ctx = Context::default();
        style::apply(&ctx, appearance(Base::Light, scale));
        runtime::prepare_input(&ctx);
        let sent_offers = Rc::<RefCell<Vec<SentOffer>>>::default();
        let log = Rc::clone(&sent_offers);
        let app = Gallery::new(move |notification| {
            let offer = Rc::new(FakeOffer::default());
            log.borrow_mut().push(SentOffer {
                notification,
                offer: Rc::clone(&offer),
            });
            Box::new(OfferHandle(offer))
        });
        let mut window = Self {
            ctx,
            app,
            sent_offers,
            size_pixels: size_points * scale.factor(),
            shapes: Vec::new(),
            repaint_delay: Duration::MAX,
            time_secs: 1.0,
            has_focus: true,
            last_press: None,
        };
        window.settle();
        window
    }

    fn run(&mut self, events: Vec<Event>) {
        self.time_secs += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size_pixels)),
            focused: self.has_focus,
            time: Some(self.time_secs),
            events,
            ..RawInput::default()
        };
        let ctx = self.ctx.clone();
        let mut output = ctx.run_ui(input, |ui| self.app.show(ui));
        self.shapes = mem::take(&mut output.shapes);
        self.repaint_delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        output.drop_without_applying_deltas();
    }

    fn settle(&mut self) {
        for _ in 0..6 {
            self.run(Vec::new());
        }
    }

    fn wait(&mut self, duration: Duration) {
        self.time_secs += duration.as_secs_f64();
        self.settle();
    }

    fn key(&mut self, key: Key) {
        self.key_with(key, Modifiers::NONE);
    }

    fn key_with(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.run(vec![key_event(key, pressed, modifiers)]);
        }
        self.settle();
    }

    fn run_requested_frames(&mut self) {
        for _ in 0..12 {
            if self.repaint_delay > REPLY_POLL_INTERVAL {
                return;
            }
            self.time_secs += self.repaint_delay.as_secs_f64();
            self.run(Vec::new());
        }
    }

    fn focused_id(&self) -> Option<Id> {
        self.ctx.memory(|memory| memory.focused())
    }

    #[track_caller]
    fn press_tab_until(&mut self, goal: &str, is_at_goal: impl Fn(&Self) -> bool) {
        let is_reached = (0..MAX_TAB_PRESSES).any(|_| {
            self.key(Key::Tab);
            is_at_goal(self)
        });
        assert!(is_reached, "Tab does not get to {goal}");
    }

    #[track_caller]
    fn move_focus_to_table(&mut self) {
        self.press_tab_until("the table", |window| {
            window.focused_id() == Some(notes::table_id())
        });
    }

    fn visible_part_of_selected_row(&self) -> Option<Rect> {
        let selected = self.app.notes.selected().next().expect("a selected note");
        let mut rows = self.app.notes.table.visible_rows().iter();
        let (_, place) = rows.find(|(id, _)| *id == selected.id)?;
        Some(*place)
    }

    #[track_caller]
    fn check_selected_row_visible(&self, case: &str) {
        let row = self.visible_part_of_selected_row();
        assert!(
            row.is_some_and(|row| row.height() > ROW_HEIGHT_POINTS - MAX_PLACE_ERROR_POINTS),
            "{case}: the table shows {row:?}"
        );
    }

    fn first_tab_stop_of_page(&mut self) -> Option<Rect> {
        let page = self.page_area().shrink(1.0);
        (0..MAX_TAB_PRESSES).find_map(|_| {
            self.key(Key::Tab);
            let stop = self.focused_control().expect("a control has the focus");
            let is_scroll_view = stop.contains_rect(page);
            (page.contains(stop.center()) && !is_scroll_view).then_some(stop)
        })
    }

    fn tab_stops_of_page(&mut self) -> Vec<Rect> {
        let page = self.page_area();
        let mut stops = Vec::new();
        for _ in 0..MAX_TAB_PRESSES {
            self.key(Key::Tab);
            let stop = self.focused_control().expect("a control has the focus");
            if page.contains(stop.center()) && !stops.contains(&stop) {
                stops.push(stop);
            }
        }
        stops
    }

    fn type_text(&mut self, text: &str) {
        self.run(vec![Event::Text(text.to_owned())]);
        self.settle();
    }

    fn click_with(&mut self, position: Pos2, button: PointerButton) {
        let position = self.to_pixels(position);
        self.run(vec![Event::PointerMoved(position - Vec2::splat(3.0))]);
        self.run(vec![Event::PointerMoved(position)]);
        for pressed in [true, false] {
            self.run(vec![Event::PointerButton {
                pos: position,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    #[track_caller]
    fn click(&mut self, text: &str) {
        let place = self.text_place(text);
        self.click_with(place.center(), PointerButton::Primary);
    }

    fn turn_wheel_up_above_page(&mut self, lines: f32) {
        let position = (self.size_pixels * 0.75).to_pos2();
        self.run(vec![Event::PointerMoved(position)]);
        self.run(vec![wheel_event(lines)]);
        self.settle();
    }

    fn open(&mut self, view: View) {
        self.app.open_view(view);
        self.settle();
    }

    fn scale(&self) -> f32 {
        style::appearance(&self.ctx).scale().factor()
    }

    fn to_pixels(&self, point: Pos2) -> Pos2 {
        point * self.scale()
    }

    fn set_size(&mut self, size_points: Vec2) {
        self.size_pixels = size_points * self.scale();
    }

    fn window_area(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.size_pixels / self.scale())
    }

    fn visible_texts(&self) -> impl Iterator<Item = &TextShape> {
        self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) if shape.clip_rect.intersects(text.visual_bounding_rect()) => {
                Some(text)
            }
            _ => None,
        })
    }

    fn find_text(&self, words: &str) -> Option<&TextShape> {
        let texts = self.visible_texts();
        texts.filter(|text| text.galley.text() == words).last()
    }

    fn has_text(&self, words: &str) -> bool {
        self.find_text(words).is_some()
    }

    fn find_text_place(&self, words: &str) -> Option<Rect> {
        let shape = self.find_text(words)?;
        Some(Rect::from_min_size(shape.pos, shape.galley.size()))
    }

    #[track_caller]
    fn text_place(&self, words: &str) -> Rect {
        self.find_text_place(words)
            .unwrap_or_else(|| panic!("no text {words:?}"))
    }

    #[track_caller]
    fn check_text(&self, words: &str, style: TextStyle, role: Role) {
        let shape = self
            .find_text(words)
            .unwrap_or_else(|| panic!("no text {words:?}"));
        let format = &shape.galley.job.sections[0].format;
        let expected = text::format(&self.ctx, style, role);
        assert_eq!(format.font_id, expected.font_id, "{words}");
        assert_eq!(format.line_height, expected.line_height, "{words}");
        let color = shape.override_text_color.unwrap_or(format.color);
        assert_eq!(color, expected.color, "{words}");
    }

    fn focused_control(&self) -> Option<Rect> {
        Some(self.ctx.read_response(self.focused_id()?)?.rect)
    }

    #[track_caller]
    fn check_focus_on_text(&self, words: &str) {
        let place = self.text_place(words);
        let focused = self.focused_control();
        assert!(
            focused.is_some_and(|control| control.contains(place.center())),
            "{words:?} at {place:?} is not in {focused:?}"
        );
    }

    #[track_caller]
    fn move_focus_to(&mut self, words: &str) {
        self.press_tab_until(words, |window| {
            let text = window.find_text_place(words);
            let focused = window.focused_control();
            text.zip(focused)
                .is_some_and(|(text, control)| control.contains(text.center()))
        });
    }

    fn page_area(&self) -> Rect {
        let color = style::color(&self.ctx, Role::Surface);
        let fills = self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Rect(rect) if rect.fill == color => Some(rect.rect),
            _ => None,
        });
        // The toolbar and the selected tab also have this fill, but they are not as high as the
        // content.
        fills
            .max_by(|a, b| a.height().total_cmp(&b.height()))
            .expect("the window shows a page")
    }

    fn command(&mut self, action: Action) {
        self.frame_command(&action.id());
    }

    fn frame_command(&mut self, id: &str) {
        self.request_command(id);
        self.settle();
    }

    fn request_command(&self, id: &str) {
        muffin_ui::app::request_command(&self.ctx, id.to_owned());
    }

    fn set_reply(&self, offer_index: usize, reply: Reply) {
        let sent_offers = self.sent_offers.borrow();
        sent_offers[offer_index].offer.reply.set(Some(reply));
    }

    fn note_names(&self) -> Vec<&str> {
        let notes = self.app.notes.all().iter();
        notes.map(|note| note.name.as_str()).collect()
    }

    fn first_progress_fill(&self) -> Option<Rect> {
        let color = style::color(&self.ctx, Role::AccentBorder);
        let height = style::appearance(&self.ctx).length(Length::SizeProgress);
        self.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Rect(rect) if rect.fill == color && rect.rect.height() == height => {
                Some(rect.rect)
            }
            _ => None,
        })
    }
}

#[test]
fn given_each_command_when_its_id_read_then_same_command() {
    for action in Action::all() {
        assert_eq!(Action::from_id(&action.id()), Some(action));
    }
    assert_eq!(Action::from_id("quit"), None);
}

#[test]
fn given_each_view_when_opened_then_its_row_is_selected_and_its_rules_are_shown() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    for view in View::ALL {
        window.open(view);
        assert_eq!(window.app.page.view, view);
        window.check_text(view.label(), TextStyle::Body, Role::OnAccent);
        window.click("Rules");
        for rule in view.design_rules() {
            window.check_text(rule, TextStyle::Body, Role::Text);
        }
        window.click("Samples");
    }
}

#[test]
fn given_buttons_when_shown_then_text_styles_of_the_design() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.check_text("Kinds", TextStyle::Title, Role::Text);
    window.check_text("New", TextStyle::Body, Role::OnAccent);
    let selected = "The note \"Garden\" is selected.";
    window.check_text(selected, TextStyle::Body, Role::Text);
    window.check_text(
        samples::USE_THE_CONTROLS,
        TextStyle::Caption,
        Role::TextMuted,
    );
    window.open(View::Checkboxes);
    window.check_text("Hover", TextStyle::Caption, Role::TextMuted);
    window.open(View::TextStyles);
    let theme = Theme::built_in(Base::Light);
    let samples: Vec<_> = window
        .visible_texts()
        .filter(|text| text.galley.text() == "Muffin 14:32")
        .map(|text| text.galley.job.sections[0].format.clone())
        .collect();
    assert_eq!(samples.len(), TextStyle::ALL.len());
    for (sample, style) in samples.iter().zip(TextStyle::ALL) {
        let metrics = theme.text_metrics(style);
        assert_eq!(sample.font_id.size, f32::from(metrics.size), "{style:?}");
        let expected = text::format(&window.ctx, style, Role::Text);
        assert_eq!(sample.font_id, expected.font_id, "{style:?}");
        assert_eq!(sample.line_height, expected.line_height, "{style:?}");
    }
}

#[test]
fn given_styles_when_shown_then_each_role_and_each_icon_with_its_name() {
    for base in [Base::Light, Base::Dark] {
        let mut window = Window::new(vec2(1000.0, 1000.0));
        style::apply(&window.ctx, appearance(base, Scale::Percent100));
        window.open(View::Colors);
        for role in Role::ALL {
            window.check_text(role.name(), TextStyle::Body, Role::Text);
            let label = window.text_place(role.name());
            let color = style::color(&window.ctx, role);
            let is_beside = |rect: Rect| {
                rect.y_range().contains(label.center().y) && rect.right() + 8.0 == label.left()
            };
            let side = 16.0;
            let has_swatch = window.shapes.iter().any(|shape| match &shape.shape {
                Shape::Rect(rect) => {
                    rect.fill == color
                        && rect.rect.size() == Vec2::splat(side)
                        && is_beside(rect.rect)
                }
                _ => false,
            });
            assert!(has_swatch, "{role:?}");
        }
        window.open(View::Icons);
        for icon in Icon::ALL {
            window.check_text(icon.name(), TextStyle::Body, Role::Text);
        }
    }
}

#[test]
fn given_views_when_tab_pressed_then_each_stop_of_the_page_visible() {
    let stop_counts = [
        (View::Buttons, 5),
        (View::TextInputs, 5),
        (View::Checkboxes, 4),
        (View::RadioButtons, 1),
        (View::Toggles, 2),
        (View::Sliders, 1),
        (View::Selects, 1),
        (View::Scrollbars, 1),
        (View::ProgressBars, 1),
        (View::Menus, 1),
        (View::Dialogs, 2),
        (View::Tabs, 0),
        (View::Lists, 2),
        (View::Bin, 0),
        (View::Notifications, 1),
        (View::Cursor, 0),
        (View::TextStyles, 0),
        (View::Colors, 0),
        (View::Icons, 0),
    ];
    assert_eq!(stop_counts.map(|(view, _)| view), View::ALL);
    for (size, scale) in [
        (WIDE_WINDOW_POINTS, Scale::Percent100),
        (vec2(600.0, 320.0), Scale::Percent125),
        (vec2(330.0, 300.0), Scale::Percent200),
    ] {
        let mut window = Window::with_scale(size, scale);
        for (view, stop_count) in stop_counts {
            window.open(view);
            let page = window.page_area();
            let mut stops = Vec::new();
            for _ in 0..MAX_TAB_PRESSES {
                window.key(Key::Tab);
                let id = window
                    .focused_id()
                    .unwrap_or_else(|| panic!("{view:?} at {size:?}: no focus after {stops:?}"));
                let control = window
                    .ctx
                    .read_response(id)
                    .unwrap_or_else(|| panic!("{view:?} at {size:?}: no control {id:?}"));
                let inside = page.shrink(1.0);
                let is_scroll_view_of_page = control.rect.contains_rect(inside);
                if is_scroll_view_of_page || !inside.intersects(control.interact_rect) {
                    continue;
                }
                let case = format!("{view:?} at {size:?}: {:?} in {page:?}", control.rect);
                if id == notes::table_id() {
                    // The table can be higher than the view.
                    window.check_selected_row_visible(&case);
                } else {
                    let ring = control.rect.expand(FOCUS_RING_OUTSET_POINTS);
                    let visible_height = ring.y_range().intersection(page.y_range()).span();
                    let max_visible_height = ring.height().min(page.height());
                    let is_visible = visible_height > max_visible_height - MAX_PLACE_ERROR_POINTS;
                    assert!(is_visible, "{case}");
                }
                if !stops.contains(&id) {
                    stops.push(id);
                }
            }
            assert_eq!(stops.len(), stop_count, "{view:?} at {size:?}");
        }
    }
}

#[test]
fn given_deleted_notes_when_undo_activated_then_same_list() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    let names = ["Garden", "Recipes", "Travel plan", "Books", "Template"];
    assert_eq!(window.note_names(), names);
    window.open(View::Bin);
    let empty = "The bin is empty. Delete a note to see it here.";
    window.check_text(empty, TextStyle::Body, Role::TextMuted);

    window.open(View::Notifications);
    window.click("Delete");
    window.click("Delete");
    assert_eq!(window.note_names(), names[2..]);
    assert!(window.has_text("The note \"Travel plan\" is selected."));
    assert!(window.has_text("3 notes"));
    let sent_offers = window.sent_offers.borrow().clone();
    let [first, second] = &sent_offers[..] else {
        panic!("{} notifications", sent_offers.len());
    };
    let notification = &first.notification;
    assert_eq!(notification.text, "\"Garden\"");
    assert_eq!(notification.action_label.as_deref(), Some("Undo"));
    assert_eq!(notification.source.app_id, "gallery");
    for (kind, text) in [
        (TextKind::NotificationTitle, notification.title.as_str()),
        (TextKind::Button, "Undo"),
    ] {
        assert_eq!(violations(kind, text, &[]), []);
    }

    window.set_reply(0, Reply::Undo);
    assert!(window.repaint_delay <= REPLY_POLL_INTERVAL);
    window.wait(REPLY_POLL_INTERVAL);
    assert_eq!(window.note_names(), [&names[..1], &names[2..]].concat());
    assert!(first.offer.is_dropped.get() && !second.offer.is_dropped.get());

    window.open(View::Bin);
    window.check_text("Recipes", TextStyle::Body, Role::Text);
    window.click("Restore the deleted notes");
    assert!(second.offer.is_dropped.get());
    assert_eq!(window.app.notes.all().len(), names.len());
    assert!(window.has_text(empty));
    window.settle();
    assert_eq!(window.repaint_delay, Duration::MAX);
}

#[test]
fn given_refused_notification_when_note_deleted_then_message_until_the_next_deletion() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::Notifications);
    window.click("Delete");
    window.set_reply(0, Reply::NotificationRefused);
    window.wait(REPLY_POLL_INTERVAL);
    window.check_text(REFUSED_OFFER_MESSAGE, TextStyle::Caption, Role::DangerText);
    assert_eq!(window.app.notes.deleted().count(), 1);
    window.click("Delete");
    assert!(!window.has_text(REFUSED_OFFER_MESSAGE));

    window.set_reply(1, Reply::NotificationRefused);
    window.wait(REPLY_POLL_INTERVAL);
    assert!(window.has_text(REFUSED_OFFER_MESSAGE));
    window.click("Restore the deleted notes");
    assert!(!window.has_text(REFUSED_OFFER_MESSAGE));
}

#[test]
fn given_note_in_the_bin_when_notifications_client_disconnects_then_no_more_frames() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::Notifications);
    window.click("Delete");
    assert_eq!(window.repaint_delay, REPLY_POLL_INTERVAL);
    window.set_reply(0, Reply::Disconnected);
    window.wait(REPLY_POLL_INTERVAL);
    assert_eq!(window.repaint_delay, Duration::MAX);
    assert!(window.sent_offers.borrow()[0].offer.is_dropped.get());
    assert!(!window.has_text(REFUSED_OFFER_MESSAGE));
    assert_eq!(window.app.notes.deleted().count(), 1);
    window.click("Restore the deleted notes");
    assert_eq!(window.note_names().len(), 5);
}

#[test]
fn given_count_when_time_passes_then_progress_bar_after_the_delay_and_result() {
    for shows_completed_part in [true, false] {
        let mut window = Window::new(WIDE_WINDOW_POINTS);
        window.app.settings.shows_completed_part = shows_completed_part;
        window.command(Action::CountWords);
        assert_eq!(window.app.page.view, View::ProgressBars);
        assert!(window.has_text("The gallery counts the words."));
        let samples_title = window.text_place("Completed part");
        let fill_above_samples = |window: &Window| {
            let fill = window.first_progress_fill();
            fill.filter(|fill| fill.top() < samples_title.top())
        };
        assert_eq!(fill_above_samples(&window), None);
        window.wait(Duration::from_millis(900));
        let fill = fill_above_samples(&window).expect("a progress bar");
        if shows_completed_part {
            assert!((fill.width() / 320.0 - 0.55).abs() < 0.1, "{fill:?}");
        } else {
            assert_eq!(fill.width(), 80.0);
        }
        assert_eq!(window.text_place("Completed part"), samples_title);
        window.wait(Duration::from_secs(1));
        assert_eq!(fill_above_samples(&window), None);
        assert!(window.has_text("The last count found 2185 words."));
        assert_eq!(window.text_place("Completed part"), samples_title);
    }
}

#[test]
fn given_count_when_buttons_used_with_the_keyboard_then_focus_not_lost() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::ProgressBars);
    window.move_focus_to("Count the words");
    window.key(Key::Space);
    window.check_focus_on_text("Stop the count");
    window.key(Key::Space);
    assert!(!window.app.word_count.is_running());
    assert!(window.has_text("The gallery did not count the words."));
    window.check_focus_on_text("Count the words");
    window.key(Key::Space);
    window.wait(Duration::from_secs(2));
    window.check_focus_on_text("Count the words");
}

#[test]
fn given_page_with_the_focus_when_different_view_opened_then_focus_on_its_first_control() {
    for view in View::ALL {
        let mut expected = Window::new(WIDE_WINDOW_POINTS);
        expected.open(view);
        let mut first = expected.first_tab_stop_of_page();
        if view == View::Lists {
            // `Tab` gets to the titles of the columns first, but a new view gives the focus to
            // the table.
            expected.move_focus_to_table();
            first = expected.focused_control();
        }

        let mut window = Window::new(WIDE_WINDOW_POINTS);
        let (other_view, other_control) = if view == View::Buttons {
            (View::TextInputs, "Shopping list")
        } else {
            (View::Buttons, "Duplicate")
        };
        window.open(other_view);
        window.move_focus_to(other_control);
        window.key_with(Key::Slash, Modifiers::CTRL);
        window.type_text(view.label());
        window.run(vec![key_event(Key::Enter, true, Modifiers::NONE)]);
        window.run(vec![key_event(Key::Enter, false, Modifiers::NONE)]);
        window.run_requested_frames();
        assert_eq!(window.app.page.view, view);
        match first {
            Some(first) => assert_eq!(window.focused_control(), Some(first), "{view:?}"),
            // The page has no control, so the list of the views has the focus.
            None => window.check_focus_on_text("Text inputs"),
        }
    }
}

#[test]
fn given_low_window_when_different_view_opened_then_focus_on_a_visible_control() {
    for view in View::ALL {
        let mut window = Window::new(vec2(160.0, 190.0));
        window.open(if view == View::Buttons {
            View::TextInputs
        } else {
            View::Buttons
        });
        let _ = window
            .first_tab_stop_of_page()
            .expect("a control of the page");
        window.request_command(&Action::OpenView(view).id());
        window.run(Vec::new());
        window.run_requested_frames();
        assert_eq!(window.app.page.view, view);
        let id = window.focused_id();
        let control = id.and_then(|id| window.ctx.read_response(id));
        let is_visible = control.is_some_and(|control| {
            let area = window.window_area();
            control.interact_rect.intersect(area).is_positive()
        });
        assert!(is_visible, "{view:?}: {id:?}");
    }
}

#[test]
fn given_control_with_the_focus_when_gallery_removes_or_disables_it_then_focus_on_a_visible_one() {
    enum Cause {
        Keys(Key, Modifiers),
        Command(Action),
        CommandDuringCount(Action),
        Undo,
    }
    use Cause::{Command, CommandDuringCount, Keys, Undo};
    let space = || Keys(Key::Space, Modifiers::NONE);
    let restore = "Restore the deleted notes";
    let empty = "The bin is empty. Delete a note to see it here.";
    let rule = "A danger button is never the primary button.";
    for (size, view, lost, cause, shown, next) in [
        (
            WIDE_WINDOW_POINTS,
            View::Buttons,
            "Count the words",
            space(),
            "Work of 2 s",
            "Stop the count",
        ),
        (
            NARROW_WINDOW_POINTS,
            View::Buttons,
            "Count the words",
            space(),
            "Work of 2 s",
            "Stop the count",
        ),
        // The page has no such button, so the focus is on the one in the toolbar.
        (
            WIDE_WINDOW_POINTS,
            View::Tabs,
            "Count the words",
            space(),
            "Work of 2 s",
            "New",
        ),
        // The tab `Rules` has no control, so the list of the views gets the focus.
        (
            WIDE_WINDOW_POINTS,
            View::Buttons,
            "Duplicate",
            Keys(Key::Tab, Modifiers::CTRL),
            rule,
            "Buttons",
        ),
        (WIDE_WINDOW_POINTS, View::Bin, "Garden", Undo, empty, "Bin"),
        (
            WIDE_WINDOW_POINTS,
            View::Bin,
            "Garden",
            Command(Action::Restore),
            empty,
            "Bin",
        ),
        (WIDE_WINDOW_POINTS, View::Bin, restore, Undo, empty, "Bin"),
        (
            WIDE_WINDOW_POINTS,
            View::Bin,
            restore,
            space(),
            empty,
            "New",
        ),
        (
            WIDE_WINDOW_POINTS,
            View::Notifications,
            restore,
            space(),
            "5 notes",
            "Delete",
        ),
        (
            WIDE_WINDOW_POINTS,
            View::Notifications,
            "Delete",
            Command(Action::ClearSelection),
            "4 notes",
            restore,
        ),
        // The count disables the button `Count the words`, which follows `Duplicate`.
        (
            WIDE_WINDOW_POINTS,
            View::Buttons,
            "Duplicate",
            CommandDuringCount(Action::ClearSelection),
            "4 notes",
            "Delete all permanently…",
        ),
    ] {
        let case = format!("{view:?}: {lost}");
        let mut window = Window::new(size);
        window.command(Action::Delete);
        window.open(view);
        window.move_focus_to(lost);
        match cause {
            Keys(key, modifiers) => {
                window.run(vec![key_event(key, true, modifiers)]);
                window.run(vec![key_event(key, false, modifiers)]);
            }
            Command(action) => {
                window.request_command(&action.id());
                window.run(Vec::new());
            }
            CommandDuringCount(action) => {
                window.app.word_count.start(&window.ctx);
                window.request_command(&action.id());
                window.run(Vec::new());
            }
            Undo => {
                window.set_reply(0, Reply::Undo);
                window.run(Vec::new());
            }
        }
        window.run_requested_frames();
        assert!(window.has_text(shown), "{case}: no text {shown:?}");
        let place = window.text_place(next).center();
        let focused = window.focused_control();
        assert!(
            focused.is_some_and(|control| control.contains(place)),
            "{case}: {focused:?} and not {next:?} has the focus"
        );
    }
}

#[test]
fn given_command_confirmed_in_a_dialog_when_its_button_disabled_then_focus_on_a_different_one() {
    for (view, before, next) in [
        (View::Buttons, "Delete all permanently…", "New"),
        (View::Dialogs, "Delete all permanently…", "New"),
        (View::Dialogs, "Export…", "New"),
        (View::Tabs, "Export…", "New"),
        // The table is empty and keeps the focus.
        (
            View::Lists,
            "Garden",
            "There is no note. Press \"New\" to add a note.",
        ),
    ] {
        let mut window = Window::new(WIDE_WINDOW_POINTS);
        window.open(view);
        window.move_focus_to(before);
        window.command(Action::DeleteAll);
        window.key(Key::Tab);
        window.key(Key::Space);
        assert_eq!(window.app.notes.count_with_bin(), 0);
        window.check_focus_on_text(next);
    }
}

#[test]
fn given_any_area_with_the_focus_when_areas_change_then_focus_on_a_visible_control() {
    for (view, words) in [
        (View::TextInputs, "Sliders"),
        (View::Tabs, "Export…"),
        (View::Tabs, "Samples"),
        (View::TextInputs, "Shopping list"),
        (View::Lists, "Garden"),
    ] {
        for is_narrower in [true, false] {
            let mut window = Window::new(WIDE_WINDOW_POINTS);
            window.open(view);
            window.move_focus_to(words);
            if is_narrower {
                window.set_size(NARROW_WINDOW_POINTS);
            } else {
                window.request_command("sidebar");
            }
            window.run(Vec::new());
            window.run_requested_frames();
            let case = format!("{view:?}: {words}, narrower: {is_narrower}");
            let focused = window.focused_control().unwrap_or_else(|| panic!("{case}"));
            assert!(
                focused.intersect(window.window_area()).is_positive(),
                "{case}: {focused:?}"
            );
        }
    }
}

#[test]
fn given_last_note_when_deleted_with_the_keyboard_then_focus_on_restore() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::Notifications);
    window.move_focus_to("Delete");
    for _ in 0..4 {
        window.key(Key::Space);
    }
    assert_eq!(window.note_names(), ["Template"]);
    assert!(window.has_text("No note is selected."));
    window.check_focus_on_text("Restore the deleted notes");
    let expected = "There is no note that you can select. Add a note first.";
    let reason = window.app.disabled_reason(Action::Duplicate);
    assert_eq!(reason.as_deref(), Some(expected));
    window.command(Action::New);
    window.command(Action::ClearSelection);
    let expected = "Select a note in the view \"Lists\" first.";
    let reason = window.app.disabled_reason(Action::Duplicate);
    assert_eq!(reason.as_deref(), Some(expected));
}

#[test]
fn given_changed_shortcut_when_notifications_shown_then_hint_has_it() {
    let mut changed = appearance(Base::Light, Scale::Percent100);
    let action = muffin_settings::Action::FocusNewestNotification;
    let default = "After you delete the selected notes, a notification offers \"Undo\". Press \
                   Super+N to go to it.";
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::Notifications);
    assert!(window.has_text(default));
    let table = &mut changed.settings.shortcuts;
    table.set(action, "Super+J".parse().unwrap()).unwrap();
    style::apply(&window.ctx, changed);
    window.settle();
    assert!(window.has_text(&default.replace("Super+N", "Super+J")));
}

#[test]
fn given_each_command_when_requested_then_in_the_menus() {
    // The frame ignores a requested command that the menus do not have.
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.command(Action::ToggleStatusLine);
    assert!(!window.app.has_status_line);
    window.command(Action::New);
    assert_eq!(window.note_names().len(), 6);
    window.command(Action::Duplicate);
    assert_eq!(window.note_names().len(), 7);
    window.command(Action::Delete);
    assert_eq!(window.note_names().len(), 6);
    window.command(Action::Restore);
    assert_eq!(window.note_names().len(), 7);
    window.command(Action::ClearSelection);
    assert_eq!(window.app.notes.selected().count(), 0);
    window.command(Action::CountWords);
    assert!(window.app.word_count.is_running());
    window.command(Action::StopCount);
    assert!(!window.app.word_count.is_running());
    for (action, title) in [
        (Action::Export, "Export the notes"),
        (Action::DeleteAll, "Delete 7 notes permanently?"),
    ] {
        window.command(action);
        assert!(window.has_text(title), "{action:?}");
        window.key(Key::Escape);
    }
    for view in View::ALL {
        window.command(Action::OpenView(view));
        assert_eq!(window.app.page.view, view);
    }
    window.command(Action::OpenPreviousView);
    assert_eq!(window.app.page.view, View::Colors);
    window.command(Action::OpenNextView);
    assert_eq!(window.app.page.view, View::Icons);
}

#[test]
fn given_text_input_when_name_typed_then_new_note_or_reason() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::TextInputs);
    window.move_focus_to("Shopping list");
    window.type_text("a/b");
    window.key(Key::Enter);
    assert_eq!(window.app.notes.all().len(), 5);
    window.key(Key::Tab);
    let error = "The name must not contain \"/\".";
    window.check_text(error, TextStyle::Caption, Role::DangerText);
    window.key_with(Key::Tab, Modifiers::SHIFT);
    window.key(Key::Backspace);
    window.key(Key::Backspace);
    window.key(Key::Enter);
    assert_eq!(window.note_names().last(), Some(&"a"));
    assert!(window.has_text("The note \"a\" is selected."));
    window.key(Key::Enter);
    assert_eq!(window.note_names().last(), Some(&"Note 7"));
}

#[test]
fn given_search_when_text_typed_then_notes_in_the_same_moment() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::TextInputs);
    let label = window.text_place("Search the notes");
    window.click_with(center_of_input_below(label), PointerButton::Primary);
    window.run(vec![Event::Text("pe".to_owned())]);
    window.run(Vec::new());
    assert!(window.has_text("The search finds \"Recipes\"."));
    window.type_text("x");
    assert!(window.has_text("No note has these letters in its name."));
    window.app.notes.delete_all_permanently();
    window.settle();
    assert!(window.has_text("There is no note."));
}

#[test]
fn given_export_dialog_when_confirmed_then_work_of_two_seconds() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::Dialogs);
    window.move_focus_to("Export…");
    window.move_focus_to("Delete all permanently…");
    window.key_with(Key::Tab, Modifiers::SHIFT);
    window.key(Key::Space);
    window.check_text("Export the notes", TextStyle::Title, Role::Text);
    window.type_text("/");
    window.key(Key::Enter);
    assert!(window.has_text("The name must not contain \"/\"."));
    window.key(Key::Backspace);
    window.key(Key::Enter);
    window.wait(Duration::from_millis(500));
    assert!(window.has_text("The export takes 2 s."));
    window.key(Key::Escape);
    assert!(!window.has_text("Export the notes"));
    assert!(window.has_text("The last answer is \"Cancel\"."));
    window.check_focus_on_text("Export…");

    window.key(Key::Space);
    window.key(Key::Enter);
    window.wait(Duration::from_secs(2));
    assert!(!window.has_text("Export the notes"));
    assert!(window.has_text("The last answer is \"Export\"."));
}

#[test]
fn given_danger_dialog_when_confirmed_then_no_note_and_reason_for_each_command() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.command(Action::Delete);
    window.open(View::Dialogs);
    window.click("Delete all permanently…");
    window.check_text("Delete 5 notes permanently?", TextStyle::Title, Role::Text);
    // One of the five notes is in the bin.
    let hint = "This number includes the notes in the bin. You cannot undo this.";
    window.check_text(hint, TextStyle::Body, Role::Text);
    window.key(Key::Enter);
    assert_eq!(window.app.notes.count_with_bin(), 5);
    window.check_focus_on_text("Cancel");
    window.key(Key::Space);
    assert!(window.has_text("The last answer is \"Cancel\"."));
    window.click("Delete all permanently…");
    window.click("Delete");
    assert_eq!(window.app.notes.count_with_bin(), 0);
    assert!(window.sent_offers.borrow()[0].offer.is_dropped.get());
    for action in [
        Action::Export,
        Action::CountWords,
        Action::Restore,
        Action::DeleteAll,
        Action::Duplicate,
        Action::Delete,
        Action::ClearSelection,
    ] {
        let reason = window.app.disabled_reason(action).expect("a reason");
        assert_eq!(violations(TextKind::Message, &reason, &[]), [], "{reason}");
        window.command(action);
        assert!(!window.app.word_count.is_running(), "{action:?}");
    }
    let expected = "There is no note that you can select. Add a note first.";
    let reason = window.app.disabled_reason(Action::Duplicate);
    assert_eq!(reason.as_deref(), Some(expected));
    window.open(View::Lists);
    let sentence = "There is no note. Press \"New\" to add a note.";
    window.check_text(sentence, TextStyle::Body, Role::TextMuted);
    window.command(Action::New);
    assert_eq!(window.note_names(), ["Note 6"]);
}

#[test]
fn given_table_when_used_with_mouse_and_keyboard_then_opened_and_context_menu() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::Lists);
    let row = window.text_place("Recipes").center();
    window.click_with(row, PointerButton::Primary);
    window.key(Key::Enter);
    assert!(window.has_text("You opened the note \"Recipes\"."));

    let other = window.text_place("Books").center();
    window.click_with(other, PointerButton::Secondary);
    let selected: Vec<_> = window.app.notes.selected().collect();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].name, "Books");
    window.click("Duplicate");
    assert_eq!(window.note_names().last(), Some(&"Copy of Books"));

    // The menu has only commands for the selected notes, so a locked row has no menu.
    let locked = window.text_place("Template").center();
    window.click_with(locked, PointerButton::Secondary);
    assert!(!window.has_text("Clear the selection"));
    let names: Vec<_> = window.app.notes.selected().map(|note| &note.name).collect();
    assert_eq!(names, ["Books"]);
    window.click_with(other, PointerButton::Secondary);
    window.click("Clear the selection");
    assert_eq!(window.app.notes.selected().count(), 0);
}

#[test]
fn given_each_scale_when_first_pixel_of_a_row_pressed_then_context_menu_of_that_row() {
    for &scale in Scale::ALL {
        let mut window = Window::with_scale(WIDE_WINDOW_POINTS, scale);
        window.open(View::Lists);
        let selectable_rows = [1, 2, 3, 0];
        for index in selectable_rows {
            let (id, place) = window.app.notes.table.visible_rows()[index];
            let first_pixel = pos2(place.center().x, place.top());
            window.click_with(first_pixel, PointerButton::Secondary);
            let selected: Vec<_> = window.app.notes.selected().map(|note| note.id).collect();
            assert_eq!(selected, [id], "{scale:?}, row {index}");
            assert!(window.has_text("Clear the selection"), "{scale:?}, {index}");
            window.key(Key::Escape);
        }
    }
}

#[test]
fn given_steps_and_menus_when_used_then_view_from_its_start() {
    let mut window = Window::new(vec2(700.0, 300.0));
    assert!(
        window
            .app
            .disabled_reason(Action::OpenPreviousView)
            .is_some()
    );
    window.turn_wheel_up_above_page(-20.0);
    assert!(!window.has_text("Kinds"));
    window.command(Action::OpenNextView);
    assert_eq!(window.app.page.view, View::TextInputs);
    window.check_text("Name of a new note", TextStyle::Caption, Role::TextMuted);
    window.command(Action::OpenView(View::Icons));
    assert!(window.app.disabled_reason(Action::OpenNextView).is_some());
    window.command(Action::OpenPreviousView);
    assert_eq!(window.app.page.view, View::Colors);
    window.check_text("Colors", TextStyle::Body, Role::OnAccent);

    // The key selects the last view after the menus of the frame gave the command.
    window.move_focus_to("Colors");
    window.request_command(&Action::OpenNextView.id());
    window.key(Key::ArrowDown);
    assert_eq!(window.app.page.view, View::Icons);
}

#[test]
fn given_narrow_window_when_view_opened_then_page_in_the_place_of_the_sidebar() {
    let mut window = Window::new(NARROW_WINDOW_POINTS);
    assert!(!window.has_text("Checkboxes"));
    window.frame_command("sidebar");
    assert!(window.has_text("Checkboxes") && !window.has_text("Kinds"));
    window.click("Checkboxes");
    assert!(window.has_text("Parts of an export"));
    window.frame_command("sidebar");
    window.command(Action::OpenView(View::Sliders));
    assert!(window.has_text("Words in a new note"));
}

#[test]
fn given_control_with_the_focus_when_window_gets_a_new_size_or_scale_then_visible() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::TextInputs);
    let label = window.text_place("Search the notes");
    window.click_with(center_of_input_below(label), PointerButton::Primary);
    let check = |window: &Window, case: &str| {
        let ring = window
            .focused_control()
            .expect("the input has the focus")
            .expand(FOCUS_RING_OUTSET_POINTS);
        let page = window.page_area();
        let page_rows = page.y_range().expand(MAX_PLACE_ERROR_POINTS);
        let is_visible = page_rows.contains(ring.top()) && page_rows.contains(ring.bottom());
        assert!(is_visible, "{case}: {ring:?} in {page:?}");
    };
    // In one of these windows, the input is visible and only its ring is cut off.
    for height in (260..264).chain(370..386_u16) {
        window.set_size(WIDE_WINDOW_POINTS);
        window.settle();
        window.set_size(vec2(700.0, f32::from(height)));
        window.settle();
        check(&window, "small window");
    }
    style::apply(&window.ctx, appearance(Base::Light, Scale::Percent125));
    window.settle();
    check(&window, "125 %");
    window.turn_wheel_up_above_page(20.0);
    window.check_text("Name of a new note", TextStyle::Caption, Role::TextMuted);
    window.key(Key::ArrowLeft);
    check(&window, "key");
}

#[test]
fn given_table_with_the_focus_when_window_gets_lower_then_current_row_visible() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::Lists);
    for _ in 0..5 {
        window.command(Action::New);
    }
    let last = window.text_place("Note 10").center();
    window.click_with(last, PointerButton::Primary);
    window.set_size(vec2(700.0, 300.0));
    window.settle();
    window.check_selected_row_visible("a lower window");
}

#[test]
fn given_high_table_when_arrow_keys_used_then_current_row_visible() {
    for (height, scale, note_count) in [
        (240.0, Scale::Percent150, 5),
        (210.0, Scale::Percent150, 5),
        (180.0, Scale::Percent100, 5),
        (366.0, Scale::Percent100, 10),
        (540.0, Scale::Percent100, 20),
    ] {
        let mut window = Window::with_scale(vec2(640.0, height), scale);
        for _ in 5..note_count {
            window.command(Action::New);
        }
        window.open(View::Lists);
        window.move_focus_to_table();
        for key in [Key::ArrowDown, Key::ArrowUp] {
            for _ in 0..note_count {
                window.key(key);
                let case = format!("{height} points, {scale:?}, {key:?}");
                window.check_selected_row_visible(&case);
            }
        }
    }
}

#[test]
fn given_high_table_when_status_line_shown_then_current_row_visible() {
    for height in (200..=260).step_by(10) {
        for is_from_menu in [false, true] {
            let mut window = Window::new(vec2(640.0, height as f32));
            window.command(Action::ToggleStatusLine);
            window.open(View::Lists);
            window.move_focus_to_table();
            for _ in 0..4 {
                if is_from_menu {
                    window.click("Window");
                    window.click("Status line");
                } else {
                    window.command(Action::ToggleStatusLine);
                }
                assert!(window.app.has_status_line);
                let case = format!("{height} points, menu: {is_from_menu}");
                window.check_selected_row_visible(&case);
                window.command(Action::ToggleStatusLine);
                window.key(Key::ArrowDown);
            }
        }
    }
}

#[test]
fn given_narrow_window_when_shown_then_no_control_covers_a_different_one() {
    // Small tiles have these widths. The height has space for all contents, so no page scrolls.
    for width in [115.0, 57.0] {
        let mut window = Window::with_scale(vec2(width, 2000.0), Scale::Percent200);
        window.app.settings.shows_completed_part = false;
        let mut pages: Vec<_> = View::ALL
            .into_iter()
            .map(|view| {
                window.open(view);
                (view.label(), window.tab_stops_of_page())
            })
            .collect();
        window.frame_command("settings");
        let settings = window.tab_stops_of_page();
        assert_eq!(settings.len(), 2, "the toggle and `Reset` at {width}");
        pages.push(("Settings", settings));
        for (name, stops) in pages {
            for (index, stop) in stops.iter().enumerate() {
                assert!(
                    width < 100.0 || stop.right() <= window.window_area().right(),
                    "{name} at {width}: the window cuts off {stop:?}"
                );
                for other in &stops[..index] {
                    // The button that shows a password is inside its text input.
                    let is_inside = name == "Text inputs" && other.contains_rect(*stop);
                    assert!(
                        is_inside || !stop.intersect(*other).is_positive(),
                        "{name} at {width}: {stop:?} covers {other:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn given_narrow_window_when_settings_shown_then_toggle_as_wide_as_the_form() {
    let mut window = Window::with_scale(vec2(115.0, 700.0), Scale::Percent200);
    window.frame_command("settings");
    let toggle = window.tab_stops_of_page()[0];
    let page_padding = 16.0;
    let form_width = 115.0 - 2.0 * page_padding;
    assert!(
        (toggle.width() - form_width).abs() < MAX_PLACE_ERROR_POINTS,
        "{toggle:?}"
    );
}

#[test]
fn given_settings_when_reset_with_the_keyboard_then_focus_on_the_toggle() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.key_with(Key::Comma, Modifiers::CTRL);
    let label = "Completed part of the work";
    window.check_text(label, TextStyle::Body, Role::Text);
    window.move_focus_to(label);
    window.key(Key::Space);
    assert!(!window.app.settings.shows_completed_part);
    window.key(Key::Tab);
    window.check_focus_on_text("Reset");
    window.key(Key::Space);
    assert!(window.app.settings.shows_completed_part);
    window.check_focus_on_text(label);
}

#[test]
fn given_status_line_when_switched_then_absent_and_present() {
    let mut window = Window::with_scale(WIDE_WINDOW_POINTS, Scale::Percent150);
    window.check_text("5 notes", TextStyle::Caption, Role::TextMuted);
    window.check_text("Scale 150 %", TextStyle::Caption, Role::TextMuted);
    window.command(Action::ToggleStatusLine);
    assert!(!window.has_text("5 notes"));
    window.open(View::Toggles);
    window.click("Status line");
    assert!(window.has_text("5 notes"));
}

#[test]
fn given_narrow_page_when_pictures_of_rows_shown_then_no_picture_is_cut_off() {
    // The page has a scrollbar in the low windows and no scrollbar in the high ones. It is
    // beside the sidebar in a window of 480 points or more.
    let low = [335.0, 505.0].map(|width| (vec2(width, 330.0), true));
    let high_widths = [
        230.0, 343.0, 344.0, 479.0, 480.0, 500.0, 511.0, 512.0, 700.0,
    ];
    let high = high_widths.map(|width| (vec2(width, 1400.0), false));
    for scale in [Scale::Percent100, Scale::Percent125, Scale::Percent200] {
        for (size, has_scrollbar) in low.into_iter().chain(high) {
            let mut window = Window::with_scale(size, scale);
            window.open(View::Lists);
            let page = window.page_area();
            // `Selected` is not in the text of a different part. In a low window, the pictures
            // are below the visible part of the page.
            let all_texts = window.shapes.iter().filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            });
            let label_counts = ["Row", "Selected"]
                .map(|label| all_texts.clone().filter(|text| *text == label).count());
            assert_eq!(label_counts, [5, 4], "{scale:?}, {size}");
            let roles = [Role::Accent, Role::AccentHover, Role::AccentPressed];
            let fills = roles.map(|role| style::color(&window.ctx, role));
            let pictures: Vec<_> = window
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    Shape::Rect(rect) if fills.contains(&rect.fill) => {
                        Some((rect.rect, shape.clip_rect))
                    }
                    _ => None,
                })
                .filter(|(picture, _)| (picture.width() - 112.0).abs() < 1.0)
                .collect();
            assert_eq!(pictures.len(), 4, "{scale:?}, {size}");
            for (picture, clip) in pictures {
                let is_narrower = clip.right() < page.right() - 1.0;
                assert_eq!(is_narrower, has_scrollbar, "{scale:?}, {size}");
                let visible = page.intersect(clip).x_range();
                assert!(
                    visible.contains(picture.left()) && visible.contains(picture.right()),
                    "{scale:?}, {size}: {picture:?} is not in {visible:?}"
                );
            }
        }
    }
}

#[test]
fn given_each_scale_when_pictures_shown_then_full_display_pixels() {
    for &scale in Scale::ALL {
        let mut window = Window::with_scale(WIDE_WINDOW_POINTS, scale);
        for view in [View::Colors, View::Cursor, View::Lists, View::Toggles] {
            window.open(view);
            let page = window.page_area();
            let factor = scale.factor();
            for shape in &window.shapes {
                if let Shape::Rect(rect) = &shape.shape
                    && rect.fill != Color32::TRANSPARENT
                    && page.contains_rect(rect.rect)
                {
                    let pixels = rect.rect * factor;
                    for edge in [pixels.min.x, pixels.min.y, pixels.max.x, pixels.max.y] {
                        let distance = (edge - edge.round()).abs();
                        assert!(distance < 0.01, "{view:?} at {scale:?}: {pixels:?}");
                    }
                }
            }
        }
    }
}
