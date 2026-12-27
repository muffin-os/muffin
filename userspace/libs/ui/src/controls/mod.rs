//! `Tab` skips a disabled control, so a user without a mouse cannot open the
//! tooltip that gives the reason. In a form, show the reason also as a text next
//! to the control.

pub mod button;
pub mod checkbox;
pub mod dialog;
pub mod key_cap;
mod label;
pub mod list;
pub mod menu;
mod pass_state;
mod placement;
pub mod progress_bar;
pub mod radio_button;
pub mod scrollbar;
pub mod select;
mod selection_control;
pub mod slider;
pub mod tabs;
#[cfg(test)]
mod testing;
pub mod text_input;
pub mod toggle;

use crate::audit::Availability;
use crate::states::{Interaction, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    state: State,
    has_focus: bool,
}

impl Look {
    /// A disabled control cannot have the focus, so `has_focus` has no effect for
    /// [`State::Disabled`].
    #[must_use]
    pub const fn new(state: State, has_focus: bool) -> Self {
        Self {
            state,
            has_focus: has_focus && !matches!(state, State::Disabled),
        }
    }

    #[must_use]
    pub const fn state(self) -> State {
        self.state
    }

    #[must_use]
    pub const fn has_focus(self) -> bool {
        self.has_focus
    }
}

impl From<&Interaction> for Look {
    fn from(control: &Interaction) -> Self {
        Self::new(control.state, control.has_focus)
    }
}

fn availability(state: State, disabled_reason: Option<&str>) -> Availability {
    match state {
        State::Disabled => Availability::Disabled {
            reason: disabled_reason.map(str::to_owned),
        },
        State::Default | State::Hover | State::Pressed => Availability::Enabled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_disabled_state_when_look_made_then_no_focus() {
        for state in [State::Default, State::Hover, State::Pressed] {
            assert!(Look::new(state, true).has_focus(), "{state:?}");
        }
        assert!(!Look::new(State::Disabled, true).has_focus());
    }
}
