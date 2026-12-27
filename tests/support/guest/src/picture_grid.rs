use egui::{Rect, Ui, Vec2, vec2};
use muffin_ui::probe;
use pictured_state::PicturedState;

use crate::{show_at, show_caption};

const STATE_NAME_ROW_HEIGHT: f32 = 24.0;

/// The pictures of a control, with one column for each [`PicturedState`].
///
/// The grid must fit in half the width of the screen. The window of [`crate::start_focus_taker`]
/// gets the other half, and the test then examines the pictures without the focus.
pub struct PictureGrid {
    pub first_picture: Vec2,
    pub pitch: Vec2,
}

impl PictureGrid {
    #[must_use]
    pub fn row_top(&self, row: u8) -> f32 {
        self.first_picture.y + f32::from(row) * self.pitch.y
    }

    fn column_left(&self, column: u8) -> f32 {
        self.first_picture.x + f32::from(column) * self.pitch.x
    }

    pub fn show_state_names(&self, ui: &mut Ui) {
        let top = self.first_picture.y - STATE_NAME_ROW_HEIGHT;
        for (column, state) in (0..).zip(PicturedState::ALL) {
            let offset = vec2(self.column_left(column), top);
            show_caption(ui, offset, self.pitch.x, state.name());
        }
    }

    /// `show_picture` returns the place of the picture. The probe line of a picture has the name
    /// [`PicturedState::probe_name`].
    pub fn show_row(
        &self,
        ui: &mut Ui,
        row: u8,
        row_name: &str,
        show_picture: impl Fn(&mut Ui, PicturedState) -> Rect,
    ) {
        for (column, state) in (0..).zip(PicturedState::ALL) {
            let offset = vec2(self.column_left(column), self.row_top(row));
            let place = show_at(ui, offset, self.pitch.x, |ui| show_picture(ui, state));
            probe::widget(ui.ctx(), &state.probe_name(row_name), place);
        }
    }
}
