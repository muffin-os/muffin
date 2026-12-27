use muffin_settings::{
    Action, Key, KeyCharacter, Modifier, Modifiers, NamedKey, Settings, Shortcut,
};
use muffin_ui::controls::menu::{Command, CommandId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    Stop,
    ClearOutput,
    Cut,
    Copy,
    Paste,
    SelectAll,
    SelectWord,
    SelectLine,
    GoToStart,
    GoToEnd,
}

impl MenuCommand {
    pub const SESSION: [Self; 2] = [Self::Stop, Self::ClearOutput];
    pub const SELECTION: [Self; 6] = [
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::SelectAll,
        Self::SelectWord,
        Self::SelectLine,
    ];
    /// `SelectWord` and `SelectLine` act at the moving end of the selection. This menu opens
    /// at the mouse pointer, where the user can expect them to act, so it does not have them.
    pub const CONTEXT_MENU: [Self; 4] = [Self::Cut, Self::Copy, Self::Paste, Self::SelectAll];
    pub const WINDOW: [Self; 2] = [Self::GoToStart, Self::GoToEnd];

    pub fn all() -> impl Iterator<Item = Self> {
        Self::SESSION
            .into_iter()
            .chain(Self::SELECTION)
            .chain(Self::WINDOW)
    }

    const fn id(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::ClearOutput => "clear-output",
            Self::Cut => "cut",
            Self::Copy => "copy",
            Self::Paste => "paste",
            Self::SelectAll => "select-all",
            Self::SelectWord => "select-word",
            Self::SelectLine => "select-line",
            Self::GoToStart => "go-to-start",
            Self::GoToEnd => "go-to-end",
        }
    }

    pub fn from_id(id: &CommandId) -> Option<Self> {
        Self::all().find(|command| command.id() == id.as_str())
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Stop => "Stop the command",
            Self::ClearOutput => "Clear the output",
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::SelectAll => "Select all",
            Self::SelectWord => "Select the word",
            Self::SelectLine => "Select the line",
            Self::GoToStart => "Go to the start",
            Self::GoToEnd => "Go to the end",
        }
    }

    pub fn shortcut(self, settings: &Settings) -> Option<Shortcut> {
        match self {
            Self::Stop => Some(settings.shortcuts.get(Action::Cancel)),
            Self::ClearOutput | Self::SelectWord | Self::SelectLine => None,
            Self::Cut => Some(const { ctrl_letter('X') }),
            Self::Copy => Some(const { ctrl_letter('C') }),
            Self::Paste => Some(const { ctrl_letter('V') }),
            Self::SelectAll => Some(const { ctrl_letter('A') }),
            Self::GoToStart => Some(ctrl(Key::Named(NamedKey::Home))),
            Self::GoToEnd => Some(ctrl(Key::Named(NamedKey::End))),
        }
    }

    pub fn item(self, settings: &Settings, disabled_reason: Option<&str>) -> Command {
        let mut item = Command::new(self.id(), self.label());
        item.shortcut = self.shortcut(settings);
        item.disabled_reason = disabled_reason.map(ToOwned::to_owned);
        item
    }
}

const fn ctrl(key: Key) -> Shortcut {
    Shortcut {
        modifiers: Modifiers::one(Modifier::Ctrl),
        key,
    }
}

const fn ctrl_letter(letter: char) -> Shortcut {
    let character = KeyCharacter::new(letter).expect("each letter has a key");
    ctrl(Key::Character(character))
}
