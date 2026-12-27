use super::*;
use crate::fixtures::{A, B, C, D, GEOMETRY, rect};

fn layout_with(tiling: TilingLayout, geometry: Geometry, windows: &[WindowId]) -> Layout {
    let mut layout = Layout::new(tiling, geometry, windows[0]);
    for &[previous, window] in windows.array_windows() {
        layout.insert(window, previous).unwrap();
    }
    layout
}

fn dwindle(windows: &[WindowId]) -> Layout {
    layout_with(TilingLayout::Dwindle, GEOMETRY, windows)
}

fn large_and_column(windows: &[WindowId]) -> Layout {
    layout_with(TilingLayout::Column, GEOMETRY, windows)
}

fn bounds(layout: &Layout) -> Vec<Rect> {
    layout.tiles().iter().map(|tile| tile.bounds).collect()
}

/// Asserts that windows and gaps cover the work area and that no two windows
/// overlap. For this, each window gets the gap at its right edge and its bottom
/// edge. Then each pixel must be in exactly one window, except the gap at the
/// left edge and the top edge of the work area.
#[track_caller]
fn assert_covers_work_area_one_time(layout: &Layout) {
    let work_area = layout.geometry.work_area;
    let (width, height) = (work_area.width as usize, work_area.height as usize);
    let mut owners = vec![0u8; width * height];
    for Tile { window, bounds } in layout.tiles() {
        let left = (bounds.x - work_area.x) as usize;
        let top = (bounds.y - work_area.y) as usize;
        let right = left + (bounds.width + gap) as usize;
        let bottom = top + (bounds.height + gap) as usize;
        assert!(right <= width && bottom <= height, "{window:?} is outside");
        for row in top..bottom {
            for count in &mut owner_counts[row * width + left..row * width + right] {
                *count += 1;
            }
        }
    }
    for (index, &count) in owners.iter().enumerate() {
        let (column, row) = (index % width, index / width);
        let is_edge = column < gap as usize || row < gap as usize;
        assert_eq!(
            count,
            u8::from(!is_edge),
            "pixel {column}, {row} of {:?}",
            layout.tiles()
        );
    }
}

#[test]
fn dwindle_splits_the_longer_side() {
    let expected = [
        rect(4, 32, 634, 764),
        rect(642, 32, 634, 380),
        rect(642, 416, 315, 380),
        rect(961, 416, 315, 380),
    ];

    assert_eq!(bounds(&dwindle(&[A])), [rect(4, 32, 1272, 764)]);
    assert_eq!(
        bounds(&dwindle(&[A, B])),
        [expected[0], rect(642, 32, 634, 764)]
    );
    assert_eq!(
        bounds(&dwindle(&[A, B, C])),
        [expected[0], expected[1], rect(642, 416, 634, 380)]
    );
    let four = dwindle(&[A, B, C, D]);
    assert_eq!(bounds(&four), expected);
    assert_covers_work_area_one_time(&four);
}

#[test]
fn largest_window_is_the_one_with_the_largest_area() {
    assert_eq!(dwindle(&[A]).largest_window(), A);
    assert_eq!(dwindle(&[A, B]).largest_window(), A, "A is the first one");
    assert_eq!(dwindle(&[A, B, C]).largest_window(), A);

    let mut layout = dwindle(&[A, B]);
    layout.insert(C, A).unwrap();
    assert_eq!(layout.largest_window(), B);
}

#[test]
fn insert_rejects_a_known_window_and_an_unknown_target() {
    let mut layout = dwindle(&[A]);

    assert_eq!(layout.insert(A, A), Err(LayoutError::DuplicateWindow(A)));
    assert_eq!(layout.insert(B, C), Err(LayoutError::UnknownWindow(C)));
    assert_eq!(bounds(&layout), [rect(4, 32, 1272, 764)]);
}

#[test]
fn splits_keep_their_proportion_in_a_new_work_area() {
    let mut layout = dwindle(&[A, B, C]);

    layout.set_geometry(Geometry {
        work_area: rect(10, 20, 120, 60),
        spacing: Spacing { gap: 2, border: 1 },
    });

    assert_eq!(
        bounds(&layout),
        [
            rect(12, 22, 57, 56),
            rect(71, 22, 57, 27),
            rect(71, 51, 57, 27)
        ]
    );
    assert_covers_work_area_one_time(&layout);
}

#[test]
fn sibling_takes_the_space_of_a_closed_window() {
    let mut layout = dwindle(&[A, B, C, D]);

    assert_eq!(layout.remove(D), Ok(C));
    assert_eq!(bounds(&layout), bounds(&dwindle(&[A, B, C])));
    assert_eq!(layout.remove(B), Ok(C));
    assert_eq!(bounds(&layout), bounds(&dwindle(&[A, C])));
    assert_eq!(layout.remove(A), Ok(C));
    assert_eq!(bounds(&layout), bounds(&dwindle(&[C])));
    assert_eq!(layout.remove(A), Err(LayoutError::UnknownWindow(A)));
}

#[test]
fn layout_keeps_its_only_window() {
    for tiling in [TilingLayout::Dwindle, TilingLayout::Column] {
        let mut layout = layout_with(tiling, GEOMETRY, &[A]);

        assert_eq!(layout.remove(A), Err(LayoutError::OnlyWindow(A)));

        assert_eq!(bounds(&layout), [rect(4, 32, 1272, 764)]);
    }
}

#[test]
fn group_takes_the_space_of_a_closed_window() {
    let mut layout = dwindle(&[A, B, C, D]);

    assert_eq!(layout.remove(A), Ok(B));

    assert_eq!(
        bounds(&layout),
        [
            rect(4, 32, 1272, 380),
            rect(4, 416, 634, 380),
            rect(642, 416, 634, 380)
        ]
    );
    assert_covers_work_area_one_time(&layout);
}

#[test]
fn neighbor_is_next_to_the_middle_of_the_window() {
    let layout = dwindle(&[A, B, C, D]);

    let neighbors = |window| {
        [
            Direction::Left,
            Direction::Right,
            Direction::Up,
            Direction::Down,
        ]
        .map(|direction| layout.neighbor(window, direction).unwrap())
    };

    assert_eq!(neighbors(A), [None, Some(B), None, None]);
    assert_eq!(neighbors(B), [Some(A), None, None, Some(C)]);
    assert_eq!(neighbors(C), [Some(A), Some(D), Some(B), None]);
    assert_eq!(neighbors(D), [Some(C), None, Some(B), None]);
    assert_eq!(
        layout.neighbor(WindowId(9), Direction::Left),
        Err(LayoutError::UnknownWindow(WindowId(9)))
    );
}

#[test]
fn middle_on_the_first_pixel_after_the_gap_selects_the_window_after_the_gap() {
    let mut layout = dwindle(&[A, B, C]);
    layout.set_geometry(Geometry {
        work_area: rect(0, 0, 200, 102),
        spacing: Spacing { gap: 1, border: 1 },
    });
    let [a, b, c] = [A, B, C].map(|window| layout.tile(window).unwrap().bounds);
    let first_row_after_the_gap = b.y + b.height + 1;
    assert_eq!(c.y, first_row_after_the_gap);
    assert_eq!(a.y + a.height / 2, first_row_after_the_gap);

    assert_eq!(layout.neighbor(A, Direction::Right), Ok(Some(C)));
    assert_eq!(layout.remove(A), Ok(C));
}

#[test]
fn exchange_changes_only_the_two_windows() {
    let mut layout = dwindle(&[A, B, C, D]);

    layout.exchange(A, D).unwrap();

    assert_eq!(layout.windows(), [D, B, C, A]);
    assert_eq!(bounds(&layout), bounds(&dwindle(&[A, B, C, D])));
    assert_eq!(
        layout.exchange(A, WindowId(9)),
        Err(LayoutError::UnknownWindow(WindowId(9)))
    );
}

#[test]
fn drag_target_is_the_gap_and_the_two_borders() {
    let layout = dwindle(&[A, B, C]);
    let axis_at = |x, y| {
        let split = layout.split_at(Point { x, y })?;
        Some(split.movement_axis())
    };
    let gap_at = |x, y| layout.gap(layout.split_at(Point { x, y }).unwrap());

    assert_eq!(gap_at(640, 100), Some(rect(638, 32, 4, 764)));
    assert_eq!(axis_at(635, 100), None);
    for x in 636..644 {
        assert_eq!(axis_at(x, 100), Some(Axis::Horizontal), "column {x}");
    }
    assert_eq!(axis_at(644, 100), None);

    assert_eq!(gap_at(900, 413), Some(rect(642, 412, 634, 4)));
    assert_eq!(axis_at(900, 409), None);
    for y in 410..418 {
        assert_eq!(axis_at(900, y), Some(Axis::Vertical), "row {y}");
    }
    assert_eq!(axis_at(900, 418), None);
    assert_eq!(axis_at(300, 413), None);
    assert_eq!(axis_at(2, 100), None);
}

#[test]
fn outer_split_has_priority_where_two_drag_targets_overlap() {
    let layout = dwindle(&[A, B, C]);
    let axis_at = |x| {
        let split = layout.split_at(Point { x, y: 413 })?;
        Some(split.movement_axis())
    };

    assert_eq!(axis_at(643), Some(Axis::Horizontal));
    assert_eq!(axis_at(644), Some(Axis::Vertical));
}

#[test]
fn drag_target_ends_at_an_empty_window() {
    let mut layout = dwindle(&[A, B]);
    let split = layout.split_at(Point { x: 640, y: 100 }).unwrap();
    let is_target = |layout: &Layout, x| layout.split_at(Point { x, y: 100 }).is_some();

    layout.move_split(split, -634).unwrap();
    assert_eq!(layout.gap(split), Some(rect(4, 32, 4, 764)));
    assert!(!is_target(&layout, 3));
    assert!(is_target(&layout, 4));
    assert!(is_target(&layout, 9));
    assert!(!is_target(&layout, 10));

    layout.move_split(split, 1268).unwrap();
    assert_eq!(layout.gap(split), Some(rect(1272, 32, 4, 764)));
    assert!(!is_target(&layout, 1269));
    assert!(is_target(&layout, 1270));
    assert!(is_target(&layout, 1275));
    assert!(!is_target(&layout, 1276));
}

#[test]
fn split_moves_by_full_pixels() {
    let mut layout = dwindle(&[A, B, C, D]);
    let split = layout.split_at(Point { x: 640, y: 100 }).unwrap();

    assert_eq!(layout.move_split(split, 101), Some(101));

    assert_eq!(
        bounds(&layout),
        [
            rect(4, 32, 735, 764),
            rect(743, 32, 533, 380),
            rect(743, 416, 264, 380),
            rect(1011, 416, 265, 380)
        ]
    );
    assert_covers_work_area_one_time(&layout);
    assert_eq!(layout.move_split(split, -101), Some(-101));
    assert_eq!(bounds(&layout), bounds(&dwindle(&[A, B, C, D])));
}

#[test]
fn split_stops_at_the_edge_and_comes_back() {
    let mut layout = dwindle(&[A, B]);
    let split = layout.split_at(Point { x: 640, y: 100 }).unwrap();

    assert_eq!(layout.move_split(split, i32::MIN), Some(-634));
    assert_eq!(
        bounds(&layout),
        [rect(4, 32, 0, 764), rect(8, 32, 1268, 764)]
    );
    assert_covers_work_area_one_time(&layout);
    assert_eq!(layout.move_split(split, -1), Some(0));
    assert_eq!(layout.split_at(Point { x: 4, y: 100 }), Some(split));

    assert_eq!(layout.move_split(split, i32::MAX), Some(1268));
    assert_eq!(
        bounds(&layout),
        [rect(4, 32, 1268, 764), rect(1276, 32, 0, 764)]
    );
    assert_covers_work_area_one_time(&layout);
}

#[test]
fn moved_split_keeps_its_proportion_in_a_new_work_area() {
    let mut layout = dwindle(&[A, B]);
    layout.move_edge(A, Axis::Horizontal, 317).unwrap();

    layout.set_geometry(Geometry {
        work_area: rect(0, 0, 412, 100),
        ..GEOMETRY
    });

    assert_eq!(
        bounds(&layout),
        [rect(4, 4, 300, 92), rect(308, 4, 100, 92)]
    );
}

#[test]
fn split_that_does_not_move_keeps_its_proportion() {
    for delta in [0, -16] {
        let mut layout = dwindle(&[A, B]);
        layout.set_geometry(Geometry {
            work_area: rect(0, 0, 13, 100),
            ..GEOMETRY
        });
        assert_eq!(bounds(&layout), [rect(4, 4, 0, 92), rect(8, 4, 1, 92)]);

        assert_eq!(layout.move_edge(A, Axis::Horizontal, delta), Ok(0));

        layout.set_geometry(GEOMETRY);
        assert_eq!(
            bounds(&layout),
            [rect(4, 32, 634, 764), rect(642, 32, 634, 764)]
        );
    }
}

#[test]
fn split_goes_away_when_a_window_beside_it_closes() {
    let mut layout = dwindle(&[A, B, C]);
    let split = layout.split_at(Point { x: 900, y: 414 }).unwrap();

    layout.remove(C).unwrap();

    assert_eq!(layout.move_split(split, 5), None);
    assert_eq!(layout.gap(split), None);
}

#[test]
fn right_edge_or_bottom_edge_moves_if_a_window_is_beside_it() {
    let bounds_after_move = |window, axis| {
        let mut layout = dwindle(&[A, B, C, D]);
        assert_eq!(layout.move_edge(window, axis, 16), Ok(16));
        assert_covers_work_area_one_time(&layout);
        layout.tile(window).unwrap().bounds
    };

    assert_eq!(
        bounds_after_move(A, Axis::Horizontal),
        rect(4, 32, 650, 764)
    );
    assert_eq!(
        bounds_after_move(C, Axis::Horizontal),
        rect(642, 416, 331, 380)
    );

    let at_right_edge_of_work_area =
        [B, D].map(|window| bounds_after_move(window, Axis::Horizontal));
    assert_eq!(
        at_right_edge_of_work_area,
        [rect(658, 32, 618, 380), rect(977, 416, 299, 380)]
    );

    assert_eq!(
        bounds_after_move(B, Axis::Vertical),
        rect(642, 32, 634, 396)
    );
    assert_eq!(
        bounds_after_move(C, Axis::Vertical),
        rect(642, 432, 315, 364)
    );
}

#[test]
fn edge_of_a_window_with_the_full_height_does_not_move() {
    let mut layout = dwindle(&[A, B]);

    assert_eq!(layout.move_edge(A, Axis::Vertical, 16), Ok(0));

    assert_eq!(bounds(&layout), bounds(&dwindle(&[A, B])));
    assert_eq!(
        layout.move_edge(C, Axis::Vertical, 16),
        Err(LayoutError::UnknownWindow(C))
    );
}

#[test]
fn dragged_window_goes_to_the_outlined_half() {
    let left_of_b = (Point { x: 700, y: 100 }, B, rect(642, 32, 315, 380));
    let right_of_b = (Point { x: 1200, y: 100 }, B, rect(961, 32, 315, 380));
    let top_of_a = (Point { x: 100, y: 100 }, A, rect(4, 32, 634, 380));
    let bottom_of_a = (Point { x: 100, y: 700 }, A, rect(4, 416, 634, 380));
    for (point, target, expected) in [left_of_b, right_of_b, top_of_a, bottom_of_a] {
        let mut layout = dwindle(&[A, B, C, D]);

        assert_eq!(layout.drop_outline(D, point), Ok(Some(expected)));
        assert_eq!(layout.drop_window(D, point), Ok(Some(target)));

        assert_eq!(layout.tile(D).unwrap().bounds, expected);
        assert_covers_work_area_one_time(&layout);
    }
}

#[test]
fn drop_on_the_sibling_uses_the_space_of_the_dragged_window() {
    let mut layout = dwindle(&[A, B]);
    let top_of_b = Point { x: 700, y: 100 };
    let bottom_of_b = Point { x: 700, y: 700 };

    assert_eq!(
        layout.drop_outline(A, top_of_b),
        Ok(Some(rect(4, 32, 1272, 380)))
    );
    assert_eq!(layout.drop_window(A, bottom_of_b), Ok(Some(B)));

    assert_eq!(layout.windows(), [B, A]);
    assert_eq!(
        bounds(&layout),
        [rect(4, 32, 1272, 380), rect(4, 416, 1272, 380)]
    );
}

#[test]
fn drop_needs_a_different_window_below_the_pointer() {
    let mut layout = dwindle(&[A, B]);
    let before = layout.tiles();

    let (on_a, on_gap, on_edge_gap) = (100, 640, 2);
    for x in [on_a, on_gap, on_edge_gap] {
        let point = Point { x, y: 100 };
        assert_eq!(layout.drop_outline(A, point), Ok(None));
        assert_eq!(layout.drop_window(A, point), Ok(None));
    }
    let point = Point { x: on_a, y: 100 };
    let error = LayoutError::UnknownWindow(C);
    assert_eq!(layout.drop_outline(C, point), Err(error));
    assert_eq!(layout.drop_window(C, point), Err(error));

    assert_eq!(layout.tiles(), before);
}

#[test]
fn column_layout_has_a_large_window_and_an_equal_column() {
    assert_eq!(
        bounds(&large_and_column(&[A, B])),
        [rect(4, 32, 760, 764), rect(768, 32, 508, 764)]
    );
    let layout = large_and_column(&[A, B, C, D]);
    assert_eq!(layout.windows(), [A, B, C, D]);
    assert_eq!(
        bounds(&layout),
        [
            rect(4, 32, 760, 764),
            rect(768, 32, 508, 252),
            rect(768, 288, 508, 252),
            rect(768, 544, 508, 252)
        ]
    );
    assert_covers_work_area_one_time(&layout);
    assert_eq!(layout.neighbor(A, Direction::Right), Ok(Some(C)));
    assert_eq!(layout.neighbor(D, Direction::Left), Ok(Some(A)));
}

#[test]
fn new_window_in_the_column_goes_below_its_target() {
    let mut layout = large_and_column(&[A, B, C]);

    layout.insert(D, B).unwrap();
    assert_eq!(layout.windows(), [A, B, D, C]);
    assert_eq!(bounds(&layout), bounds(&large_and_column(&[A, B, C, D])));

    layout.insert(WindowId(5), A).unwrap();
    assert_eq!(layout.windows(), [A, WindowId(5), B, D, C]);
    assert_covers_work_area_one_time(&layout);
}

#[test]
fn large_window_keeps_its_width_when_the_column_changes() {
    let mut layout = large_and_column(&[A, B, C]);
    layout.move_edge(A, Axis::Horizontal, 40).unwrap();

    layout.insert(D, C).unwrap();
    assert_eq!(layout.windows(), [A, B, C, D]);
    assert_eq!(
        bounds(&layout),
        [
            rect(4, 32, 800, 764),
            rect(808, 32, 468, 252),
            rect(808, 288, 468, 252),
            rect(808, 544, 468, 252)
        ]
    );

    let before = bounds(&layout);
    let top_of_b = Point { x: 1000, y: 40 };
    assert_eq!(layout.drop_window(D, top_of_b), Ok(Some(B)));
    assert_eq!(layout.windows(), [A, D, B, C]);
    assert_eq!(bounds(&layout), before);
}

#[test]
fn top_of_the_column_replaces_a_closed_large_window() {
    let mut layout = large_and_column(&[A, B, C, D]);
    layout.move_edge(A, Axis::Horizontal, 40).unwrap();

    assert_eq!(layout.remove(A), Ok(B));

    assert_eq!(layout.windows(), [B, C, D]);
    assert_eq!(
        bounds(&layout),
        [
            rect(4, 32, 800, 764),
            rect(808, 32, 468, 380),
            rect(808, 416, 468, 380)
        ]
    );
    assert_eq!(layout.remove(D), Ok(C));
    assert_eq!(layout.remove(C), Ok(B));
    assert_eq!(bounds(&layout), [rect(4, 32, 1272, 764)]);
}

#[test]
fn windows_that_stay_in_the_column_keep_their_proportion() {
    for (closed, successor, large) in [(A, B, B), (B, C, A)] {
        let mut layout = large_and_column(&[A, B, C, D]);
        layout.move_edge(C, Axis::Vertical, 60).unwrap();

        assert_eq!(layout.remove(closed), Ok(successor));

        assert_eq!(layout.windows(), [large, C, D]);
        assert_eq!(
            bounds(&layout),
            [
                rect(4, 32, 760, 764),
                rect(768, 32, 508, 470),
                rect(768, 506, 508, 290)
            ]
        );
        assert_covers_work_area_one_time(&layout);
    }
}

#[test]
fn drop_in_the_column_layout_changes_the_order() {
    let left_of_a = Point { x: 100, y: 700 };
    let right_of_a = Point { x: 700, y: 100 };
    let top_of_b = Point { x: 1000, y: 100 };
    let bottom_of_b = Point { x: 1000, y: 200 };
    let cases = [
        (D, left_of_a, [D, A, B, C]),
        (D, right_of_a, [A, D, B, C]),
        (D, top_of_b, [A, D, B, C]),
        (D, bottom_of_b, [A, B, D, C]),
        (A, bottom_of_b, [B, A, C, D]),
    ];
    for (dragged, point, expected) in cases {
        let mut layout = large_and_column(&[A, B, C, D]);
        let outline = layout.drop_outline(dragged, point);

        layout.drop_window(dragged, point).unwrap();

        assert_eq!(layout.windows(), expected);
        assert_eq!(bounds(&layout), bounds(&large_and_column(&expected)));
        assert_eq!(outline, Ok(Some(layout.tile(dragged).unwrap().bounds)));
    }
}

#[test]
fn drop_that_keeps_the_order_has_the_present_place_as_its_outline() {
    let mut layout = large_and_column(&[A, B]);
    let before = layout.tiles();
    let right_of_a = Point { x: 700, y: 100 };

    assert_eq!(
        layout.drop_outline(B, right_of_a),
        Ok(Some(rect(768, 32, 508, 764)))
    );
    assert_eq!(layout.drop_window(B, right_of_a), Ok(Some(A)));

    assert_eq!(layout.tiles(), before);
}

#[test]
fn present_tiling_keeps_a_moved_split() {
    for tiling in [TilingLayout::Dwindle, TilingLayout::Column] {
        let mut layout = layout_with(tiling, GEOMETRY, &[A, B]);
        layout.move_edge(A, Axis::Horizontal, 40).unwrap();
        let before = layout.tiles();

        layout.set_tiling(tiling);

        assert_eq!(layout.tiles(), before);
    }
}

#[test]
fn change_of_the_tiling_keeps_the_order() {
    let mut layout = dwindle(&[A, B, C, D]);

    layout.set_tiling(TilingLayout::Column);
    assert_eq!(layout.windows(), [A, B, C, D]);
    assert_eq!(bounds(&layout), bounds(&large_and_column(&[A, B, C, D])));

    layout.set_tiling(TilingLayout::Dwindle);
    assert_eq!(layout.windows(), [A, B, C, D]);
    assert_eq!(bounds(&layout), bounds(&dwindle(&[A, B, C, D])));
}

#[test]
fn neighbor_in_order_goes_through_all_windows() {
    let layout = dwindle(&[A, B, C]);

    assert_eq!(layout.neighbor_in_order(C, Direction::Right), Ok(Some(A)));
    assert_eq!(layout.neighbor_in_order(A, Direction::Down), Ok(Some(B)));
    assert_eq!(layout.neighbor_in_order(A, Direction::Left), Ok(Some(C)));
    assert_eq!(layout.neighbor_in_order(C, Direction::Up), Ok(Some(B)));
    assert_eq!(
        layout.neighbor_in_order(D, Direction::Up),
        Err(LayoutError::UnknownWindow(D))
    );
    assert_eq!(
        dwindle(&[A]).neighbor_in_order(A, Direction::Right),
        Ok(None)
    );
}

#[test]
fn work_area_can_end_after_the_last_coordinate() {
    let geometry = Geometry {
        work_area: rect(u32::MAX - 20, u32::MAX - 20, 100, 100),
        ..GEOMETRY
    };
    let last_pixel = Point {
        x: u32::MAX,
        y: u32::MAX,
    };
    assert!(geometry.work_area.contains(last_pixel));

    let mut layout = layout_with(TilingLayout::Dwindle, geometry, &[A, B, C, D]);

    assert_eq!(layout.window_at(last_pixel), Some(A));
    assert_eq!(layout.neighbor(A, Direction::Right), Ok(Some(C)));
    assert_eq!(layout.drop_window(B, last_pixel), Ok(Some(A)));
    assert!(layout.split_at(last_pixel).is_some());
}

#[test]
fn split_never_fails_in_a_small_work_area() {
    for width in 0..24 {
        for height in 0..24 {
            let work_area = rect(3, 5, width, height);
            let geometry = Geometry {
                work_area,
                ..GEOMETRY
            };
            let windows: Vec<_> = (0..12).map(WindowId).collect();
            let tiles = open(LayoutKind::Dwindle, geometry, &windows).tiles();

            assert_eq!(tiles.len(), 12);
            let mut owners = [[0; 24]; 24];
            for Tile { bounds, .. } in tiles {
                assert!(bounds.x >= work_area.x && bounds.y >= work_area.y);
                let (left, top) = (bounds.x - work_area.x, bounds.y - work_area.y);
                assert!(left + bounds.width <= width && top + bounds.height <= height);
                for row in top..top + bounds.height {
                    for column in left..left + bounds.width {
                        owners[row as usize][column as usize] += 1;
                    }
                }
            }
            assert!(owners.iter().flatten().all(|&count| count <= 1));
        }
    }
}
