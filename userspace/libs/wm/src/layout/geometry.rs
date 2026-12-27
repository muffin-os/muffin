/// One pixel of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    /// The screen column.
    pub x: u32,
    /// The screen row.
    pub y: u32,
}

impl Point {
    pub fn distance_px(self, other: Point) -> f32 {
        let x = self.x.abs_diff(other.x) as f32;
        let y = self.y.abs_diff(other.y) as f32;
        x.hypot(y)
    }

    pub(crate) fn coordinate(self, axis: Axis) -> u32 {
        match axis {
            Axis::Horizontal => self.x,
            Axis::Vertical => self.y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn contains(self, point: Point) -> bool {
        (self.x..self.x + self.width).contains(&point.x)
            && (self.y..self.y + self.height).contains(&point.y)
    }

    pub(super) fn longer_axis(self) -> Axis {
        if self.width >= self.height {
            Axis::Horizontal
        } else {
            Axis::Vertical
        }
    }

    pub(super) fn area(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    pub(super) fn extent(self, axis: Axis) -> u32 {
        match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        }
    }

    /// The coordinate of the left edge or the top edge.
    pub(crate) fn start(self, axis: Axis) -> u32 {
        Point {
            x: self.x,
            y: self.y,
        }
        .coordinate(axis)
    }

    /// The coordinate at half of the side along `axis`.
    pub(super) fn middle(self, axis: Axis) -> u32 {
        self.start(axis) + self.extent(axis) / 2
    }

    pub(super) fn slice(self, axis: Axis, offset: u32, length: u32) -> Rect {
        match axis {
            Axis::Horizontal => Rect {
                x: self.x.saturating_add(offset),
                width: length,
                ..self
            },
            Axis::Vertical => Rect {
                y: self.y.saturating_add(offset),
                height: length,
                ..self
            },
        }
    }

    /// The area with `before` more pixels at the start of the side along
    /// `axis` and `after` more pixels at its end.
    pub(super) fn extended(self, axis: Axis, before: u32, after: u32) -> Rect {
        match axis {
            Axis::Horizontal => Rect {
                x: self.x - before,
                width: before + self.width + after,
                ..self
            },
            Axis::Vertical => Rect {
                y: self.y - before,
                height: before + self.height + after,
                ..self
            },
        }
    }

    fn inset(self, margin: u32) -> Rect {
        [Axis::Horizontal, Axis::Vertical]
            .into_iter()
            .fold(self, |rect, axis| {
                let extent = rect.extent(axis);
                let length = extent.saturating_sub(margin.saturating_mul(2));
                rect.slice(axis, (extent - length) / 2, length)
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub work_area: Rect,
    pub spacing: Spacing,
}

impl Geometry {
    pub(crate) fn work_area_inside_edge_gap(self) -> Rect {
        self.work_area.inset(self.spacing.gap)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spacing {
    /// The distance between two windows, and between a window and the edge of
    /// the work area.
    pub gap: u32,
    /// The width of the border inside each window.
    pub border: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    pub(super) fn forward(self) -> Direction {
        match self {
            Axis::Horizontal => Direction::Right,
            Axis::Vertical => Direction::Down,
        }
    }

impl From<muffin_settings::Direction> for Direction {
    fn from(direction: muffin_settings::Direction) -> Direction {
        match direction {
            muffin_settings::Direction::Left => Direction::Left,
            muffin_settings::Direction::Right => Direction::Right,
            muffin_settings::Direction::Up => Direction::Up,
            muffin_settings::Direction::Down => Direction::Down,
        }
    }
}

pub(crate) trait DirectionExt {
    fn axis(self) -> Axis;
    fn is_forward(&self) -> bool;
}

impl DirectionExt for Direction {
    fn axis(self) -> Axis {
        match self {
            Direction::Left | Direction::Right => Axis::Horizontal,
            Direction::Up | Direction::Down => Axis::Vertical,
        }
    }

    fn is_forward(&self) -> bool {
        matches!(self, Direction::Right | Direction::Down)
    }

    /// The direction to the right or to the bottom.
    pub(super) fn forward(axis: Axis) -> Direction {
        match axis {
            Axis::Horizontal => Direction::Right,
            Axis::Vertical => Direction::Down,
        }
    }
}
