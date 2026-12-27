use std::mem;
use std::num::NonZeroU32;

use muffin_settings::Direction;

use super::geometry::{Axis, DirectionExt, Rect};
use super::share::FirstShare;
use super::{SplitId, Tile, WindowId};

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
    pub(super) fn rearrange_with_large_window(
        &mut self,
        large: WindowId,
        column_above_bottom: &[WindowId],
        bottom_of_column: WindowId,
    ) {
        *self = Node::Split(Box::new(SplitNode {
            movement_axis: Axis::Horizontal,
            share: match self {
                Node::Split(split) => split.share,
                Node::Window(_) => FirstShare::DEFAULT_LARGE_WINDOW,
            },
            first: Node::Window(large),
            second: Node::column(column_above_bottom, bottom_of_column),
        }));
    }

    fn column(above_bottom: &[WindowId], bottom: WindowId) -> Node {
        let mut column = Node::Window(bottom);
        let mut window_count = NonZeroU32::MIN;
        for &window in above_bottom.iter().rev() {
            column = Node::Split(Box::new(SplitNode {
                movement_axis: Axis::Vertical,
                share: FirstShare::EqualParts {
                    count_after_first: window_count,
                },
                first: Node::Window(window),
                second: column,
            }));
            window_count = window_count.saturating_add(1);
        }
        column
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
