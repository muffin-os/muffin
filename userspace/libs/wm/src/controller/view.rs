use super::effect::{CursorShape, Effect};
use crate::layout::{Axis, Rect, WindowId};
use crate::workspace::{Focus, PlacedWindow, Snapshot, Workspaces};

#[derive(Debug, Clone)]
pub(super) struct View {
    /// The windows of all workspaces.
    pub(super) windows: Vec<WindowView>,
    pub(super) focused: Option<WindowId>,
    pub(super) pointer: PointerView,
    pub(super) snapshot: Snapshot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PointerView {
    Plain,
    Resize(Axis),
    DropTarget(Rect),
    NoDropTarget,
}

impl PointerView {
    fn cursor(self) -> Option<CursorShape> {
        match self {
            PointerView::Plain => None,
            PointerView::Resize(Axis::Horizontal) => Some(CursorShape::ResizeHorizontal),
            PointerView::Resize(Axis::Vertical) => Some(CursorShape::ResizeVertical),
            PointerView::DropTarget(_) => Some(CursorShape::Move),
            PointerView::NoDropTarget => Some(CursorShape::NotAllowed),
        }
    }

    fn drop_outline(self) -> Option<Rect> {
        match self {
            PointerView::DropTarget(outline) => Some(outline),
            PointerView::Plain | PointerView::Resize(_) | PointerView::NoDropTarget => None,
        }
    }

    fn effects_to(self, next: PointerView) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.drop_outline() != next.drop_outline() {
            effects.push(Effect::DropOutline(next.drop_outline()));
        }
        if self.drop_outline() != next.drop_outline() {
            effects.push(Effect::DropOutline(next.drop_outline()));
        }
        effects
    }
}

impl View {
    pub(super) fn new(workspaces: &Workspaces, screen_bounds: Rect, pointer: PointerView) -> View {
        View {
            windows: workspaces.placed_windows(screen_bounds),
            focus: workspaces.focus(),
            pointer,
            snapshot: workspaces.snapshot(),
        }
    }

    pub(super) fn cursor(&self) -> Option<CursorShape> {
        self.pointer.cursor()
    }

    pub(super) fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub(super) fn replace_pointer(&mut self, next: PointerView) -> Vec<Effect> {
        let effects = self.pointer.effects_to(next);
        self.pointer = next;
        effects
    }

    pub(super) fn effects_to(&self, next: &View, fading_in: Option<WindowId>) -> Vec<Effect> {
        let mut effects = Vec::new();
        let mut shows = Vec::new();
        let mut fade_in = None;
        for placed in &next.windows {
            let window = placed.tile.window;
            let previous = self.window(window);
            let was_visible = previous.is_some_and(|previous| previous.is_visible);
            match (was_visible, placed.is_visible) {
                (true, false) => effects.push(Effect::Hide(window)),
                (false, true) if fading_in == Some(window) => {
                    fade_in = Some(Effect::FadeIn(window));
                }
                (false, true) => shows.push(Effect::Show(window)),
                _ => {}
            }
        }
        let has_new_tile = |placed: &&PlacedWindow| {
            let previous = self.window(placed.tile.window);
            previous.is_none_or(|previous| previous.tile != placed.tile)
        };
        let moved = next.windows.iter().filter(has_new_tile);
        effects.extend(moved.map(|placed| Effect::Place(placed.tile)));
        effects.append(&mut shows);
        effects.extend(fade_in);
        if self.full_screen != next.full_screen {
            effects.push(Effect::FullScreen(next.full_screen));
        }
        if self.focused_window() != next.focused_window() {
            effects.push(Effect::Focus(next.focused_window()));
        }
        effects.extend(self.pointer.effects_to(next.pointer));
        if self.snapshot != next.snapshot {
            effects.push(Effect::Snapshot(next.snapshot.clone()));
        }
        effects
    }

    fn window(&self, window: WindowId) -> Option<&PlacedWindow> {
        self.windows
            .iter()
            .find(|placed| placed.tile.window == window)
    }

    fn focused_window(&self) -> Option<WindowId> {
        self.focus.map(Focus::window)
    }

    fn full_screen_window(&self) -> Option<WindowId> {
        self.focus.and_then(Focus::full_screen_window)
    }
}
