use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use egui::epaint::ClippedShape;
use egui::viewport::ImmediateViewport;
use egui::{
    Context, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Ui, ViewportBuilder,
    ViewportId, ViewportIdPair, pos2, vec2,
};
use egui_muffin::{PopupKind, Side};
use muffin_settings::{Choice, Scale};

use super::popup::PopupRequest;
use super::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use crate::states::{Control, Interaction, State};
use crate::style::Appearance;
use crate::style::tests::{WINDOW, appearance_with, context, frame, window_input};
use crate::tooltip::Tooltip;
use crate::tooltip::tests::{TOOLTIP_GAP, TOOLTIP_HEIGHT};

const WINDOW_ORIGIN_PIXELS: Pos2 = pos2(100.0, 50.0);

const SCREEN_WIDTH_PIXELS: f32 = 1280.0;

#[derive(Clone, Default)]
pub(crate) struct TestCompositor {
    popups: Arc<Mutex<Vec<TestPopup>>>,
}

pub(crate) struct TestPopup {
    pub(crate) id: Id,
    pub(crate) kind: PopupKind,
    pub(crate) screen_rect_pixels: Rect,
    pub(crate) events_in_pixels: Vec<Event>,
    pub(crate) shapes_in_points: Vec<ClippedShape>,
    is_shown: bool,
    is_closed_by_press_outside: bool,
}

impl TestPopup {
    fn take_input(&mut self, viewport: ViewportIdPair, time_secs: f64) -> RawInput {
        let size_pixels = self.screen_rect_pixels.size();
        let mut input = RawInput {
            viewport_id: viewport.this,
            time: Some(time_secs),
            events: mem::take(&mut self.events_in_pixels),
            focused: self.kind == PopupKind::Menu,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size_pixels)),
            ..RawInput::default()
        };
        let info = input.viewports.remove(&ViewportId::ROOT).unwrap();
        input.viewports.insert(
            viewport.this,
            egui::ViewportInfo {
                parent: Some(viewport.parent),
                native_pixels_per_point: Some(1.0),
                inner_rect: Some(self.screen_rect_pixels),
                ..info
            },
        );
        input
    }
}

fn popup_mut(popups: &mut [TestPopup], id: Id) -> Option<&mut TestPopup> {
    popups.iter_mut().find(|popup| popup.id == id)
}

impl TestCompositor {
    pub(crate) fn install(ctx: &Context) -> Self {
        let compositor = Self::default();
        let popups = compositor.clone();
        ctx.set_embed_viewports(false);
        Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            popups.run_viewport(ctx, viewport);
        });
        compositor
    }

    pub(crate) fn use_for_overlays(&self, ctx: &Context) {
        ctx.data_mut(|data| data.insert_temp(Id::NULL, self.clone()));
    }

    pub(crate) fn popups(&self) -> MutexGuard<'_, Vec<TestPopup>> {
        self.popups.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn begin_frame(&self) {
        for popup in &mut *self.popups() {
            popup.is_shown = false;
        }
    }

    pub(crate) fn close_popups_not_shown(&self) -> Vec<TestPopup> {
        let mut popups = self.popups();
        let (shown, closed) = mem::take(&mut *popups)
            .into_iter()
            .partition(|popup| popup.is_shown);
        *popups = shown;
        closed
    }

    fn show_at<R>(
        &self,
        ctx: &Context,
        id: Id,
        kind: PopupKind,
        screen_rect_pixels: Rect,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> Option<R> {
        {
            let mut popups = self.popups();
            match popup_mut(&mut popups, id) {
                Some(popup) if popup.is_closed_by_press_outside => return None,
                Some(popup) => {
                    popup.screen_rect_pixels = screen_rect_pixels;
                    popup.is_shown = true;
                }
                None => popups.push(TestPopup {
                    id,
                    kind,
                    screen_rect_pixels,
                    events_in_pixels: Vec::new(),
                    shapes_in_points: Vec::new(),
                    is_shown: true,
                    is_closed_by_press_outside: false,
                }),
            }
        }
        let mut contents = Some(contents);
        let mut result = None;
        ctx.show_viewport_immediate(ViewportId(id), ViewportBuilder::default(), |ui, _| {
            result = contents.take().map(|contents| contents(ui));
        });
        result
    }

    pub(super) fn of(ctx: &Context) -> Option<Self> {
        ctx.data(|data| data.get_temp(Id::NULL))
    }

    #[expect(
        clippy::unused_self,
        reason = "the compositor of muffin has the same function"
    )]
    pub(super) fn screen_width_pixels(&self) -> Option<f32> {
        Some(SCREEN_WIDTH_PIXELS)
    }

    pub(super) fn show<R>(
        &self,
        ctx: &Context,
        request: PopupRequest,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> Option<R> {
        let anchor = request.anchor_in_parent_pixels;
        let gap = request.gap_pixels as f32;
        let min = match request.side {
            Side::Below => anchor.left_bottom() + vec2(0.0, gap),
            Side::Right => anchor.right_top() + vec2(gap, 0.0),
            Side::Above | Side::Left => panic!("the host asks only for Below and Right"),
        };
        let parent = ctx.input(|input| input.viewport().inner_rect).unwrap();
        let screen_rect_pixels =
            Rect::from_min_size(parent.min + min.to_vec2(), request.size_pixels);
        self.show_at(ctx, request.id, request.kind, screen_rect_pixels, contents)
    }

    fn run_viewport(&self, ctx: &Context, mut viewport: ImmediateViewport) {
        let id = viewport.ids.this.0;
        let parent_time_secs = ctx.input(|input| input.time);
        let input = popup_mut(&mut self.popups(), id)
            .unwrap()
            .take_input(viewport.ids, parent_time_secs);
        let mut output = ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui));
        let shapes = mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        popup_mut(&mut self.popups(), id).unwrap().shapes_in_points = shapes;
    }
}

struct TestWindow {
    ctx: Context,
    compositor: TestCompositor,
    time_secs: f64,
}

impl TestWindow {
    fn new() -> Self {
        Self::with_appearance(appearance_with(""))
    }

    fn with_appearance(appearance: Appearance) -> Self {
        let ctx = context(appearance);
        crate::runtime::prepare_input(&ctx);
        Self {
            compositor: TestCompositor::install(&ctx),
            ctx,
            time_secs: 0.0,
        }
    }

    fn with_popup_overlays(appearance: Appearance) -> Self {
        let window = Self::with_appearance(appearance);
        window.compositor.use_for_overlays(&window.ctx);
        window
    }

    fn run<T>(&mut self, window_events: Vec<Event>, run_ui: impl FnMut(&mut Ui) -> T) -> T {
        self.time_secs += 0.01;
        let mut input = RawInput {
            time: Some(self.time_secs),
            events: window_events,
            ..window_input()
        };
        let window = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
        window.inner_rect = Some(Rect::from_min_size(WINDOW_ORIGIN_PIXELS, WINDOW));
        self.compositor.begin_frame();
        let result = frame(&self.ctx, input, run_ui);
        self.compositor.close_popups_not_shown();
        result
    }

    fn settle<T>(&mut self, mut run_ui: impl FnMut(&mut Ui) -> T) -> T {
        for _ in 0..10 {
            let result = self.run(vec![], &mut run_ui);
            if !self.wants_a_frame() {
                return result;
            }
        }
        panic!("the frames never end");
    }

    fn wants_a_frame(&self) -> bool {
        let popups: Vec<_> = self
            .compositor
            .popups()
            .iter()
            .map(|popup| popup.id)
            .collect();
        let viewports = popups.into_iter().map(ViewportId);
        std::iter::once(ViewportId::ROOT)
            .chain(viewports)
            .any(|viewport| self.ctx.has_requested_repaint_for(&viewport))
    }

    fn queue_popup_events(&self, name: &'static str, events_in_pixels: Vec<Event>) {
        popup_mut(&mut self.compositor.popups(), Id::unique(name))
            .expect("the popup is open")
            .events_in_pixels = events_in_pixels;
    }

    fn focus(&self) -> Option<Id> {
        self.ctx.memory(|memory| memory.focused())
    }
}

fn appearance_at(scale: Scale) -> Appearance {
    let mut appearance = appearance_with("");
    appearance.settings.scale = scale;
    appearance
}

pub(super) fn control(name: &'static str, rect: Rect) -> Control {
    Control::new(Id::unique(name), rect)
}

pub(crate) fn key_event(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

pub(super) fn button_event(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn row(index: u8) -> Rect {
    Rect::from_min_size(pos2(10.0, 10.0 + 40.0 * f32::from(index)), vec2(80.0, 28.0))
}

struct ControlsAroundPopup {
    first: Interaction,
    popup_item: Interaction,
    last: Interaction,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Reaction {
    state: State,
    is_activated: bool,
}

impl Reaction {
    const REST: Self = Self::without_action(State::Default);
    const HOVER: Self = Self::without_action(State::Hover);
    const PRESSED: Self = Self::without_action(State::Pressed);
    const CLICKED: Self = Self {
        state: State::Hover,
        is_activated: true,
    };
    const ACTIVATED_BY_KEY: Self = Self {
        state: State::Default,
        is_activated: true,
    };

    const fn without_action(state: State) -> Self {
        Self {
            state,
            is_activated: false,
        }
    }
}

impl From<&Interaction> for Reaction {
    fn from(interaction: &Interaction) -> Self {
        Self {
            state: interaction.state,
            is_activated: interaction.is_activated,
        }
    }
}

const POPUP_SCREEN_RECT_PIXELS: Rect = Rect::from_min_max(pos2(300.0, 200.0), pos2(400.0, 300.0));

impl ControlsAroundPopup {
    fn show(compositor: &TestCompositor, ui: &Ui) -> Self {
        let add = |ui: &Ui, name, index| {
            let control = control(name, row(index)).act_on_release(ui);
            Tooltip::new("Tip").show(ui, &control.response);
            control
        };
        let first = add(ui, "first", 0);
        let popup_item = compositor
            .show_at(
                ui.ctx(),
                Id::unique("popup"),
                PopupKind::Menu,
                POPUP_SCREEN_RECT_PIXELS,
                |ui| add(ui, "item", 0),
            )
            .unwrap();
        let last = add(ui, "last", 1);
        Self {
            first,
            popup_item,
            last,
        }
    }

    fn reactions(&self) -> [Reaction; 3] {
        [&self.first, &self.popup_item, &self.last].map(Reaction::from)
    }
}

pub(crate) fn is_tooltip_shown(ctx: &Context, control: &'static str) -> bool {
    let id = Tooltip::id_for(Id::unique(control));
    OverlayHost::is_shown(ctx, OverlayKind::Tooltip.layer(id))
}

#[test]
fn given_open_popup_when_clicked_then_only_the_control_below_the_cursor_acts() {
    const POPUP_ITEM_INDEX: usize = 1;

    let mut window = TestWindow::new();
    let compositor = window.compositor.clone();
    let mut run = |control_index: usize, event: Event| {
        let mut events = vec![event];
        if control_index == POPUP_ITEM_INDEX {
            window.queue_popup_events("popup", mem::take(&mut events));
        }
        window
            .run(events, |ui| ControlsAroundPopup::show(&compositor, ui))
            .reactions()
    };
    run(0, Event::PointerGone);
    for (control_index, rect) in [(0, row(0)), (POPUP_ITEM_INDEX, row(0)), (2, row(1))] {
        let position = rect.center();
        let expected = |reaction| {
            let mut reactions = [Reaction::REST; 3];
            reactions[control_index] = reaction;
            reactions
        };

        run(control_index, Event::PointerMoved(position));
        let press = run(control_index, button_event(position, true));
        let release = run(control_index, button_event(position, false));

        assert_eq!(press, expected(Reaction::PRESSED));
        assert_eq!(release, expected(Reaction::CLICKED));
        run(control_index, Event::PointerGone);
    }
}

#[test]
fn given_open_popup_when_keys_pressed_then_each_viewport_has_its_own_focus() {
    let mut window = TestWindow::new();
    let compositor = window.compositor.clone();
    let show = |ui: &mut Ui| ControlsAroundPopup::show(&compositor, ui);
    window.run(vec![], show);
    for name in ["first", "last", "first"] {
        let controls = window.run(vec![key_event(Key::Tab, true)], show);

        assert_eq!(window.focus(), Some(Id::unique(name)));
        assert!(!controls.popup_item.has_focus);
    }

    window.queue_popup_events("popup", vec![key_event(Key::Tab, true)]);
    let controls = window.run(vec![], show);
    assert!(controls.popup_item.has_focus);
    assert_eq!(window.focus(), Some(Id::unique("first")));

    for (is_pressed, reaction) in [
        (true, Reaction::PRESSED),
        (false, Reaction::ACTIVATED_BY_KEY),
    ] {
        window.queue_popup_events("popup", vec![key_event(Key::Space, is_pressed)]);
        let controls = window.run(vec![], show);

        assert_eq!(
            controls.reactions(),
            [Reaction::REST, reaction, Reaction::REST]
        );
    }
}

#[test]
fn given_open_popup_when_control_of_window_has_a_tooltip_then_it_stays() {
    let mut window = TestWindow::new();
    let compositor = window.compositor.clone();
    let show = |ui: &mut Ui| ControlsAroundPopup::show(&compositor, ui);
    window.run(vec![], show);

    window.run(vec![key_event(Key::Tab, true)], show);
    for _ in 0..3 {
        assert!(is_tooltip_shown(&window.ctx, "first"));
        window.settle(show);
    }
    window.run(vec![Event::PointerMoved(row(1).center())], show);
    window.run(vec![], show);
    window.time_secs += 1.0;
    for _ in 0..3 {
        window.settle(show);
        assert!(is_tooltip_shown(&window.ctx, "last"));
    }
}

#[test]
fn given_popup_of_a_dialog_when_frames_run_then_dialog_keeps_focus_and_keyboard() {
    let mut window = TestWindow::new();
    let compositor = window.compositor.clone();
    let mut is_open = true;
    let mut show = |ui: &mut Ui| {
        control("window", row(0)).act_on_release(ui);
        if is_open {
            let place = OverlayPlace::TopLeftAt(pos2(200.0, 100.0));
            let dialog = overlay("dialog", OverlayKind::Dialog, place);
            let shown = OverlayHost::show(ui, dialog, |ui| {
                control("item", ui.max_rect()).act_on_release(ui);
                compositor.show_at(
                    ui.ctx(),
                    Id::unique("popup"),
                    PopupKind::Tooltip,
                    POPUP_SCREEN_RECT_PIXELS,
                    |_| (),
                );
            });
            is_open = shown.is_some();
        }
    };
    window.run(vec![], &mut show);
    window.run(vec![key_event(Key::Tab, true)], &mut show);

    window.settle(&mut show);

    assert_eq!(window.focus(), Some(Id::unique("item")));
    window.run(vec![key_event(Key::Escape, true)], &mut show);
    window.settle(&mut show);
    assert_eq!(window.focus(), None);
    assert!(!is_open);
}

#[test]
fn given_overlay_place_when_popup_asked_for_then_display_pixels() {
    let anchor = Rect::from_min_max(pos2(10.0, 20.0), pos2(90.0, 48.0));
    let request = |place| {
        let overlay = Overlay {
            size: vec2(100.0, 24.0),
            ..menu("menu", place)
        };
        PopupRequest::from_overlay(&overlay, 1.5).unwrap()
    };

    let below = request(OverlayPlace::Below {
        control: anchor,
        gap: 4.0,
    });
    assert_eq!(
        below,
        PopupRequest {
            id: Id::unique("menu"),
            kind: PopupKind::Menu,
            anchor_in_parent_pixels: Rect::from_min_max(pos2(15.0, 30.0), pos2(135.0, 72.0)),
            side: Side::Below,
            gap_pixels: 6,
            size_pixels: vec2(150.0, 36.0),
        }
    );
    let beside = request(OverlayPlace::Beside {
        item: anchor,
        gap: 0.0,
    });
    assert_eq!(
        (beside.anchor_in_parent_pixels, beside.side),
        (below.anchor_in_parent_pixels, Side::Right)
    );
    let at = request(OverlayPlace::TopLeftAt(pos2(10.0, 20.0)));
    let at_anchor = at.anchor_in_parent_pixels;
    assert_eq!(
        (at_anchor.max, at.side, at.gap_pixels),
        (pos2(15.0, 30.0), Side::Below, 0)
    );
    assert_eq!(at_anchor.width(), 0.0);
    assert!(at_anchor.top() < -20_000.0, "a popup fits above the anchor");
}

pub(super) const TITLE: Rect = Rect::from_min_max(pos2(10.0, 10.0), pos2(90.0, 38.0));
pub(super) const COVERED_BY_OVERLAY: Rect = Rect::from_min_max(pos2(10.0, 60.0), pos2(90.0, 88.0));
pub(super) const FAR: Rect = Rect::from_min_max(pos2(400.0, 300.0), pos2(480.0, 328.0));
const OVERLAY_SIZE: egui::Vec2 = vec2(200.0, 100.0);
const ITEM_SIZE: egui::Vec2 = vec2(200.0, 28.0);

#[derive(Default)]
struct MenuWindow {
    is_open: bool,
    has_submenu: bool,
    menu_that_requests_focus_for_far: Option<&'static str>,
    is_closed_by_its_code: bool,
    covered: Option<Interaction>,
    far: Option<Interaction>,
    item: Option<Interaction>,
    submenu_item: Option<Interaction>,
    released_on: Vec<&'static str>,
    keys_pressed_in_menu: Vec<Key>,
}

pub(super) fn overlay(name: &'static str, kind: OverlayKind, place: OverlayPlace) -> Overlay {
    Overlay {
        id: Id::unique(name),
        name,
        kind,
        place,
        size: OVERLAY_SIZE,
    }
}

fn menu(name: &'static str, place: OverlayPlace) -> Overlay {
    overlay(name, OverlayKind::Menu, place)
}

pub(super) fn first_item_rect(ui: &Ui) -> Rect {
    Rect::from_min_size(ui.max_rect().min, ITEM_SIZE)
}

fn is_released_on(ui: &Ui, rect: Rect) -> bool {
    ui.input(|input| {
        input.events.iter().any(|event| match *event {
            Event::PointerButton { pos, pressed, .. } => !pressed && rect.contains(pos),
            _ => false,
        })
    })
}

impl MenuWindow {
    fn show(&mut self, ui: &Ui) {
        self.released_on.clear();
        if is_released_on(ui, FAR) {
            self.released_on.push("far");
        }
        control("title", TITLE).act_on_press(ui);
        self.covered = Some(control("covered", COVERED_BY_OVERLAY).act_on_release(ui));
        let far = control("far", FAR).primary().act_on_release(ui);
        let far_response = far.response.clone();
        let request = |from| {
            if self.menu_that_requests_focus_for_far == Some(from) {
                far_response.request_focus();
            }
        };
        self.far = Some(far);
        (self.item, self.submenu_item) = (None, None);
        self.keys_pressed_in_menu.clear();
        if !self.is_open {
            return;
        }
        let place = OverlayPlace::Below {
            control: TITLE,
            gap: 0.0,
        };
        let shown = OverlayHost::show(ui, menu("menu", place), |ui| {
            let rect = first_item_rect(ui);
            let item = control("item", rect).act_on_release(ui);
            if is_released_on(ui, rect) {
                self.released_on.push("menu");
            }
            if self.has_submenu {
                let place = OverlayPlace::Beside {
                    item: rect,
                    gap: 0.0,
                };
                let shown = OverlayHost::show(ui, menu("submenu", place), |ui| {
                    request("submenu");
                    let rect = first_item_rect(ui);
                    if is_released_on(ui, rect) {
                        self.released_on.push("submenu");
                    }
                    control("submenu item", rect).act_on_release(ui)
                });
                self.has_submenu = shown.is_some();
                self.submenu_item = shown;
            }
            request("menu");
            self.item = Some(item);
            ui.input(|input| {
                self.keys_pressed_in_menu = Key::ALL
                    .iter()
                    .copied()
                    .filter(|key| input.key_pressed(*key))
                    .collect();
            });
            if self.is_closed_by_its_code {
                OverlayHost::close(ui.ctx(), Id::unique("menu"));
            }
        });
        self.is_open = shown.is_some() && !self.is_closed_by_its_code;
    }

    fn open(&mut self, window: &mut TestWindow, has_submenu: bool) {
        window.run(vec![], |ui| self.show(ui));
        window.run(vec![key_event(Key::Tab, true)], |ui| self.show(ui));
        assert_eq!(window.focus(), Some(Id::unique("title")));
        self.is_open = true;
        self.has_submenu = has_submenu;
        window.settle(|ui| self.show(ui));
        assert_eq!(window.focus(), None);
    }

    fn run_with_popup_event(&mut self, window: &mut TestWindow, name: &'static str, event: Event) {
        window.queue_popup_events(name, vec![event]);
        window.run(vec![], |ui| self.show(ui));
    }
}

fn reaction(control: Option<&Interaction>) -> Reaction {
    Reaction::from(control.unwrap())
}

#[test]
fn given_open_menu_when_drawn_then_popup_below_the_title_and_contents_in_the_popup() {
    for scale in [Scale::Percent100, Scale::Percent200] {
        let factor = scale.factor();
        let mut window = TestWindow::with_popup_overlays(appearance_at(scale));
        let mut menus = MenuWindow::default();
        menus.open(&mut window, true);

        let popups = window.compositor.popups();
        let screen_rects_pixels: Vec<Rect> = popups
            .iter()
            .map(|popup| popup.screen_rect_pixels)
            .collect();
        let menu = WINDOW_ORIGIN_PIXELS + TITLE.left_bottom().to_vec2() * factor;
        let submenu = menu + vec2(ITEM_SIZE.x, 0.0) * factor;
        let size = OVERLAY_SIZE * factor;
        assert_eq!(
            screen_rects_pixels,
            [menu, submenu].map(|min| Rect::from_min_size(min, size))
        );
        for item in [&menus.item, &menus.submenu_item] {
            let rect = item.as_ref().unwrap().response.rect;
            assert_eq!(rect, Rect::from_min_size(Pos2::ZERO, ITEM_SIZE));
        }
    }
}

#[test]
fn given_open_menu_when_mouse_and_keys_used_in_the_window_then_its_controls_do_nothing() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut menus = MenuWindow::default();
    menus.open(&mut window, false);

    for position in [COVERED_BY_OVERLAY.center(), FAR.center()] {
        window.run(vec![Event::PointerMoved(position)], |ui| menus.show(ui));
        window.run(vec![], |ui| menus.show(ui));
        assert_eq!(reaction(menus.covered.as_ref()), Reaction::REST);
        assert_eq!(reaction(menus.far.as_ref()), Reaction::REST);
    }
    for key in [Key::Enter, Key::Tab, Key::Space] {
        for is_pressed in [true, false] {
            window.run(vec![key_event(key, is_pressed)], |ui| menus.show(ui));
            assert_eq!(reaction(menus.far.as_ref()), Reaction::REST);
            assert_eq!(window.focus(), None);
        }
    }
    assert!(menus.is_open);
}

#[test]
fn given_menu_when_mouse_and_enter_used_in_it_then_its_item_and_its_code_get_them() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut menus = MenuWindow::default();
    menus.open(&mut window, true);

    for (name, position) in [("menu", pos2(20.0, 10.0)), ("submenu", pos2(30.0, 10.0))] {
        let steps = [
            (Event::PointerMoved(position), Reaction::HOVER),
            (button_event(position, true), Reaction::PRESSED),
            (button_event(position, false), Reaction::CLICKED),
        ];
        for (event, expected) in steps {
            menus.run_with_popup_event(&mut window, name, event);

            let [item, other] = if name == "menu" {
                [&menus.item, &menus.submenu_item]
            } else {
                [&menus.submenu_item, &menus.item]
            };
            assert_eq!(reaction(item.as_ref()), expected, "{name}");
            assert_eq!(reaction(other.as_ref()), Reaction::REST, "{name}");
        }
        menus.run_with_popup_event(&mut window, name, Event::PointerGone);
    }
    menus.run_with_popup_event(&mut window, "menu", key_event(Key::Enter, true));
    assert_eq!(menus.keys_pressed_in_menu, [Key::Enter]);
}

#[test]
fn given_submenu_when_escape_pressed_then_one_level_closes_and_title_gets_the_focus() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut menus = MenuWindow::default();
    menus.open(&mut window, true);

    menus.run_with_popup_event(&mut window, "submenu", key_event(Key::Escape, true));
    assert_eq!((menus.is_open, menus.has_submenu), (true, false));
    window.settle(|ui| menus.show(ui));
    menus.run_with_popup_event(&mut window, "menu", key_event(Key::Escape, true));

    assert!(!menus.is_open);
    // The popup of the closed menu is on the screen until the next frame, so the contents
    // of the menu ran one more time.
    assert!(menus.item.is_some());
    assert_eq!(menus.keys_pressed_in_menu, []);
    assert_eq!(window.focus(), Some(Id::unique("title")));
    assert!(window.wants_a_frame());
    window.settle(|ui| menus.show(ui));
    assert!(window.compositor.popups().is_empty());
}

#[test]
fn given_menu_when_keyboard_comes_back_after_its_submenu_then_menu_stays_open() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut menus = MenuWindow::default();
    menus.open(&mut window, true);

    menus.has_submenu = false;
    for has_focus in [false, true] {
        menus.run_with_popup_event(&mut window, "menu", Event::WindowFocused(has_focus));
    }

    assert!(menus.is_open);
}

#[test]
fn given_open_menu_when_compositor_closes_it_then_title_gets_the_focus() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut menus = MenuWindow::default();
    menus.open(&mut window, false);

    window.compositor.popups()[0].is_closed_by_press_outside = true;
    window.run(vec![], |ui| menus.show(ui));

    assert!(!menus.is_open);
    assert_eq!(window.focus(), Some(Id::unique("title")));
}

#[test]
fn given_request_for_the_window_from_a_menu_when_menu_closes_then_control_gets_the_focus() {
    for from in ["menu", "submenu"] {
        let mut window = TestWindow::with_popup_overlays(appearance_with(""));
        let mut menus = MenuWindow::default();
        menus.open(&mut window, from == "submenu");

        menus.menu_that_requests_focus_for_far = Some(from);
        window.run(vec![], |ui| menus.show(ui));
        menus.menu_that_requests_focus_for_far = None;
        assert_eq!(window.focus(), None, "{from}");
        menus.run_with_popup_event(&mut window, "menu", key_event(Key::Enter, true));
        assert_eq!(menus.keys_pressed_in_menu, [Key::Enter], "{from}");
        menus.is_open = false;
        window.settle(|ui| menus.show(ui));

        assert_eq!(window.focus(), Some(Id::unique("far")), "{from}");
    }
}

#[test]
fn given_command_that_closes_its_menu_when_frame_ends_then_title_has_the_focus() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut menus = MenuWindow::default();
    menus.open(&mut window, false);

    menus.is_closed_by_its_code = true;
    window.run(vec![], |ui| menus.show(ui));

    assert_eq!(window.focus(), Some(Id::unique("title")));
}

#[test]
fn given_menu_in_a_dialog_when_escape_pressed_then_menu_closes_and_dialog_stays() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let (mut has_dialog, mut has_menu) = (true, false);
    let mut run = |window: &mut TestWindow, opens_menu: bool, events| {
        has_menu |= opens_menu;
        window.run(events, |ui| {
            if !has_dialog {
                return;
            }
            let place = OverlayPlace::TopLeftAt(pos2(100.0, 60.0));
            let dialog = overlay("dialog", OverlayKind::Dialog, place);
            let shown = OverlayHost::show(ui, dialog, |ui| {
                let button = control("button", ui.max_rect()).act_on_release(ui);
                let place = OverlayPlace::Below {
                    control: button.response.rect,
                    gap: 0.0,
                };
                has_menu = has_menu && OverlayHost::show(ui, menu("menu", place), |_| ()).is_some();
            });
            has_dialog = shown.is_some();
        });
        (has_dialog, has_menu)
    };
    let button = Some(Id::unique("button"));
    run(&mut window, false, vec![]);
    assert!(
        window.compositor.popups().is_empty(),
        "the dialog is not inside the window"
    );
    run(&mut window, false, vec![key_event(Key::Tab, true)]);
    assert_eq!(window.focus(), button);
    for _ in 0..3 {
        assert_eq!(run(&mut window, true, vec![]), (true, true));
        assert_eq!(window.focus(), None);
    }

    window.queue_popup_events("menu", vec![key_event(Key::Escape, true)]);
    assert_eq!(run(&mut window, false, vec![]), (true, false));
    assert_eq!(window.focus(), button);
    run(&mut window, false, vec![]);

    let escape = vec![key_event(Key::Escape, true)];
    assert_eq!(run(&mut window, false, escape), (false, false));
}

#[test]
fn given_control_with_tooltip_when_cursor_rests_then_popup_next_to_it_until_cursor_leaves() {
    let long_text = "long ".repeat(200);
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut show = |ui: &mut Ui| {
        let title = control("title", TITLE).act_on_press(ui);
        Tooltip::new(&long_text).show(ui, &title.response);
        let place = OverlayPlace::TopLeftAt(pos2(300.0, 100.0));
        OverlayHost::show(ui, menu("menu", place), |ui| {
            let item = control("item", first_item_rect(ui));
            let item = item.enabled(false).act_on_release(ui).response;
            Tooltip::new("Reason").for_menu_item(false).show(ui, &item);
        });
    };
    window.run(vec![], &mut show);
    let tooltips = |window: &TestWindow| {
        let popups = window.compositor.popups();
        let tooltips = popups
            .iter()
            .filter(|popup| popup.kind == PopupKind::Tooltip);
        tooltips
            .map(|popup| popup.screen_rect_pixels)
            .collect::<Vec<_>>()
    };

    window.queue_popup_events("menu", vec![Event::PointerMoved(pos2(20.0, 10.0))]);
    window.run(vec![], &mut show);
    window.run(vec![], &mut show);
    assert_eq!(tooltips(&window), []);
    window.time_secs += 0.3;
    for _ in 0..3 {
        window.settle(&mut show);
        let menu = WINDOW_ORIGIN_PIXELS + vec2(300.0, 100.0);
        let [tooltip] = tooltips(&window)[..] else {
            panic!("there is one tooltip");
        };
        let center_offset = (ITEM_SIZE.y - TOOLTIP_HEIGHT) / 2.0;
        assert_eq!(
            tooltip.min,
            menu + vec2(ITEM_SIZE.x + TOOLTIP_GAP, center_offset)
        );
        assert_eq!(tooltip.height(), TOOLTIP_HEIGHT);
    }
    window.queue_popup_events("menu", vec![Event::PointerGone]);
    window.run(vec![], &mut show);
    assert_eq!(tooltips(&window), []);

    let mut show = |ui: &mut Ui| {
        let title = control("title", TITLE).act_on_press(ui);
        Tooltip::new(&long_text).show(ui, &title.response);
    };
    window.settle(&mut show);
    window.run(vec![key_event(Key::Tab, true)], &mut show);
    let [tooltip] = tooltips(&window)[..] else {
        panic!("there is one tooltip");
    };
    assert_eq!(
        tooltip.min,
        WINDOW_ORIGIN_PIXELS + TITLE.left_bottom().to_vec2() + vec2(0.0, TOOLTIP_GAP)
    );
    assert!((SCREEN_WIDTH_PIXELS - 20.0..=SCREEN_WIDTH_PIXELS).contains(&tooltip.width()));
}

#[test]
fn given_long_tooltip_at_200_percent_when_shown_then_not_wider_than_the_screen() {
    let mut window = TestWindow::with_popup_overlays(appearance_at(Scale::Percent200));
    let text = "long ".repeat(200);
    let mut show = |ui: &mut Ui| {
        let title = control("title", TITLE).act_on_press(ui);
        Tooltip::new(&text).show(ui, &title.response);
    };
    window.run(vec![], &mut show);

    window.run(vec![key_event(Key::Tab, true)], &mut show);

    let popups = window.compositor.popups();
    assert_eq!(popups.len(), 1);
    let width_pixels = popups[0].screen_rect_pixels.width();
    assert!(
        (SCREEN_WIDTH_PIXELS - 40.0..=SCREEN_WIDTH_PIXELS).contains(&width_pixels),
        "{width_pixels}"
    );
}

const POINT_ON_ITEM: Pos2 = pos2(30.0, 50.0);
const POINT_ON_SUBMENU: Pos2 = pos2(230.0, 50.0);

#[test]
fn given_press_on_the_title_when_released_on_a_menu_then_its_item_gets_cursor_and_release() {
    for scale in [Scale::Percent100, Scale::Percent200] {
        let factor = scale.factor();
        let mut window = TestWindow::with_popup_overlays(appearance_at(scale));
        let mut menus = MenuWindow::default();
        let mut run = |menus: &mut MenuWindow, event| {
            window.run(vec![event], |ui| menus.show(ui));
            [&menus.item, &menus.submenu_item].map(|item| item.as_ref().map(|item| item.state))
        };
        let to = |position: Pos2| Event::PointerMoved(position * factor);
        let states = |item, submenu_item| [Some(item), Some(submenu_item)];
        run(&mut menus, to(TITLE.center()));
        run(&mut menus, button_event(TITLE.center() * factor, true));
        menus.is_open = true;
        menus.has_submenu = true;
        for _ in 0..3 {
            run(&mut menus, to(TITLE.center()));
        }

        assert_eq!(
            run(&mut menus, to(POINT_ON_ITEM)),
            states(State::Hover, State::Default)
        );
        assert_eq!(
            run(&mut menus, to(POINT_ON_SUBMENU)),
            states(State::Default, State::Hover)
        );
        assert_eq!(
            run(&mut menus, to(FAR.center())),
            states(State::Default, State::Default)
        );
        assert_eq!(
            run(&mut menus, to(POINT_ON_SUBMENU)),
            states(State::Default, State::Hover)
        );
        run(&mut menus, button_event(POINT_ON_SUBMENU * factor, false));
        assert_eq!(menus.released_on, ["submenu"]);

        // After the release, the compositor gives the mouse to the menu itself.
        assert_eq!(
            run(&mut menus, to(POINT_ON_ITEM)),
            states(State::Default, State::Hover)
        );
        assert_eq!(menus.released_on, [""; 0]);
        assert!(menus.is_open && menus.has_submenu);
    }
}

#[test]
fn given_press_in_the_submenu_when_released_on_the_menu_or_the_window_then_it_gets_the_release() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut menus = MenuWindow::default();
    menus.open(&mut window, true);
    let submenu = TITLE.left_bottom() + vec2(ITEM_SIZE.x, 0.0);
    let local = |position: Pos2| (position - submenu).to_pos2();

    for (target, name) in [(POINT_ON_ITEM, "menu"), (FAR.center(), "far")] {
        menus.run_with_popup_event(
            &mut window,
            "submenu",
            Event::PointerMoved(local(POINT_ON_SUBMENU)),
        );
        menus.run_with_popup_event(
            &mut window,
            "submenu",
            button_event(local(POINT_ON_SUBMENU), true),
        );
        assert_eq!(reaction(menus.item.as_ref()), Reaction::REST);
        window.settle(|ui| menus.show(ui));
        menus.run_with_popup_event(&mut window, "submenu", Event::PointerMoved(local(target)));
        assert!(window.wants_a_frame());
        window.run(vec![], |ui| menus.show(ui));
        let expected = if name == "menu" {
            Reaction::HOVER
        } else {
            Reaction::REST
        };
        assert_eq!(reaction(menus.item.as_ref()), expected);
        menus.run_with_popup_event(&mut window, "submenu", button_event(local(target), false));
        window.run(vec![], |ui| menus.show(ui));

        assert_eq!(menus.released_on, [name]);
        assert_eq!(reaction(menus.far.as_ref()), Reaction::REST);
        assert!(menus.is_open && menus.has_submenu);
        // The compositor sends this event when the cursor leaves the menu.
        menus.run_with_popup_event(&mut window, "menu", Event::PointerGone);
        window.settle(|ui| menus.show(ui));
    }
}

#[test]
fn given_press_on_the_title_when_released_at_the_edge_of_a_menu_then_only_pixels_in_it_count() {
    for scale in Scale::ALL {
        let appearance = appearance_at(*scale);
        let factor = scale.factor();
        let pixel_aligned_origin = pos2(40.0, 40.0);
        let first_pixel_after_menu = (pixel_aligned_origin + OVERLAY_SIZE) * factor;
        let middle = (pixel_aligned_origin + vec2(100.0, 50.0)) * factor;
        for (pixel, is_in_menu) in [
            (pos2(first_pixel_after_menu.x - 1.0, middle.y), true),
            (pos2(first_pixel_after_menu.x, middle.y), false),
            (pos2(middle.x, first_pixel_after_menu.y - 1.0), true),
            (pos2(middle.x, first_pixel_after_menu.y), false),
        ] {
            let mut window = TestWindow::with_popup_overlays(appearance.clone());
            let mut is_released = false;
            let mut run = |event: Event, is_open: bool| {
                window.run(vec![event], |ui| {
                    if !is_open {
                        return;
                    }
                    let place = OverlayPlace::TopLeftAt(pixel_aligned_origin);
                    OverlayHost::show(ui, menu("menu", place), |ui| {
                        is_released |= is_released_on(ui, Rect::EVERYTHING);
                    });
                });
            };
            let title = TITLE.center() * factor;
            run(button_event(title, true), false);
            run(Event::PointerMoved(title), true);
            run(Event::PointerMoved(pixel), true);
            run(button_event(pixel, false), true);

            assert_eq!(is_released, is_in_menu, "{scale:?} {pixel}");
        }
    }
}

#[test]
fn given_menu_in_the_window_when_pressed_at_its_edge_then_it_closes_only_after_the_edge() {
    let origin = pos2(40.0, 40.0);
    let end = origin + OVERLAY_SIZE;
    for (pixel, is_open) in [
        (pos2(end.x - 1.0, 60.0), true),
        (pos2(end.x, 60.0), false),
        (pos2(60.0, end.y - 1.0), true),
        (pos2(60.0, end.y), false),
    ] {
        let mut window = TestWindow::new();
        let mut run = |events| {
            window.run(events, |ui| {
                let menu = menu("menu", OverlayPlace::TopLeftAt(origin));
                OverlayHost::show(ui, menu, |_| {}).is_some()
            })
        };
        assert!(run(vec![Event::PointerMoved(pixel)]));

        assert_eq!(run(vec![button_event(pixel, true)]), is_open, "{pixel}");
    }
}

#[test]
fn given_press_from_before_the_menu_when_menu_open_then_only_a_press_outside_closes_it() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut menus = MenuWindow::default();
    menus.open(&mut window, false);

    for (position, is_open) in [(POINT_ON_ITEM, true), (FAR.center(), false)] {
        for is_pressed in [true, false] {
            window.run(vec![button_event(position, is_pressed)], |ui| {
                menus.show(ui)
            });
        }
        assert_eq!(menus.is_open, is_open);
        assert!(!menus.far.as_ref().unwrap().is_activated);
    }
    assert_eq!(window.focus(), Some(Id::unique("title")));
}

#[test]
fn given_submenu_that_covers_its_menu_when_released_there_then_only_the_submenu_gets_it() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut releases = Vec::new();
    let mut run = |event: Event, is_open: bool| {
        window.run(vec![event], |ui| {
            if !is_open {
                return;
            }
            let place = OverlayPlace::TopLeftAt(TITLE.left_bottom());
            OverlayHost::show(ui, menu("menu", place), |ui| {
                if is_released_on(ui, ui.max_rect()) {
                    releases.push("menu");
                }
                let place = OverlayPlace::TopLeftAt(pos2(50.0, 0.0));
                OverlayHost::show(ui, menu("submenu", place), |ui| {
                    if is_released_on(ui, ui.max_rect()) {
                        releases.push("submenu");
                    }
                });
            });
        });
    };
    let on_both = TITLE.left_bottom() + vec2(60.0, 10.0);

    run(button_event(TITLE.center(), true), false);
    run(Event::PointerMoved(TITLE.center()), true);
    run(Event::PointerMoved(on_both), true);
    run(button_event(on_both, false), true);

    assert_eq!(releases, ["submenu"]);
}

#[test]
fn given_menu_that_closed_during_a_press_when_it_opens_again_then_next_press_ends_at_release() {
    let mut window = TestWindow::with_popup_overlays(appearance_with(""));
    let mut menus = MenuWindow::default();
    menus.open(&mut window, false);
    let local = |position: Pos2| (position - TITLE.left_bottom()).to_pos2();
    let secondary = Event::PointerButton {
        pos: local(POINT_ON_ITEM),
        button: PointerButton::Secondary,
        pressed: true,
        modifiers: Modifiers::NONE,
    };
    menus.run_with_popup_event(&mut window, "menu", secondary);
    menus.is_open = false;
    window.settle(|ui| menus.show(ui));
    menus.is_open = true;
    window.settle(|ui| menus.show(ui));

    let far = FAR.center();
    menus.run_with_popup_event(
        &mut window,
        "menu",
        button_event(local(POINT_ON_ITEM), true),
    );
    menus.run_with_popup_event(&mut window, "menu", Event::PointerMoved(local(far)));
    menus.run_with_popup_event(&mut window, "menu", button_event(local(far), false));
    // After the release, the compositor gives the mouse to the window and takes it from the
    // menu.
    window.queue_popup_events("menu", vec![Event::PointerGone]);
    window.run(vec![Event::PointerMoved(far)], |ui| menus.show(ui));
    window.settle(|ui| menus.show(ui));

    let cursor = window.ctx.input(|input| input.pointer.hover_pos());
    assert_eq!(cursor, Some(far));
}
