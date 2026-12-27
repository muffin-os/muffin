use muffin_ui::controls::Look;
use muffin_ui::states::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PicturedState {
    Default,
    Hover,
    Focus,
    Pressed,
    Disabled,
}

impl PicturedState {
    pub const ALL: [Self; 5] = [
        Self::Default,
        Self::Hover,
        Self::Focus,
        Self::Pressed,
        Self::Disabled,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Hover => "hover",
            Self::Focus => "focus",
            Self::Pressed => "pressed",
            Self::Disabled => "disabled",
        }
    }

    #[must_use]
    pub const fn state(self) -> State {
        match self {
            Self::Default | Self::Focus => State::Default,
            Self::Hover => State::Hover,
            Self::Pressed => State::Pressed,
            Self::Disabled => State::Disabled,
        }
    }

    #[must_use]
    pub const fn has_focus(self) -> bool {
        matches!(self, Self::Focus)
    }

    #[must_use]
    pub const fn look(self) -> Look {
        Look::new(self.state(), self.has_focus())
    }

    #[must_use]
    pub fn probe_name(self, row_name: &str) -> String {
        format!("{row_name}-{}", self.name())
    }
}
