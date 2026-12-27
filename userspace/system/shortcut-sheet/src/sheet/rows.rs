use std::borrow::Cow;
use std::mem;

use egui_muffin::WindowCommand;
use muffin_settings::{Action, ActionGroup, Choice, Modifier, Modifiers, Shortcut, ShortcutTable};
use muffin_ui::app::ACTIONS_WITH_FRAME_COMMAND;
use muffin_ui::format::{self, KEY_SEPARATOR};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub probe_id: String,
    pub label: Cow<'static, str>,
    pub keys: Vec<Cow<'static, str>>,
    lowercase_search_texts: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    Windows,
    Workspaces,
    System,
    EachApplication,
    FocusedApplication,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Left,
    Right,
}

impl GroupKind {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Windows => "Windows",
            Self::Workspaces => "Workspaces",
            Self::System => "System",
            Self::EachApplication => "In each application",
            Self::FocusedApplication => "In the focused application",
        }
    }

    pub const fn column(self) -> Column {
        // The column does not depend on the other visible groups. Otherwise a group could move to
        // the other column while the user types.
        match self {
            Self::Windows | Self::System | Self::FocusedApplication => Column::Left,
            Self::Workspaces | Self::EachApplication => Column::Right,
        }
    }

    pub const fn probe_name(self) -> &'static str {
        match self {
            Self::Windows => "group-windows",
            Self::Workspaces => "group-workspaces",
            Self::System => "group-system",
            Self::EachApplication => "group-each-application",
            Self::FocusedApplication => "group-focused-application",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub kind: GroupKind,
    pub rows: Vec<Row>,
}

impl Group {
    pub fn with_rows_that_match(mut self, query: &Query) -> Self {
        self.rows.retain(|row| row.matches(query));
        self
    }
}

pub struct Query {
    lowercase_words: Vec<String>,
}

impl Query {
    pub fn new(text: &str) -> Self {
        let text = text.to_lowercase();
        Self {
            lowercase_words: text.split_whitespace().map(str::to_owned).collect(),
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.lowercase_words.is_empty()
    }

    fn has_each_word_in(&self, lowercase_text: &str) -> bool {
        self.lowercase_words
            .iter()
            .all(|word| lowercase_text.contains(word.as_str()))
    }
}

impl Row {
    fn of_action(shortcuts: &ShortcutTable, action: Action) -> Self {
        Self {
            probe_id: action.to_string(),
            label: action.label(),
            keys: format::key_names(shortcuts.get(action)),
            lowercase_search_texts: vec![action_search_text(shortcuts, action)],
        }
    }

    // The settings have no shortcut for the menu row, because `Alt` alone goes there.
    fn of_menu_row() -> Self {
        let label = "Go to the menu row";
        let key = Modifier::Alt.label();
        Self {
            probe_id: "menu-row".to_owned(),
            label: Cow::Borrowed(label),
            keys: vec![Cow::Borrowed(key)],
            lowercase_search_texts: vec![search_text(label, key)],
        }
    }

    fn matches(&self, query: &Query) -> bool {
        self.lowercase_search_texts
            .iter()
            .any(|text| query.has_each_word_in(text))
    }
}

pub fn action_groups(shortcuts: &ShortcutTable) -> [Group; 4] {
    [
        (GroupKind::Windows, ActionGroup::Windows),
        (GroupKind::Workspaces, ActionGroup::Workspaces),
        (GroupKind::System, ActionGroup::System),
        (GroupKind::EachApplication, ActionGroup::Application),
    ]
    .map(|(kind, group)| Group {
        kind,
        rows: action_rows(shortcuts, group),
    })
}

fn action_rows(shortcuts: &ShortcutTable, group: ActionGroup) -> Vec<Row> {
    let actions: Vec<Action> = Action::all()
        .filter(|action| action.group() == group)
        .collect();
    let mut rows = Vec::new();
    // `Action::all` gives the actions of one variant one after the other, for example
    // `GoToWorkspace` with each number.
    for variant_actions in actions.chunk_by(|a, b| mem::discriminant(a) == mem::discriminant(b)) {
        let shared_row = SharedRowText::for_variant_of(variant_actions[0])
            .and_then(|text| text.into_row(shortcuts, variant_actions));
        if let Some(row) = shared_row {
            rows.push(row);
        } else {
            let single_rows = variant_actions
                .iter()
                .map(|&action| Row::of_action(shortcuts, action));
            rows.extend(single_rows);
        }
        if variant_actions == [Action::QuitApplication] {
            rows.push(Row::of_menu_row());
        }
    }
    rows
}

struct SharedRowText {
    probe_id: &'static str,
    label: &'static str,
    key_name: &'static str,
}

impl SharedRowText {
    const fn for_variant_of(action: Action) -> Option<Self> {
        const ARROW_KEYS: &str = "Arrow";
        const DIGIT_KEYS: &str = "1 … 9, 0";
        let (probe_id, label, key_name) = match action {
            Action::FocusWindow(_) => ("focus-window", "Move the focus", ARROW_KEYS),
            Action::MoveWindow(_) => ("move-window", "Move the window", ARROW_KEYS),
            Action::GoToWorkspace(_) => ("go-to-workspace", "Go to a workspace", DIGIT_KEYS),
            Action::MoveWindowToWorkspace(_) => (
                "move-window-to-workspace",
                "Move the window to a workspace",
                DIGIT_KEYS,
            ),
            _ => return None,
        };
        Some(Self {
            probe_id,
            label,
            key_name,
        })
    }

    fn into_row(self, shortcuts: &ShortcutTable, actions: &[Action]) -> Option<Row> {
        let modifiers = modifiers_with_default_keys(shortcuts, actions)?;
        let keys = format::key_names_with(modifiers, Cow::Borrowed(self.key_name));
        let lowercase_search_texts = actions
            .iter()
            .map(|&action| action_search_text(shortcuts, action))
            .chain([search_text(self.label, &keys.join(KEY_SEPARATOR))])
            .collect();
        Some(Row {
            probe_id: self.probe_id.to_owned(),
            label: Cow::Borrowed(self.label),
            keys,
            lowercase_search_texts,
        })
    }
}

fn modifiers_with_default_keys(shortcuts: &ShortcutTable, actions: &[Action]) -> Option<Modifiers> {
    let modifiers = shortcuts.get(*actions.first()?).modifiers;
    let has_default_key = |&action: &Action| {
        let key = action.default_shortcut().key;
        shortcuts.get(action) == Shortcut { modifiers, key }
    };
    actions.iter().all(has_default_key).then_some(modifiers)
}

pub fn command_group(
    commands: &[WindowCommand],
    shortcuts: &ShortcutTable,
    query: &Query,
) -> Group {
    // When the search already finds the row of an action, a row for the command of `AppFrame`
    // would repeat it.
    let found_action_shortcuts: Vec<String> = ACTIONS_WITH_FRAME_COMMAND
        .into_iter()
        .filter(|&action| Row::of_action(shortcuts, action).matches(query))
        .map(|action| format::shortcut(shortcuts.get(action)))
        .collect();
    let rows = commands.iter().filter_map(|command| {
        let shortcut = command.shortcut.as_deref()?;
        let names = [&command.label].into_iter().chain(&command.other_names);
        let row = Row {
            probe_id: format!("command-{}", command.id),
            label: Cow::Owned(command.label.clone()),
            keys: shortcut
                .split(KEY_SEPARATOR)
                .map(|key| Cow::Owned(key.to_owned()))
                .collect(),
            lowercase_search_texts: names.map(|name| search_text(name, shortcut)).collect(),
        };
        let is_repeated = found_action_shortcuts
            .iter()
            .any(|action_shortcut| action_shortcut == shortcut);
        (row.matches(query) && !is_repeated).then_some(row)
    });
    Group {
        kind: GroupKind::FocusedApplication,
        rows: rows.collect(),
    }
}

fn action_search_text(shortcuts: &ShortcutTable, action: Action) -> String {
    search_text(&action.label(), &format::shortcut(shortcuts.get(action)))
}

fn search_text(name: &str, shortcut: &str) -> String {
    format!("{name} {shortcut}").to_lowercase()
}
