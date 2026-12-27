use gfx::api::Rect;

/// Returns the top, the bottom, the left, and the right line of an outline inside `rect`. In a
/// small `rect`, the lines cover each other.
#[must_use]
pub fn lines(rect: Rect, line_width: u32) -> [Rect; 4] {
    let Rect {
        x,
        y,
        width,
        height,
    } = rect;
    let row = Rect {
        height: line_width.min(height),
        ..rect
    };
    let column = Rect {
        width: line_width.min(width),
        ..rect
    };
    [
        row,
        Rect {
            y: y + height - row.height,
            ..row
        },
        column,
        Rect {
            x: x + width - column.width,
            ..column
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn the_lines_are_inside_the_rectangle_at_its_edges() {
        assert_eq!(
            lines(rect(10, 20, 100, 50), 2),
            [
                rect(10, 20, 100, 2),
                rect(10, 68, 100, 2),
                rect(10, 20, 2, 50),
                rect(108, 20, 2, 50),
            ]
        );
    }

    #[test]
    fn a_small_rectangle_has_no_line_outside_it() {
        assert_eq!(lines(rect(10, 20, 1, 1), 2), [rect(10, 20, 1, 1); 4]);
    }
}
