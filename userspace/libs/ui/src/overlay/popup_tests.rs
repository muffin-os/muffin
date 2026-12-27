use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use egui::viewport::ImmediateViewport;
use egui::{
    Context, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Ui, ViewportBuilder,
    ViewportId, ViewportIdPair, pos2, vec2,
};
use egui_muffin::PopupKind;

use super::popup::PopupRequest;
use super::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use crate::states::{Control, Interaction, State};
use crate::style::tests::{WINDOW, appearance_with, context, frame, window_input};
use crate::tooltip::Tooltip;
use crate::tooltip::tests::{TOOLTIP_GAP, TOOLTIP_HEIGHT};

const WINDOW_ORIGIN_PIXELS: Pos2 = pos2(100.0, 50.0);

/// A compositor that shows popups in a test on the host. It replaces the frame
/// loop of `egui_muffin`.
#[derive(Clone, Default)]
pub(crate) struct TestCompositor {
    popups: Arc<Mutex<Vec<TestPopup>>>,
}

struct TestPopup {
    id: Id,
    kind: PopupKind,
    /// The place on the screen, in display pixels.
    pub(crate) rect: Rect,
    pub(crate) events: Vec<Event>,
    /// The shapes of the last frame. Each position is in points from the top left
    /// corner of the popup.
    pub(crate) shapes: Vec<ClippedShape>,
    pub(crate) is_shown: bool,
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

    fn popups(&self) -> MutexGuard<'_, Vec<TestPopup>> {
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
                    rect,
                    events: Vec::new(),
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

    fn run_viewport(&self, ctx: &Context, mut viewport: ImmediateViewport) {
        let id = viewport.ids.this.0;
        let parent_time_secs = ctx.input(|input| input.time);
        let input = popup_mut(&mut self.popups(), id)
            .unwrap()
            .take_input(viewport.ids, parent_time_secs);
        let mut output = ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui));
        let mut popups = self.popups();
        let popup = popups.iter_mut().find(|popup| popup.id == id.0).unwrap();
        popup.shapes_in_points = mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
    }
}

struct TestWindow {
    ctx: Context,
    compositor: TestCompositor,
    time_secs: f64,
}

impl TestWindow {
    fn new() -> Self {
        let ctx = context(appearance_with(""));
        crate::runtime::prepare_input(&ctx);
        Self {
            compositor: TestCompositor::install(&ctx),
            ctx,
            time_secs: 0.0,
        }
    }

    /// A window in which the host of the overlays shows menus and tooltips in
    /// popups.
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
