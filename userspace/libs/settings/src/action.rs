use std::borrow::Cow;
use std::fmt;

use crate::choice::choices;
use crate::{Choice, Key, KeyCharacter, Modifier, Modifiers, NamedKey, Shortcut};

macro_rules! character_key {
    ($character:literal) => {
        const { Key::Character(KeyCharacter::new($character).unwrap()) }
    };
}

choices! {
    pub enum Direction {
        Left = "left" => "to the left",
        Right = "right" => "to the right",
        Up = "up",
        Down = "down",
    }
}

impl Direction {
    const fn arrow_key(self) -> Key {
        Key::Named(match self {
            Self::Left => NamedKey::Left,
            Self::Right => NamedKey::Right,
            Self::Up => NamedKey::Up,
            Self::Down => NamedKey::Down,
        })
    }
}

/// The number of a workspace, from 1 to [`Self::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkspaceNumber(u8);

impl WorkspaceNumber {
    pub const MAX: u8 = 10;

    #[must_use]
    pub const fn new(number: u8) -> Option<Self> {
        if 1 <= number && number <= Self::MAX {
            Some(Self(number))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (1..=Self::MAX).map(Self)
    }

    const fn digit_key(self) -> Key {
        Key::Character(KeyCharacter::last_digit_of(self.0))
    }
}

impl fmt::Display for WorkspaceNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionGroup {
    Windows,
    Workspaces,
    System,
    Application,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    FocusWindow(Direction),
    MoveWindow(Direction),
    CloseWindow,
    /// The second use gives the window its previous position and size again.
    FillWorkspace,
    /// Starts a mode in which the arrow keys change the size of the window.
    ResizeWindow,
    GoToWorkspace(WorkspaceNumber),
    MoveWindowToWorkspace(WorkspaceNumber),
    /// The previous workspace is the one that was on the screen before. It can
    /// have a higher number.
    GoToPreviousWorkspace,
    OpenLauncher,
    ShowShortcutSheet,
    FocusMenuBar,
    FocusNewestNotification,
    SearchCommands,
    OpenApplicationSettings,
    QuitApplication,
    FocusNextControl,
    FocusPreviousControl,
    ActivateControl,
    /// In a list, a menu, and the launcher, this acts on the current item.
    ActivatePrimaryButton,
    Cancel,
}

impl Action {
    /// The order is the order of the shortcut sheet, so the actions of a group
    /// are neighbors, and the actions of a variant are too.
    pub fn all() -> impl Iterator<Item = Self> {
        let directions = Direction::ALL.iter().copied();
        directions
            .clone()
            .map(Self::FocusWindow)
            .chain(directions.map(Self::MoveWindow))
            .chain([Self::CloseWindow, Self::FillWorkspace, Self::ResizeWindow])
            .chain(WorkspaceNumber::all().map(Self::GoToWorkspace))
            .chain(WorkspaceNumber::all().map(Self::MoveWindowToWorkspace))
            .chain([
                Self::GoToPreviousWorkspace,
                Self::OpenLauncher,
                Self::ShowShortcutSheet,
                Self::FocusMenuBar,
                Self::FocusNewestNotification,
                Self::SearchCommands,
                Self::OpenApplicationSettings,
                Self::QuitApplication,
                Self::FocusNextControl,
                Self::FocusPreviousControl,
                Self::ActivateControl,
                Self::ActivatePrimaryButton,
                Self::Cancel,
            ])
    }

    #[must_use]
    pub const fn group(self) -> ActionGroup {
        match self {
            Self::FocusWindow(_)
            | Self::MoveWindow(_)
            | Self::CloseWindow
            | Self::FillWorkspace
            | Self::ResizeWindow => ActionGroup::Windows,
            Self::GoToWorkspace(_)
            | Self::MoveWindowToWorkspace(_)
            | Self::GoToPreviousWorkspace => ActionGroup::Workspaces,
            Self::OpenLauncher
            | Self::ShowShortcutSheet
            | Self::FocusMenuBar
            | Self::FocusNewestNotification => ActionGroup::System,
            Self::SearchCommands
            | Self::OpenApplicationSettings
            | Self::QuitApplication
            | Self::FocusNextControl
            | Self::FocusPreviousControl
            | Self::ActivateControl
            | Self::ActivatePrimaryButton
            | Self::Cancel => ActionGroup::Application,
        }
    }

    #[must_use]
    pub fn label(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::FocusWindow(direction) => {
                return format!("Move the focus {}", direction.label()).into();
            }
            Self::MoveWindow(direction) => {
                return format!("Move the window {}", direction.label()).into();
            }
            Self::GoToWorkspace(number) => return format!("Go to workspace {number}").into(),
            Self::MoveWindowToWorkspace(number) => {
                return format!("Move the window to workspace {number}").into();
            }
            Self::CloseWindow => "Close the window",
            Self::FillWorkspace => "Fill the workspace",
            Self::ResizeWindow => "Change the size of the window",
            Self::GoToPreviousWorkspace => "Go to the previous workspace",
            Self::OpenLauncher => "Open the launcher",
            Self::ShowShortcutSheet => "Show the shortcut sheet",
            Self::FocusMenuBar => "Go to the menu bar",
            Self::FocusNewestNotification => "Go to the newest notification",
            Self::SearchCommands => "Search the commands",
            Self::OpenApplicationSettings => "Open the settings of the application",
            Self::QuitApplication => "Quit the application",
            Self::FocusNextControl => "Go to the next control",
            Self::FocusPreviousControl => "Go to the previous control",
            Self::ActivateControl => "Activate the control with the focus",
            Self::ActivatePrimaryButton => "Activate the primary button",
            Self::Cancel => "Cancel",
        })
    }

    #[must_use]
    pub const fn default_shortcut(self) -> Shortcut {
        const SUPER: Modifiers = Modifiers::one(Modifier::Super);
        const SUPER_SHIFT: Modifiers = Modifiers::one(Modifier::Super)
            .with(Modifier::Shift)
            .unwrap();
        const CTRL: Modifiers = Modifiers::one(Modifier::Ctrl);
        const SHIFT: Modifiers = Modifiers::one(Modifier::Shift);

        let (modifiers, key) = match self {
            Self::FocusWindow(direction) => (SUPER, direction.arrow_key()),
            Self::MoveWindow(direction) => (SUPER_SHIFT, direction.arrow_key()),
            Self::CloseWindow => (SUPER, character_key!('Q')),
            Self::FillWorkspace => (SUPER, character_key!('F')),
            Self::ResizeWindow => (SUPER, character_key!('R')),
            Self::GoToWorkspace(number) => (SUPER, number.digit_key()),
            Self::MoveWindowToWorkspace(number) => (SUPER_SHIFT, number.digit_key()),
            Self::GoToPreviousWorkspace => (SUPER, Key::Named(NamedKey::Tab)),
            Self::OpenLauncher => (SUPER, Key::Named(NamedKey::Space)),
            Self::ShowShortcutSheet => (SUPER, character_key!('/')),
            Self::FocusMenuBar => (SUPER, character_key!('B')),
            Self::FocusNewestNotification => (SUPER, character_key!('N')),
            Self::SearchCommands => (CTRL, character_key!('/')),
            Self::OpenApplicationSettings => (CTRL, character_key!(',')),
            Self::QuitApplication => (CTRL, character_key!('Q')),
            Self::FocusNextControl => (Modifiers::NONE, Key::Named(NamedKey::Tab)),
            Self::FocusPreviousControl => (SHIFT, Key::Named(NamedKey::Tab)),
            Self::ActivateControl => (Modifiers::NONE, Key::Named(NamedKey::Space)),
            Self::ActivatePrimaryButton => (Modifiers::NONE, Key::Named(NamedKey::Enter)),
            Self::Cancel => (Modifiers::NONE, Key::Named(NamedKey::Esc)),
        };
        Shortcut { modifiers, key }
    }
}

/// Writes the text that identifies the action in the settings file, for example
/// `go-to-workspace-3`.
impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::FocusWindow(direction) => return write!(f, "focus-window-{}", direction.id()),
            Self::MoveWindow(direction) => return write!(f, "move-window-{}", direction.id()),
            Self::GoToWorkspace(number) => return write!(f, "go-to-workspace-{number}"),
            Self::MoveWindowToWorkspace(number) => {
                return write!(f, "move-window-to-workspace-{number}");
            }
            Self::CloseWindow => "close-window",
            Self::FillWorkspace => "fill-workspace",
            Self::ResizeWindow => "resize-window",
            Self::GoToPreviousWorkspace => "go-to-previous-workspace",
            Self::OpenLauncher => "open-launcher",
            Self::ShowShortcutSheet => "show-shortcut-sheet",
            Self::FocusMenuBar => "focus-menu-bar",
            Self::FocusNewestNotification => "focus-notification",
            Self::SearchCommands => "search-commands",
            Self::OpenApplicationSettings => "open-application-settings",
            Self::QuitApplication => "quit-application",
            Self::FocusNextControl => "focus-next-control",
            Self::FocusPreviousControl => "focus-previous-control",
            Self::ActivateControl => "activate-control",
            Self::ActivatePrimaryButton => "activate-primary-button",
            Self::Cancel => "cancel",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_design_table_when_compared_with_actions_then_groups_and_shortcuts_are_equal() {
        use ActionGroup::{Application, System, Windows, Workspaces};

        // The shortcuts are from `docs/design/behaviors/keyboard.md`. The groups are the
        // parts of `docs/design/mocks/shortcut-sheet.svg`, which does not show `Shift+Tab`.
        let expected = [
            (Windows, "focus-window-left", "Super+Left"),
            (Windows, "focus-window-right", "Super+Right"),
            (Windows, "focus-window-up", "Super+Up"),
            (Windows, "focus-window-down", "Super+Down"),
            (Windows, "move-window-left", "Super+Shift+Left"),
            (Windows, "move-window-right", "Super+Shift+Right"),
            (Windows, "move-window-up", "Super+Shift+Up"),
            (Windows, "move-window-down", "Super+Shift+Down"),
            (Windows, "close-window", "Super+Q"),
            (Windows, "fill-workspace", "Super+F"),
            (Windows, "resize-window", "Super+R"),
            (Workspaces, "go-to-workspace-1", "Super+1"),
            (Workspaces, "go-to-workspace-2", "Super+2"),
            (Workspaces, "go-to-workspace-3", "Super+3"),
            (Workspaces, "go-to-workspace-4", "Super+4"),
            (Workspaces, "go-to-workspace-5", "Super+5"),
            (Workspaces, "go-to-workspace-6", "Super+6"),
            (Workspaces, "go-to-workspace-7", "Super+7"),
            (Workspaces, "go-to-workspace-8", "Super+8"),
            (Workspaces, "go-to-workspace-9", "Super+9"),
            (Workspaces, "go-to-workspace-10", "Super+0"),
            (Workspaces, "move-window-to-workspace-1", "Super+Shift+1"),
            (Workspaces, "move-window-to-workspace-2", "Super+Shift+2"),
            (Workspaces, "move-window-to-workspace-3", "Super+Shift+3"),
            (Workspaces, "move-window-to-workspace-4", "Super+Shift+4"),
            (Workspaces, "move-window-to-workspace-5", "Super+Shift+5"),
            (Workspaces, "move-window-to-workspace-6", "Super+Shift+6"),
            (Workspaces, "move-window-to-workspace-7", "Super+Shift+7"),
            (Workspaces, "move-window-to-workspace-8", "Super+Shift+8"),
            (Workspaces, "move-window-to-workspace-9", "Super+Shift+9"),
            (Workspaces, "move-window-to-workspace-10", "Super+Shift+0"),
            (Workspaces, "go-to-previous-workspace", "Super+Tab"),
            (System, "open-launcher", "Super+Space"),
            (System, "show-shortcut-sheet", "Super+/"),
            (System, "focus-menu-bar", "Super+B"),
            (System, "focus-notification", "Super+N"),
            (Application, "search-commands", "Ctrl+/"),
            (Application, "open-application-settings", "Ctrl+,"),
            (Application, "quit-application", "Ctrl+Q"),
            (Application, "focus-next-control", "Tab"),
            (Application, "focus-previous-control", "Shift+Tab"),
            (Application, "activate-control", "Space"),
            (Application, "activate-primary-button", "Enter"),
            (Application, "cancel", "Esc"),
        ]
        .map(|(group, id, shortcut)| (group, id.to_owned(), shortcut.to_owned()));

        let actual: Vec<(ActionGroup, String, String)> = Action::all()
            .map(|action| {
                (
                    action.group(),
                    action.to_string(),
                    action.default_shortcut().to_string(),
                )
            })
            .collect();

        assert_eq!(actual, expected);
    }
}
