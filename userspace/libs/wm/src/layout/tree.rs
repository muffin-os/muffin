use std::mem;
use std::num::NonZeroU32;

use muffin_settings::Direction;

use super::geometry::{Axis, DirectionExt, Rect};
use super::share::FirstShare;
use super::{SplitId, Tile, WindowId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FirstShare {
    EqualParts { count_in_second: NonZeroU32 },
    Ratio { first: u32, second: u32 },
}

impl FirstShare {
    const HALF: FirstShare = FirstShare::EqualParts {
        count_in_second: NonZeroU32::MIN,
    };

    /// The large window beside the column gets 60 % of the width.
    const LARGE: Share = Share::Proportion {
        first: 3,
        of: NonZeroU32::new(5).unwrap(),
    };

    fn length(self, extent: u32, gap: u32) -> u32 {
        match self {
            FirstShare::EqualParts { count_in_second } => {
                let gaps = gap.saturating_mul(count_in_second.get());
                extent.saturating_sub(gaps) / count_in_second.saturating_add(1)
            }
            FirstShare::Ratio { first, second } => {
                let space = u64::from(extent.saturating_sub(gap));
                let total = u64::from(first) + u64::from(second);
                (space * u64::from(first)).checked_div(total).unwrap_or(0) as u32
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum Node {
    Window(WindowId),
    Split(Box<SplitNode>),
}

#[derive(Debug, Clone)]
pub(super) struct SplitNode {
    movement_axis: Axis,
    share: FirstShare,
    first: Node,
    second: Node,
}

struct Parts {
    first: Rect,
    gap: Rect,
    second: Rect,
}

pub(super) struct PlacedSplit<'a> {
    split: &'a SplitNode,
    parts: Parts,
}

impl Node {
    /// Puts the first window at the left and the others into a column of
    /// windows with the same height at the right. The split between them has
    /// the position of the outer split of `previous`, the tree before the
    /// change. `None` if there is no window.
    pub(super) fn large_and_column(windows: &[WindowId], previous: Option<&Node>) -> Option<Node> {
        let (&large, column) = windows.split_first()?;
        let large = Node::Window(large);
        let Some(column) = Node::column(column) else {
            return Some(large);
        };
        let share = match previous {
            Some(Node::Split(split)) => split.share,
            _ => Share::LARGE,
        };
        Some(Node::Split(Box::new(SplitNode {
            axis: Axis::Horizontal,
            share,
            first: large,
            second: column,
        })))
    }

    /// Puts the windows one below the other with the same height. `None` if
    /// there is no window.
    fn column(windows: &[WindowId]) -> Option<Node> {
        let (&bottom, above) = windows.split_last()?;
        let mut count = NonZeroU32::MIN;
        Some(
            above
                .iter()
                .rfold(Node::Window(bottom), |windows_below, &window| {
                    count = count.saturating_add(1);
                    Node::Split(Box::new(SplitNode {
                        axis: Axis::Vertical,
                        share: Share::EqualPart { count },
                        first: Node::Window(window),
                        second: windows_below,
                    }))
                }),
        )
    }

    pub(super) fn collect_tiles(&self, bounds: Rect, gap: u32, tiles: &mut Vec<Tile>) {
        match self {
            Node::Window(window) => tiles.push(Tile {
                window: *window,
                bounds,
            }),
            Node::Split(split) => {
                let parts = split.divide(bounds, gap);
                split.first.collect_tiles(parts.first, gap, tiles);
                split.second.collect_tiles(parts.second, gap, tiles);
            }
        }
    }

    pub(super) fn collect_splits_outermost_first<'a>(
        &'a self,
        bounds: Rect,
        gap: u32,
        splits: &mut Vec<PlacedSplit<'a>>,
    ) {
        if let Node::Split(split) = self {
            let parts = split.divide(bounds, gap);
            let (first, second) = (parts.first, parts.second);
            splits.push(PlacedSplit { split, parts });
            split
                .first
                .collect_splits_outermost_first(first, gap, splits);
            split
                .second
                .collect_splits_outermost_first(second, gap, splits);
        }
    }

    pub(super) fn first_window(&self) -> WindowId {
        match self {
            Node::Window(window) => *window,
            Node::Split(split) => split.first.first_window(),
        }
    }

    fn last_window(&self) -> WindowId {
        match self {
            Node::Window(window) => *window,
            Node::Split(split) => split.second.last_window(),
        }
    }

    fn first_window(&self) -> WindowId {
        match self {
            Node::Window(window) => *window,
            Node::Split(split) => split.first.first_window(),
        }
    }

    fn last_window(&self) -> WindowId {
        match self {
            Node::Window(window) => *window,
            Node::Split(split) => split.second.last_window(),
        }
    }

    fn is_window(&self, window: WindowId) -> bool {
        matches!(self, Node::Window(leaf) if *leaf == window)
    }

    pub(super) fn contains(&self, window: WindowId) -> bool {
        match self {
            Node::Window(leaf) => *leaf == window,
            Node::Split(split) => split.first.contains(window) || split.second.contains(window),
        }
    }

    fn window_facing_middle_of(
        &self,
        origin: Rect,
        direction: Direction,
        bounds: Rect,
        gap: u32,
    ) -> WindowId {
        match self {
            Node::Window(window) => *window,
            Node::Split(split) => {
                let parts = split.divide(bounds, gap);
                let axis = split.movement_axis;
                let is_first_facing = if axis == direction.axis() {
                    direction.is_forward()
                } else {
                    origin.middle(axis) < parts.second.start(axis)
                };
                let (node, bounds) = if is_first_facing {
                    (&split.first, parts.first)
                } else {
                    (&split.second, parts.second)
                };
                node.window_facing_middle_of(origin, direction, bounds, gap)
            }
        }
    }

    pub(super) fn insert_beside(&mut self, window: WindowId, target: WindowId, half: Direction) {
        match self {
            Node::Window(leaf) if *leaf == target => {
                let (first, second) = if half.is_forward() {
                    (target, window)
                } else {
                    (window, target)
                };
                *self = Node::Split(Box::new(SplitNode {
                    movement_axis: half.axis(),
                    share: FirstShare::HALF,
                    first: Node::Window(first),
                    second: Node::Window(second),
                }));
            }
            Node::Window(_) => {}
            Node::Split(split) => {
                split.first.insert_beside(window, target, half);
                split.second.insert_beside(window, target, half);
            }
        }
    }

    pub(super) fn remove(&mut self, window: WindowId) {
        let Node::Split(split) = self else {
            return;
        };
        let survivor = if split.first.is_window(window) {
            &mut split.second
        } else if split.second.is_window(window) {
            &mut split.first
        } else {
            split.first.remove(window);
            split.second.remove(window);
            return;
        };
        let placeholder = Node::Window(window);
        *self = mem::replace(survivor, placeholder);
    }

    pub(super) fn move_split(
        &mut self,
        bounds: Rect,
        gap: u32,
        target: SplitId,
        delta: i32,
    ) -> Option<i32> {
        let Node::Split(split) = self else {
            return None;
        };
        if split.id() == target {
            let extent = bounds.extent(split.movement_axis);
            return Some(split.share.move_end(extent, gap, delta));
        }
        let parts = split.divide(bounds, gap);
        split
            .first
            .move_split(parts.first, gap, target, delta)
            .or_else(|| split.second.move_split(parts.second, gap, target, delta))
    }

    pub(super) fn exchange(&mut self, one: WindowId, other: WindowId) {
        match self {
            Node::Window(leaf) if *leaf == one => *leaf = other,
            Node::Window(leaf) if *leaf == other => *leaf = one,
            Node::Window(_) => {}
            Node::Split(split) => {
                split.first.exchange(one, other);
                split.second.exchange(one, other);
            }
        }
    }
}

impl PlacedSplit<'_> {
    pub(super) fn id(&self) -> SplitId {
        self.split.id()
    }

    pub(super) fn gap(&self) -> Rect {
        self.parts.gap
    }

    pub(super) fn drag_target(&self, border: u32) -> Rect {
        let axis = self.split.movement_axis;
        let first = self.parts.first;
        let first_length = first.extent(axis);
        let before = border.min(first_length);
        let after = border.min(self.parts.second.extent(axis));
        let length = before + self.parts.gap.extent(axis) + after;
        first.slice(axis, first_length - before, length)
    }

    pub(super) fn is_beside(&self, window: WindowId, direction: Direction) -> bool {
        let near = if direction.is_forward() {
            &self.split.first
        } else {
            &self.split.second
        };
        self.split.movement_axis == direction.axis() && near.contains(window)
    }

    pub(super) fn direction_to_sibling(&self, window: WindowId) -> Option<Direction> {
        if self.split.first.is_window(window) {
            Some(self.split.movement_axis.forward())
        } else if self.split.second.is_window(window) {
            Some(self.split.movement_axis.backward())
        } else {
            None
        }
    }

    pub(super) fn window_across(&self, origin: Rect, direction: Direction, gap: u32) -> WindowId {
        let (node, bounds) = if direction.is_forward() {
            (&self.split.second, self.parts.second)
        } else {
            (&self.split.first, self.parts.first)
        };
        node.window_facing_middle_of(origin, direction, bounds, gap)
    }
}

impl SplitNode {
    fn id(&self) -> SplitId {
        SplitId {
            movement_axis: self.movement_axis,
            window_before: self.first.last_window(),
            window_after: self.second.first_window(),
        }
    }

    fn divide(&self, bounds: Rect, gap: u32) -> Parts {
        let axis = self.movement_axis;
        let extent = bounds.extent(axis);
        let gap_length = gap.min(extent);
        let first_length = self.share.length(extent, gap);
        let second_start = first_length + gap_length;
        Parts {
            first: bounds.slice(axis, 0, first_length),
            gap: bounds.slice(axis, first_length, gap_length),
            second: bounds.slice(axis, second_start, extent - second_start),
        }
    }
}
