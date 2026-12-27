//! The fills of the states of `docs/design/behaviors/states.md`.

use egui::{Color32, Context};
use muffin_theme::Role;

use crate::style;

/// The kinds of elements for which `docs/design/behaviors/states.md` gives the
/// fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    NoFill,
    Fill,
    Accent,
}

/// The focus is in [`Interaction::has_focus`], because a control with the focus
/// can also have the hover state or the pressed state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Default,
    Hover,
    Pressed,
    Disabled,
}

impl Element {
    #[must_use]
    pub const fn fill_role(self, state: State) -> Option<Role> {
        match (self, state) {
            (_, State::Disabled) | (Self::NoFill, State::Default) => None,
            (Self::NoFill, State::Hover) | (Self::Fill, State::Default) => Some(Role::Fill),
            (Self::NoFill, State::Pressed) | (Self::Fill, State::Hover) => Some(Role::FillHover),
            (Self::Fill, State::Pressed) => Some(Role::FillPressed),
            (Self::Accent, State::Default) => Some(Role::Accent),
            (Self::Accent, State::Hover) => Some(Role::AccentHover),
            (Self::Accent, State::Pressed) => Some(Role::AccentPressed),
        }
    }

    #[must_use]
    pub fn fill(self, ctx: &Context, state: State) -> Option<Color32> {
        self.fill_role(state).map(|role| style::color(ctx, role))
    }

    #[must_use]
    pub const fn text_role(self, state: State) -> Role {
        match (self, state) {
            (_, State::Disabled) => Role::TextDisabled,
            (Self::Accent, _) => Role::OnAccent,
            (Self::NoFill | Self::Fill, _) => Role::Text,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use egui::{Key, Modifiers, RawInput, pos2, vec2};

    use super::*;
    use crate::style::tests::{appearance_with, context, frame, window_input};

    #[test]
    fn given_each_element_and_state_when_drawn_then_role_of_the_design() {
        let fills = [Element::NoFill, Element::Fill, Element::Accent].map(|element| {
            [
                State::Default,
                State::Hover,
                State::Pressed,
                State::Disabled,
            ]
            .map(|state| element.fill_role(state))
        });

        assert_eq!(
            fills,
            [
                [None, Some(Role::Fill), Some(Role::FillHover), None],
                [
                    Some(Role::Fill),
                    Some(Role::FillHover),
                    Some(Role::FillPressed),
                    None
                ],
                [
                    Some(Role::Accent),
                    Some(Role::AccentHover),
                    Some(Role::AccentPressed),
                    None
                ],
            ]
        );
    }

    #[test]
    fn given_each_element_and_state_when_text_drawn_then_role_of_the_design() {
        for (element, role) in [
            (Element::NoFill, Role::Text),
            (Element::Fill, Role::Text),
            (Element::Accent, Role::OnAccent),
        ] {
            for state in [State::Default, State::Hover, State::Pressed] {
                assert_eq!(element.text_role(state), role, "{element:?} {state:?}");
            }
            assert_eq!(element.text_role(State::Disabled), Role::TextDisabled);
        }
    }

    #[test]
    fn given_window_without_focus_when_accent_drawn_then_gray_fill() {
        let appearance = appearance_with("");
        let gray = appearance.color(Role::FillHover, muffin_theme::Focus::Focused);
        let ctx = context(appearance);
        let input = RawInput {
            focused: false,
            ..window_input()
        };

        let fill = frame(&ctx, input, |ui| {
            Element::Accent.fill(ui.ctx(), State::Hover)
        });

        assert_eq!(fill, Some(gray));
    }
}
