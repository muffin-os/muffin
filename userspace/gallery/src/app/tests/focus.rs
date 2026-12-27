//! These tests check the rules of `docs/design/behaviors/focus.md`.

use egui::text_edit::TextEditState;
use egui::{Order, Sense, StrokeKind};
use muffin_settings::MenuRowMode;

use super::*;

const ROUND_COUNT: usize = 12;
const MIN_STEP_COUNT: usize = 40;

const SCALES: [Scale; Scale::ALL.len()] = *Scale::ALL.first_chunk().unwrap();

const TILE_AND_WINDOW_SIZES_POINTS: [Vec2; 11] = [
    vec2(115.0, 158.0),
    vec2(312.0, 158.0),
    vec2(115.0, 400.0),
    vec2(640.0, 160.0),
    vec2(640.0, 180.0),
    vec2(640.0, 200.0),
    vec2(640.0, 240.0),
    vec2(640.0, 330.0),
    vec2(636.0, 354.0),
    vec2(400.0, 260.0),
    vec2(1000.0, 500.0),
];

const WINDOWS_LOWER_THAN_TABLE: [(Vec2, Scale); 5] = [
    (vec2(640.0, 180.0), Scale::Percent100),
    (vec2(640.0, 210.0), Scale::Percent150),
    (vec2(640.0, 240.0), Scale::Percent150),
    (vec2(640.0, 260.0), Scale::Percent100),
    (vec2(400.0, 260.0), Scale::Percent200),
];

const LOWEST_WINDOWS: [(Vec2, Scale); 9] = [
    (vec2(115.0, 158.0), Scale::Percent200),
    (vec2(312.0, 158.0), Scale::Percent200),
    (vec2(640.0, 160.0), Scale::Percent100),
    (vec2(640.0, 180.0), Scale::Percent100),
    (vec2(640.0, 200.0), Scale::Percent100),
    (vec2(505.0, 210.0), Scale::Percent125),
    (vec2(420.0, 228.0), Scale::Percent150),
    (vec2(640.0, 230.0), Scale::Percent100),
    (vec2(640.0, 260.0), Scale::Percent100),
];

#[derive(Debug, Clone, Copy)]
struct WindowConfig {
    size_points: Vec2,
    scale: Scale,
    base: Base,
    menu_row: MenuRowMode,
}

#[derive(Debug, Clone, Copy)]
enum MousePlace {
    ControlWithWrappedIndex(usize),
    FractionOfWindow(Vec2),
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Key(Key, Modifiers),
    HeldKey {
        key: Key,
        press_event_count: usize,
    },
    Letter(Key, &'static str),
    Alt,
    CommandFromSearch(Action),
    CommandFromSystem(Action),
    FrameCommand(&'static str),
    Reply {
        wrapped_index_from_newest: usize,
        reply: Reply,
    },
    HoldButton {
        place: MousePlace,
        button: PointerButton,
        modifiers: Modifiers,
        drag: Vec2,
    },
    HoldButtonAgain,
    PressInUnfocusedWindow(MousePlace),
    Wheel {
        place: MousePlace,
        lines_up: f32,
    },
    Wait,
    ChangeConfig(WindowConfig),
    LoseWindowFocus,
    GainWindowFocus,
}

impl Step {
    const fn can_move_caret(self) -> bool {
        match self {
            Self::Letter(..) => true,
            Self::Key(key, _) | Self::HeldKey { key, .. } => !matches!(
                key,
                Key::Tab
                    | Key::Enter
                    | Key::Escape
                    | Key::PageUp
                    | Key::PageDown
                    | Key::Comma
                    // `TextEdit` types a space only for an `Event::Text`, which this step does not
                    // have.
                    | Key::Space
            ),
            _ => false,
        }
    }

    const fn gives_window_focus(self) -> bool {
        matches!(
            self,
            Self::PressInUnfocusedWindow(_) | Self::GainWindowFocus
        )
    }

    const fn is_possible_without_window_focus(self) -> bool {
        matches!(
            self,
            Self::CommandFromSystem(_)
                | Self::FrameCommand(_)
                | Self::Reply { .. }
                | Self::PressInUnfocusedWindow(_)
                | Self::Wait
                | Self::ChangeConfig(_)
                | Self::GainWindowFocus
        )
    }
}

struct RepeatableRandom(u32);

impl RepeatableRandom {
    fn index<const COUNT: usize>(&mut self) -> usize {
        const { assert!(COUNT > 0, "an empty collection has no index") }
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % COUNT
    }

    fn choose<T: Copy, const COUNT: usize>(&mut self, values: &[T; COUNT]) -> T {
        values[self.index::<COUNT>()]
    }

    fn fraction(&mut self) -> f32 {
        self.index::<100>() as f32 / 100.0
    }

    fn window_size_points(&mut self) -> Vec2 {
        if self.index::<3>() == 0 {
            return self.choose(&TILE_AND_WINDOW_SIZES_POINTS);
        }
        // A narrower window cuts off a slider with its smallest width, or the focus ring of it.
        let width = match self.index::<3>() {
            0 => 115 + self.index::<135>(),
            1 => 240 + self.index::<300>(),
            _ => 480 + self.index::<800>(),
        };
        // In a lower window, the page has less than 30 points.
        let height = match self.index::<3>() {
            0 => 146 + self.index::<60>(),
            1 => 200 + self.index::<160>(),
            _ => 340 + self.index::<450>(),
        };
        vec2(width as f32, height as f32)
    }

    fn window_config(&mut self) -> WindowConfig {
        WindowConfig {
            size_points: self.window_size_points(),
            scale: self.choose(&SCALES),
            base: self.choose(&[Base::Light, Base::Dark]),
            menu_row: self.choose(&[
                MenuRowMode::Always,
                MenuRowMode::Always,
                MenuRowMode::Always,
                MenuRowMode::AfterAlt,
            ]),
        }
    }

    fn mouse_place(&mut self) -> MousePlace {
        match self.index::<2>() {
            0 => MousePlace::ControlWithWrappedIndex(self.index::<1000>()),
            _ => MousePlace::FractionOfWindow(vec2(self.fraction(), self.fraction())),
        }
    }

    fn action(&mut self) -> Action {
        const COMMANDS: [Action; 13] = [
            Action::New,
            Action::Export,
            Action::CountWords,
            Action::StopCount,
            Action::Restore,
            Action::DeleteAll,
            Action::Duplicate,
            Action::Delete,
            Action::ClearSelection,
            Action::ToggleStatusLine,
            Action::ToggleStatusLine,
            Action::OpenNextView,
            Action::OpenPreviousView,
        ];
        match self.index::<5>() {
            0 => Action::OpenView(self.choose(&View::ALL)),
            // The focus moves in the most ways in the table and in the bin.
            1 => Action::OpenView(self.choose(&[View::Lists, View::Bin])),
            _ => self.choose(&COMMANDS),
        }
    }

    fn system_step(&mut self) -> Step {
        match self.index::<8>() {
            0..=2 => Step::ChangeConfig(self.window_config()),
            3 | 4 => Step::CommandFromSystem(self.action()),
            5 => Step::FrameCommand(self.choose(&["settings", "about", "sidebar"])),
            6 => {
                let reply = self.choose(&[Reply::Undo, Reply::Undo, Reply::NotificationRefused]);
                Step::Reply {
                    wrapped_index_from_newest: self.index::<100>(),
                    reply,
                }
            }
            _ => Step::Wait,
        }
    }

    fn user_step(&mut self) -> Step {
        const CTRL_SHIFT: Modifiers = Modifiers {
            shift: true,
            ..Modifiers::CTRL
        };
        const KEYS: [(Key, Modifiers); 31] = [
            (Key::Tab, Modifiers::NONE),
            (Key::Tab, Modifiers::NONE),
            (Key::Tab, Modifiers::NONE),
            (Key::Tab, Modifiers::SHIFT),
            (Key::Tab, Modifiers::SHIFT),
            (Key::Tab, Modifiers::CTRL),
            (Key::ArrowDown, Modifiers::NONE),
            (Key::ArrowDown, Modifiers::NONE),
            (Key::ArrowDown, Modifiers::SHIFT),
            (Key::ArrowDown, Modifiers::SHIFT),
            (Key::ArrowUp, Modifiers::NONE),
            (Key::ArrowUp, Modifiers::SHIFT),
            (Key::ArrowLeft, Modifiers::NONE),
            (Key::ArrowRight, Modifiers::NONE),
            (Key::Space, Modifiers::NONE),
            (Key::Enter, Modifiers::NONE),
            (Key::Escape, Modifiers::NONE),
            (Key::Escape, Modifiers::NONE),
            (Key::Home, Modifiers::NONE),
            (Key::End, Modifiers::NONE),
            (Key::PageDown, Modifiers::NONE),
            (Key::PageUp, Modifiers::NONE),
            (Key::ArrowDown, Modifiers::CTRL),
            (Key::ArrowDown, Modifiers::CTRL),
            (Key::ArrowUp, Modifiers::CTRL),
            (Key::ArrowUp, CTRL_SHIFT),
            (Key::Space, Modifiers::CTRL),
            (Key::Tab, CTRL_SHIFT),
            (Key::A, Modifiers::CTRL),
            (Key::Comma, Modifiers::CTRL),
            (Key::Backspace, Modifiers::NONE),
        ];
        const HELD_KEYS: [Key; 5] = [
            Key::ArrowDown,
            Key::ArrowUp,
            Key::ArrowRight,
            Key::Tab,
            Key::PageDown,
        ];
        const LETTERS: [(Key, &str); 4] = [
            (Key::A, "a"),
            (Key::G, "g"),
            (Key::T, "t"),
            (Key::Slash, "/"),
        ];
        match self.index::<18>() {
            0..=8 => {
                let (key, modifiers) = self.choose(&KEYS);
                Step::Key(key, modifiers)
            }
            9 => {
                let (key, letter) = self.choose(&LETTERS);
                Step::Letter(key, letter)
            }
            10 | 11 => Step::CommandFromSearch(self.action()),
            12 => Step::Alt,
            13 => Step::Wheel {
                place: match self.index::<2>() {
                    0 => self.mouse_place(),
                    // The two places are in the sidebar and in the page of a wide window.
                    _ => MousePlace::FractionOfWindow(vec2(self.choose(&[0.1, 0.75]), 0.7)),
                },
                lines_up: self.choose(&[-20.0, -3.0, -1.0, 1.0, 3.0, 20.0]),
            },
            14 => Step::HeldKey {
                key: self.choose(&HELD_KEYS),
                press_event_count: 1 + self.index::<12>(),
            },
            _ => {
                let drag = match self.index::<5>() {
                    0 => vec2(0.0, self.choose(&[-40.0, 40.0])),
                    1 => vec2(self.fraction() - 0.5, self.fraction() - 0.5) * vec2(640.0, 400.0),
                    _ => Vec2::ZERO,
                };
                Step::HoldButton {
                    place: self.mouse_place(),
                    button: self.choose(&[
                        PointerButton::Primary,
                        PointerButton::Primary,
                        PointerButton::Secondary,
                    ]),
                    modifiers: self.choose(&[
                        Modifiers::NONE,
                        Modifiers::NONE,
                        Modifiers::NONE,
                        Modifiers::CTRL,
                        Modifiers::SHIFT,
                    ]),
                    drag,
                }
            }
        }
    }

    fn steps(&mut self) -> Vec<Step> {
        let mut steps = Vec::new();
        while steps.len() < MIN_STEP_COUNT {
            match self.index::<20>() {
                0..=11 => steps.push(self.user_step()),
                12..=15 => steps.push(self.system_step()),
                16 => {
                    steps.push(Step::HoldButton {
                        place: self.mouse_place(),
                        button: PointerButton::Primary,
                        modifiers: Modifiers::NONE,
                        drag: Vec2::ZERO,
                    });
                    steps.push(Step::HoldButtonAgain);
                }
                17 => {
                    steps.push(Step::FrameCommand("sidebar"));
                    steps.push(Step::ChangeConfig(self.window_config()));
                }
                _ => {
                    steps.push(Step::LoseWindowFocus);
                    for _ in 0..=self.index::<3>() {
                        steps.push(self.system_step());
                    }
                    steps.push(match self.index::<2>() {
                        0 => Step::PressInUnfocusedWindow(self.mouse_place()),
                        _ => Step::GainWindowFocus,
                    });
                }
            }
        }
        steps
    }
}

// A display pixel at 200 % is larger than this, so a hidden pixel is never a rounding error.
const MAX_CUT_POINTS: f32 = 0.3;
const MAX_FOCUS_RING_OUTSET_POINTS: f32 = 5.5;
const MAX_CARET_SCROLL_CUT_POINTS: f32 = 1.5;
const MIN_WINDOW_WIDTH_FOR_FULL_CONTENT_POINTS: f32 = 240.0;

#[derive(Debug, Clone, Copy)]
struct FocusRing {
    full: Rect,
    clip: Rect,
}

impl FocusRing {
    fn visible(&self) -> Rect {
        self.full.intersect(self.clip)
    }

    fn with_clip_below(self, top: f32) -> Self {
        Self {
            clip: self.clip.with_min_y(self.clip.top().max(top)),
            ..self
        }
    }

    fn is_visible_as_far_as_possible(&self, window_width: f32) -> bool {
        let visible = self.visible();
        let max_visible_height = self.full.height().min(self.clip.height());
        let has_full_height = visible.height() > max_visible_height - MAX_CUT_POINTS;
        // A narrower window can cut off a part of the content, for example a title of the table.
        let can_cut_width = window_width < MIN_WINDOW_WIDTH_FOR_FULL_CONTENT_POINTS;
        let has_full_width = visible.width() > self.full.width() - MAX_CUT_POINTS;
        visible.is_positive() && has_full_height && (has_full_width || can_cut_width)
    }
}

impl Window {
    fn with_note_count((size_points, scale): (Vec2, Scale), note_count: usize) -> Self {
        let mut window = Self::with_scale(size_points, scale);
        if note_count == 0 {
            window.app.notes.delete_all_permanently();
        }
        for _ in window.note_names().len()..note_count {
            window.command(Action::New);
        }
        window
    }

    fn run_with_requested_frames(&mut self, events: Vec<Event>) {
        self.run(events);
        for _ in 0..30 {
            if !self.repaint_delay.is_zero() {
                return;
            }
            self.run(Vec::new());
        }
    }

    fn press(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.run_with_requested_frames(vec![key_event(key, pressed, modifiers)]);
        }
    }

    fn press_letter(&mut self, key: Key, letter: &str) {
        let press = key_event(key, true, Modifiers::NONE);
        self.run_with_requested_frames(vec![press, Event::Text(letter.to_owned())]);
        self.run_with_requested_frames(vec![key_event(key, false, Modifiers::NONE)]);
    }

    fn tap_alt(&mut self) {
        self.run(vec![Event::ModifiersChanged(Modifiers::ALT)]);
        self.run_with_requested_frames(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    fn set_window_focus(&mut self, has_focus: bool) {
        self.has_focus = has_focus;
        self.run_with_requested_frames(vec![Event::WindowFocused(has_focus)]);
    }

    fn resize(&mut self, size_points: Vec2, scale: Scale) {
        self.set_config(WindowConfig {
            size_points,
            scale,
            base: Base::Light,
            menu_row: MenuRowMode::Always,
        });
    }

    fn set_config(&mut self, config: WindowConfig) {
        let mut appearance = appearance(config.base, config.scale);
        appearance.settings.menu_row = config.menu_row;
        style::apply(&self.ctx, appearance);
        self.size_pixels = (config.size_points * config.scale.factor()).round();
        self.run_with_requested_frames(Vec::new());
    }

    fn resize_without_window_focus(&mut self, size_points: Vec2, scale: Scale) {
        self.set_window_focus(false);
        self.resize(size_points, scale);
        self.set_window_focus(true);
    }

    fn run_from_launcher(&mut self, action: Action) {
        self.set_window_focus(false);
        self.do_step(Step::CommandFromSystem(action));
        self.set_window_focus(true);
    }

    fn run_from_search(&mut self, action: Action) {
        self.press(Key::Slash, Modifiers::CTRL);
        let words = action.label().trim_end_matches('…').to_owned();
        self.run_with_requested_frames(vec![Event::Text(words)]);
        self.press(Key::Enter, Modifiers::NONE);
    }

    fn reply_to_newest_offer(&mut self, reply: Reply) {
        self.reply_to_pending_offer(0, reply);
    }

    fn reply_to_pending_offer(&mut self, wrapped_index_from_newest: usize, reply: Reply) {
        let pending: Vec<_> = {
            let sent_offers = self.sent_offers.borrow();
            let newest_first = sent_offers.iter().rev().map(|sent| Rc::clone(&sent.offer));
            newest_first
                .filter(|offer| !offer.is_dropped.get())
                .collect()
        };
        if pending.is_empty() {
            return;
        }
        let index = wrapped_index_from_newest % pending.len();
        pending[index].reply.set(Some(reply));
        self.time_secs += REPLY_POLL_INTERVAL.as_secs_f64();
        self.run_with_requested_frames(Vec::new());
    }

    fn turn_wheel_up_at(&mut self, width_fraction: f32, lines: f32) {
        let place = MousePlace::FractionOfWindow(vec2(width_fraction, 0.7));
        self.turn_wheel_up_above(self.point(place), lines);
    }

    fn turn_wheel_up_above(&mut self, point: Pos2, lines: f32) {
        let position = self.to_pixels(point);
        self.run_with_requested_frames(vec![Event::PointerMoved(position)]);
        self.run_with_requested_frames(vec![wheel_event(lines)]);
    }

    fn hold_button(&mut self, start: Pos2, end: Pos2, button: PointerButton) {
        self.hold_button_with(start, end, button, Modifiers::NONE);
    }

    fn hold_button_with(
        &mut self,
        start: Pos2,
        end: Pos2,
        button: PointerButton,
        modifiers: Modifiers,
    ) {
        for (point, pressed) in [(start, true), (end, false)] {
            // The mouse is always on a full display pixel.
            let position = self.to_pixels(point).round();
            self.run_with_requested_frames(vec![Event::PointerMoved(position)]);
            if pressed {
                // A dialog can close in the frames before the press, for example at the end of the
                // export.
                let pressed_pixel = position / self.scale();
                self.last_press = Some(Press {
                    start,
                    can_hide_focus: self.can_press_hide_focus(pressed_pixel),
                });
            }
            self.run_with_requested_frames(vec![Event::PointerButton {
                pos: position,
                button,
                pressed,
                modifiers,
            }]);
            for _ in 0..3 {
                self.run(Vec::new());
            }
        }
        // Without this event, a tooltip can appear later.
        self.run_with_requested_frames(vec![Event::PointerGone]);
    }

    fn visible_mouse_controls(&self) -> Vec<WidgetRect> {
        let area = self.window_area();
        let mut controls: Vec<_> = self.ctx.viewport(|viewport| {
            let widgets = &viewport.prev_pass.widgets;
            let layers = widgets.layer_ids();
            let controls = layers.flat_map(|layer| widgets.get_layer(layer));
            controls
                .filter(|widget| widget.enabled && widget.sense.interactive())
                .map(|widget| WidgetRect {
                    interact_rect: widget.interact_rect.intersect(area),
                    ..*widget
                })
                .filter(|widget| widget.interact_rect.is_positive())
                .collect()
        });
        let position_and_width = |control: &WidgetRect| {
            let place = control.interact_rect;
            [place.top(), place.left(), place.width()]
        };
        controls.sort_by(|a, b| {
            let order = position_and_width(a).partial_cmp(&position_and_width(b));
            order.expect("a finite place")
        });
        controls
    }

    fn point(&self, place: MousePlace) -> Pos2 {
        match place {
            MousePlace::ControlWithWrappedIndex(index) => {
                let controls = self.visible_mouse_controls();
                controls[index % controls.len()].interact_rect.center()
            }
            MousePlace::FractionOfWindow(fraction) => {
                (self.window_area().size() * fraction).to_pos2()
            }
        }
    }

    #[track_caller]
    fn move_focus_to_radio_group(&mut self) {
        self.open(View::RadioButtons);
        self.press_tab_until("the radio group", |window| {
            let option = window.text_place("Small").center();
            // The scroll view of the page also contains the option.
            let is_option = |place: Rect| place.height() < 30.0 && place.contains(option);
            window.focused_place().is_some_and(is_option)
        });
    }

    #[track_caller]
    fn move_focus_to_page_button(&mut self, action: Action) {
        let mut buttons = self.app.shown_buttons.iter();
        let id = buttons
            .find(|button| button.action == action && button.area == Area::Page)
            .expect("a button")
            .id;
        self.press_tab_until(action.label(), |window| window.focused_id() == Some(id));
    }

    #[track_caller]
    fn move_focus_to_sample_scroll_view(&mut self) {
        self.press_tab_until("the scroll view", |window| {
            let page = window.app.visible_page.expect("the window shows the page");
            // The scroll view of the page starts at the edge of the page.
            let is_sample =
                |place: Rect| place.height() > 100.0 && place.left() > page.left() + 1.0;
            window.focused_place().is_some_and(is_sample)
        });
    }

    fn do_step(&mut self, step: Step) {
        match step {
            Step::Key(key, modifiers) => self.press(key, modifiers),
            Step::HeldKey {
                key,
                press_event_count,
            } => {
                for index in 0..press_event_count {
                    self.run(vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: index > 0,
                        modifiers: Modifiers::NONE,
                    }]);
                }
                self.run_with_requested_frames(vec![key_event(key, false, Modifiers::NONE)]);
            }
            Step::Letter(key, letter) => self.press_letter(key, letter),
            Step::Alt => self.tap_alt(),
            Step::CommandFromSearch(action) => self.run_from_search(action),
            Step::CommandFromSystem(action) => {
                self.request_command(&action.id());
                self.run_with_requested_frames(Vec::new());
            }
            Step::FrameCommand(id) => {
                self.request_command(id);
                self.run_with_requested_frames(Vec::new());
            }
            Step::Reply {
                wrapped_index_from_newest,
                reply,
            } => self.reply_to_pending_offer(wrapped_index_from_newest, reply),
            Step::HoldButton {
                place,
                button,
                modifiers,
                drag,
            } => {
                let start = self.point(place);
                self.hold_button_with(start, start + drag, button, modifiers);
            }
            Step::HoldButtonAgain => {
                if let Some(Press { start, .. }) = self.last_press {
                    self.hold_button(start, start, PointerButton::Primary);
                }
            }
            Step::PressInUnfocusedWindow(place) => {
                let point = self.point(place);
                self.has_focus = true;
                self.run(vec![Event::WindowFocused(true)]);
                self.hold_button(point, point, PointerButton::Primary);
            }
            Step::Wheel { place, lines_up } => {
                self.turn_wheel_up_above(self.point(place), lines_up);
            }
            Step::Wait => {
                self.time_secs += 1.2;
                self.run_with_requested_frames(Vec::new());
            }
            Step::ChangeConfig(config) => self.set_config(config),
            Step::LoseWindowFocus => self.set_window_focus(false),
            Step::GainWindowFocus => self.set_window_focus(true),
        }
    }

    fn can_scroll_hide_focus(&self, step: Step) -> bool {
        match step {
            Step::Wheel { .. } => true,
            // In the sidebar, these keys move the view and keep the current row. Thus the current
            // row can go out of the view. The table and the list in the bin do not use the keys.
            Step::Key(Key::Home | Key::End | Key::PageDown | Key::PageUp, _)
            | Step::HeldKey {
                key: Key::PageDown, ..
            } => self.focused_id() == Some(view_list_id()),
            _ => false,
        }
    }

    fn can_press_hide_focus(&self, point: Pos2) -> bool {
        // An open menu or an open dialog takes each press, so no control below it reacts.
        let order = if self.has_menu_or_search() {
            Order::Foreground
        } else if self.has_layer(Order::Middle) {
            Order::Middle
        } else {
            Order::Background
        };
        let appearance = style::appearance(&self.ctx);
        let scrollbar_width = appearance.length(Length::SizeScrollbar);
        // A scrollbar and the background of an overlay react to the mouse and cannot have the
        // focus. The background is wider than a scrollbar.
        let is_scrollbar = |control: &WidgetRect| {
            control.sense == Sense::CLICK | Sense::DRAG
                && control.rect.size().min_elem() < scrollbar_width + MAX_CUT_POINTS
        };
        let is_scrollbar_pressed = self.visible_mouse_controls().iter().any(|control| {
            control.layer_id.order == order
                && is_scrollbar(control)
                && control.interact_rect.contains(point)
        });
        if is_scrollbar_pressed {
            return true;
        }
        // A dialog has no list.
        if order != Order::Background {
            return false;
        }
        // A double press needs the same row below the mouse two times, so a pressed row does not
        // move, also if the view cuts it off.
        let app = &self.app;
        self.has_cut_row_at(point, notes::table_id(), &app.notes.table)
            || self.has_cut_row_at(point, notes::bin_list_id(), &app.notes.bin_list)
            || self.has_cut_row_at(point, view_list_id(), &app.view_list)
    }

    fn has_cut_row_at<K: RowKey>(&self, point: Pos2, id: Id, list: &ListState<K>) -> bool {
        let row_height = style::appearance(&self.ctx).length(Length::SizeRow);
        let is_cut = |place: &Rect| place.height() < row_height - MAX_CUT_POINTS;
        // A list that the last frame did not show keeps the places of its rows.
        self.place_of(id).is_some()
            && list
                .visible_row_at(&self.ctx, point)
                .is_some_and(|(_, visible_part)| is_cut(visible_part))
    }

    fn is_focus_on_list(&self) -> bool {
        let lists = [notes::table_id(), notes::bin_list_id(), view_list_id()];
        self.focused_id().is_some_and(|id| lists.contains(&id))
    }

    fn must_scroll_back_to_focus(&self, step: Step) -> bool {
        if !self.is_focus_on_list() {
            return matches!(
                step,
                Step::Key(..) | Step::HeldKey { .. } | Step::Letter(..)
            );
        }
        // A list in which the user can select only one row uses an arrow key only without
        // `Shift` and `Ctrl`. The table uses no arrow key if the user can select none of its
        // rows.
        let is_table = self.focused_id() == Some(notes::table_id());
        let has_rows = !is_table || self.app.notes.has_selectable_note();
        match step {
            Step::Key(Key::Tab, modifiers) => !modifiers.ctrl,
            Step::Key(Key::ArrowDown | Key::ArrowUp, modifiers) => {
                has_rows && (is_table || modifiers.is_none())
            }
            Step::HeldKey { key, .. } => match key {
                Key::Tab => true,
                Key::ArrowDown | Key::ArrowUp => has_rows,
                _ => false,
            },
            _ => false,
        }
    }

    fn has_layer(&self, order: Order) -> bool {
        self.ctx.memory(|memory| {
            let layers = memory.areas().visible_layer_ids();
            layers.into_iter().any(|layer| layer.order == order)
        })
    }

    fn has_menu_or_search(&self) -> bool {
        self.has_layer(Order::Foreground)
    }

    // After a frame, `Context::read_response` gives the place in the pass before that frame.
    fn place_of(&self, id: Id) -> Option<Rect> {
        self.ctx.viewport(|viewport| {
            let widgets = &viewport.prev_pass.widgets;
            widgets.get(id).map(|widget| widget.rect)
        })
    }

    fn focused_place(&self) -> Option<Rect> {
        self.place_of(self.focused_id()?)
    }

    fn focus_rings(&self) -> impl Iterator<Item = FocusRing> {
        let appearance = style::appearance(&self.ctx);
        let width = appearance.length(Length::LineFocus);
        let colors = [Role::AccentBorder, Role::OnAccent].map(|role| style::color(&self.ctx, role));
        let is_ring = move |stroke_width: f32, color: Color32| {
            (stroke_width - width).abs() < 0.01 && colors.contains(&color)
        };
        let area = self.window_area();
        self.shapes.iter().filter_map(move |shape| {
            let full = match &shape.shape {
                Shape::Rect(rect) if is_ring(rect.stroke.width, rect.stroke.color) => {
                    match rect.stroke_kind {
                        StrokeKind::Inside => rect.rect,
                        StrokeKind::Middle => rect.rect.expand(width / 2.0),
                        StrokeKind::Outside => rect.rect.expand(width),
                    }
                }
                Shape::Circle(circle) if is_ring(circle.stroke.width, circle.stroke.color) => {
                    Rect::from_center_size(circle.center, Vec2::splat(2.0 * circle.radius))
                }
                _ => return None,
            };
            Some(FocusRing {
                full,
                clip: shape.clip_rect.intersect(area),
            })
        })
    }

    fn focus_error(&self) -> Option<String> {
        if self.repaint_delay.is_zero() {
            return Some("the window asks for frames without an end".to_owned());
        }
        let Some(id) = self.focused_id() else {
            return Some("no control has the focus".to_owned());
        };
        let Some(control) = self.focused_place() else {
            return Some(format!("the window does not have {id:?}"));
        };
        // The ring of a row is in its list. Each other ring is around its control or inside it.
        // The pictures of the states also show rings, so we count only the rings at the control.
        let place = control.expand(MAX_FOCUS_RING_OUTSET_POINTS);
        let width = self.window_area().width();
        // A scroll view does not react to a press of the mouse. Its ring is inside its edge, and
        // the page can also show the ring of a picture there.
        let is_scroll_view = self.ctx.viewport(|viewport| {
            let widget = viewport.prev_pass.widgets.get(id);
            widget.is_some_and(|widget| !widget.sense.interactive())
        });
        let is_visible = |ring: FocusRing| {
            if id == notes::table_id() {
                // The header row of the table stays at the top of the page and can cover a row.
                // The response of the table is the part below it.
                let ring = ring.with_clip_below(control.top());
                return place.contains_rect(ring.visible())
                    && ring.is_visible_as_far_as_possible(width);
            }
            if is_scroll_view {
                let is_at_edge = control.expand(1.0).contains_rect(ring.full)
                    && ring.full.expand(1.0).contains_rect(control);
                return is_at_edge && ring.is_visible_as_far_as_possible(width);
            }
            // The ring of a text input is also around its icon button.
            let is_around = ring.full.contains_rect(control) && ring.full.height() < place.height();
            (place.contains_rect(ring.full) || is_around)
                && ring.is_visible_as_far_as_possible(width)
        };
        if self.focus_rings().any(is_visible) {
            return None;
        }
        let rings: Vec<_> = self
            .focus_rings()
            .filter(|ring| place.intersects(ring.full))
            .collect();
        Some(format!("{id:?} at {control:?} has the rings {rings:?}"))
    }

    fn is_input_ring_cut_by_caret_scroll(&self) -> bool {
        // A key that changes the text or the place of the caret in a text input also moves the
        // view to the caret (`TextEdit` of egui). In a dialog whose view is lower than the focus
        // ring, this scroll can cut off a part of the ring. For example, the letter `/` in the
        // form of the export shows a message. In a window of 151 x 159 points at 100 %, the view
        // is then 23 points high and shows 22 points of the ring.
        let Some((id, control)) = self.focused_id().zip(self.focused_place()) else {
            return false;
        };
        let is_input = TextEditState::load(&self.ctx, id).is_some();
        let fills_view_almost = |ring: FocusRing| {
            // The border of the dialog has the same color as the ring.
            let is_ring = ring.full.contains_rect(control)
                && ring.full.height() < control.expand(MAX_FOCUS_RING_OUTSET_POINTS).height();
            is_ring
                && ring.full.height() > ring.clip.height()
                && ring.visible().height() > ring.clip.height() - MAX_CARET_SCROLL_CUT_POINTS
        };
        is_input && self.has_layer(Order::Middle) && self.focus_rings().any(fills_view_almost)
    }

    #[track_caller]
    fn check_focus_ring_visible(&self, case: &str) {
        if let Some(error) = self.focus_error() {
            panic!("{case}: {error}");
        }
    }
}

#[derive(Debug)]
struct StartState {
    config: WindowConfig,
    note_count: usize,
    delete_command_count: usize,
    view: View,
}

struct FailedStep {
    index: usize,
    error: String,
}

impl StartState {
    fn window(&self) -> Window {
        let size = (self.config.size_points, self.config.scale);
        let mut window = Window::with_note_count(size, self.note_count);
        for _ in 0..self.delete_command_count {
            window.command(Action::Delete);
        }
        window.set_config(self.config);
        window.open(self.view);
        window.press(Key::Tab, Modifiers::NONE);
        window
    }

    fn first_failure(&self, steps: &[Step]) -> Option<FailedStep> {
        let mut window = self.window();
        let mut hidden_focus = None;
        let mut focus_after_caret_key = None;
        for (index, step) in steps.iter().enumerate() {
            let is_possible = if window.has_focus {
                !step.gives_window_focus()
            } else {
                step.is_possible_without_window_focus()
            };
            if !is_possible {
                continue;
            }
            let can_scroll_hide_focus = window.can_scroll_hide_focus(*step);
            window.do_step(*step);
            let can_hide_focus = match step {
                Step::HoldButton { .. }
                | Step::HoldButtonAgain
                | Step::PressInUnfocusedWindow(_) => {
                    let press = window.last_press.as_ref();
                    press.is_some_and(|press| press.can_hide_focus)
                }
                _ => can_scroll_hide_focus,
            };
            if step.can_move_caret() {
                focus_after_caret_key = window.focused_id();
            } else if matches!(step, Step::Key(..) | Step::HeldKey { .. }) {
                focus_after_caret_key = None;
            }
            // A menu shows its current item and no focus ring.
            if window.has_menu_or_search() || !window.has_focus {
                if can_hide_focus {
                    hidden_focus = window.focused_id();
                }
                continue;
            }
            let focused = window.focused_id();
            let Some(error) = window.focus_error() else {
                hidden_focus = None;
                continue;
            };
            if focus_after_caret_key == focused && window.is_input_ring_cut_by_caret_scroll() {
                continue;
            }
            let stays_hidden = hidden_focus == focused && !window.must_scroll_back_to_focus(*step);
            if focused.is_none() || !(can_hide_focus || stays_hidden) {
                let page = window.app.page;
                let has_dialog = window.has_layer(Order::Middle);
                let error = format!("{page:?}, dialog: {has_dialog}: {error}");
                return Some(FailedStep { index, error });
            }
            hidden_focus = focused;
        }
        None
    }

    fn without_unnecessary_steps(&self, mut steps: Vec<Step>, failure: FailedStep) -> String {
        let mut error = failure.error;
        steps.truncate(failure.index + 1);
        for index in (0..steps.len()).rev() {
            let mut fewer = steps.clone();
            fewer.remove(index);
            if let Some(failure) = self.first_failure(&fewer) {
                steps = fewer;
                error = failure.error;
            }
        }
        format!("{self:?}, {steps:?}: {error}")
    }
}

fn check_random_steps(round: usize) -> Result<(), String> {
    let mut random = RepeatableRandom(104_729 * (round as u32 + 1) + 13);
    let note_count = random.choose(&[0, 5, 12, 20]);
    let start = StartState {
        config: random.window_config(),
        note_count,
        delete_command_count: random.choose(&[0, 0, 4, 11]).min(note_count),
        view: random.choose(&View::ALL),
    };
    let steps = random.steps();
    match start.first_failure(&steps) {
        None => Ok(()),
        Some(failure) => {
            let failure = start.without_unnecessary_steps(steps, failure);
            Err(format!("round {round}, {failure}"))
        }
    }
}

#[test]
fn given_random_steps_when_done_then_focus_on_the_screen() {
    let errors: Vec<_> = (0..ROUND_COUNT)
        .filter_map(|round| check_random_steps(round).err())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn given_table_with_a_low_current_row_when_its_view_opened_again_then_row_visible() {
    // The lowest window shows no row at the start of the page.
    let cases = WINDOWS_LOWER_THAN_TABLE[1..].iter().map(|size| (*size, 5));
    let more_notes = (vec2(640.0, 330.0), Scale::Percent100);
    for (size, count) in cases.chain([(more_notes, 6)]) {
        for row in 1..4 {
            let mut window = Window::with_note_count(size, count);
            window.open(View::Lists);
            let id = window.app.notes.all()[row].id;
            window.app.notes.table.select(id);
            window.move_focus_to_table();
            window.run_from_search(Action::OpenView(View::Dialogs));
            let case = format!("{size:?}, {count} notes, row {row}");
            window.check_focus_on_text("Export…");
            window.run_from_search(Action::OpenView(View::Lists));
            assert_eq!(window.focused_id(), Some(notes::table_id()), "{case}");
            window.check_selected_row_visible(&case);
            window.check_focus_ring_visible(&case);
        }
    }
}

#[test]
fn given_high_table_when_deleted_note_comes_back_then_current_row_visible() {
    for size in WINDOWS_LOWER_THAN_TABLE {
        for row in 0..3 {
            for is_from_notification in [true, false] {
                let mut window = Window::with_note_count(size, 5);
                window.open(View::Lists);
                window.move_focus_to_table();
                for _ in 0..row {
                    window.press(Key::ArrowDown, Modifiers::NONE);
                }
                window.run_from_search(Action::Delete);
                let case = format!("{size:?}, row {row}, notification: {is_from_notification}");
                window.check_selected_row_visible(&case);
                if is_from_notification {
                    window.reply_to_newest_offer(Reply::Undo);
                } else {
                    window.run_from_search(Action::Restore);
                }
                assert_eq!(window.note_names().len(), 5);
                window.check_selected_row_visible(&case);
                window.check_focus_ring_visible(&case);
            }
        }
    }
}

#[test]
fn given_sorted_table_when_copy_comes_above_the_current_row_then_row_visible() {
    let mut window = Window::with_note_count(WINDOWS_LOWER_THAN_TABLE[0], 5);
    window.open(View::Lists);
    window.move_focus_to_table();
    window.press(Key::Tab, Modifiers::SHIFT);
    window.press(Key::Space, Modifiers::NONE);
    window.move_focus_to_table();
    window.press(Key::ArrowDown, Modifiers::NONE);
    window.press(Key::ArrowDown, Modifiers::NONE);
    let row = window.visible_part_of_selected_row();
    window.do_step(Step::CommandFromSystem(Action::Duplicate));
    assert_eq!(window.note_names().len(), 6);
    window.check_selected_row_visible(&format!("the row was at {row:?}"));
}

#[test]
fn given_sidebar_moved_with_the_wheel_when_it_gets_the_focus_then_row_of_the_view_visible() {
    let mut window = Window::new(vec2(700.0, 400.0));
    window.move_focus_to("Duplicate");
    window.turn_wheel_up_at(0.1, -20.0);
    assert!(!window.has_text("Buttons"));
    window.press(Key::Tab, Modifiers::CTRL);
    assert_eq!(window.focused_id(), Some(view_list_id()));
    window.check_focus_ring_visible("the list of the views");
}

#[test]
fn given_menu_row_with_the_focus_when_count_ends_then_escape_gives_the_focus_to_a_button() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::ProgressBars);
    window.move_focus_to("Count the words");
    window.press(Key::Space, Modifiers::NONE);
    window.check_focus_on_text("Stop the count");
    window.tap_alt();
    window.check_focus_on_text("Gallery");
    window.wait(Duration::from_secs(2));
    window.check_focus_on_text("Gallery");
    window.press(Key::Escape, Modifiers::NONE);
    window.check_focus_on_text("Count the words");
    window.check_focus_ring_visible("the end of the count");
}

#[test]
fn given_menu_row_with_the_focus_when_export_started_then_focus_on_the_name() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.move_focus_to("Duplicate");
    window.tap_alt();
    window.press(Key::ArrowRight, Modifiers::NONE);
    window.press(Key::ArrowDown, Modifiers::NONE);
    window.press(Key::ArrowDown, Modifiers::NONE);
    window.press(Key::Enter, Modifiers::NONE);
    assert!(window.has_text("Export the notes"));
    window.check_focus_on_text("Notes");
    window.press(Key::Escape, Modifiers::NONE);
    window.check_focus_on_text("Duplicate");
}

#[test]
fn given_column_title_with_the_focus_when_note_added_then_view_stays_at_the_new_note() {
    let mut window = Window::with_note_count(WINDOWS_LOWER_THAN_TABLE[0], 20);
    window.open(View::Lists);
    window.move_focus_to_table();
    window.press(Key::Tab, Modifiers::SHIFT);
    window.do_step(Step::CommandFromSystem(Action::New));
    window.check_selected_row_visible("the new note");
    window.check_focus_ring_visible("the title");
}

#[test]
fn given_radio_group_moved_out_of_the_view_when_arrow_pressed_then_option_visible() {
    let mut window = Window::with_note_count(WINDOWS_LOWER_THAN_TABLE[2], 5);
    window.move_focus_to_radio_group();
    window.turn_wheel_up_at(0.75, -20.0);
    assert!(window.focus_error().is_some());
    window.press(Key::ArrowUp, Modifiers::NONE);
    window.check_focus_ring_visible("the option");
}

#[test]
fn given_control_moved_out_of_the_view_when_sidebar_gives_the_focus_back_then_visible() {
    let mut window = Window::with_note_count(WINDOWS_LOWER_THAN_TABLE[4], 5);
    window.move_focus_to_radio_group();
    window.turn_wheel_up_at(0.75, -20.0);
    assert!(window.focus_error().is_some());
    // In a narrow window, the sidebar takes the place of the page.
    window.do_step(Step::FrameCommand("sidebar"));
    assert_eq!(window.focused_id(), Some(view_list_id()));
    window.do_step(Step::FrameCommand("sidebar"));
    window.check_focus_on_text("Small");
    window.check_focus_ring_visible("the option");
}

#[test]
fn given_about_page_when_view_opened_then_focus_on_the_screen() {
    let mut window = Window::with_note_count(WINDOWS_LOWER_THAN_TABLE[4], 5);
    window.open(View::TextStyles);
    window.press(Key::Tab, Modifiers::NONE);
    window.do_step(Step::FrameCommand("about"));
    window.press(Key::Tab, Modifiers::SHIFT);
    // The frame gives the focus to the scroll view of the page. The new view does not scroll, but
    // the scroll view keeps the focus.
    window.do_step(Step::CommandFromSystem(Action::OpenView(View::Bin)));
    window.check_focus_ring_visible("the bin");
}

#[test]
fn given_menu_row_with_the_focus_when_count_starts_then_escape_gives_the_focus_to_a_button() {
    let mut window = Window::new(WIDE_WINDOW_POINTS);
    window.open(View::Tabs);
    window.move_focus_to("Count the words");
    window.tap_alt();
    window.do_step(Step::CommandFromSystem(Action::CountWords));
    window.check_focus_on_text("Gallery");
    window.press(Key::Escape, Modifiers::NONE);
    window.check_focus_ring_visible("the start of the count");
}

#[test]
fn given_low_window_when_export_opened_then_focus_ring_of_the_name_visible() {
    #[derive(Debug, Clone, Copy)]
    enum Way {
        Search,
        Launcher,
        Mouse,
        Keyboard,
        MenuRowAfterAlt,
    }
    for size in LOWEST_WINDOWS {
        for way in [
            Way::Search,
            Way::Launcher,
            Way::Mouse,
            Way::Keyboard,
            Way::MenuRowAfterAlt,
        ] {
            let mut window = Window::with_note_count(size, 5);
            window.open(View::Dialogs);
            window.move_focus_to_page_button(Action::Export);
            match way {
                Way::Search => window.run_from_search(Action::Export),
                Way::Launcher => window.run_from_launcher(Action::Export),
                Way::Mouse => {
                    let button = window.text_place("Export…").center();
                    window.hold_button(button, button, PointerButton::Primary);
                }
                Way::Keyboard => window.press(Key::Space, Modifiers::NONE),
                Way::MenuRowAfterAlt => {
                    window.tap_alt();
                    window.do_step(Step::CommandFromSystem(Action::Export));
                }
            }
            let case = format!("{size:?}, {way:?}");
            // If the view of the dialog shows no part of the input, the view has the focus.
            if window.has_text("Notes") {
                window.check_focus_on_text("Notes");
            }
            window.check_focus_ring_visible(&case);
            window.press_letter(Key::A, "a");
            window.check_focus_ring_visible(&format!("{case}, after a letter"));
        }
    }
}

#[test]
fn given_export_form_when_window_gets_lower_then_focus_ring_visible() {
    for (size, scale) in LOWEST_WINDOWS {
        for stop in 0..5 {
            let mut window = Window::with_note_count((vec2(size.x, 500.0), scale), 5);
            window.run_from_search(Action::Export);
            for _ in 0..stop {
                window.press(Key::Tab, Modifiers::NONE);
            }
            window.resize_without_window_focus(size, scale);
            window.check_focus_ring_visible(&format!("{size:?}, {scale:?}, stop {stop}"));
        }
    }
}

#[test]
fn given_list_in_the_bin_when_status_line_shown_or_note_restored_then_current_row_visible() {
    let sizes = LOWEST_WINDOWS.map(|size| (size, 5));
    let more_notes = [(vec2(636.0, 354.0), 12), (vec2(1000.0, 500.0), 20)];
    let more_notes = more_notes.map(|(size, count)| ((size, Scale::Percent100), count));
    for (size, count) in sizes.into_iter().chain(more_notes) {
        for row in (0..count - 1).step_by(count / 5) {
            for is_restored in [true, false] {
                let mut window = Window::with_note_count(size, count);
                window.do_step(Step::CommandFromSystem(Action::ToggleStatusLine));
                for _ in 1..count {
                    window.do_step(Step::CommandFromSystem(Action::Delete));
                }
                window.open(View::Bin);
                window.press_tab_until("the list in the bin", |window| {
                    window.focused_id() == Some(notes::bin_list_id())
                });
                for _ in 0..row {
                    window.press(Key::ArrowDown, Modifiers::NONE);
                }
                if is_restored {
                    window.set_reply(0, Reply::Undo);
                    window.do_step(Step::Wait);
                    assert_eq!(window.note_names().len(), 2);
                } else {
                    window.run_from_launcher(Action::ToggleStatusLine);
                }
                window.check_focus_ring_visible(&format!(
                    "{size:?}, {count} notes, row {row}, restored: {is_restored}"
                ));
            }
        }
    }
}

#[test]
fn given_list_with_the_focus_when_menu_row_appears_then_current_row_visible() {
    for scale in [Scale::Percent100, Scale::Percent150] {
        let (size, base) = (vec2(400.0, 260.0), Base::Light);
        let config = |menu_row| WindowConfig {
            size_points: size,
            scale,
            base,
            menu_row,
        };
        for row in 1..7 {
            let mut window = Window::with_note_count((size, scale), 8);
            window.set_config(config(MenuRowMode::AfterAlt));
            window.open(View::Lists);
            window.move_focus_to_table();
            for _ in 0..row {
                window.press(Key::ArrowDown, Modifiers::NONE);
            }
            window.set_config(config(MenuRowMode::Always));
            window.check_focus_ring_visible(&format!("{scale:?}, row {row}"));
        }
    }
}

#[test]
fn given_table_without_a_selectable_note_when_page_gets_lower_then_focus_ring_visible() {
    for (size, scale) in LOWEST_WINDOWS {
        for is_empty in [true, false] {
            let mut window = Window::with_note_count((vec2(size.x, 700.0), scale), 5);
            window.open(View::Lists);
            window.move_focus_to_table();
            if is_empty {
                window.do_step(Step::CommandFromSystem(Action::DeleteAll));
                window.press(Key::Tab, Modifiers::NONE);
                window.press(Key::Space, Modifiers::NONE);
            } else {
                for _ in 0..4 {
                    window.do_step(Step::CommandFromSystem(Action::Delete));
                }
            }
            assert_eq!(window.note_names().len(), usize::from(!is_empty));
            let case = format!("{size:?}, {scale:?}, empty: {is_empty}");
            window.resize_without_window_focus(size, scale);
            window.check_focus_ring_visible(&case);
            window.do_step(Step::CommandFromSystem(Action::ToggleStatusLine));
            window.press(Key::Tab, Modifiers::SHIFT);
            window.move_focus_to_table();
            window.run_from_launcher(Action::ToggleStatusLine);
            window.check_focus_ring_visible(&format!("{case}, status line"));
        }
    }
}

#[test]
fn given_high_table_when_all_selected_notes_deleted_then_focus_ring_visible() {
    let sizes = LOWEST_WINDOWS.map(|size| (size, 5));
    let more_notes = ((vec2(636.0, 354.0), Scale::Percent100), 12);
    for (size, count) in sizes.into_iter().chain([more_notes]) {
        let mut window = Window::with_note_count(size, count);
        window.open(View::Lists);
        window.move_focus_to_table();
        for _ in 0..count {
            window.press(Key::ArrowUp, Modifiers::NONE);
        }
        for _ in 0..count {
            window.press(Key::ArrowDown, Modifiers::SHIFT);
        }
        window.run_from_launcher(Action::Delete);
        assert_eq!(window.note_names(), ["Template"]);
        window.check_focus_ring_visible(&format!("{size:?}, {count} notes"));
    }
}

#[test]
fn given_settings_when_window_gets_lower_then_focus_ring_of_reset_visible() {
    for (size, scale) in LOWEST_WINDOWS {
        let mut window = Window::with_note_count((vec2(size.x, 400.0), scale), 5);
        window.press(Key::Comma, Modifiers::CTRL);
        window.move_focus_to("Completed part of the work");
        window.press(Key::Space, Modifiers::NONE);
        window.move_focus_to("Reset");
        window.resize_without_window_focus(size, scale);
        window.check_focus_ring_visible(&format!("{size:?}, {scale:?}"));
    }
}

#[test]
fn given_toggle_with_the_focus_when_status_line_pressed_then_focus_ring_visible() {
    for scale in [Scale::Percent100, Scale::Percent150, Scale::Percent200] {
        for height in (160..=260).step_by(10) {
            let mut window = Window::with_note_count((vec2(640.0, height as f32), scale), 5);
            window.do_step(Step::CommandFromSystem(Action::ToggleStatusLine));
            window.open(View::Toggles);
            window.move_focus_to("Completed part of the work");
            let toggle = window.text_place("Status line").center();
            window.hold_button(toggle, toggle, PointerButton::Primary);
            assert!(window.app.has_status_line);
            window.check_focus_ring_visible(&format!("{height} points, {scale:?}"));
        }
    }
}

#[test]
fn given_input_that_the_page_cuts_off_when_pressed_then_focus_ring_visible_after_the_release() {
    let mut cut_count = 0;
    for height in (160..=260).step_by(4) {
        let mut window = Window::new(vec2(640.0, height as f32));
        window.open(View::TextInputs);
        let label = window.text_place("Name of a new note");
        let input = pos2(label.center().x, label.bottom() + 8.0);
        let page = window.app.visible_page.expect("the window shows the page");
        if !page.contains(input) {
            continue;
        }
        window.hold_button(input, input, PointerButton::Primary);
        window.check_focus_ring_visible(&format!("{height} points"));
        cut_count += usize::from(label.bottom() + 28.0 > page.bottom());
    }
    assert!(cut_count > 0, "no window cuts off the input");
}

#[test]
fn given_export_form_in_a_narrow_window_when_confirmed_then_focus_ring_visible() {
    // In some of these windows, the message of the command makes the title a part of the view.
    for height in (180..=240).step_by(4) {
        let size = vec2(115.0, height as f32);
        let mut window = Window::with_note_count((size, Scale::Percent100), 5);
        window.run_from_search(Action::Export);
        window.press(Key::Enter, Modifiers::NONE);
        window.check_focus_ring_visible(&format!("{height} points"));
    }
}

#[test]
fn given_format_moved_out_of_the_view_when_press_closes_its_list_then_focus_ring_visible() {
    let mut window = Window::with_note_count((vec2(115.0, 386.0), Scale::Percent100), 5);
    window.run_from_search(Action::Export);
    window.press(Key::Tab, Modifiers::NONE);
    window.turn_wheel_up_at(0.75, 3.0);
    window.press(Key::Space, Modifiers::NONE);
    assert!(window.has_menu_or_search());
    window.turn_wheel_up_at(0.75, -20.0);
    let beside_list = pos2(99.0, 131.0);
    window.hold_button(beside_list, beside_list, PointerButton::Primary);
    assert!(!window.has_menu_or_search());
    window.check_focus_ring_visible("the format");
}

#[test]
fn given_export_form_above_the_table_when_window_gets_lower_then_focus_ring_visible() {
    // A title of the table has its ring inside. The input of the form has it outside.
    let mut window = Window::with_note_count((vec2(640.0, 160.0), Scale::Percent200), 5);
    window.open(View::Lists);
    window.run_from_search(Action::Export);
    window.resize(vec2(640.0, 330.0), Scale::Percent200);
    window.resize(vec2(640.0, 200.0), Scale::Percent100);
    window.check_focus_ring_visible("the form");
}

#[test]
fn given_input_that_fills_the_page_when_scale_makes_its_ring_larger_then_ring_visible() {
    let mut window = Window::with_note_count((vec2(115.0, 400.0), Scale::Percent100), 5);
    window.open(View::Checkboxes);
    window.press(Key::Tab, Modifiers::NONE);
    window.run_from_search(Action::OpenView(View::TextInputs));
    let size = vec2(640.0, 160.0);
    window.resize(size, Scale::Percent100);
    window.check_focus_ring_visible("100 %");
    window.resize(size, Scale::Percent125);
    window.check_focus_ring_visible("125 %");
}

#[test]
fn given_table_without_a_selectable_note_when_notes_restored_then_current_row_visible() {
    for size in LOWEST_WINDOWS {
        let mut window = Window::with_note_count(size, 5);
        window.open(View::Lists);
        window.move_focus_to_table();
        for _ in 0..4 {
            window.do_step(Step::CommandFromSystem(Action::Delete));
        }
        window.do_step(Step::CommandFromSystem(Action::Restore));
        assert_eq!(window.note_names().len(), 5);
        window.check_focus_ring_visible(&format!("{size:?}"));
    }
}

#[test]
fn given_hidden_row_of_the_sidebar_when_press_gives_the_sidebar_the_focus_then_row_visible() {
    let mut window = Window::new(vec2(640.0, 330.0));
    window.open(View::Lists);
    window.move_focus_to_table();
    window.turn_wheel_up_at(0.1, 20.0);
    assert!(!window.has_text("Lists"));
    let tab = window.text_place("Rules").center();
    window.hold_button(tab, tab, PointerButton::Primary);
    assert_eq!(window.focused_id(), Some(view_list_id()));
    window.check_focus_ring_visible("the tab");
}

#[test]
fn given_hidden_scroll_view_that_is_higher_than_the_page_when_key_pressed_then_part_visible() {
    let mut window = Window::with_note_count((vec2(640.0, 160.0), Scale::Percent100), 5);
    window.open(View::Scrollbars);
    window.move_focus_to_sample_scroll_view();
    window.turn_wheel_up_at(0.9, -20.0);
    assert!(window.focus_error().is_some());
    window.press(Key::ArrowUp, Modifiers::NONE);
    window.check_focus_ring_visible("the scroll view");
}

#[test]
fn given_hidden_current_row_when_locked_note_pressed_then_current_row_visible() {
    let mut window = Window::with_note_count((vec2(640.0, 260.0), Scale::Percent100), 12);
    let first = window.app.notes.all()[0].id;
    window.app.notes.table.select(first);
    window.open(View::Lists);
    window.press(Key::Tab, Modifiers::NONE);
    assert_ne!(window.focused_id(), Some(notes::table_id()));
    window.turn_wheel_up_at(0.75, -2.0);
    assert_eq!(window.visible_part_of_selected_row(), None);
    let locked = window.text_place("Template").center();
    window.hold_button(locked, locked, PointerButton::Primary);
    assert_eq!(window.focused_id(), Some(notes::table_id()));
    window.check_selected_row_visible("a press on a locked note");
}

#[test]
fn given_row_that_the_page_cuts_off_when_pressed_then_row_stays_for_a_second_press() {
    // The page cuts off the sixth row. The user cannot select the fifth one.
    let mut window = Window::with_note_count((vec2(640.0, 350.0), Scale::Percent100), 12);
    let first = window.app.notes.all()[0].id;
    window.app.notes.table.select(first);
    window.open(View::Lists);
    window.press(Key::Tab, Modifiers::NONE);
    assert_ne!(window.focused_id(), Some(notes::table_id()));
    let rows = window.app.notes.table.visible_rows();
    let row = rows.last().expect("a visible row").1;
    assert!(
        row.height() < ROW_HEIGHT_POINTS - MAX_PLACE_ERROR_POINTS,
        "the page does not cut off {row:?}"
    );
    window.hold_button(row.center(), row.center(), PointerButton::Primary);
    assert_eq!(window.focused_id(), Some(notes::table_id()));
    assert_eq!(window.visible_part_of_selected_row(), Some(row));
}

#[test]
fn given_first_pixel_of_a_cut_row_when_pressed_then_row_stays_for_a_second_press() {
    let mut cut_count = 0;
    for &scale in Scale::ALL {
        // The places of the rows have rounding errors that depend on the offset of the page.
        for pixels in 0..24 {
            let case = format!("{scale:?}, {pixels}");
            let mut window = Window::with_note_count((vec2(640.0, 350.0), scale), 14);
            let first = window.app.notes.all()[0].id;
            window.app.notes.table.select(first);
            window.open(View::Lists);
            window.press(Key::Tab, Modifiers::NONE);
            let line_points = window
                .ctx
                .options(|options| options.input_options.line_scroll_speed);
            window.turn_wheel_up_at(0.75, -pixels as f32 / scale.factor() / line_points);
            let (id, row) = *window.app.notes.table.visible_rows().last().unwrap();
            let mut notes = window.app.notes.all().iter();
            let is_locked = notes.any(|note| note.id == id && note.is_locked);
            if is_locked || row.height() > ROW_HEIGHT_POINTS - MAX_PLACE_ERROR_POINTS {
                continue;
            }
            cut_count += 1;
            let first_pixel = pos2(row.center().x, row.top());
            window.hold_button(first_pixel, first_pixel, PointerButton::Primary);
            let selected = window.app.notes.selected().map(|note| note.id);
            assert_eq!(selected.collect::<Vec<_>>(), [id], "{case}");
            let selected_row = window.visible_part_of_selected_row();
            let selected_row = selected_row.expect("the page shows the pressed row");
            let distance = (selected_row.top() - row.top()).abs();
            assert!(distance < 0.01, "{case}: the row moved by {distance}");
        }
    }
    assert!(cut_count > 40, "the page cuts off only {cut_count} rows");
}

#[test]
fn given_scroll_view_around_a_picture_when_it_has_the_focus_then_its_own_ring_visible() {
    let mut window = Window::with_scale(vec2(1000.0, 330.0), Scale::Percent100);
    window.open(View::Checkboxes);
    let page = window.page_area();
    window.press_tab_until("the scroll view", |window| {
        let place = window.focused_place().expect("the control with the focus");
        place.expand(1.0).contains_rect(page) && page.expand(1.0).contains_rect(place)
    });
    window.press(Key::End, Modifiers::NONE);
    let has_picture = window.focus_rings().any(|ring| {
        page.contains_rect(ring.visible())
            && ring.is_visible_as_far_as_possible(1000.0)
            && ring.full.height() < ROW_HEIGHT_POINTS
    });
    assert!(has_picture, "the page shows no picture with a ring");
    window.check_focus_ring_visible("the scroll view");
}

#[test]
fn given_each_view_when_sidebar_with_the_focus_disappears_then_focus_ring_visible() {
    // Some pages have no control that is visible at their start, but they have a scrollbar.
    let size = vec2(640.0, 354.0);
    let narrow = vec2(312.0, 354.0);
    let scale = Scale::Percent100;
    for view in View::ALL {
        for is_resized in [true, false] {
            let mut window = Window::with_note_count((size, scale), 5);
            window.open(view);
            window.press_tab_until("the sidebar", |window| {
                window.focused_id() == Some(view_list_id())
            });
            if is_resized {
                window.resize_without_window_focus(narrow, scale);
            } else {
                window.do_step(Step::FrameCommand("sidebar"));
            }
            window.check_focus_ring_visible(&format!("{view:?}, new size: {is_resized}"));
        }
    }
}

#[test]
fn given_page_that_is_lower_than_a_focus_ring_when_window_gets_its_size_then_ring_visible() {
    // The ring of a slider is only around its thumb, and the ring of a checkbox around its box.
    // The page has space for these rings, but not for a ring around the full control.
    for (size, scale) in [
        (vec2(1189.0, 146.0), Scale::Percent100),
        (vec2(223.0, 147.0), Scale::Percent125),
        (vec2(189.0, 148.0), Scale::Percent125),
        (vec2(467.0, 148.0), Scale::Percent175),
        (vec2(1135.0, 146.0), Scale::Percent175),
    ] {
        for view in [View::Sliders, View::Checkboxes, View::Toggles] {
            let mut window = Window::with_note_count((vec2(size.x, 500.0), scale), 5);
            window.open(view);
            window.resize_without_window_focus(size, scale);
            for stop in 0..12 {
                window.press(Key::Tab, Modifiers::NONE);
                window.check_focus_ring_visible(&format!("{size:?}, {scale:?}, {view:?}, {stop}"));
            }
        }
    }
}

#[test]
fn given_button_with_the_focus_when_scale_gets_smaller_then_full_focus_ring_visible() {
    let size = vec2(640.0, 160.0);
    for scale in [Scale::Percent200, Scale::Percent175, Scale::Percent150] {
        let mut window = Window::with_note_count((size, scale), 5);
        window.open(View::TextInputs);
        window.move_focus_to_page_button(Action::New);
        window.resize(size, Scale::Percent100);
        window.check_focus_ring_visible(&format!("from {scale:?}"));
    }
}

#[test]
fn given_scroll_view_that_is_higher_than_the_page_when_window_gets_lower_then_no_pixel_free() {
    // Some of these heights put the scroll view one display pixel below the top of the page.
    for half_pixels in 0..60 {
        let height = 240.0 + half_pixels as f32 / 2.0;
        let mut window = Window::with_note_count((vec2(1180.0, height), Scale::Percent200), 5);
        window.open(View::Scrollbars);
        window.move_focus_to_sample_scroll_view();
        window.resize(vec2(640.0, 180.0), Scale::Percent200);
        window.check_focus_ring_visible(&format!("{height} points"));
    }
}

#[test]
fn given_empty_table_when_page_gets_wider_then_focus_ring_visible() {
    // The message of the empty table has fewer lines in the wider page.
    let mut window = Window::with_note_count((vec2(516.0, 264.0), Scale::Percent125), 0);
    window.open(View::Lists);
    window.move_focus_to_table();
    window.turn_wheel_up_at(0.5, -1.0);
    window.check_focus_ring_visible("with the sidebar");
    window.do_step(Step::FrameCommand("sidebar"));
    window.check_focus_ring_visible("without the sidebar");
}
