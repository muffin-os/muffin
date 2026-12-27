use std::collections::HashMap;

use muffin_settings::{ActionGroup, KeyCharacter, WorkspaceNumber};

use super::*;
use crate::fixtures::{A, B, C, D, GEOMETRY, new_window, rect};
use crate::layout::Tile;
use crate::workspace::{
    ApplicationId, FillPosition, Focus, FocusedWindow, PlacedWindow, WindowDescription,
    WorkspaceCell,
};

const SCREEN: Screen = Screen {
    bounds: rect(0, 0, 1280, 800),
    work_area: GEOMETRY.work_area,
};

const FULL: Rect = rect(4, 32, 1272, 764);
const LEFT: Rect = rect(4, 32, 634, 764);
const RIGHT: Rect = rect(642, 32, 634, 764);
const TOP_RIGHT: Rect = rect(642, 32, 634, 380);
const BOTTOM_RIGHT: Rect = rect(642, 416, 634, 380);

const SETTINGS: WindowSettings = WindowSettings {
    tiling: TilingLayout::Dwindle,
    focus_mode: FocusMode::Press,
    spacing: GEOMETRY.spacing,
    scale: 1.0,
};

const FOCUS_BY_POINTER: WindowSettings = WindowSettings {
    focus_mode: FocusMode::Pointer,
    ..SETTINGS
};

const fn place(window: WindowId, bounds: Rect) -> Effect {
    Effect::Place(Tile { window, bounds })
}

fn go_to(number: u8) -> Action {
    Action::GoToWorkspace(WorkspaceNumber::new(number).unwrap())
}

fn move_to(number: u8) -> Action {
    Action::MoveWindowToWorkspace(WorkspaceNumber::new(number).unwrap())
}

fn focus(direction: Direction) -> Action {
    Action::FocusWindow(direction)
}

#[derive(Debug, Clone)]
struct FakeCompositor {
    controller: Controller,
    windows: HashMap<WindowId, PlacedWindow>,
    full_screen: Option<WindowId>,
    focused: Option<WindowId>,
    drop_outline: Option<Rect>,
    snapshot: Snapshot,
}

impl FakeCompositor {
    fn new(settings: WindowSettings) -> FakeCompositor {
        let controller = Controller::new(DisplayId(0), SCREEN, settings);
        FakeCompositor {
            windows: HashMap::new(),
            full_screen: None,
            focused: None,
            drop_outline: None,
            snapshot: controller.snapshot().clone(),
            controller,
        }
    }

    fn with_windows_of_user(windows: &[WindowId]) -> FakeCompositor {
        let mut compositor = FakeCompositor::new(SETTINGS);
        for &window in windows {
            compositor.open(window);
        }
        compositor
    }

    fn apply(&mut self, mut effects: Vec<Effect>) -> Vec<Effect> {
        for effect in &effects {
            match effect {
                Effect::RequestClose(window) => assert!(self.windows.contains_key(window)),
                Effect::Hide(window) => {
                    let window = self.windows.get_mut(window).unwrap();
                    assert!(window.is_visible);
                    window.is_visible = false;
                }
                Effect::Place(tile) => {
                    let is_visible = self
                        .windows
                        .get(&tile.window)
                        .is_some_and(|window| window.is_visible);
                    let placed = PlacedWindow {
                        tile: *tile,
                        is_visible,
                    };
                    self.windows.insert(tile.window, placed);
                }
                Effect::Show(window) | Effect::FadeIn(window) => {
                    let window = self.windows.get_mut(window).unwrap();
                    assert!(!window.is_visible);
                    window.is_visible = true;
                }
                Effect::FullScreen(window) => {
                    assert_ne!(self.full_screen, *window);
                    self.full_screen = *window;
                }
                Effect::Focus(window) => {
                    assert_ne!(self.focused, *window);
                    self.focused = *window;
                }
                Effect::DropOutline(outline) => {
                    assert_ne!(self.drop_outline, *outline);
                    self.drop_outline = *outline;
                }
                Effect::Snapshot(snapshot) => {
                    assert_ne!(self.snapshot, *snapshot);
                    self.snapshot = snapshot.clone();
                }
            }
        }
        self.assert_shows_the_model();
        effects.retain(|effect| !matches!(effect, Effect::Snapshot(_)));
        effects
    }

    #[track_caller]
    fn assert_shows_the_model(&self) {
        let workspaces = &self.controller.workspaces;
        let focus = workspaces.focus();
        assert_eq!(self.focused, focus.map(Focus::window));
        assert_eq!(self.full_screen, focus.and_then(Focus::full_screen_window));
        let mut expected: Vec<_> = workspaces
            .placed_windows(self.controller.screen.bounds)
            .into_iter()
            .filter(|window| window.is_visible)
            .map(|window| window.tile)
            .collect();
        expected.sort_unstable_by_key(|tile| tile.window.0);
        assert_eq!(self.visible_tiles_by_id(), expected);
        assert!(
            self.focused
                .is_none_or(|focused| self.windows[&focused].is_visible),
            "the user sees the window that gets the keys"
        );
        assert_eq!(self.snapshot, workspaces.snapshot());
        assert_eq!(&self.snapshot, self.controller.snapshot());
    }

    fn visible_tiles_by_id(&self) -> Vec<Tile> {
        let mut tiles: Vec<_> = self
            .windows
            .values()
            .filter(|window| window.is_visible)
            .map(|window| window.tile)
            .collect();
        tiles.sort_unstable_by_key(|tile| tile.window.0);
        tiles
    }

    fn fill_position(&self) -> Option<String> {
        let position = self.snapshot.focused_window.as_ref()?.fill_position?;
        Some(position.to_string())
    }

    fn visible_windows(&self) -> Vec<WindowId> {
        let tiles = self.visible_tiles_by_id().into_iter();
        tiles.map(|tile| tile.window).collect()
    }

    fn bounds(&self, window: WindowId) -> Rect {
        self.windows[&window].tile.bounds
    }

    fn open(&mut self, window: WindowId) -> Vec<Effect> {
        let window = new_window(window, "terminal", OpenedBy::User);
        let effects = self.controller.open_window(window).unwrap();
        self.apply(effects)
    }

    fn open_by_application(&mut self, window: WindowId, application: &str) -> Vec<Effect> {
        let window = new_window(window, application, OpenedBy::Application);
        let effects = self.controller.open_window(window).unwrap();
        self.apply(effects)
    }

    fn close(&mut self, window: WindowId) -> Vec<Effect> {
        let effects = self.controller.close_window(window).unwrap();
        self.windows.remove(&window);
        self.apply(effects)
    }

    fn set_full_screen(&mut self, window: WindowId, is_full_screen: bool) -> Vec<Effect> {
        let effects = self
            .controller
            .set_full_screen(window, is_full_screen)
            .unwrap();
        self.apply(effects)
    }

    fn focus(&mut self, window: WindowId) -> Vec<Effect> {
        let effects = self.controller.focus_window(window).unwrap();
        self.apply(effects)
    }

    fn run(&mut self, action: Action) -> Vec<Effect> {
        let effects = self.controller.run_action(action).unwrap();
        self.apply(effects)
    }

    fn set_settings(&mut self, settings: WindowSettings) -> Vec<Effect> {
        let effects = self.controller.set_settings(settings);
        self.apply(effects)
    }

    fn set_screen(&mut self, screen: Screen) -> Vec<Effect> {
        let effects = self.controller.set_screen(screen);
        self.apply(effects)
    }

    fn press(&mut self, key: NamedKey) -> Option<Vec<Effect>> {
        let effects = self.controller.press_key(Some(Key::Named(key)))?;
        Some(self.apply(effects))
    }

    fn move_pointer(&mut self, x: u32, y: u32) -> Vec<Effect> {
        let effects = self.controller.move_pointer(Point { x, y });
        self.apply(effects)
    }

    fn press_gap(&mut self, x: u32, y: u32) -> Option<Vec<Effect>> {
        let effects = self.controller.press_gap(Point { x, y })?;
        Some(self.apply(effects))
    }

    fn drag_window(&mut self, window: WindowId, x: u32, y: u32) -> Vec<Effect> {
        let point = Point { x, y };
        let effects = self.controller.drag_window(window, point).unwrap();
        self.apply(effects)
    }

    fn double_press_title_bar(&mut self, window: WindowId) -> Vec<Effect> {
        let effects = self.controller.double_press_title_bar(window).unwrap();
        self.apply(effects)
    }

    fn release(&mut self) -> Vec<Effect> {
        let effects = self.controller.release_pointer();
        self.apply(effects)
    }
}

#[test]
fn new_window_of_the_user_splits_the_focused_window_and_gets_the_focus() {
    let mut compositor = FakeCompositor::new(SETTINGS);

    assert_eq!(
        compositor.open(A),
        [place(A, FULL), Effect::Show(A), Effect::Focus(Some(A))]
    );
    assert_eq!(
        compositor.open(B),
        [
            place(A, LEFT),
            place(B, RIGHT),
            Effect::Show(B),
            Effect::Focus(Some(B))
        ]
    );
    compositor.open(C);
    assert_eq!(compositor.bounds(B), TOP_RIGHT);
    assert_eq!(compositor.bounds(C), BOTTOM_RIGHT);
}

#[test]
fn window_of_an_application_fades_in_without_the_focus() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);

    assert_eq!(
        compositor.open_by_application(C, "terminal"),
        [
            place(A, rect(4, 32, 634, 380)),
            place(C, rect(4, 416, 634, 380)),
            Effect::FadeIn(C)
        ]
    );
    assert!(compositor.snapshot.workspaces[0].needs_attention);
}

#[test]
fn window_that_takes_the_space_of_a_closed_window_gets_the_focus() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);

    assert_eq!(
        compositor.close(B),
        [place(A, FULL), Effect::Focus(Some(A))]
    );
    assert_eq!(compositor.close(A), [Effect::Focus(None)]);
}

#[test]
fn arrow_key_moves_the_focus() {
    use Direction::{Down, Left, Right, Up};
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);

    for (direction, window) in [(Up, B), (Left, A), (Right, B), (Down, C)] {
        assert_eq!(
            compositor.run(focus(direction)),
            [Effect::Focus(Some(window))]
        );
    }
    assert_eq!(compositor.run(focus(Right)), []);
}

#[test]
fn arrow_key_with_shift_exchanges_two_windows() {
    use Direction::{Down, Left, Right, Up};
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);

    let expected = [
        (Left, [(C, LEFT), (A, BOTTOM_RIGHT)]),
        (Right, [(B, LEFT), (C, TOP_RIGHT)]),
        (Down, [(A, TOP_RIGHT), (C, BOTTOM_RIGHT)]),
        (Up, [(C, TOP_RIGHT), (A, BOTTOM_RIGHT)]),
    ];
    for (direction, tiles) in expected {
        let effects = compositor.run(Action::MoveWindow(direction));
        assert_eq!(
            effects,
            tiles.map(|(window, bounds)| place(window, bounds)),
            "{direction:?}"
        );
    }
    assert_eq!(compositor.focused, Some(C));
}

#[test]
fn close_action_asks_the_application_and_the_window_stays() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);

    assert_eq!(
        compositor.run(Action::CloseWindow),
        [Effect::RequestClose(B)]
    );
    assert_eq!(compositor.visible_windows(), [A, B]);

    compositor.run(go_to(2));
    assert_eq!(compositor.run(Action::CloseWindow), []);
}

#[test]
fn fill_action_hides_the_other_windows_and_shows_them_again() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);

    assert_eq!(
        compositor.run(Action::FillWorkspace),
        [Effect::Hide(A), Effect::Hide(B), place(C, FULL)]
    );
    assert_eq!(compositor.fill_position().as_deref(), Some("3 of 3"));

    assert_eq!(
        compositor.run(Action::FillWorkspace),
        [place(C, BOTTOM_RIGHT), Effect::Show(A), Effect::Show(B)]
    );
    assert_eq!(compositor.fill_position(), None);
}

#[test]
fn arrow_key_in_the_fill_state_fills_the_workspace_with_the_next_window() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);
    compositor.run(Action::FillWorkspace);

    assert_eq!(
        compositor.run(focus(Direction::Right)),
        [
            Effect::Hide(C),
            place(A, FULL),
            place(C, BOTTOM_RIGHT),
            Effect::Show(A),
            Effect::Focus(Some(A)),
        ]
    );
    assert_eq!(compositor.fill_position().as_deref(), Some("1 of 3"));
}

#[test]
fn new_window_ends_the_fill_state() {
    for opened_by in [OpenedBy::User, OpenedBy::Application] {
        let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
        compositor.run(Action::FillWorkspace);

        let window = new_window(C, "terminal", opened_by);
        let effects = compositor.controller.open_window(window).unwrap();
        compositor.apply(effects);

        assert_eq!(compositor.visible_windows(), [A, B, C], "{opened_by:?}");
    }
}

#[test]
fn window_of_an_application_fades_in_after_the_hidden_windows_appear() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.focus(A);
    compositor.run(Action::FillWorkspace);

    assert_eq!(
        compositor.open_by_application(C, "terminal"),
        [
            place(A, rect(4, 32, 634, 380)),
            place(C, rect(4, 416, 634, 380)),
            Effect::Show(B),
            Effect::FadeIn(C)
        ]
    );
}

#[test]
fn step_of_the_size_change_includes_the_scale() {
    let scale_of_settings_and_theme = 1.25 * 1.25;
    for (scale, step) in [(1.5, 24), (2.0, 32), (scale_of_settings_and_theme, 25)] {
        let mut compositor = FakeCompositor::new(WindowSettings { scale, ..SETTINGS });
        compositor.open(A);
        compositor.open(B);
        compositor.focus(A);
        compositor.run(Action::ResizeWindow);

        compositor.press(NamedKey::Right).unwrap();
        assert_eq!(
            compositor.bounds(A),
            rect(4, 32, 634 + step, 764),
            "{scale}"
        );
        compositor.press(NamedKey::Left).unwrap();
        assert_eq!(compositor.bounds(A), LEFT, "{scale}");
    }
}

#[test]
fn arrow_key_in_the_size_change_mode_moves_an_edge() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);
    assert_eq!(compositor.press(NamedKey::Left), None);

    compositor.run(Action::ResizeWindow);
    compositor.press(NamedKey::Left).unwrap();
    assert_eq!(compositor.bounds(A), rect(4, 32, 618, 764));
    assert_eq!(compositor.bounds(C), rect(626, 416, 650, 380));
    compositor.press(NamedKey::Down).unwrap();
    assert_eq!(compositor.bounds(B), rect(626, 32, 650, 396));
    assert_eq!(compositor.bounds(C), rect(626, 432, 650, 364));
    compositor.press(NamedKey::Up).unwrap();
    compositor.press(NamedKey::Right).unwrap();
    assert_eq!(compositor.bounds(A), LEFT);
    assert_eq!(compositor.bounds(C), BOTTOM_RIGHT);

    compositor.focus(A);
    compositor.run(Action::ResizeWindow);
    compositor.press(NamedKey::Right).unwrap();
    assert_eq!(compositor.bounds(A), rect(4, 32, 650, 764));
}

#[test]
fn enter_or_esc_ends_the_size_change_mode() {
    for key in [NamedKey::Enter, NamedKey::Esc] {
        let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
        compositor.run(Action::ResizeWindow);

        assert_eq!(compositor.press(NamedKey::Tab), Some(vec![]), "{key:?}");
        let character = Key::Character(KeyCharacter::new('A').unwrap());
        for key_for_window in [Some(character), None] {
            assert_eq!(
                compositor.controller.press_key(key_for_window),
                Some(vec![]),
                "no key goes to a window in the mode"
            );
        }
        assert_eq!(compositor.press(key), Some(vec![]));

        assert_eq!(compositor.press(NamedKey::Left), None);
        assert_eq!(compositor.press(key), None, "{key:?} goes to the window");
    }
}

#[test]
fn compositor_can_end_the_size_change_mode() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.run(Action::ResizeWindow);

    compositor.controller.end_size_change();
    assert_eq!(compositor.press(NamedKey::Left), None);

    compositor.drag_window(A, 100, 40);
    compositor.controller.end_size_change();
    assert!(compositor.controller.is_dragging());
}

#[test]
fn size_change_mode_ends_with_a_new_focus_and_in_the_fill_state() {
    for action in [
        focus(Direction::Left),
        Action::FillWorkspace,
        move_to(2),
        go_to(2),
    ] {
        let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
        compositor.run(Action::ResizeWindow);
        compositor.run(action);
        assert_eq!(compositor.press(NamedKey::Left), None, "{action}");
    }

    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.run(Action::FillWorkspace);
    compositor.run(Action::ResizeWindow);
    assert_eq!(compositor.press(NamedKey::Left), None);
}

#[test]
fn size_change_mode_continues_when_a_different_window_opens_or_closes() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.run(Action::ResizeWindow);

    compositor.open_by_application(C, "gallery");
    assert!(compositor.press(NamedKey::Left).is_some());
    compositor.close(C);
    assert!(compositor.press(NamedKey::Left).is_some());
}

#[test]
fn cursor_has_a_resize_shape_above_a_gap() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);

    let expected = [
        (635, 100, None),
        (636, 100, Some(CursorShape::ResizeHorizontal)),
        (643, 100, Some(CursorShape::ResizeHorizontal)),
        (644, 100, None),
        (900, 409, None),
        (900, 410, Some(CursorShape::ResizeVertical)),
        (900, 417, Some(CursorShape::ResizeVertical)),
        (900, 418, None),
    ];
    for (x, y, shape) in expected {
        compositor.move_pointer(x, y);
        assert_eq!(compositor.controller.cursor_override(), shape, "{x}, {y}");
    }

    compositor.move_pointer(640, 100);
    let effects = compositor.controller.leave_pointer();
    assert_eq!(compositor.apply(effects), []);
    assert_eq!(compositor.controller.cursor_override(), None);
}

#[test]
fn cursor_shape_goes_away_when_the_gap_goes_away() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.move_pointer(640, 100);

    compositor.run(Action::FillWorkspace);
    assert_eq!(compositor.controller.cursor_override(), None);
    compositor.run(Action::FillWorkspace);
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::ResizeHorizontal)
    );
}

#[test]
fn split_moves_with_the_pointer() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    assert_eq!(compositor.press_gap(100, 100), None);

    let border_of_a = 636;
    assert_eq!(compositor.press_gap(border_of_a, 100), Some(vec![]));
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::ResizeHorizontal)
    );
    assert_eq!(
        compositor.move_pointer(736, 500),
        [
            place(A, rect(4, 32, 734, 764)),
            place(B, rect(742, 32, 534, 764)),
        ]
    );
    assert_eq!(compositor.move_pointer(736, 600), []);

    compositor.move_pointer(0, 0);
    assert_eq!(compositor.bounds(A), rect(4, 32, 0, 764));
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::ResizeHorizontal)
    );
    compositor.move_pointer(636, 100);
    assert_eq!(compositor.bounds(A), LEFT);

    assert_eq!(compositor.release(), []);
    compositor.move_pointer(700, 100);
    assert_eq!(compositor.bounds(A), LEFT);
    assert_eq!(compositor.controller.cursor_override(), None);
}

#[test]
fn split_between_two_windows_one_above_the_other_moves_with_the_pointer() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);

    let border_of_b = 411;
    assert_eq!(compositor.press_gap(900, border_of_b), Some(vec![]));
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::ResizeVertical)
    );
    assert_eq!(
        compositor.move_pointer(100, 511),
        [
            place(B, rect(642, 32, 634, 480)),
            place(C, rect(642, 516, 634, 280)),
        ]
    );
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::ResizeVertical)
    );
}

#[test]
fn drag_continues_until_the_release_or_until_its_target_goes_away() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    assert!(!compositor.controller.is_dragging());

    compositor.press_gap(640, 100).unwrap();
    assert!(compositor.controller.is_dragging());
    compositor.release();
    assert!(!compositor.controller.is_dragging());
    compositor.press_gap(640, 100).unwrap();
    compositor.open_by_application(C, "terminal");
    assert!(!compositor.controller.is_dragging());

    compositor.drag_window(A, 100, 40);
    assert!(compositor.controller.is_dragging());
    compositor.close(C);
    assert!(compositor.controller.is_dragging());
    compositor.close(A);
    assert!(!compositor.controller.is_dragging());

    compositor.run(Action::ResizeWindow);
    assert!(!compositor.controller.is_dragging());
}

#[test]
fn drag_of_a_gap_ends_when_its_split_goes_away() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.press_gap(640, 100).unwrap();

    compositor.open_by_application(C, "terminal");
    assert_eq!(
        compositor.controller.cursor_override(),
        None,
        "the pointer can be at a different place than the gap"
    );
    compositor.move_pointer(740, 100);
    assert_eq!(compositor.bounds(B), RIGHT);
}

#[test]
fn dragged_window_goes_to_the_outlined_half() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);

    assert_eq!(compositor.drag_window(A, 100, 40), [Effect::Focus(Some(A))]);
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::NotAllowed)
    );
    compositor.move_pointer(1000, 500);
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::Move)
    );
    let outline = compositor.drop_outline.unwrap();
    assert_eq!(compositor.visible_windows(), [A, B, C]);
    assert_eq!(compositor.bounds(A), LEFT);

    compositor.release();
    assert_eq!(compositor.bounds(A), outline);
    assert_eq!(compositor.drop_outline, None);
    assert_eq!(compositor.controller.cursor_override(), None);
    assert_eq!(compositor.focused, Some(A));
}

#[test]
fn dragged_window_stays_after_a_release_outside_a_target() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.drag_window(A, 100, 40);
    compositor.move_pointer(1000, 500);

    let row_of_menu_bar = 10;
    assert_eq!(
        compositor.move_pointer(1000, row_of_menu_bar),
        [Effect::DropOutline(None)]
    );
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::NotAllowed)
    );
    assert_eq!(compositor.release(), []);
    assert_eq!(compositor.controller.cursor_override(), None);
    assert_eq!(compositor.bounds(A), LEFT);
}

#[test]
fn drag_of_a_window_ends_when_the_window_leaves_the_screen() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);

    for action in [move_to(2), go_to(3)] {
        compositor.run(go_to(1));
        let window = compositor.focused.unwrap();
        compositor.drag_window(window, 100, 40);
        compositor.run(action);
        assert_eq!(compositor.controller.cursor_override(), None, "{action}");
        assert_eq!(compositor.drop_outline, None, "{action}");
    }
}

#[test]
fn drag_of_the_focused_window_ends_the_size_change_mode() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.run(Action::ResizeWindow);

    compositor.drag_window(B, 1000, 40);
    assert_eq!(compositor.press(NamedKey::Left), None);
    compositor.release();
    assert_eq!(compositor.press(NamedKey::Left), None);
}

#[test]
fn window_that_fills_the_workspace_has_no_drop_target() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.run(Action::FillWorkspace);

    compositor.drag_window(B, 100, 40);
    compositor.move_pointer(1000, 500);

    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::NotAllowed)
    );
    assert_eq!(compositor.release(), []);
    assert_eq!(compositor.controller.cursor_override(), None);
}

#[test]
fn dragged_window_keeps_the_focus_above_a_different_window() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.set_settings(FOCUS_BY_POINTER);

    compositor.drag_window(A, 100, 40);
    compositor.move_pointer(1000, 500);
    let bottom_half_of_b = rect(4, 416, 1272, 380);
    assert_eq!(compositor.drop_outline, Some(bottom_half_of_b));
    assert_eq!(compositor.focused, Some(A));

    compositor.release();
    assert_eq!(compositor.bounds(A), bottom_half_of_b);
    assert_eq!(compositor.focused, Some(A));
}

#[test]
fn double_press_on_a_title_bar_changes_the_fill_state() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);

    assert_eq!(
        compositor.double_press_title_bar(A),
        [Effect::Hide(B), place(A, FULL), Effect::Focus(Some(A))]
    );
    assert_eq!(
        compositor.double_press_title_bar(A),
        [place(A, LEFT), Effect::Show(B)]
    );
}

#[test]
fn press_on_a_gap_ends_the_size_change_mode() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.run(Action::ResizeWindow);

    assert_eq!(compositor.press_gap(100, 100), None);
    assert!(compositor.press(NamedKey::Tab).is_some());

    compositor.press_gap(640, 100).unwrap();
    assert_eq!(compositor.press(NamedKey::Left), None);
    compositor.release();
    assert_eq!(compositor.press(NamedKey::Left), None);
}

#[test]
fn window_below_the_pointer_gets_the_focus_with_the_setting() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    assert_eq!(compositor.move_pointer(100, 100), [], "the mode is a press");

    assert_eq!(compositor.set_settings(FOCUS_BY_POINTER), []);
    assert_eq!(compositor.move_pointer(100, 101), [Effect::Focus(Some(A))]);
    assert_eq!(compositor.move_pointer(100, 102), []);
    assert_eq!(
        compositor.move_pointer(640, 102),
        [],
        "the focus stays when the pointer is on a gap"
    );
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::ResizeHorizontal)
    );
    assert_eq!(compositor.move_pointer(800, 102), [Effect::Focus(Some(B))]);
    assert_eq!(compositor.controller.cursor_override(), None);
}

#[test]
fn drag_of_a_gap_does_not_move_the_focus() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.set_settings(FOCUS_BY_POINTER);

    compositor.press_gap(640, 100).unwrap();
    compositor.move_pointer(0, 100);
    compositor.move_pointer(300, 100);

    assert_eq!(compositor.focused, Some(B));
}

#[test]
fn pointer_that_does_not_move_changes_the_cursor_and_not_the_focus() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.set_settings(FOCUS_BY_POINTER);

    let border_of_a = Point { x: 637, y: 100 };
    assert_eq!(compositor.controller.rest_pointer(border_of_a), []);
    assert_eq!(
        compositor.controller.cursor_override(),
        Some(CursorShape::ResizeHorizontal)
    );
    let content_of_a = Point { x: 100, y: 100 };
    assert_eq!(compositor.controller.rest_pointer(content_of_a), []);
    assert_eq!(compositor.controller.cursor_override(), None);
}

#[test]
fn size_change_mode_continues_with_new_settings() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.focus(A);
    compositor.run(Action::ResizeWindow);

    let settings = WindowSettings {
        scale: 2.0,
        ..SETTINGS
    };
    assert_eq!(compositor.set_settings(settings), []);

    compositor.press(NamedKey::Right).unwrap();
    assert_eq!(compositor.bounds(A), rect(4, 32, 634 + 32, 764));
}

#[test]
fn each_workspace_action_goes_to_its_workspace() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);

    assert_eq!(
        compositor.run(go_to(10)),
        [Effect::Hide(A), Effect::Hide(B), Effect::Focus(None)]
    );
    for number in 1..=10 {
        compositor.run(go_to(number));
        assert_eq!(compositor.snapshot.active_workspace.get(), number);
    }

    assert_eq!(compositor.run(Action::GoToPreviousWorkspace), []);
    compositor.run(go_to(1));
    compositor.run(Action::GoToPreviousWorkspace);
    assert_eq!(compositor.visible_windows(), []);
    assert_eq!(
        compositor.run(Action::GoToPreviousWorkspace),
        [Effect::Show(A), Effect::Show(B), Effect::Focus(Some(B))]
    );
}

#[test]
fn moved_window_gets_its_new_size_before_its_workspace_appears() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);

    assert_eq!(
        compositor.run(move_to(2)),
        [
            Effect::Hide(B),
            place(A, FULL),
            place(B, FULL),
            Effect::Focus(Some(A)),
        ]
    );
    assert_eq!(compositor.snapshot.workspaces[1].windows, [B]);

    assert_eq!(
        compositor.run(go_to(2)),
        [Effect::Hide(A), Effect::Show(B), Effect::Focus(Some(B))]
    );
}

#[test]
fn press_in_a_window_gives_it_the_focus() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);

    assert_eq!(compositor.focus(A), [Effect::Focus(Some(A))]);
    assert_eq!(compositor.focus(A), []);

    compositor.run(go_to(2));
    compositor.focus(B);
    assert_eq!(compositor.visible_windows(), [A, B]);
}

#[test]
fn snapshot_has_the_cells_and_the_focused_window() {
    let cell = |number, windows: &[WindowId]| WorkspaceCell {
        number: WorkspaceNumber::new(number).unwrap(),
        windows: windows.to_vec(),
        needs_attention: windows == [B],
    };
    let mut compositor = FakeCompositor::with_windows_of_user(&[A]);
    compositor.run(go_to(3));
    let empty = Snapshot {
        workspaces: vec![cell(1, &[A]), cell(3, &[])],
        active_workspace: WorkspaceNumber::new(3).unwrap(),
        focused_window: None,
    };
    assert_eq!(compositor.snapshot, empty);

    compositor.open_by_application(B, "gallery");
    let effects = compositor
        .controller
        .set_title(B, "Buttons".to_owned())
        .unwrap();
    compositor.apply(effects);
    compositor.run(Action::FillWorkspace);

    assert_eq!(
        compositor.snapshot,
        Snapshot {
            workspaces: vec![cell(1, &[A]), cell(3, &[B])],
            active_workspace: WorkspaceNumber::new(3).unwrap(),
            focused_window: Some(FocusedWindow {
                window: B,
                description: WindowDescription {
                    application: ApplicationId("gallery".to_owned()),
                    title: "Buttons".to_owned(),
                },
                fill_position: FillPosition::find(&[B], |&window| window == B),
            }),
        }
    );
}

#[test]
fn new_work_area_and_new_settings_place_each_window() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B, C]);
    compositor.run(move_to(2));

    let screen = Screen {
        work_area: SCREEN.bounds,
        ..SCREEN
    };
    assert_eq!(
        compositor.set_screen(screen),
        [
            place(A, rect(4, 4, 634, 792)),
            place(B, rect(642, 4, 634, 792)),
            place(C, rect(4, 4, 1272, 792)),
        ]
    );

    let settings = WindowSettings {
        tiling: TilingLayout::Column,
        focus_mode: FocusMode::Press,
        spacing: Spacing { gap: 0, border: 1 },
        scale: 1.0,
    };
    assert_eq!(
        compositor.set_settings(settings),
        [
            place(A, rect(0, 0, 768, 800)),
            place(B, rect(768, 0, 512, 800)),
            place(C, rect(0, 0, 1280, 800)),
        ]
    );
}

#[test]
fn windows_get_their_places_in_the_order_of_the_workspaces() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A]);
    compositor.run(go_to(2));
    compositor.open(B);

    let screen = Screen {
        work_area: SCREEN.bounds,
        ..SCREEN
    };
    let full = rect(4, 4, 1272, 792);
    assert_eq!(
        compositor.set_screen(screen),
        [place(A, full), place(B, full)]
    );
}

#[test]
fn window_in_full_screen_covers_the_menu_bar() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);

    assert_eq!(
        compositor.set_full_screen(B, true),
        [
            Effect::Hide(A),
            place(B, SCREEN.bounds),
            Effect::FullScreen(Some(B))
        ]
    );
    assert_eq!(
        compositor.run(go_to(2)),
        [
            Effect::Hide(B),
            Effect::FullScreen(None),
            Effect::Focus(None)
        ]
    );
    compositor.run(go_to(1));
    assert_eq!(
        compositor.run(focus(Direction::Left)),
        [
            place(B, RIGHT),
            Effect::Show(A),
            Effect::FullScreen(None),
            Effect::Focus(Some(A))
        ]
    );
}

#[test]
fn fill_action_ends_the_full_screen() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.set_full_screen(B, true);

    assert_eq!(
        compositor.run(Action::FillWorkspace),
        [place(B, RIGHT), Effect::Show(A), Effect::FullScreen(None)]
    );
}

#[test]
fn fill_action_in_full_screen_keeps_the_fill_state() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.run(Action::FillWorkspace);
    compositor.set_full_screen(B, true);

    assert_eq!(
        compositor.run(Action::FillWorkspace),
        [place(B, FULL), Effect::FullScreen(None)]
    );
    assert_eq!(compositor.visible_windows(), [B]);
}

#[test]
fn window_in_full_screen_gets_the_size_of_a_new_screen() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.set_full_screen(B, true);

    let screen = Screen {
        bounds: rect(0, 0, 1920, 1080),
        work_area: rect(0, 28, 1920, 1052),
    };
    assert_eq!(
        compositor.set_screen(screen),
        [
            place(A, rect(4, 32, 954, 1044)),
            place(B, rect(0, 0, 1920, 1080)),
        ]
    );
}

#[test]
fn window_in_full_screen_hides_a_window_that_opens_by_itself() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A]);
    compositor.set_full_screen(A, true);

    assert_eq!(
        compositor.open_by_application(B, "gallery"),
        [place(B, RIGHT)]
    );
    assert_eq!(
        compositor.set_full_screen(A, false),
        [place(A, LEFT), Effect::Show(B), Effect::FullScreen(None)]
    );
}

#[test]
fn window_in_full_screen_takes_the_pointer_and_the_keys() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.set_settings(FOCUS_BY_POINTER);
    compositor.set_full_screen(B, true);

    let (column_of_a, column_of_hidden_gap) = (100, 640);
    assert_eq!(compositor.move_pointer(column_of_a, 100), []);
    assert_eq!(compositor.move_pointer(column_of_hidden_gap, 100), []);
    assert_eq!(compositor.press_gap(column_of_hidden_gap, 100), None);
    compositor.run(Action::ResizeWindow);
    assert_eq!(compositor.press(NamedKey::Left), None);
}

#[test]
fn dragged_window_stays_after_its_outline_goes_away() {
    let mut compositor = FakeCompositor::with_windows_of_user(&[A, B]);
    compositor.drag_window(B, 1000, 40);
    compositor.move_pointer(100, 500);
    assert!(compositor.drop_outline.is_some());

    compositor.set_full_screen(B, true);
    assert_eq!(compositor.drop_outline, None);
    compositor.release();
    compositor.set_full_screen(B, false);

    assert_eq!(compositor.bounds(A), LEFT);
    assert_eq!(compositor.bounds(B), RIGHT);
}

fn assert_each_sequence_shows_the_model(compositor: &FakeCompositor, input_count: u32) {
    if input_count == 0 {
        return;
    }
    let assert_after = |input: &dyn Fn(&mut FakeCompositor)| {
        let mut compositor = compositor.clone();
        input(&mut compositor);
        assert_each_sequence_shows_the_model(&compositor, input_count - 1);
    };
    let unused_id = WindowId(u64::from(input_count) + 10);
    assert_after(&|c| drop(c.open(unused_id)));
    assert_after(&|c| drop(c.open_by_application(unused_id, "gallery")));
    for action in [
        focus(Direction::Left),
        Action::MoveWindow(Direction::Up),
        Action::FillWorkspace,
        Action::ResizeWindow,
        go_to(2),
        move_to(2),
        Action::GoToPreviousWorkspace,
    ] {
        assert_after(&|c| drop(c.run(action)));
    }
    if let Some(focused) = compositor.focused {
        assert_after(&|c| drop(c.close(focused)));
        assert_after(&|c| drop(c.set_full_screen(focused, true)));
        assert_after(&|c| drop(c.drag_window(focused, 100, 40)));
    }
    assert_after(&|c| drop(c.press(NamedKey::Left)));
    assert_after(&|c| drop(c.press_gap(640, 100)));
    assert_after(&|c| drop(c.move_pointer(1000, 500)));
    assert_after(&|c| drop(c.release()));
}

#[test]
fn effects_of_each_sequence_of_inputs_show_the_model() {
    assert_each_sequence_shows_the_model(&FakeCompositor::with_windows_of_user(&[A, B]), 4);
}

#[test]
fn action_that_is_not_for_a_window_or_a_workspace_changes_nothing() {
    let mut controller = Controller::new(DisplayId(0), SCREEN, SETTINGS);

    for action in Action::all() {
        let is_window_management = matches!(
            action.group(),
            ActionGroup::Windows | ActionGroup::Workspaces
        );
        assert_eq!(
            controller.run_action(action).is_some(),
            is_window_management,
            "{action}"
        );
    }
}

#[test]
fn unknown_window_is_an_error() {
    let mut controller = Controller::new(DisplayId(0), SCREEN, SETTINGS);
    let error = Err(LayoutError::UnknownWindow(D));

    assert_eq!(controller.close_window(D), error);
    assert_eq!(controller.focus_window(D), error);
    assert_eq!(controller.set_title(D, String::new()), error);
    assert_eq!(controller.set_full_screen(D, true), error);
    assert_eq!(controller.drag_window(D, Point { x: 0, y: 0 }), error);
    assert_eq!(controller.double_press_title_bar(D), error);

    let window = new_window(D, "terminal", OpenedBy::User);
    controller.open_window(window.clone()).unwrap();
    assert_eq!(
        controller.open_window(window),
        Err(LayoutError::DuplicateWindow(D))
    );
}
