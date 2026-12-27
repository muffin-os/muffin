use super::*;
use crate::fixtures::{A, B, C, D, GEOMETRY, new_window, rect};
use crate::layout::Spacing;

const DISPLAY: DisplayId = DisplayId(7);

fn number(number: u8) -> WorkspaceNumber {
    WorkspaceNumber::new(number).unwrap()
}

fn empty() -> Workspaces {
    Workspaces::new(DISPLAY, TilingLayout::Dwindle, GEOMETRY)
}

fn with_windows_of_user(windows: &[WindowId]) -> Workspaces {
    let mut workspaces = empty();
    for &window in windows {
        open_by_user(&mut workspaces, window);
    }
    workspaces
}

fn open_by_user(workspaces: &mut Workspaces, window: WindowId) {
    workspaces
        .open_window(new_window(window, "terminal", OpenedBy::User))
        .unwrap();
}

fn open_by_application(workspaces: &mut Workspaces, window: WindowId, application: &str) {
    workspaces
        .open_window(new_window(window, application, OpenedBy::Application))
        .unwrap();
}

fn full_screen_window(workspaces: &Workspaces) -> Option<WindowId> {
    workspaces.focus()?.full_screen_window()
}

fn visible_tiles(workspaces: &Workspaces) -> Vec<Tile> {
    let screen_bounds = rect(0, 0, 1280, 800);
    let placed = workspaces.placed_windows(screen_bounds).into_iter();
    placed
        .filter(|window| window.is_visible)
        .map(|window| window.tile)
        .collect()
}

fn visible_bounds(workspaces: &Workspaces) -> Vec<Rect> {
    let tiles = visible_tiles(workspaces).into_iter();
    tiles.map(|tile| tile.bounds).collect()
}

fn active_windows(workspaces: &Workspaces) -> Vec<WindowId> {
    workspaces
        .active()
        .map_or_else(Vec::new, |workspace| workspace.layout.windows())
}

fn fill_position(workspaces: &Workspaces) -> Option<String> {
    let position = workspaces.snapshot().focused_window?.fill_position?;
    Some(position.to_string())
}

fn windows_by_number(workspaces: &Workspaces) -> Vec<(u8, Vec<WindowId>)> {
    let cells = workspaces.cells().into_iter();
    cells
        .map(|cell| (cell.number.get(), cell.windows))
        .collect()
}

fn numbers_with_attention(workspaces: &Workspaces) -> Vec<u8> {
    let cells = workspaces.cells().into_iter();
    cells
        .filter(|cell| cell.needs_attention)
        .map(|cell| cell.number.get())
        .collect()
}

#[test]
fn workspace_exists_while_it_has_a_window_or_is_on_the_screen() {
    let mut workspaces = without_windows();
    assert_eq!(windows_by_number(&workspaces), [(1, vec![])]);

    open_by_user(&mut workspaces, A);
    workspaces.go_to(number(3));
    assert_eq!(windows_by_number(&workspaces), [(1, vec![A]), (3, vec![])]);

    workspaces.go_to(number(2));
    assert_eq!(windows_by_number(&workspaces), [(1, vec![A]), (2, vec![])]);

    workspaces.close_window(A).unwrap();
    assert_eq!(windows_by_number(&workspaces), [(2, vec![])]);
}

#[test]
fn active_workspace_exists_after_its_last_window_closes() {
    let mut workspaces = with_windows_of_user(&[A]);

    workspaces.close_window(A).unwrap();

    assert_eq!(windows_by_number(&workspaces), [(1, vec![])]);
    assert_eq!(workspaces.focused_window(), None);
}

#[test]
fn each_number_goes_to_its_workspace() {
    let mut workspaces = without_windows();
    for number in WorkspaceNumber::all() {
        workspaces.go_to(number);
        assert_eq!(workspaces.active_number(), number);
        open_by_user(&mut workspaces, WindowId(number.get().into()));
    }

    for number in WorkspaceNumber::all() {
        workspaces.go_to(number);
        assert_eq!(active_windows(&workspaces), [WindowId(number.get().into())]);
    }
}

#[test]
fn previous_workspace_appears_again() {
    let mut workspaces = with_windows_of_user(&[A]);
    workspaces.go_to_previous();
    assert_eq!(workspaces.active_number(), number(1));

    workspaces.go_to(number(2));
    workspaces.go_to(number(4));
    let already_active = number(4);
    workspaces.go_to(already_active);

    workspaces.go_to_previous();
    assert_eq!(
        windows_by_number(&workspaces),
        [(1, vec![A]), (2, vec![])],
        "workspace 2 had no window and appears as an empty workspace"
    );
    workspaces.go_to_previous();
    assert_eq!(workspaces.active_number(), number(4));
}

#[test]
fn window_has_the_focus_again_when_its_workspace_appears() {
    let mut workspaces = with_windows_of_user(&[A, B, C]);
    workspaces.focus_window(B).unwrap();

    workspaces.go_to(number(2));
    assert_eq!(workspaces.focused_window(), None);
    open_by_user(&mut workspaces, D);

    workspaces.go_to(number(1));
    assert_eq!(workspaces.focused_window(), Some(B));
    workspaces.go_to(number(2));
    assert_eq!(workspaces.focused_window(), Some(D));
}

#[test]
fn focus_on_a_hidden_window_shows_its_workspace() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    workspaces.go_to(number(2));

    workspaces.focus_window(A).unwrap();

    assert_eq!(workspaces.active_number(), number(1));
    assert_eq!(workspaces.focused_window(), Some(A));
    workspaces.go_to_previous();
    assert_eq!(workspaces.active_number(), number(2));
}

#[test]
fn moved_window_goes_to_the_other_workspace_and_the_screen_stays() {
    let mut workspaces = with_windows_of_user(&[A, B, C]);
    workspaces.focus_window(B).unwrap();

    workspaces.move_focused_window(number(10));

    assert_eq!(workspaces.active_number(), number(1));
    assert_eq!(
        windows_by_number(&workspaces),
        [(1, vec![A, C]), (10, vec![B])]
    );
    assert_eq!(workspaces.focused_window(), Some(C));
    assert_eq!(numbers_with_attention(&workspaces), []);
}

#[test]
fn moved_window_splits_the_focused_window_of_the_other_workspace() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    workspaces.focus_window(A).unwrap();
    workspaces.go_to(number(2));
    open_by_user(&mut workspaces, C);

    workspaces.move_focused_window(number(1));

    assert_eq!(
        windows_by_number(&workspaces),
        [(1, vec![A, C, B]), (2, vec![])]
    );
    assert_eq!(workspaces.focused_window(), None);
    workspaces.go_to(number(1));
    assert_eq!(workspaces.focused_window(), Some(C));
}

#[test]
fn move_needs_a_focused_window_and_a_different_workspace() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    workspaces.move_focused_window(number(1));
    assert_eq!(windows_by_number(&workspaces), [(1, vec![A, B])]);
    assert_eq!(workspaces.focused_window(), Some(B));

    workspaces.go_to(number(2));
    workspaces.move_focused_window(number(3));
    assert_eq!(
        windows_by_number(&workspaces),
        [(1, vec![A, B]), (2, vec![])]
    );
}

#[test]
fn window_of_the_user_splits_the_focused_window_and_gets_the_focus() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    workspaces.focus_window(A).unwrap();

    open_by_user(&mut workspaces, C);

    assert_eq!(active_windows(&workspaces), [A, C, B]);
    assert_eq!(workspaces.focused_window(), Some(C));
    assert_eq!(numbers_with_attention(&workspaces), []);
}

#[test]
fn window_of_an_application_splits_a_window_of_the_same_application() {
    let mut workspaces = with_windows_of_user(&[A]);
    workspaces
        .open_window(new_window(B, "gallery", OpenedBy::User))
        .unwrap();
    open_by_user(&mut workspaces, C);

    open_by_application(&mut workspaces, D, "gallery");

    assert_eq!(active_windows(&workspaces), [A, B, D, C]);
    assert_eq!(workspaces.focused_window(), Some(C));
    assert_eq!(numbers_with_attention(&workspaces), [1]);
}

#[test]
fn window_of_an_application_without_a_window_here_splits_the_largest_window() {
    let mut workspaces = without_windows();
    workspaces
        .open_window(new_window(D, "gallery", OpenedBy::User))
        .unwrap();
    workspaces.go_to(number(2));
    for window in [A, B] {
        open_by_user(&mut workspaces, window);
    }
    workspaces.focus_window(A).unwrap();
    open_by_user(&mut workspaces, C);
    assert_eq!(workspaces.tiled_layout().unwrap().largest_window(), B);

    open_by_application(&mut workspaces, WindowId(5), "gallery");

    assert_eq!(
        windows_by_number(&workspaces),
        [(1, vec![D]), (2, vec![A, C, B, WindowId(5)])],
        "the window stays on the current workspace"
    );
    assert_eq!(workspaces.focused_window(), Some(C));
    assert_eq!(numbers_with_attention(&workspaces), [2]);
}

#[test]
fn window_of_an_application_gets_the_focus_on_an_empty_workspace() {
    let mut workspaces = without_windows();

    open_by_application(&mut workspaces, A, "gallery");

    assert_eq!(workspaces.focused_window(), Some(A));
    assert_eq!(numbers_with_attention(&workspaces), [1]);
}

#[test]
fn attention_mark_goes_away_when_the_workspace_appears() {
    let mut workspaces = with_windows_of_user(&[A]);
    open_by_application(&mut workspaces, B, "gallery");

    workspaces.go_to(number(2));
    open_by_user(&mut workspaces, C);
    open_by_application(&mut workspaces, D, "gallery");
    assert_eq!(numbers_with_attention(&workspaces), [1, 2]);

    workspaces.go_to(number(1));
    assert_eq!(numbers_with_attention(&workspaces), [2]);
    assert_eq!(workspaces.focused_window(), Some(A));
}

#[test]
fn attention_mark_stays_until_each_marked_window_closes_or_gets_the_focus() {
    let mut workspaces = with_windows_of_user(&[A]);
    for window in [B, C] {
        open_by_application(&mut workspaces, window, "gallery");
    }

    workspaces.focus_window(B).unwrap();
    assert_eq!(numbers_with_attention(&workspaces), [1]);
    workspaces.close_window(C).unwrap();
    assert_eq!(numbers_with_attention(&workspaces), []);
}

#[test]
fn hidden_window_keeps_its_attention_mark_when_a_different_window_closes() {
    let mut workspaces = with_windows_of_user(&[A]);
    open_by_application(&mut workspaces, B, "gallery");
    workspaces.go_to(number(2));

    workspaces.close_window(A).unwrap();
    assert_eq!(numbers_with_attention(&workspaces), [1]);

    workspaces.go_to(number(1));
    assert_eq!(workspaces.focused_window(), Some(B));
    assert_eq!(numbers_with_attention(&workspaces), []);
}

#[test]
fn visible_window_loses_its_attention_mark_when_it_takes_the_space_and_the_focus() {
    let mut workspaces = with_windows_of_user(&[A]);
    open_by_application(&mut workspaces, B, "gallery");

    workspaces.close_window(A).unwrap();

    assert_eq!(workspaces.focused_window(), Some(B));
    assert_eq!(numbers_with_attention(&workspaces), []);
}

#[test]
fn moved_window_loses_its_attention_mark() {
    let mut workspaces = without_windows();
    open_by_application(&mut workspaces, A, "gallery");
    assert_eq!(numbers_with_attention(&workspaces), [1]);

    workspaces.move_focused_window(number(2));

    assert_eq!(windows_by_number(&workspaces), [(1, vec![]), (2, vec![A])]);
    assert_eq!(numbers_with_attention(&workspaces), []);
}

#[test]
fn window_that_takes_the_space_of_a_closed_window_gets_the_focus() {
    let mut workspaces = with_windows_of_user(&[A, B, C]);

    workspaces.close_window(C).unwrap();
    assert_eq!(workspaces.focused_window(), Some(B));
    workspaces.focus_window(A).unwrap();
    workspaces.close_window(A).unwrap();
    assert_eq!(workspaces.focused_window(), Some(B));
}

#[test]
fn focus_stays_when_a_different_window_closes() {
    let mut workspaces = with_windows_of_user(&[A, B, C]);
    workspaces.focus_window(A).unwrap();

    workspaces.close_window(C).unwrap();

    assert_eq!(workspaces.focused_window(), Some(A));
}

#[test]
fn focus_of_a_hidden_workspace_goes_to_the_window_that_takes_the_space() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    workspaces.go_to(number(2));
    open_by_user(&mut workspaces, C);

    workspaces.close_window(B).unwrap();

    assert_eq!(workspaces.focused_window(), Some(C));
    workspaces.go_to(number(1));
    assert_eq!(workspaces.focused_window(), Some(A));
}

#[test]
fn cell_has_the_windows_in_the_order_of_the_layout() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    workspaces.focus_window(A).unwrap();
    open_by_application(&mut workspaces, C, "terminal");
    workspaces.go_to(number(4));

    assert_eq!(
        workspaces.cells(),
        [
            WorkspaceCell {
                number: number(1),
                windows: vec![A, C, B],
                needs_attention: true,
            },
            WorkspaceCell {
                number: number(4),
                windows: vec![],
                needs_attention: false,
            },
        ]
    );
}

#[test]
fn window_is_known_on_each_workspace() {
    let mut workspaces = with_windows_of_user(&[A]);
    workspaces.go_to(number(2));

    assert_eq!(
        workspaces.open_window(new_window(A, "terminal", OpenedBy::User)),
        Err(LayoutError::DuplicateWindow(A))
    );
    assert_eq!(
        workspaces.close_window(B),
        Err(LayoutError::UnknownWindow(B))
    );
    assert_eq!(
        workspaces.focus_window(B),
        Err(LayoutError::UnknownWindow(B))
    );
    assert_eq!(windows_by_number(&workspaces), [(1, vec![A]), (2, vec![])]);

    workspaces.close_window(A).unwrap();
    open_by_user(&mut workspaces, A);
    assert_eq!(windows_by_number(&workspaces), [(2, vec![A])]);
}

#[test]
fn neighbor_gets_the_focus() {
    let mut workspaces = with_windows_of_user(&[A, B, C]);

    workspaces.focus_neighbor(Direction::Up);
    assert_eq!(workspaces.focused_window(), Some(B));
    workspaces.focus_neighbor(Direction::Left);
    assert_eq!(workspaces.focused_window(), Some(A));
    workspaces.focus_neighbor(Direction::Left);
    assert_eq!(
        workspaces.focused_window(),
        Some(A),
        "A is at the left edge"
    );
}

#[test]
fn window_that_changes_its_place_with_its_neighbor_keeps_the_focus() {
    let mut workspaces = with_windows_of_user(&[A, B, C]);

    workspaces.exchange_focused_with_neighbor(Direction::Left);
    assert_eq!(active_windows(&workspaces), [C, B, A]);
    assert_eq!(workspaces.focused_window(), Some(C));

    workspaces.exchange_focused_with_neighbor(Direction::Up);
    assert_eq!(
        active_windows(&workspaces),
        [C, B, A],
        "C is at the top edge"
    );
}

#[test]
fn window_that_fills_the_workspace_hides_the_others_and_gets_its_place_back() {
    let mut workspaces = with_windows_of_user(&[A, B, C]);
    workspaces.focus_window(A).unwrap();
    workspaces.move_edge_of_focused(Axis::Horizontal, 48);
    workspaces.focus_window(B).unwrap();
    let before = visible_tiles(&workspaces);
    let split = workspaces
        .tiled_layout()
        .unwrap()
        .split_at(Point { x: 688, y: 100 });

    workspaces.toggle_fill();

    let bounds = rect(4, 32, 1272, 764);
    assert_eq!(visible_tiles(&workspaces), [Tile { window: B, bounds }]);
    assert_eq!(fill_position(&workspaces).as_deref(), Some("2 of 3"));
    assert!(workspaces.tiled_layout().is_none());
    workspaces.move_edge_of_focused(Axis::Horizontal, 16);
    assert_eq!(workspaces.move_split(split.unwrap(), 16), None);
    workspaces.drop_window(A, Point { x: 700, y: 100 }).unwrap();

    workspaces.toggle_fill();

    assert_eq!(visible_tiles(&workspaces), before);
    assert_eq!(fill_position(&workspaces), None);
    assert_eq!(workspaces.focused_window(), Some(B));
}

#[test]
fn hidden_tiles_do_not_change_in_full_screen() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    let before = visible_tiles(&workspaces);
    let on_gap = Point { x: 640, y: 100 };
    let split = workspaces.tiled_layout().unwrap().split_at(on_gap).unwrap();
    let top_of_a = Point { x: 100, y: 100 };

    workspaces.set_full_screen(B, true).unwrap();
    workspaces.move_edge_of_focused(Axis::Horizontal, 16);
    assert_eq!(workspaces.move_split(split, 16), None);
    workspaces.drop_window(B, top_of_a).unwrap();
    workspaces.set_full_screen(B, false).unwrap();

    assert_eq!(visible_tiles(&workspaces), before);
}

#[test]
fn dropped_window_moves_on_its_own_workspace() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    let top_of_a = Point { x: 100, y: 100 };
    workspaces.go_to(number(2));
    assert_eq!(
        workspaces.drop_window(C, top_of_a),
        Err(LayoutError::UnknownWindow(C))
    );

    workspaces.drop_window(B, top_of_a).unwrap();

    assert_eq!(
        windows_by_number(&workspaces),
        [(1, vec![B, A]), (2, vec![])]
    );
}

#[test]
fn window_that_gets_the_focus_fills_the_workspace_in_place_of_the_window_before() {
    let mut workspaces = with_windows_of_user(&[A, B, C]);
    workspaces.toggle_fill();
    assert_eq!(fill_position(&workspaces).as_deref(), Some("3 of 3"));

    workspaces.focus_neighbor(Direction::Right);
    assert_eq!(workspaces.focused_window(), Some(A));
    assert_eq!(fill_position(&workspaces).as_deref(), Some("1 of 3"));

    workspaces.focus_window(B).unwrap();
    assert_eq!(fill_position(&workspaces).as_deref(), Some("2 of 3"));
}

#[test]
fn new_window_ends_the_fill_state() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    workspaces.toggle_fill();

    open_by_user(&mut workspaces, C);

    assert_eq!(fill_position(&workspaces), None);
    assert_eq!(
        visible_tiles(&workspaces),
        visible_tiles(&with_windows_of_user(&[A, B, C]))
    );
}

#[test]
fn only_the_close_of_the_window_that_fills_the_workspace_ends_the_fill_state() {
    let mut workspaces = with_windows_of_user(&[A, B, C]);
    workspaces.focus_window(B).unwrap();
    workspaces.toggle_fill();

    workspaces.close_window(A).unwrap();
    assert_eq!(fill_position(&workspaces).as_deref(), Some("1 of 2"));

    workspaces.close_window(B).unwrap();
    assert_eq!(fill_position(&workspaces), None);
    assert_eq!(
        visible_tiles(&workspaces),
        visible_tiles(&with_windows_of_user(&[C]))
    );
}

#[test]
fn change_of_the_tiling_keeps_the_fill_state() {
    let mut workspaces = with_windows_of_user(&[A, B, C, D]);
    workspaces.focus_window(C).unwrap();
    workspaces.toggle_fill();

    workspaces.set_tiling(TilingLayout::Column);

    assert_eq!(fill_position(&workspaces).as_deref(), Some("3 of 4"));
}

#[test]
fn full_screen_ends_when_the_window_loses_the_focus_of_its_workspace() {
    let operations: [fn(&mut Workspaces); 6] = [
        |w| w.focus_neighbor(Direction::Left),
        |w| open_by_user(w, C),
        |w| w.close_window(B).unwrap(),
        |w| w.move_focused_window(number(2)),
        |w| w.set_full_screen(B, false).unwrap(),
        Workspaces::toggle_fill,
    ];
    for operation in operations {
        let mut workspaces = with_windows(&[A, B]);
        workspaces.set_full_screen(B, true).unwrap();
        assert_eq!(workspaces.active().full_screen_window(), Some(B));

        operation(&mut workspaces);

        for (_, workspace) in workspaces.numbered_workspaces() {
            assert_eq!(workspace.full_screen_window(), None, "{workspace:?}");
            assert_eq!(workspace.layout.filled_window(), None, "{workspace:?}");
        }
    }
}

#[test]
fn full_screen_continues_when_its_workspace_appears_again() {
    let mut workspaces = with_windows(&[A, B]);
    workspaces.set_full_screen(B, true).unwrap();

    open_by_application(&mut workspaces, C, gallery());
    workspaces.go_to(number(2));
    assert_eq!(workspaces.active().full_screen_window(), None);
    workspaces.close_window(A).unwrap();
    workspaces.go_to(number(1));

    assert_eq!(workspaces.active().full_screen_window(), Some(B));
}

#[test]
fn full_screen_needs_the_focus_of_the_workspace() {
    let mut workspaces = with_windows(&[A, B]);

    workspaces.set_full_screen(A, true).unwrap();
    assert_eq!(workspaces.active().full_screen_window(), None);

    workspaces.go_to(number(2));
    workspaces.set_full_screen(B, true).unwrap();
    workspaces.go_to(number(1));
    assert_eq!(workspaces.active().full_screen_window(), Some(B));
    assert_eq!(
        workspaces.set_full_screen(C, true),
        Err(LayoutError::UnknownWindow(C))
    );
}

#[test]
fn new_geometry_and_new_tiling_change_each_workspace() {
    let geometry = Geometry {
        work_area: rect(0, 0, 1000, 500),
        spacing: Spacing { gap: 10, border: 1 },
    };
    let mut workspaces = with_windows_of_user(&[A, B, C]);
    workspaces.go_to(number(2));
    open_by_user(&mut workspaces, D);

    workspaces.set_geometry(geometry);
    workspaces.set_tiling(TilingLayout::Column);

    assert_eq!(visible_bounds(&workspaces), [rect(10, 10, 980, 480)]);
    workspaces.go_to(number(1));
    let expected = [
        rect(10, 10, 582, 480),
        rect(602, 10, 388, 235),
        rect(602, 255, 388, 235),
    ];
    assert_eq!(visible_bounds(&workspaces), expected);

    workspaces.go_to(number(3));
    for window in [5, 6, 7].map(WindowId) {
        open_by_user(&mut workspaces, window);
    }
    assert_eq!(visible_bounds(&workspaces), expected, "workspace 3 is new");
}

#[test]
fn workspaces_are_on_their_display() {
    assert_eq!(empty().display(), DISPLAY);
}

/// Examines the invariants of `workspaces` now and after each operation of each
/// sequence of `depth` operations on the workspaces 1 and 2:
///
/// - Each window of `open_windows` is on exactly one workspace.
/// - Each workspace with a window has one of its windows as the focused window.
/// - Only the focused window can fill a workspace.
/// - A workspace without a window is not in full screen.
/// - Each attention mark is on a window of its workspace.
/// - Each hidden workspace has a window.
///
/// `open_windows` is in the order of the ids.
fn assert_invariants_hold(workspaces: &Workspaces, open_windows: &[WindowId], depth: u32) {
    let mut all_windows = Vec::new();
    for workspace in workspaces.workspaces_with_windows.values() {
        let windows = workspace.layout.windows();
        match workspace.focused {
            Some(focused) => assert!(windows.contains(&focused), "{workspace:?}"),
            None => {
                assert_eq!(windows, [], "{workspace:?}");
                assert!(!workspace.is_full_screen, "{workspace:?}");
            }
        }
        if let Some(filled) = workspace.layout.filled_window() {
            assert_eq!(workspace.focused, Some(filled), "{workspace:?}");
        }
        if let Some(filled) = workspace.layout.filled_window() {
            assert_eq!(workspace.focused, Some(filled), "{workspace:?}");
        }
        for marked in &workspace.attention {
            assert!(windows.contains(marked), "{workspace:?}");
        }
        all_windows.extend(windows);
    }
    all_windows.sort_unstable_by_key(|window| window.0);
    assert_eq!(all_windows, open_windows, "each one is on one workspace");
    assert_eq!(workspaces.descriptions.len(), open_windows.len());

    if operation_count == 0 {
        return;
    }
    let assert_after = |operation: &dyn Fn(&mut Workspaces), open_windows: &[WindowId]| {
        let mut workspaces = workspaces.clone();
        operation(&mut workspaces);
        assert_invariants_after_each_sequence(&workspaces, open_windows, operation_count - 1);
    };
    let lowest_new_id = WindowId(u64::from(operation_count));
    let with_new_window = [&[lowest_new_id], open_windows].concat();
    assert_after(&|w| open_by_user(w, lowest_new_id), &with_new_window);
    assert_after(
        &|w| open_by_application(w, lowest_new_id, "gallery"),
        &with_new_window,
    );
    assert_after(&Workspaces::go_to_previous, open_windows);
    assert_after(&Workspaces::toggle_fill, open_windows);
    for number in [number(1), number(2)] {
        assert_after(&|w| w.go_to(number), open_windows);
        assert_after(&|w| w.move_focused_window(number), open_windows);
    }
    for &window in open_windows {
        assert_after(&|w| w.focus_window(window).unwrap(), open_windows);
        let mut others = open_windows.to_vec();
        others.retain(|&other| other != window);
        assert_after(&|w| w.close_window(window).unwrap(), &others);
    }
}

#[test]
fn no_sequence_of_operations_breaks_an_invariant() {
    assert_invariants_after_each_sequence(&without_windows(), &[], 6);
}
