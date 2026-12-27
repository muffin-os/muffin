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
//!     gap: 4,
//! });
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

pub use geometry::{Axis, Direction, Rect};
use tree::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub window: WindowId,
    /// The area of the window with its border.
    pub bounds: Rect,
}

/// The sizes from which a [`Layout`] calculates the tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    /// The part of the screen for windows and gaps.
    pub work_area: Rect,
    /// The pixels between two windows, and between a window and the edge of
    /// the work area.
    pub gap: u32,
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
    /// `None` if the layout has no window.
    root: Option<Node>,
}

impl Layout {
    /// Makes a layout without windows.
    pub fn new(geometry: Geometry) -> Layout {
        Layout {
            geometry,
            root: None,
        }
    }

    /// Each split keeps its proportion.
    pub fn set_geometry(&mut self, geometry: Geometry) {
        self.geometry = geometry;
    }

    /// The tiles of all windows, in the order of the windows.
    pub fn tiles(&self) -> Vec<Tile> {
        let mut tiles = Vec::new();
        if let Some(root) = &self.root {
            root.collect_tiles(self.tiled_area(), self.geometry.gap, &mut tiles);
        }
        tiles
    }

    /// Adds `window`. It splits `target` along the longer side into two equal
    /// parts and gets the right part or the bottom part. If the number of
    /// pixels is odd, `window` gets one pixel more.
    ///
    /// Without a `target`, `window` splits the largest window. The first window
    /// gets the full work area.
    pub fn insert(
        &mut self,
        window: WindowId,
        target: Option<WindowId>,
    ) -> Result<(), LayoutError> {
        let tiles = self.tiles();
        let find = |window| tiles.iter().find(|tile| tile.window == window);
        if find(window).is_some() {
            return Err(LayoutError::DuplicateWindow(window));
        }
        let split_tile = match target {
            Some(target) => Some(find(target).ok_or(LayoutError::UnknownWindow(target))?),
            None => tiles.iter().min_by_key(|tile| Reverse(tile.bounds.area())),
        };
        match (&mut self.root, split_tile) {
            (Some(root), Some(tile)) => {
                let half = Direction::forward(tile.bounds.longer_axis());
                root.split_window(tile.window, window, half);
            }
            _ => self.root = Some(Node::Window(window)),
        }
        Ok(())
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
