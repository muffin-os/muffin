use egui::{InputState, Pos2, Rect};

#[derive(Debug, Clone, Copy)]
pub struct CursorPosition {
    pub on_surface: Pos2,
    on_screen_px: Pos2,
}

impl CursorPosition {
    pub fn new(input: &InputState, on_surface: Pos2) -> Self {
        let origin = surface_rect_px(input).min;
        Self {
            on_surface,
            on_screen_px: origin + on_surface.to_vec2() * input.pixels_per_point(),
        }
    }

    fn is_different_pixel(self, other: Self) -> bool {
        self.on_screen_px.distance(other.on_screen_px) > 0.5
    }
}

// The compositor also sends a position of the cursor when the user does not move the mouse: when
// the launcher appears or changes its place below the cursor, and when a menu or a surface of a
// different program above the launcher goes away. A result below a cursor that rests must not
// become the current one, so we compare the places of the cursor on the screen.
//
// The launcher does not see a move on a surface of a different program. If the launcher knows an
// earlier position, the first position after such a move selects a result.
#[derive(Debug, Clone, Copy, Default)]
pub enum CursorState {
    #[default]
    Unknown,
    OnLauncher(CursorPosition),
    Outside {
        last: CursorPosition,
        launcher_rect_px: Rect,
    },
}

impl CursorState {
    pub fn position_on_surface(&self) -> Option<Pos2> {
        match self {
            Self::OnLauncher(position) => Some(position.on_surface),
            Self::Unknown | Self::Outside { .. } => None,
        }
    }

    pub fn is_moved_by_user_to(&self, position: CursorPosition) -> bool {
        match self {
            Self::Unknown => false,
            Self::OnLauncher(last) | Self::Outside { last, .. } => {
                position.is_different_pixel(*last)
            }
        }
    }

    pub fn leave_launcher(&mut self, input: &InputState) {
        if let Self::OnLauncher(last) = *self {
            *self = Self::Outside {
                last,
                launcher_rect_px: surface_rect_px(input),
            };
        }
    }

    pub fn forget_outside_position_if_launcher_moved(&mut self, input: &InputState) {
        // A launcher with a new place can reach a cursor that rests beside it. The launcher can
        // also get its old place again before the next position arrives, so we compare the places
        // in each pass.
        if let Self::Outside {
            launcher_rect_px, ..
        } = *self
            && launcher_rect_px != surface_rect_px(input)
        {
            *self = Self::Unknown;
        }
    }
}

fn surface_rect_px(input: &InputState) -> Rect {
    input.viewport().inner_rect.unwrap_or(Rect::ZERO)
}
