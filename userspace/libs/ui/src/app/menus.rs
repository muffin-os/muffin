use std::borrow::Cow;

use egui_muffin::WindowCommand;
use muffin_settings::{Action, ShortcutTable};

use crate::controls::menu::{Command, Entry, Menu, SubmenuEntry};
use crate::format;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FrameCommand {
    OpenSettings,
    ShowKeyboardShortcuts,
    OpenAbout,
    Quit,
    ToggleSidebar,
}

impl FrameCommand {
    const ALL: [Self; 5] = [
        Self::OpenSettings,
        Self::ShowKeyboardShortcuts,
        Self::OpenAbout,
        Self::Quit,
        Self::ToggleSidebar,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::OpenSettings => "settings",
            Self::ShowKeyboardShortcuts => "keyboard-shortcuts",
            Self::OpenAbout => "about",
            Self::Quit => "quit",
            Self::ToggleSidebar => "sidebar",
        }
    }

    pub fn from_id(id: &CommandId) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|command| command.id() == id.as_str())
    }
}

pub(super) const SIDEBAR_LABEL: &str = "Sidebar";

/// The actions for which the frame adds a command with the same shortcut to the menus of
/// each application.
pub const ACTIONS_WITH_FRAME_COMMAND: [Action; 3] = [
    Action::OpenApplicationSettings,
    Action::ShowShortcutSheet,
    Action::QuitApplication,
];

/// The menus of an application in the order of the design: the application, the document,
/// `Selection`, `Window`, and the other objects.
///
/// The application gives only its own commands. The frame adds the first menu with
/// `Settings`, `Keyboard shortcuts`, `About`, and `Quit`. It adds `Sidebar` to the menu
/// `Window` if the window has a sidebar. An application must not use the ids `settings`,
/// `keyboard-shortcuts`, `about`, `quit`, and `sidebar` for its own commands.
///
/// ```ignore
/// Menus::new("Notes")
///     .document(Menu::new("Note", [Command::new("new", "New").into()]))
///     .selection([Command::new("copy", "Copy").into()])
///     .window(
///         [Command::new("zoom-in", "Zoom in").into(), Entry::Separator],
///         [sort_by.into()],
///     )
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menus {
    application: String,
    document: Option<Menu>,
    selection: Vec<Entry>,
    above_sidebar: Vec<Entry>,
    below_sidebar: Vec<Entry>,
    others: Vec<Menu>,
}

impl Menus {
    /// `application` is the name of the application and the title of its menu.
    pub fn new(application: impl Into<String>) -> Self {
        Self {
            application: application.into(),
            document: None,
            selection: Vec::new(),
            above_sidebar: Vec::new(),
            below_sidebar: Vec::new(),
            others: Vec::new(),
        }
    }

    /// Adds the menu of the open document or place. Its title is the noun for it, for
    /// example `Note`.
    #[must_use]
    pub fn document(mut self, menu: Menu) -> Self {
        self.document = Some(menu);
        self
    }

    /// Adds the menu `Selection`. The window does not have this menu without entries.
    #[must_use]
    pub fn selection(mut self, entries: impl IntoIterator<Item = Entry>) -> Self {
        self.selection = entries.into_iter().collect();
        self
    }

    /// Adds entries above and below the item `Sidebar` of the menu `Window`. The window
    /// does not have this menu without entries and without a sidebar.
    #[must_use]
    pub fn window(
        mut self,
        above_sidebar: impl IntoIterator<Item = Entry>,
        below_sidebar: impl IntoIterator<Item = Entry>,
    ) -> Self {
        self.above_sidebar = above_sidebar.into_iter().collect();
        self.below_sidebar = below_sidebar.into_iter().collect();
        self
    }

    /// Adds the menu of a different object, for example `Table`, after `Window`.
    #[must_use]
    pub fn other(mut self, menu: Menu) -> Self {
        self.others.push(menu);
        self
    }

    pub(super) fn application(&self) -> &str {
        &self.application
    }

    pub(super) fn with_frame_commands(self, commands: &FrameCommandStates) -> Vec<Menu> {
        let application = commands.application_menu(self.application);
        let selection =
            (!self.selection.is_empty()).then(|| Menu::new("Selection", self.selection));
        let sidebar = commands
            .sidebar
            .as_ref()
            .map(|sidebar| sidebar.command().into());
        let window: Vec<Entry> = self
            .above_sidebar
            .into_iter()
            .chain(sidebar)
            .chain(self.below_sidebar)
            .collect();
        let window = (!window.is_empty()).then(|| Menu::new("Window", window));
        [Some(application), self.document, selection, window]
            .into_iter()
            .flatten()
            .chain(self.others)
            .collect()
    }
}

pub(super) struct FrameCommandStates<'a> {
    pub shortcuts: &'a ShortcutTable,
    pub settings_disabled_reason: Option<&'a str>,
    pub sidebar: Option<SidebarCommandState>,
}

pub(super) struct SidebarCommandState {
    pub is_on: bool,
    pub disabled_reason: Option<&'static str>,
}

impl FrameCommandStates<'_> {
    fn application_menu(&self, application: String) -> Menu {
        let shortcut = |action| self.shortcuts.get(action);
        let mut settings = Command::new(FrameCommand::OpenSettings.id(), "Settings")
            .view()
            .shortcut(shortcut(Action::OpenApplicationSettings))
            .other_names(["Preferences", "Options"]);
        settings.disabled_reason = self.settings_disabled_reason.map(ToOwned::to_owned);
        let keyboard_shortcuts = Command::new(
            FrameCommand::ShowKeyboardShortcuts.id(),
            "Keyboard shortcuts",
        )
        .view()
        .shortcut(shortcut(Action::ShowShortcutSheet))
        .other_names(["Help"]);
        let about = Command::new(FrameCommand::OpenAbout.id(), format!("About {application}"))
            .view()
            .other_names(["Licenses"]);
        let quit = Command::new(FrameCommand::Quit.id(), "Quit")
            .shortcut(shortcut(Action::QuitApplication))
            .other_names(["Exit"]);
        Menu::new(
            application,
            [
                settings.into(),
                keyboard_shortcuts.into(),
                about.into(),
                Entry::Separator,
                quit.into(),
            ],
        )
    }
}

impl SidebarCommandState {
    fn command(&self) -> Command {
        let mut command =
            Command::new(FrameCommand::ToggleSidebar.id(), SIDEBAR_LABEL).switch(self.is_on);
        command.disabled_reason = self.disabled_reason.map(ToOwned::to_owned);
        command
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ListedCommand<'a> {
    pub command: &'a Command,
    // The label of a command in a submenu is not clear alone, so it starts with the label of
    // the submenu, for example `Sort by › Name`.
    pub label: Cow<'a, str>,
    pub disabled_reason: Option<&'a str>,
}

impl<'a> ListedCommand<'a> {
    fn new(
        command: &'a Command,
        label: Cow<'a, str>,
        disabled_reason_of_container: Option<&'a str>,
    ) -> Self {
        Self {
            command,
            label,
            disabled_reason: disabled_reason_of_container.or(command.disabled_reason.as_deref()),
        }
    }

    pub const fn id(&self) -> &CommandId {
        &self.command.id
    }

    pub fn shortcut(&self) -> Option<String> {
        self.command.shortcut.map(format::shortcut)
    }

    pub fn item(&self) -> Item<'_> {
        Item {
            label: &self.label,
            disabled_reason: self.disabled_reason,
            ..self.command.item()
        }
    }

    fn to_window_command(&self) -> WindowCommand {
        WindowCommand {
            id: self.id().as_str().to_owned(),
            label: self.label.clone().into_owned(),
            other_names: self.command.other_names.clone(),
            shortcut: self.shortcut(),
            disabled_reason: self.disabled_reason.map(ToOwned::to_owned),
        }
    }
}

pub(super) fn listed_commands(menus: &[Menu]) -> Vec<ListedCommand<'_>> {
    let mut commands = Vec::new();
    for menu in menus {
        let menu_reason = menu.disabled_reason.as_deref();
        for entry in &menu.entries {
            match entry {
                Entry::Command(command) => {
                    let label = Cow::Borrowed(command.label.as_str());
                    commands.push(ListedCommand::new(command, label, menu_reason));
                }
                Entry::Submenu(submenu) => {
                    let submenu_reason = menu_reason.or(submenu.disabled_reason.as_deref());
                    commands.extend(submenu.entries.iter().filter_map(|entry| match entry {
                        SubmenuEntry::Command(command) => {
                            let label = format!("{} › {}", submenu.label, command.label);
                            Some(ListedCommand::new(command, label.into(), submenu_reason))
                        }
                        SubmenuEntry::Separator => None,
                    }));
                }
                Entry::Separator => {}
            }
        }
    }
    commands
}

/// Tells if the menus have the command `id` and the user can start it now.
pub(super) fn can_run_command(menus: &[Menu], id: &str) -> bool {
    commands(menus)
        .iter()
        .any(|listed| listed.command.id.as_str() == id && listed.disabled_reason.is_none())
}

pub(super) fn window_commands(menus: &[Menu]) -> Vec<WindowCommand> {
    listed_commands(menus)
        .iter()
        .map(ListedCommand::to_window_command)
        .collect()
}

#[cfg(test)]
mod tests {
    use muffin_settings::Shortcut;

    use super::*;

    #[test]
    fn given_commands_of_the_frame_when_they_have_a_shortcut_then_action_is_in_the_list() {
        let shortcuts = ShortcutTable::default();
        let standard = FrameCommandStates {
            shortcuts: &shortcuts,
            settings_disabled_reason: None,
            sidebar: Some(SidebarCommandState {
                is_on: true,
                disabled_reason: None,
            }),
        };

        let menus = Menus::new("Notes").with_frame_commands(&standard);

        let command_shortcuts: Vec<Shortcut> = listed_commands(&menus)
            .iter()
            .filter_map(|listed| listed.command.shortcut)
            .collect();
        let action_shortcuts = ACTIONS_WITH_FRAME_COMMAND.map(|action| shortcuts.get(action));
        assert_eq!(command_shortcuts, action_shortcuts);
    }
}
