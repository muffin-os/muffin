use std::mem;
use std::num::NonZeroU32;

use super::geometry::{Axis, Direction, Rect};
use super::{Tile, WindowId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Share {
    /// The first part is one of `count` equal parts that are side by side with
    /// a gap between each two. The second part has the other parts.
    EqualPart { count: NonZeroU32 },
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

/// The two parts of a split. The gap is between them.
struct Parts {
    first: Rect,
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

    /// Moves the gap of `target` by `delta` pixels along the axis of the split
    /// and stops at the edges of the split. Returns the pixels that the gap
    /// moved, or `None` if `target` is not in the tree.
    pub(super) fn move_split(
        &mut self,
        bounds: Rect,
        gap: u32,
        target: Split,
        delta: i32,
    ) -> Option<i32> {
        let Node::Split(split) = self else {
            return None;
        };
        let parts = split.divide(bounds, gap);
        if split.id() == target {
            return Some(split.move_gap(&parts, delta));
        }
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
    pub(super) fn id(&self) -> Split {
        self.split.id()
    }

    /// The area in which a press takes the gap: the gap and `border` pixels
    /// on each side of it. The area stays inside the split.
    pub(super) fn drag_target(&self, border: u32) -> Rect {
        let axis = self.split.axis;
        let before = border.min(self.parts.first.extent(axis));
        let after = border.min(self.parts.second.extent(axis));
        self.parts.gap.extended(axis, before, after)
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
    fn id(&self) -> Split {
        Split {
            axis: self.axis,
            before: self.first.last_window(),
            after: self.second.first_window(),
        }
    }

    /// Moves the gap by `delta` pixels, but not out of the split. `parts` is
    /// the current division. Returns the pixels that the gap moved.
    ///
    /// If the gap does not move, the share does not change.
    fn move_gap(&mut self, parts: &Parts, delta: i32) -> i32 {
        let first = parts.first.extent(self.axis);
        let second = parts.second.extent(self.axis);
        let saturating_i32 = |length| i32::try_from(length).unwrap_or(i32::MAX);
        let moved = delta.clamp(-saturating_i32(first), saturating_i32(second));
        // The lengths in `parts` are rounded. For example, a 50/50 share of one
        // pixel gives the lengths 0 and 1. If we make a share from these lengths
        // when the gap does not move, the first part stays empty in each larger
        // work area. Thus we change the share only when the gap moves.
        if let Some(of) = NonZeroU32::new(first + second)
            && moved != 0
        {
            self.share = Share::Proportion {
                first: first.saturating_add_signed(moved),
                of,
            };
        }
        moved
    }

    fn divide(&self, bounds: Rect, gap: u32) -> Parts {
        let axis = self.movement_axis;
        let extent = bounds.extent(axis);
        let gap_length = gap.min(extent);
        let first_length = self.share.length(extent, gap);
        let second_start = first_length + gap_length;
        Parts {
            first: bounds.slice(self.axis, 0, first_length),
            second: bounds.slice(self.axis, second_start, extent - second_start),
        }
    }
}
