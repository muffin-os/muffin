//! The layout of the windows of one workspace.
//!
//! A [`Layout`] divides a work area between its windows. Two windows never
//! overlap. The windows, the gaps between them, and the gap at the edges cover
//! the work area. A window has no smallest size, so it can be 0 pixels long.
//!
//! ```
//! use muffin_wm::layout::{Geometry, Layout, Rect, WindowId};
//!
//! let mut layout = Layout::new(Geometry {
//!     work_area: Rect { x: 0, y: 28, width: 1280, height: 772 },
//!     spacing: Spacing { gap: 4, border: 2 },
//! };
//! let mut layout = Layout::new(LayoutKind::Dwindle, geometry);
//! layout.insert(WindowId(1), None)?;
//! layout.insert(WindowId(2), Some(WindowId(1)))?;
//!
//! let right = layout.tiles()[1];
//! assert_eq!(right.window, WindowId(2));
//! assert_eq!(right.bounds, Rect { x: 642, y: 32, width: 634, height: 764 });
//! # Ok::<(), muffin_wm::layout::LayoutError>(())
//! ```

mod geometry;
mod share;
#[cfg(test)]
mod tests;
mod tree;

use std::cmp::Reverse;
use std::error::Error;
use std::fmt;

pub use geometry::{Axis, Direction, Point, Rect};
use tree::{Node, PlacedSplit};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub window: WindowId,
    /// The area of the window with its border.
    pub bounds: Rect,
}

/// Identifies a split by the two windows that are next to it in the order of
/// [`Layout::windows`]. The id is valid while no other window is between these
/// two and the split moves along the same axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitId {
    movement_axis: Axis,
    window_before: WindowId,
    window_after: WindowId,
}

impl SplitId {
    pub fn movement_axis(self) -> Axis {
        self.movement_axis
    }
}

/// The sizes from which a [`Layout`] calculates the tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    /// The part of the screen for windows and gaps.
    pub work_area: Rect,
    /// The pixels between two windows, and between a window and the edge of
    /// the work area.
    pub gap: u32,
    /// The width of the border inside each window. A press on it takes the gap
    /// next to it.
    pub border: u32,
}

/// The place of the window that fills the work area in the order of all
/// windows. [`Display`](fmt::Display) gives the text for the menu bar, for
/// example `1 of 3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FillPosition {
    /// The first window has the ordinal 1.
    pub ordinal: usize,
    /// The number of windows in the layout.
    pub count: usize,
}

impl fmt::Display for FillPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} of {}", self.ordinal, self.count)
    }
}

/// The reason why a [`Layout`] did not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError {
    UnknownWindow(WindowId),
    DuplicateWindow(WindowId),
    /// A [`Layout`] cannot lose its only window.
    OnlyWindow(WindowId),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayoutError::UnknownWindow(WindowId(id)) => {
                write!(f, "window {id} does not exist")
            }
            LayoutError::DuplicateWindow(WindowId(id)) => {
                write!(f, "window {id} exists already")
            }
            LayoutError::OnlyWindow(WindowId(id)) => {
                write!(f, "window {id} is the only window of the layout")
            }
        }
    }
}

impl Error for LayoutError {}

/// The windows of one workspace and their positions. A layout has one window or
/// more.
///
/// A method that takes the id of a window of the layout returns
/// [`LayoutError::UnknownWindow`] if the layout does not have that window.
#[derive(Debug, Clone)]
pub struct Layout {
    geometry: Geometry,
    root: Node,
}

impl Layout {
    /// Makes a layout without windows.
    pub fn new(geometry: Geometry) -> Layout {
        Layout {
            geometry,
            root: Node::Window(first_window),
        }
    }

    /// Each split keeps its proportion.
    pub fn set_geometry(&mut self, geometry: Geometry) {
        self.geometry = geometry;
    }

    /// Changes the kind. The windows keep their order and the fill state, and
    /// get the places that they have if the user opens them in this order.
    pub fn set_kind(&mut self, kind: LayoutKind) {
        if self.kind == kind {
            return;
        }
        let windows = self.windows();
        self.kind = kind;
        self.root = None;
        let mut previous = None;
        for window in windows {
            self.put_after(window, previous.and_then(|previous| self.tile(previous)));
            previous = Some(window);
        }
    }

    /// At each split, the windows on the left or at the top come first.
    pub fn windows(&self) -> Vec<WindowId> {
        self.tiles().into_iter().map(|tile| tile.window).collect()
    }

    /// The tiles have the order of [`Layout::windows`].
    pub fn tiles(&self) -> Vec<Tile> {
        match self.filled {
            Some(window) => vec![Tile {
                window,
                bounds: self.tiled_area(),
            }],
            None => self.split_tiles(),
        }
    }

    /// Adds `window`. It splits `target` along the longer side into two equal
    /// parts and gets the right part or the bottom part. If the number of
    /// pixels is odd, `window` gets one pixel more.
    ///
    /// Without a `target`, `window` splits the largest window. The first window
    /// gets the full work area. A new window ends the fill state.
    pub fn insert(
        &mut self,
        window: WindowId,
        target: Option<WindowId>,
    ) -> Result<(), LayoutError> {
        let tiles = self.split_tiles();
        let find = |window| tiles.iter().find(|tile| tile.window == window);
        if find(window).is_some() {
            return Err(LayoutError::DuplicateWindow(window));
        }
        let split_tile = match target {
            Some(target) => Some(find(target).ok_or(LayoutError::UnknownWindow(target))?),
            None => tiles.iter().min_by_key(|tile| Reverse(tile.bounds.area())),
        };
        self.put_after(window, split_tile.copied());
        self.filled = None;
        Ok(())
    }

    /// Removes `window` and returns the window that gets its place. If more than
    /// one window gets a part of its place, the result is the window next to the
    /// middle of `window`.
    ///
    /// If `window` is the large window of [`LayoutKind::LargeAndColumn`], the
    /// top window of the column takes its place. The windows that stay in the
    /// column keep their proportion.
    ///
    /// Returns the window that is now at the place of `window`, or `None` if
    /// `window` was the last one. If more than one window takes the space of
    /// `window`, the result is the one next to the middle of `window`.
    pub fn remove(&mut self, window: WindowId) -> Result<Option<WindowId>, LayoutError> {
        let tile = self
            .tile(window)
            .ok_or(LayoutError::UnknownWindow(window))?;
        let successor = if self.is_large(window) {
            self.remove_large(window)
        } else {
            self.remove_from_split(tile)
        };
        self.filled = self.filled.filter(|&filled| filled != window);
        Ok(successor)
    }

    /// Removes the large window and puts the top window of the column at its
    /// place. Returns that window, or `None` if the column is empty.
    fn remove_large(&mut self, large: WindowId) -> Option<WindowId> {
        let top_of_column = self.windows().get(1).copied();
        match (&mut self.root, top_of_column) {
            (Some(root), Some(top_of_column)) => {
                root.exchange(large, top_of_column);
                root.remove(large);
            }
            _ => self.root = None,
        }
        top_of_column
    }

    /// Removes the window of `tile` from its split and returns the window that
    /// is now at its place.
    fn remove_from_split(&mut self, tile: Tile) -> Option<WindowId> {
        let window = tile.window;
        let successor = self.splits().iter().find_map(|split| {
            let direction = split.direction_to_sibling(window)?;
            Some(split.window_across(tile.bounds, direction, self.geometry.gap))
        });
        match &mut self.root {
            Some(root) if successor.is_some() => root.remove(window),
            _ => self.root = None,
        }
        successor
    }

    /// The window next to the middle of `window` in `direction`. `None` if
    /// `window` is at that edge of the work area.
    pub fn neighbor(
        &self,
        window: WindowId,
        direction: Direction,
    ) -> Result<Option<WindowId>, LayoutError> {
        let tile = self.tile(window)?;
        let split = self.innermost_split_beside(window, direction);
        Ok(split
            .map(|split| split.window_across(tile.bounds, direction, self.geometry.spacing.gap)))
    }

    /// Exchanges the positions and the sizes of two windows.
    pub fn exchange(&mut self, one: WindowId, other: WindowId) -> Result<(), LayoutError> {
        for window in [one, other] {
            if self.tile(window).is_none() {
                return Err(LayoutError::UnknownWindow(window));
            }
        }
        if let Some(root) = &mut self.root {
            root.exchange(one, other);
        }
        Ok(())
    }

    /// The visible window at `point`. `None` if `point` is on a gap or outside
    /// the work area.
    pub fn window_at(&self, point: Point) -> Option<WindowId> {
        Some(self.tile_at(point)?.window)
    }

    /// The area that `dragged` gets if [`Layout::drop_window`] puts it at
    /// `point`. The result is `None` if [`Layout::drop_window`] returns `None`
    /// for the same arguments, for example in the fill state.
    ///
    /// In [`LayoutKind::Dwindle`], the area is a half of the window at
    /// `point`. If the space of `dragged` goes to that window, the area is a
    /// half of the larger window.
    ///
    /// In [`LayoutKind::LargeAndColumn`], the area is the full tile that
    /// `dragged` gets in the new order of the windows. This tile can be
    /// outside the window at `point`.
    pub fn drop_outline(&self, dragged: WindowId, point: Point) -> Option<Rect> {
        let mut result = self.clone();
        result.drop_window(dragged, point)?;
        Some(result.tile(dragged)?.bounds)
    }

    /// Moves `dragged` to the half of the window at `point`. `point` selects
    /// the half.
    ///
    /// In [`LayoutKind::Dwindle`], the halves are the two parts along the
    /// longer side of the window at `point`.
    ///
    /// In [`LayoutKind::LargeAndColumn`], `dragged` goes before or after the
    /// window at `point` in the order of the windows. The halves are left and
    /// right for the large window, and top and bottom in the column.
    ///
    /// Returns the window at `point`. The result is `None` if `point` is not
    /// on a different window, if `dragged` is not in the layout, or in the
    /// fill state. Then the layout does not change.
    pub fn drop_window(&mut self, dragged: WindowId, point: Point) -> Option<WindowId> {
        if self.filled.is_some() || self.tile(dragged).is_none() {
            return None;
        }
        let target = self.tile_at(point)?;
        if target.window == dragged {
            return None;
        }
        let axis = match self.kind {
            LayoutKind::Dwindle => target.bounds.longer_axis(),
            LayoutKind::LargeAndColumn if self.is_large(target.window) => Axis::Horizontal,
            LayoutKind::LargeAndColumn => Axis::Vertical,
        };
        let half = if point.coordinate(axis) < target.bounds.middle(axis) {
            Direction::backward(axis)
        } else {
            Direction::forward(axis)
        };
        self.put_beside(dragged, target.window, half);
        Some(target.window)
    }

    /// Makes `window` fill the work area and hides the other windows. Each
    /// window keeps its position and its size for the end of the state.
    pub fn fill(&mut self, window: WindowId) -> Result<(), LayoutError> {
        if self.tile(window).is_none() {
            return Err(LayoutError::UnknownWindow(window));
        }
        self.filled = Some(window);
        Ok(())
    }

    /// Shows all windows at their positions again.
    pub fn end_fill(&mut self) {
        self.filled = None;
    }

    /// The window that fills the work area. `None` if no window fills it.
    pub fn filled_window(&self) -> Option<WindowId> {
        self.filled
    }

    /// The position of the window that fills the work area. `None` if no
    /// window fills it.
    pub fn fill_position(&self) -> Option<FillPosition> {
        let filled = self.filled?;
        let windows = self.windows();
        let index = windows
            .iter()
            .find(|split| split.drag_target(self.geometry.border).contains(point))
            .map(PlacedSplit::id)
    }

    /// The area of the gap of `split`. `None` if `split` does not exist now or
    /// a window fills the work area.
    pub fn gap(&self, split: Split) -> Option<Rect> {
        if self.filled.is_some() {
            return None;
        }
        let splits = self.splits();
        let placed = splits.iter().find(|placed| placed.id() == split)?;
        Some(placed.drag_target(0))
    }

    /// Moves `split` by `delta` pixels to the right or to the bottom. A
    /// negative `delta` moves it to the left or to the top. The split stops
    /// when the part that becomes smaller has no more pixels.
    ///
    /// Returns the pixels that the split moved, or `None` if `split` does not
    /// exist now or a window fills the work area.
    pub fn move_split(&mut self, split: Split, delta: i32) -> Option<i32> {
        if self.filled.is_some() {
            return None;
        }
        let bounds = self.tiled_area();
        self.root
            .as_mut()?
            .move_split(bounds, self.geometry.gap, split, delta)
    }

    /// Moves the right edge of `window` for [`Axis::Horizontal`], or its
    /// bottom edge for [`Axis::Vertical`]. If that edge is at the edge of the
    /// work area, the opposite edge moves.
    ///
    /// `delta` and the result are as in [`Layout::move_split`]. The result is
    /// also `None` if the two edges are at the edges of the work area.
    pub fn move_edge(&mut self, window: WindowId, axis: Axis, delta: i32) -> Option<i32> {
        let splits = self.splits();
        let split = innermost_split_beside(&splits, window, Direction::forward(axis))
            .or_else(|| innermost_split_beside(&splits, window, Direction::backward(axis)))?
            .id();
        self.move_split(split, delta)
    }

    /// Puts the new `window` into the right half or the bottom half of
    /// `tile`. Without a `tile`, `window` becomes the only window.
    fn put_after(&mut self, window: WindowId, tile: Option<Tile>) {
        match tile {
            Some(tile) => {
                let half = Direction::forward(tile.bounds.longer_axis());
                root.split_window(tile.window, window, half);
            }
            _ => self.root = Some(Node::Window(window)),
        }
    }

    /// Puts `window` into the `half` of `target`. `window` can be new or can
    /// be in the layout already.
    fn put_beside(&mut self, window: WindowId, target: WindowId, half: Direction) {
        match self.kind {
            LayoutKind::Dwindle => {
                if let Some(root) = &mut self.root {
                    root.remove(window);
                    root.split_window(target, window, half);
                }
            }
            LayoutKind::LargeAndColumn => {
                let mut windows = self.windows();
                windows.retain(|&other| other != window);
                if let Some(index) = windows.iter().position(|&other| other == target) {
                    windows.insert(index + usize::from(half.is_forward()), window);
                    self.arrange_column(&windows);
                }
            }
        }
    }

    /// Makes the first window large and puts the others into the column. The
    /// split between the large window and the column keeps its position.
    fn arrange_column(&mut self, windows: &[WindowId]) {
        self.root = Node::large_and_column(windows, self.root.as_ref());
    }

    /// Tells if `window` is the large window of [`LayoutKind::LargeAndColumn`].
    fn is_large(&self, window: WindowId) -> bool {
        self.kind == LayoutKind::LargeAndColumn && self.windows().first() == Some(&window)
    }

    fn neighbor_in_order(&self, window: WindowId, direction: Direction) -> Option<WindowId> {
        let windows = self.windows();
        let index = windows.iter().position(|&other| other == window)?;
        let step = if direction.is_forward() {
            1
        } else {
            windows.len() - 1
        };
        let neighbor = windows[(index + step) % windows.len()];
        Ok((neighbor != window).then_some(neighbor))
    }

    /// Exchanges the positions and the sizes of two windows.
    pub fn exchange(&mut self, one: WindowId, other: WindowId) -> Result<(), LayoutError> {
        for window in [one, other] {
            if !self.contains(window) {
                return Err(LayoutError::UnknownWindow(window));
            }
        }
        self.root.exchange(one, other);
        Ok(())
    }

    /// `None` if `point` is on a gap or outside the work area.
    pub fn window_at(&self, point: Point) -> Option<WindowId> {
        Some(self.tile_at(point)?.window)
    }

    /// The area that `dragged` gets from [`Layout::drop_window`]. `None` if
    /// `point` is not on a different window.
    pub fn drop_outline(
        &self,
        dragged: WindowId,
        point: Point,
    ) -> Result<Option<Rect>, LayoutError> {
        let mut result = self.clone();
        if result.drop_window(dragged, point)?.is_none() {
            return Ok(None);
        }
        Ok(Some(result.tile(dragged)?.bounds))
    }

    /// Moves `dragged` to the half of the window at `point` that contains
    /// `point`. Returns the window at `point`. The result is `None` and nothing
    /// changes if `point` is not on a different window.
    ///
    /// In [`TilingLayout::Dwindle`], the halves divide the longer side of the
    /// window at `point`.
    ///
    /// In [`TilingLayout::Column`], `dragged` goes before or after the window at
    /// `point` in the order of the windows. The halves are left and right for
    /// the large window, and top and bottom in the column. All windows of the
    /// column then have the same height.
    pub fn drop_window(
        &mut self,
        dragged: WindowId,
        point: Point,
    ) -> Result<Option<WindowId>, LayoutError> {
        if !self.contains(dragged) {
            return Err(LayoutError::UnknownWindow(dragged));
        }
        let Some(target) = self
            .tile_at(point)
            .filter(|target| target.window != dragged)
        else {
            return Ok(None);
        };
        let axis = match self.tiling {
            TilingLayout::Dwindle => target.bounds.longer_axis(),
            TilingLayout::Column if self.is_large(target.window) => Axis::Horizontal,
            TilingLayout::Column => Axis::Vertical,
        };
        self.put_beside(dragged, target.window, target.bounds.half_at(point, axis));
        Ok(Some(target.window))
    }

    /// The split that the user can drag at `point`. The user can take a split at
    /// its gap and at the border on each side of the gap. If this is true for
    /// two splits, the result is the outer one.
    pub fn split_at(&self, point: Point) -> Option<SplitId> {
        self.splits_outermost_first()
            .iter()
            .find(|split| {
                split
                    .drag_target(self.geometry.spacing.border)
                    .contains(point)
            })
            .map(PlacedSplit::id)
    }

    /// The area of the gap of `split`. `None` if the layout does not have
    /// `split`.
    pub fn gap(&self, split: SplitId) -> Option<Rect> {
        self.splits_outermost_first()
            .iter()
            .find(|placed| placed.id() == split)
            .map(PlacedSplit::gap)
    }

    pub(crate) fn signed_offset_from_gap(&self, split: SplitId, point: Point) -> Option<i32> {
        let gap = self.gap(split)?;
        Some(gap.signed_offset_to(point, split.movement_axis))
    }

    /// Moves `split` by `delta` pixels to the right or to the bottom. The split
    /// stops when one of its two parts is 0 pixels long.
    ///
    /// Returns the pixels that the split moved, or `None` if the layout does not
    /// have `split`.
    pub fn move_split(&mut self, split: SplitId, delta: i32) -> Option<i32> {
        self.root.move_split(
            self.geometry.work_area_inside_edge_gap(),
            self.geometry.spacing.gap,
            split,
            delta,
        )
    }

    /// Moves the right edge of `window` for [`Axis::Horizontal`], or its bottom
    /// edge for [`Axis::Vertical`]. If that edge is at the edge of the work
    /// area, the opposite edge moves. [`Layout::move_split`] gives the direction
    /// and the limit of the movement.
    ///
    /// Returns the pixels that the edge moved. The result is 0 if the two edges
    /// are at the edges of the work area.
    pub fn move_edge(
        &mut self,
        window: WindowId,
        axis: Axis,
        delta: i32,
    ) -> Result<i32, LayoutError> {
        if !self.contains(window) {
            return Err(LayoutError::UnknownWindow(window));
        }
        let split = self
            .innermost_split_beside(window, axis.forward())
            .or_else(|| self.innermost_split_beside(window, axis.backward()))
            .map(|split| split.id());
        let Some(split) = split else {
            return Ok(0);
        };
        let moved = self.move_split(split, delta);
        Ok(moved.expect("the split is in the layout"))
    }

    pub(crate) fn contains(&self, window: WindowId) -> bool {
        self.root.contains(window)
    }

    pub(crate) fn work_area_inside_edge_gap(&self) -> Rect {
        self.geometry.work_area_inside_edge_gap()
    }

    fn put_beside(&mut self, window: WindowId, target: WindowId, half: Direction) {
        match self.tiling {
            TilingLayout::Dwindle => {
                self.root.remove(window);
                self.root.insert_beside(window, target, half);
            }
            TilingLayout::Column => {
                let mut windows = self.windows();
                windows.retain(|&other| other != window);
                let target_index = windows
                    .iter()
                    .position(|&other| other == target)
                    .expect("the target is a different window of the layout");
                windows.insert(target_index + usize::from(half.is_forward()), window);
                let [large, ref column_above_bottom @ .., bottom] = windows[..] else {
                    unreachable!("the list has `window` and `target`");
                };
                self.root
                    .rearrange_with_large_window(large, column_above_bottom, bottom);
            }
        }
    }

    fn successor(&self, removed: Tile) -> Option<WindowId> {
        if self.is_large(removed.window) {
            return self.windows().get(1).copied();
        }
        self.splits_outermost_first().iter().find_map(|split| {
            let direction = split.direction_to_sibling(removed.window)?;
            Some(split.window_across(removed.bounds, direction, self.geometry.spacing.gap))
        })
    }

    fn is_large(&self, window: WindowId) -> bool {
        self.tiling == TilingLayout::Column && self.root.first_window() == window
    }

    fn tile(&self, window: WindowId) -> Result<Tile, LayoutError> {
        self.tiles()
            .into_iter()
            .find(|tile| tile.window == window)
            .ok_or(LayoutError::UnknownWindow(window))
    }

    fn tile_at(&self, point: Point) -> Option<Tile> {
        self.tiles()
            .into_iter()
            .find(|tile| tile.bounds.contains(point))
    }

    fn splits_outermost_first(&self) -> Vec<PlacedSplit<'_>> {
        let mut splits = Vec::new();
        self.root.collect_splits_outermost_first(
            self.geometry.work_area_inside_edge_gap(),
            self.geometry.spacing.gap,
            &mut splits,
        );
        splits
    }

    fn innermost_split_beside(
        &self,
        window: WindowId,
        direction: Direction,
    ) -> Option<PlacedSplit<'_>> {
        self.splits_outermost_first()
            .into_iter()
            .rfind(|split| split.is_beside(window, direction))
    }
}
