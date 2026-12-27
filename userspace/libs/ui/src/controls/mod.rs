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
mod placement;
pub mod progress_bar;
pub mod radio_button;
pub mod scrollbar;
pub mod select;
pub mod slider;
pub mod tabs;
#[cfg(test)]
mod testing;
pub mod text_input;
pub mod toggle;

use crate::audit::Availability;
use crate::states::State;

fn availability(state: State, disabled_reason: Option<&str>) -> Availability {
    match state {
        State::Disabled => Availability::Disabled {
            reason: disabled_reason.map(str::to_owned),
        },
        State::Default | State::Hover | State::Pressed => Availability::Enabled,
    }
}
