use super::*;
use crate::fixtures::{A, B, C, D, GEOMETRY, new_window, rect};
use crate::layout::Spacing;

const DISPLAY: DisplayId = DisplayId(7);

const A: WindowId = WindowId(1);
const B: WindowId = WindowId(2);
const C: WindowId = WindowId(3);
const D: WindowId = WindowId(4);

fn number(number: u8) -> WorkspaceNumber {
    WorkspaceNumber::new(number).unwrap()
}

fn without_windows() -> Workspaces {
    Workspaces::new(DISPLAY, TilingLayout::Dwindle, GEOMETRY)
}

fn with_windows_of_user(windows: &[WindowId]) -> Workspaces {
    let mut workspaces = without_windows();
    for &window in windows {
        open_by_user(&mut workspaces, window);
    }
    workspaces
}

fn open_by_user(workspaces: &mut Workspaces, window: WindowId) {
    workspaces.open_window(window).unwrap();
}

fn full_screen_window(workspaces: &Workspaces) -> Option<WindowId> {
    workspaces.focus()?.full_screen_window()
}

/// The areas of the visible windows.
fn bounds(workspaces: &Workspaces) -> Vec<Rect> {
    let tiles = workspaces.active().layout().tiles().into_iter();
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
fn window_of_the_user_splits_the_focused_window_and_gets_the_focus() {
    let mut workspaces = with_windows_of_user(&[A, B]);
    workspaces.focus_window(A).unwrap();

    open_by_user(&mut workspaces, C);

    assert_eq!(windows(&workspaces), [A, C, B]);
    assert_eq!(focused(&workspaces), Some(C));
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
    open_by_user(&mut workspaces, C);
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
        workspaces.open_window(A),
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
fn each_workspace_is_on_the_display_of_the_model() {
    let mut workspaces = with_windows(&[A]);

    for number in WorkspaceNumber::all() {
        workspaces.go_to(number);
        assert_eq!(workspaces.active().display(), DISPLAY);
    }
}
