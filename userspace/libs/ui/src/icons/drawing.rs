use super::Icon;
use super::grid::Part::{
    self, Arch, Circle, CircleOpenAtTop, ClosedLine, Ellipse, Frame, Line, SolidCell, SolidRect,
};

const ROUND_OUTLINE: Part = Circle {
    center: (7.5, 7.5),
    radius: 6.0,
};

const WIDE_FRAME: Part = Frame {
    top_left: (1.5, 2.5),
    bottom_right: (14.5, 13.5),
};

const PAGE_OUTLINE: Part = ClosedLine(&[
    (3.5, 1.5),
    (9.5, 1.5),
    (12.5, 4.5),
    (12.5, 14.5),
    (3.5, 14.5),
]);

// The shapes come from `docs/design/mocks/icons.svg`. A line of the mock that is between two
// pixels is not sharp at a scale of 1, so such a line has its place on the nearest pixel.
//
// In the mock, the diagonal lines of `Mail` and `Image` end on the frame. The soft edge of such a
// line goes past the frame, so our lines end at the inner edge of the frame.
impl Icon {
    pub(super) const fn parts(self) -> &'static [Part] {
        match self {
            Self::Close => &[
                Line(&[(4.5, 4.5), (11.5, 11.5)]),
                Line(&[(11.5, 4.5), (4.5, 11.5)]),
            ],
            Self::Search => &[
                Circle {
                    center: (7.0, 7.0),
                    radius: 4.5,
                },
                Line(&[(10.5, 10.5), (13.5, 13.5)]),
            ],
            Self::Check => &[Line(&[(3.5, 8.5), (6.5, 11.5), (12.5, 4.5)])],
            Self::ChevronDown => &[Line(&[(4.5, 6.5), (8.0, 10.0), (11.5, 6.5)])],
            Self::ChevronRight => &[Line(&[(6.5, 4.5), (10.0, 8.0), (6.5, 11.5)])],
            Self::Network => &[
                Frame {
                    top_left: (2.5, 9.5),
                    bottom_right: (5.5, 13.5),
                },
                Frame {
                    top_left: (6.5, 6.5),
                    bottom_right: (9.5, 13.5),
                },
                Frame {
                    top_left: (10.5, 2.5),
                    bottom_right: (13.5, 13.5),
                },
            ],
            Self::Volume => &[
                ClosedLine(&[
                    (2.5, 6.5),
                    (5.5, 6.5),
                    (8.5, 3.5),
                    (8.5, 12.5),
                    (5.5, 9.5),
                    (2.5, 9.5),
                ]),
                Line(&[(11.5, 6.5), (11.5, 9.5)]),
                Line(&[(13.5, 4.5), (13.5, 11.5)]),
            ],
            Self::Battery => &[
                Frame {
                    top_left: (1.5, 4.5),
                    bottom_right: (13.5, 11.5),
                },
                Line(&[(14.5, 6.5), (14.5, 9.5)]),
                SolidRect {
                    top_left: (3.0, 6.0),
                    bottom_right: (10.0, 10.0),
                },
            ],
            Self::Bell => &[
                Arch {
                    top_left: (4.5, 3.5),
                    bottom_right: (11.5, 11.5),
                    corner_radius: 3.5,
                },
                Line(&[(2.5, 11.5), (13.5, 11.5)]),
                Line(&[(7.5, 13.5), (8.5, 13.5)]),
            ],
            Self::Keyboard => &[
                Frame {
                    top_left: (1.5, 4.5),
                    bottom_right: (14.5, 11.5),
                },
                SolidCell { center: (4.5, 7.5) },
                Line(&[(7.5, 7.5), (8.5, 7.5)]),
                SolidCell {
                    center: (11.5, 7.5),
                },
                Line(&[(5.5, 9.5), (10.5, 9.5)]),
            ],
            Self::Lock => &[
                Frame {
                    top_left: (3.5, 7.5),
                    bottom_right: (12.5, 13.5),
                },
                Arch {
                    top_left: (5.5, 2.5),
                    bottom_right: (10.5, 7.5),
                    corner_radius: 2.5,
                },
            ],
            Self::User => &[
                Circle {
                    center: (8.0, 5.0),
                    radius: 2.5,
                },
                Arch {
                    top_left: (3.5, 9.5),
                    bottom_right: (12.5, 13.5),
                    corner_radius: 2.5,
                },
            ],
            Self::Power => &[
                Line(&[(7.5, 2.5), (7.5, 7.5)]),
                CircleOpenAtTop {
                    center: (7.5, 8.5),
                    radius: 5.0,
                    gap_width: 6.0,
                },
            ],
            Self::Terminal => &[
                WIDE_FRAME,
                Line(&[(4.5, 5.5), (6.5, 7.5), (4.5, 9.5)]),
                Line(&[(8.5, 10.5), (11.5, 10.5)]),
            ],
            Self::Folder => &[ClosedLine(&[
                (1.5, 12.5),
                (1.5, 3.5),
                (5.5, 3.5),
                (7.5, 5.5),
                (14.5, 5.5),
                (14.5, 12.5),
            ])],
            Self::Globe => &[
                ROUND_OUTLINE,
                Line(&[(1.5, 7.5), (13.5, 7.5)]),
                Ellipse {
                    center: (7.5, 7.5),
                    radius_x: 3.0,
                    radius_y: 6.0,
                },
            ],
            Self::Note => &[
                PAGE_OUTLINE,
                Line(&[(5.5, 7.5), (10.5, 7.5)]),
                Line(&[(5.5, 9.5), (10.5, 9.5)]),
                Line(&[(5.5, 11.5), (8.5, 11.5)]),
            ],
            Self::Settings => &[
                Line(&[(2.5, 4.5), (7.5, 4.5)]),
                Frame {
                    top_left: (7.5, 2.5),
                    bottom_right: (11.5, 6.5),
                },
                Line(&[(11.5, 4.5), (13.5, 4.5)]),
                Line(&[(2.5, 11.5), (4.5, 11.5)]),
                Frame {
                    top_left: (4.5, 9.5),
                    bottom_right: (8.5, 13.5),
                },
                Line(&[(8.5, 11.5), (13.5, 11.5)]),
            ],
            Self::Plus => &[
                Line(&[(7.5, 3.5), (7.5, 11.5)]),
                Line(&[(3.5, 7.5), (11.5, 7.5)]),
            ],
            Self::Minus => &[Line(&[(4.5, 7.5), (11.5, 7.5)])],
            Self::Info => &[
                ROUND_OUTLINE,
                SolidCell { center: (7.5, 4.5) },
                Line(&[(7.5, 6.5), (7.5, 10.5)]),
            ],
            Self::Success => &[ROUND_OUTLINE, Line(&[(4.5, 7.5), (6.5, 9.5), (10.5, 5.5)])],
            Self::Warning => &[
                // The triangle of the mock is wider, but its sharp corners go into the empty
                // margin of the icon when egui draws them.
                ClosedLine(&[(7.5, 3.5), (12.5, 13.5), (2.5, 13.5)]),
                Line(&[(7.5, 7.5), (7.5, 9.5)]),
                SolidCell {
                    center: (7.5, 11.5),
                },
            ],
            Self::Danger => &[
                ClosedLine(&[
                    (5.5, 1.5),
                    (10.5, 1.5),
                    (14.5, 5.5),
                    (14.5, 10.5),
                    (10.5, 14.5),
                    (5.5, 14.5),
                    (1.5, 10.5),
                    (1.5, 5.5),
                ]),
                Line(&[(5.5, 5.5), (10.5, 10.5)]),
                Line(&[(10.5, 5.5), (5.5, 10.5)]),
            ],
            Self::Mail => &[
                Frame {
                    top_left: (1.5, 3.5),
                    bottom_right: (14.5, 12.5),
                },
                Line(&[(2.5, 4.5), (8.0, 9.0), (13.5, 4.5)]),
            ],
            Self::Image => &[
                WIDE_FRAME,
                Line(&[
                    (2.5, 10.5),
                    (5.5, 7.5),
                    (8.5, 10.5),
                    (10.5, 8.5),
                    (13.5, 11.5),
                ]),
            ],
            Self::ArrowRight => &[
                Line(&[(2.5, 7.5), (12.5, 7.5)]),
                Line(&[(9.5, 4.5), (12.5, 7.5), (9.5, 10.5)]),
            ],
            Self::More => &[
                Line(&[(3.5, 4.5), (7.0, 8.0), (3.5, 11.5)]),
                Line(&[(8.5, 4.5), (12.0, 8.0), (8.5, 11.5)]),
            ],
            Self::Eye => &[
                ClosedLine(&[
                    (2.0, 8.0),
                    (5.5, 4.5),
                    (10.5, 4.5),
                    (14.0, 8.0),
                    (10.5, 11.5),
                    (5.5, 11.5),
                ]),
                Circle {
                    center: (8.0, 8.0),
                    radius: 1.5,
                },
            ],
            Self::Dot => &[SolidRect {
                top_left: (6.0, 6.0),
                bottom_right: (10.0, 10.0),
            }],
            Self::Document => &[PAGE_OUTLINE, Line(&[(9.5, 1.5), (9.5, 4.5), (12.5, 4.5)])],
            Self::Calculator => &[
                Frame {
                    top_left: (3.5, 1.5),
                    bottom_right: (12.5, 14.5),
                },
                Line(&[(5.5, 4.5), (10.5, 4.5)]),
                SolidCell { center: (5.5, 7.5) },
                SolidCell {
                    center: (10.5, 7.5),
                },
                SolidCell {
                    center: (5.5, 10.5),
                },
                SolidCell {
                    center: (10.5, 10.5),
                },
            ],
            Self::Window => &[WIDE_FRAME, Line(&[(1.5, 5.5), (14.5, 5.5)])],
        }
    }
}
