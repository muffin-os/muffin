use egui::{Pos2, Rect, Vec2, vec2};
use muffin_ui::controls::list::{EnabledState, RowLook};
use muffin_ui::states::Element;
use pictured_state::PicturedState;

#[derive(Debug, Clone, Copy)]
pub struct PictureGrid {
    pub first: Pos2,
    pub pitch: Vec2,
    pub picture_size: Vec2,
}

impl PictureGrid {
    #[must_use]
    pub fn picture(&self, row: u8, column: u8) -> Rect {
        let offset = vec2(f32::from(column), f32::from(row)) * self.pitch;
        Rect::from_min_size(self.first + offset, self.picture_size)
    }

    #[must_use]
    pub fn column_header(&self, column: u8) -> Rect {
        Rect::from_x_y_ranges(self.picture(0, column).x_range(), 8.0..=24.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowPicture {
    pub state: PicturedState,
    pub is_selected: bool,
}

impl RowPicture {
    pub const SELECTIONS: [bool; 2] = [false, true];

    pub fn all() -> impl Iterator<Item = Self> {
        Self::SELECTIONS
            .into_iter()
            .flat_map(|is_selected| PicturedState::ALL.map(|state| Self { state, is_selected }))
    }

    #[must_use]
    pub const fn look(self) -> RowLook {
        let state = match self.state {
            PicturedState::Default | PicturedState::Focus => EnabledState::Default,
            PicturedState::Hover => EnabledState::Hover,
            PicturedState::Pressed => EnabledState::Pressed,
            PicturedState::Disabled => {
                return RowLook::Disabled {
                    is_selected: self.is_selected,
                };
            }
        };
        RowLook::Enabled {
            state,
            is_selected: self.is_selected,
            has_focus: self.state.has_focus(),
        }
    }

    #[must_use]
    pub fn widget_name(self) -> String {
        let selection = if self.is_selected { "selected" } else { "row" };
        self.state.probe_name(selection)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Row,
    Button,
}

#[derive(Debug, Clone, Copy)]
pub struct Picture {
    pub title: &'static str,
    pub label: &'static str,
    pub element: Element,
    pub shape: Shape,
    name: &'static str,
}

impl Picture {
    pub const ALL: [Self; 4] = [
        Self {
            title: "Element without a fill",
            label: "Pictures",
            element: Element::NoFill,
            shape: Shape::Row,
            name: "row",
        },
        Self {
            title: "Control with a fill",
            label: "Cancel",
            element: Element::Fill,
            shape: Shape::Button,
            name: "button",
        },
        Self {
            title: "Control with the accent",
            label: "Save",
            element: Element::Accent,
            shape: Shape::Button,
            name: "primary",
        },
        Self {
            title: "Row with the accent",
            label: "Pictures",
            element: Element::Accent,
            shape: Shape::Row,
            name: "selected",
        },
    ];

    #[must_use]
    pub fn widget_name(&self, state: PicturedState) -> String {
        state.probe_name(self.name)
    }

    #[must_use]
    pub fn label_widget_name(&self, state: PicturedState) -> String {
        format!("{}-label", self.widget_name(state))
    }
}
