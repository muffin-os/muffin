use std::mem;
use std::ops::Range;

use egui_muffin::{ShellWindow, Snapshot, WindowCommand, WindowId};
use muffin_settings::SettingKey;
use muffin_ui::audit::{Availability, ControlName, ControlRecord};
use muffin_ui::icons::Icon;

use crate::applications::{Application, SETTINGS_APP_ID};
use crate::calculation::{CalculationError, Number, calculate};
use crate::recent::{RecentItem, RecentItems};

// The accent has no entry in the settings, because it is a part of a theme.
const OTHER_NAMES_OF_THEME_SETTING: &[&str] = &["Accent", "Color", "Dark", "Light"];

const IMAGE_EXTENSIONS: &[&str] = &["bmp", "gif", "jpeg", "jpg", "png", "svg", "webp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query<'a> {
    RecentItems,
    Everything(&'a str),
    Commands(&'a str),
    Files(&'a str),
    Calculation(&'a str),
}

impl<'a> Query<'a> {
    pub const COMMANDS_PREFIX: &'static str = ">";
    pub const FILES_PREFIX: &'static str = "/";
    pub const CALCULATION_PREFIX: &'static str = "=";

    pub fn new(input: &'a str) -> Self {
        let input = input.trim();
        let text_after = |prefix: &str| input.strip_prefix(prefix).map(str::trim_start);
        if input.is_empty() {
            Self::RecentItems
        } else if let Some(text) = text_after(Self::COMMANDS_PREFIX) {
            Self::Commands(text)
        } else if let Some(text) = text_after(Self::FILES_PREFIX) {
            Self::Files(text)
        } else if let Some(text) = text_after(Self::CALCULATION_PREFIX) {
            Self::Calculation(text)
        } else {
            Self::Everything(input)
        }
    }

    pub const fn text_without_prefix(self) -> &'a str {
        match self {
            Self::RecentItems => "",
            Self::Everything(text)
            | Self::Commands(text)
            | Self::Files(text)
            | Self::Calculation(text) => text,
        }
    }

    pub const fn is_for_recent_items(self) -> bool {
        matches!(self, Self::RecentItems)
    }

    pub const fn includes_files(self) -> bool {
        matches!(self, Self::Everything(_) | Self::Files(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    Application {
        app_id: String,
    },
    Window(WindowId),
    Command {
        window: WindowId,
        command_id: String,
    },
    Setting(SettingKey),
    File {
        path: String,
    },
    Calculation(Result<Number, CalculationError>),
}

impl Target {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Application { .. } => "Application",
            Self::Window(_) => "Window",
            Self::Command { .. } => "Command",
            Self::Setting(_) => "Setting",
            Self::File { .. } => "File",
            Self::Calculation(_) => "Calculation",
        }
    }

    pub const fn has_actions(&self) -> bool {
        !matches!(self, Self::File { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub target: Target,
    pub icon: Icon,
    name: String,
    // The range is empty when the text of the user matches only a different name, for example a
    // keyword of an application.
    matched_name_bytes: Range<usize>,
    pub shortcut: Option<String>,
    disabled_reason_from_sources: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameParts<'a> {
    pub before_match: &'a str,
    pub matched: &'a str,
    pub after_match: &'a str,
}

impl SearchResult {
    fn new(target: Target, icon: Icon, name: String, matched_name_bytes: Range<usize>) -> Self {
        Self {
            target,
            icon,
            name,
            matched_name_bytes,
            shortcut: None,
            disabled_reason_from_sources: None,
        }
    }

    fn of_application(application: &Application, matched_name_bytes: Range<usize>) -> Self {
        let target = Target::Application {
            app_id: application.app_id.clone(),
        };
        let name = application.name.clone();
        Self {
            disabled_reason_from_sources: (!application.is_installed)
                .then(|| "This application is not on the disk.".to_owned()),
            ..Self::new(target, application.icon, name, matched_name_bytes)
        }
    }

    fn of_command(
        window: &ShellWindow,
        command: &WindowCommand,
        matched_name_bytes: Range<usize>,
    ) -> Self {
        Self {
            target: Target::Command {
                window: window.id,
                command_id: command.id.clone(),
            },
            icon: Icon::of_window(&window.icon),
            name: command.label.clone(),
            matched_name_bytes,
            shortcut: command.shortcut.clone(),
            disabled_reason_from_sources: command.disabled_reason.clone(),
        }
    }

    fn of_calculation(expression: &str) -> Self {
        let result = calculate(expression).map(|calculation| calculation.value);
        let name = match result {
            Ok(number) => number.to_string(),
            // A row without a name looks like an error of the launcher.
            Err(_) if expression.is_empty() => Query::CALCULATION_PREFIX.to_owned(),
            Err(_) => expression.to_owned(),
        };
        Self::new(Target::Calculation(result), Icon::Calculator, name, 0..0)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn disabled_reason(&self) -> Option<&str> {
        match self.target {
            Target::Calculation(Err(error)) => Some(error.reason()),
            _ => self.disabled_reason_from_sources.as_deref(),
        }
    }

    pub fn kind_or_disabled_reason(&self) -> &str {
        self.disabled_reason().unwrap_or(self.target.kind())
    }

    pub fn probe_name(&self) -> String {
        let words: Vec<_> = self.name.split_whitespace().collect();
        format!("{}:{}", self.target.kind(), words.join("_"))
    }

    pub fn name_parts(&self) -> NameParts<'_> {
        self.name_parts_in(0..self.name.len())
    }

    /// Returns the first and the last characters of the name, which are not more than
    /// `max_char_count` characters together. If the name is longer than an odd `max_char_count`,
    /// the end has one character more than the start.
    pub fn name_ends(&self, max_char_count: usize) -> [NameParts<'_>; 2] {
        let len_bytes = self.name.len();
        let char_begins = || self.name.char_indices().map(|(begin, _)| begin);
        let first_char_count = max_char_count / 2;
        let last_char_count = max_char_count - first_char_count;
        let head_end = char_begins().nth(first_char_count).unwrap_or(len_bytes);
        let tail_begin = last_char_count.checked_sub(1).map_or(len_bytes, |index| {
            char_begins().nth_back(index).unwrap_or(0)
        });
        [
            self.name_parts_in(0..head_end),
            self.name_parts_in(tail_begin.max(head_end)..len_bytes),
        ]
    }

    fn name_parts_in(&self, bytes: Range<usize>) -> NameParts<'_> {
        let match_begin = self.matched_name_bytes.start.clamp(bytes.start, bytes.end);
        let match_end = self.matched_name_bytes.end.clamp(bytes.start, bytes.end);
        NameParts {
            before_match: &self.name[bytes.start..match_begin],
            matched: &self.name[match_begin..match_end],
            after_match: &self.name[match_end..bytes.end],
        }
    }
}

impl From<&SearchResult> for ControlRecord {
    fn from(result: &SearchResult) -> Self {
        Self {
            name: ControlName::VisibleLabel(result.name.clone()),
            availability: match result.disabled_reason() {
                Some(reason) => Availability::Disabled {
                    reason: Some(reason.to_owned()),
                },
                None => Availability::Enabled,
            },
            shortcut: result.shortcut.clone(),
            tooltip: None,
        }
    }
}

#[derive(Debug)]
pub struct Sources {
    pub applications: Vec<Application>,
    pub snapshot: Snapshot,
    pub recent_items: RecentItems,
}

impl Sources {
    /// The results have the order of their kinds in the design. In each kind, a name that starts
    /// with the text of the user comes first. Recent items have a different order: the newest one
    /// comes first.
    pub fn search(&self, query: Query, file_paths: &[String]) -> Vec<SearchResult> {
        let needle = Needle::new(query.text_without_prefix());
        match query {
            Query::RecentItems => {
                let items = self.recent_items.newest_first();
                items.filter_map(|item| self.recent_result(item)).collect()
            }
            Query::Commands(_) => self.matching_commands(&needle),
            Query::Files(_) => matching_files(file_paths, &needle),
            Query::Calculation(expression) => vec![SearchResult::of_calculation(expression)],
            Query::Everything(text) => [
                self.matching_applications(&needle),
                self.matching_windows(&needle),
                self.matching_commands(&needle),
                self.matching_settings(&needle),
                matching_files(file_paths, &needle),
                matching_calculation(text).into_iter().collect(),
            ]
            .concat(),
        }
    }

    pub fn application(&self, app_id: &str) -> Option<&Application> {
        self.applications
            .iter()
            .find(|application| application.app_id == app_id)
    }

    pub fn all_windows(&self) -> impl Iterator<Item = &ShellWindow> {
        let workspaces = self.snapshot.workspaces.iter();
        workspaces.flat_map(|workspace| &workspace.windows)
    }

    fn window(&self, id: WindowId) -> Option<&ShellWindow> {
        self.all_windows().find(|window| window.id == id)
    }

    pub fn window_name<'a>(&'a self, window: &'a ShellWindow) -> &'a str {
        let title = window.title.trim();
        if title.is_empty() {
            self.application_name(window)
        } else {
            title
        }
    }

    fn application_name<'a>(&'a self, window: &'a ShellWindow) -> &'a str {
        self.application(&window.app_id)
            .map_or(&window.app_id, |application| &application.name)
    }

    pub fn recent_item(&self, target: &Target) -> Option<RecentItem> {
        match target {
            Target::Application { app_id } => Some(RecentItem::Application {
                app_id: app_id.clone(),
            }),
            Target::Window(id) => Some(RecentItem::Window(*id)),
            Target::Command { window, command_id } => {
                self.window(*window).map(|window| RecentItem::Command {
                    app_id: window.app_id.clone(),
                    command_id: command_id.clone(),
                })
            }
            Target::Setting(key) => Some(RecentItem::Setting(*key)),
            Target::File { .. } | Target::Calculation(_) => None,
        }
    }

    fn recent_result(&self, item: &RecentItem) -> Option<SearchResult> {
        match item {
            RecentItem::Application { app_id } => self
                .application(app_id)
                .map(|application| SearchResult::of_application(application, 0..0)),
            RecentItem::Window(id) => self
                .window(*id)
                .map(|window| self.window_result(window, 0..0)),
            RecentItem::Command { app_id, command_id } => {
                let focused = self.snapshot.focused_window.as_ref()?;
                let window = self.snapshot.focused_shell_window()?;
                if window.app_id != *app_id {
                    return None;
                }
                let mut commands = focused.commands.iter();
                let command = commands.find(|command| command.id == *command_id)?;
                Some(SearchResult::of_command(window, command, 0..0))
            }
            RecentItem::Setting(key) => Some(self.setting_result(*key, 0..0)),
        }
    }

    fn matching_applications(&self, needle: &Needle) -> Vec<SearchResult> {
        best_matches_first(self.applications.iter().filter_map(|application| {
            let keywords = application.keywords.iter().map(String::as_str);
            let found = needle.find(&application.name, keywords)?;
            let result = SearchResult::of_application(application, found.name_bytes());
            Some((found, result))
        }))
    }

    fn matching_windows(&self, needle: &Needle) -> Vec<SearchResult> {
        best_matches_first(self.all_windows().filter_map(|window| {
            let other_names = [self.application_name(window)];
            let found = needle.find(self.window_name(window), other_names)?;
            let result = self.window_result(window, found.name_bytes());
            Some((found, result))
        }))
    }

    fn matching_commands(&self, needle: &Needle) -> Vec<SearchResult> {
        let (Some(focused), Some(window)) = (
            &self.snapshot.focused_window,
            self.snapshot.focused_shell_window(),
        ) else {
            return Vec::new();
        };
        best_matches_first(focused.commands.iter().filter_map(|command| {
            let other_names = command.other_names.iter().map(String::as_str);
            let found = needle.find(&command.label, other_names)?;
            let result = SearchResult::of_command(window, command, found.name_bytes());
            Some((found, result))
        }))
    }

    fn matching_settings(&self, needle: &Needle) -> Vec<SearchResult> {
        best_matches_first(SettingKey::all().filter_map(|key| {
            let other_names = match key {
                SettingKey::Theme => OTHER_NAMES_OF_THEME_SETTING,
                _ => &[],
            };
            let found = needle.find(&key.name(), other_names.iter().copied())?;
            let result = self.setting_result(key, found.name_bytes());
            Some((found, result))
        }))
    }

    fn window_result(
        &self,
        window: &ShellWindow,
        matched_name_bytes: Range<usize>,
    ) -> SearchResult {
        SearchResult::new(
            Target::Window(window.id),
            Icon::of_window(&window.icon),
            self.window_name(window).to_owned(),
            matched_name_bytes,
        )
    }

    fn setting_result(&self, key: SettingKey, matched_name_bytes: Range<usize>) -> SearchResult {
        let has_settings_application = self
            .application(SETTINGS_APP_ID)
            .is_some_and(|settings| settings.is_installed);
        let name = key.name().into_owned();
        SearchResult {
            disabled_reason_from_sources: (!has_settings_application)
                .then(|| "The disk has no settings application.".to_owned()),
            ..SearchResult::new(
                Target::Setting(key),
                Icon::Settings,
                name,
                matched_name_bytes,
            )
        }
    }
}

fn matching_files(paths: &[String], needle: &Needle) -> Vec<SearchResult> {
    best_matches_first(paths.iter().filter_map(|path| {
        let name_begin = path.rfind('/').map_or(0, |slash| slash + 1);
        let found = needle.find(&path[name_begin..], [])?;
        let Range { start, end } = found.name_bytes();
        let result = SearchResult::new(
            Target::File { path: path.clone() },
            file_icon(path),
            path.clone(),
            name_begin + start..name_begin + end,
        );
        Some((found, result))
    }))
}

// Most names, for example `notes`, are wrong calculations too, so we show a calculation only when
// the text of the user is clearly meant as one.
fn matching_calculation(text: &str) -> Option<SearchResult> {
    let is_meant_as_calculation = match calculate(text) {
        Ok(calculation) => calculation.has_binary_operator,
        Err(CalculationError::DivisionByZero | CalculationError::TooManyDigits) => true,
        Err(CalculationError::Incomplete | CalculationError::NotACalculation) => false,
    };
    is_meant_as_calculation.then(|| SearchResult::of_calculation(text))
}

fn file_icon(path: &str) -> Icon {
    let extension = path.rsplit_once('.').map(|(_, extension)| extension);
    let is_image = extension.is_some_and(|extension| {
        let mut images = IMAGE_EXTENSIONS.iter();
        images.any(|image| image.eq_ignore_ascii_case(extension))
    });
    if is_image {
        Icon::Image
    } else {
        Icon::Document
    }
}

#[derive(Debug)]
enum Match {
    StartOfName { name_bytes: Range<usize> },
    StartOfWord { name_bytes: Range<usize> },
    InsideWord { name_bytes: Range<usize> },
    OtherName,
}

impl Match {
    const fn rank(&self) -> u8 {
        match self {
            Self::StartOfName { .. } => 0,
            Self::StartOfWord { .. } => 1,
            Self::InsideWord { .. } => 2,
            Self::OtherName => 3,
        }
    }

    fn name_bytes(&self) -> Range<usize> {
        match self {
            Self::StartOfName { name_bytes }
            | Self::StartOfWord { name_bytes }
            | Self::InsideWord { name_bytes } => name_bytes.clone(),
            Self::OtherName => 0..0,
        }
    }
}

fn best_matches_first(results: impl Iterator<Item = (Match, SearchResult)>) -> Vec<SearchResult> {
    let mut results: Vec<_> = results.collect();
    results.sort_by_key(|(found, _)| found.rank());
    results.into_iter().map(|(_, result)| result).collect()
}

struct Needle {
    lowercase_chars: Vec<char>,
}

impl Needle {
    fn new(text: &str) -> Self {
        Self {
            lowercase_chars: text.chars().flat_map(char::to_lowercase).collect(),
        }
    }

    fn find<'a>(
        &self,
        name: &str,
        other_names: impl IntoIterator<Item = &'a str>,
    ) -> Option<Match> {
        self.best_match_in(name).or_else(|| {
            other_names
                .into_iter()
                .any(|other| self.best_match_in(other).is_some())
                .then_some(Match::OtherName)
        })
    }

    fn best_match_in(&self, name: &str) -> Option<Match> {
        let mut is_after_alphanumeric = false;
        let matches = name.char_indices().filter_map(|(begin, first)| {
            let is_inside_word = mem::replace(&mut is_after_alphanumeric, first.is_alphanumeric());
            let len_bytes = self.matched_prefix_len_bytes(&name[begin..])?;
            let name_bytes = begin..begin + len_bytes;
            Some(match (begin, is_inside_word) {
                (0, _) => Match::StartOfName { name_bytes },
                (_, false) => Match::StartOfWord { name_bytes },
                (_, true) => Match::InsideWord { name_bytes },
            })
        });
        matches.min_by_key(Match::rank)
    }

    fn matched_prefix_len_bytes(&self, text: &str) -> Option<usize> {
        let mut rest = self.lowercase_chars.as_slice();
        for (begin, next) in text.char_indices() {
            if rest.is_empty() {
                return Some(begin);
            }
            for lowercase_char in next.to_lowercase() {
                // The lowercase form of `İ` has two characters, `i` and a combining dot. A search
                // for `i` must find the full letter.
                let Some((first, others)) = rest.split_first() else {
                    break;
                };
                if lowercase_char != *first {
                    return None;
                }
                rest = others;
            }
        }
        rest.is_empty().then_some(text.len())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use egui_muffin::{FocusedWindow, Workspace};
    use muffin_settings::WorkspaceNumber;

    use super::*;

    pub(crate) fn application(app_id: &str, name: &str) -> Application {
        Application {
            app_id: app_id.to_owned(),
            name: name.to_owned(),
            program: format!("/bin/{app_id}"),
            icon: Icon::Note,
            keywords: Vec::new(),
            is_installed: true,
        }
    }

    pub(crate) fn window(id: u64, app_id: &str, title: &str) -> ShellWindow {
        ShellWindow {
            id: WindowId(id),
            title: title.to_owned(),
            app_id: app_id.to_owned(),
            icon: "terminal".to_owned(),
        }
    }

    pub(crate) fn command(label: &str) -> WindowCommand {
        WindowCommand {
            id: label.to_lowercase().replace(' ', "-"),
            label: label.to_owned(),
            other_names: Vec::new(),
            shortcut: None,
            disabled_reason: None,
        }
    }

    pub(crate) fn snapshot_with_first_window_focused(
        windows: Vec<ShellWindow>,
        commands: Vec<WindowCommand>,
    ) -> Snapshot {
        let number = WorkspaceNumber::new(1).unwrap();
        Snapshot {
            focused_window: windows.first().map(|window| FocusedWindow {
                id: window.id,
                commands,
                fills_workspace: false,
            }),
            workspaces: vec![Workspace {
                number,
                windows,
                needs_attention: false,
            }],
            active_workspace: number,
        }
    }

    pub(crate) fn empty_snapshot() -> Snapshot {
        snapshot_with_first_window_focused(Vec::new(), Vec::new())
    }

    fn empty_sources() -> Sources {
        Sources {
            applications: Vec::new(),
            snapshot: empty_snapshot(),
            recent_items: RecentItems::default(),
        }
    }

    fn rows_with_match_in_brackets(results: &[SearchResult]) -> Vec<String> {
        let row = |result: &SearchResult| {
            let NameParts {
                before_match,
                matched,
                after_match,
            } = result.name_parts();
            let end_text = result.kind_or_disabled_reason();
            format!("{before_match}[{matched}]{after_match}: {end_text}")
        };
        results.iter().map(row).collect()
    }

    fn rows(sources: &Sources, input: &str) -> Vec<String> {
        rows_with_files(sources, &[], input)
    }

    fn rows_with_files(sources: &Sources, file_paths: &[&str], input: &str) -> Vec<String> {
        rows_with_match_in_brackets(&sources.search(Query::new(input), &owned(file_paths)))
    }

    fn owned(paths: &[&str]) -> Vec<String> {
        paths.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn given_text_when_searched_then_kinds_in_the_order_of_the_design() {
        let sources = Sources {
            applications: vec![
                application("music", "Music"),
                application(SETTINGS_APP_ID, "Settings"),
            ],
            snapshot: snapshot_with_first_window_focused(
                vec![window(1, "music", "Multiple songs")],
                vec![command("Mute the sound")],
            ),
            recent_items: RecentItems::default(),
        };

        assert_eq!(
            rows_with_files(&sources, &["/home/Muffin.txt"], "mu"),
            [
                "[Mu]sic: Application",
                "[Mu]ltiple songs: Window",
                "[Mu]te the sound: Command",
                "/home/[Mu]ffin.txt: File",
            ]
        );
        assert_eq!(rows(&sources, "row"), ["Menu [row] of a window: Setting"]);
        assert_eq!(rows(&sources, "4/2"), ["[]2: Calculation"]);
        assert_eq!(rows(&sources, "42"), Vec::<String>::new());
    }

    #[test]
    fn given_prefix_when_searched_then_only_that_kind() {
        let sources = Sources {
            applications: vec![application("save", "Save")],
            snapshot: snapshot_with_first_window_focused(
                vec![window(1, "save", "Save")],
                vec![command("Save"), command("Close")],
            ),
            recent_items: RecentItems::default(),
        };
        let files = ["/save/a.txt", "/etc/save.txt"];
        let rows = |input| rows_with_files(&sources, &files, input);

        for input in [">sa", " > SA "] {
            assert_eq!(rows(input), ["[Sa]ve: Command"], "{input:?}");
        }
        assert_eq!(rows(">"), ["[]Save: Command", "[]Close: Command"]);
        assert_eq!(rows("=5"), ["[]5: Calculation"]);
        assert_eq!(rows("=5+"), ["[]5+: The calculation is not complete."]);
        assert_eq!(rows("="), ["[]=: The calculation is not complete."]);
    }

    #[test]
    fn given_file_when_searched_then_found_by_its_name_and_not_by_its_directory() {
        assert_eq!(
            rows_with_files(&empty_sources(), &["/save/a.txt", "/etc/save.txt"], "/save"),
            ["/etc/[save].txt: File"]
        );
    }

    #[test]
    fn given_text_without_prefix_when_division_by_zero_then_reason() {
        assert_eq!(
            rows(&empty_sources(), "1/0"),
            ["[]1/0: A division by 0 has no result."]
        );
    }

    #[test]
    fn given_names_when_searched_then_start_of_name_then_word_then_other_name() {
        let with_keyword = Application {
            keywords: vec!["Notebook".to_owned()],
            ..application("a", "Agenda")
        };
        let sources = Sources {
            applications: vec![
                with_keyword,
                application("b", "Keynote"),
                application("c", "My notes and more notes"),
                application("d", "Notes"),
            ],
            snapshot: empty_snapshot(),
            recent_items: RecentItems::default(),
        };

        assert_eq!(
            rows(&sources, "NOTE"),
            [
                "[Note]s: Application",
                "My [note]s and more notes: Application",
                "Key[note]: Application",
                "[]Agenda: Application",
            ]
        );
    }

    #[test]
    fn given_letters_with_a_different_length_when_searched_then_full_letters_match() {
        let find = |name: &str, text: &str| {
            let found = Needle::new(text).best_match_in(name)?;
            Some(name[found.name_bytes()].to_owned())
        };
        assert_eq!(find("Größe", "GRÖ").as_deref(), Some("Grö"));
        assert_eq!(find("İstanbul", "i").as_deref(), Some("İ"));
        assert_eq!(find("Straße", "x"), None);
        assert_eq!(find("ab", "abc"), None);
    }

    #[test]
    fn given_other_names_when_searched_then_found() {
        let save = WindowCommand {
            other_names: vec!["Write".to_owned()],
            shortcut: Some("Ctrl+S".to_owned()),
            disabled_reason: Some("The note has no change.".to_owned()),
            ..command("Save")
        };
        let sources = Sources {
            applications: vec![
                application("notes", "Notes"),
                application(SETTINGS_APP_ID, "Settings"),
            ],
            snapshot: snapshot_with_first_window_focused(
                vec![window(1, "notes", "Shopping list")],
                vec![save],
            ),
            recent_items: RecentItems::default(),
        };

        assert_eq!(
            rows(&sources, "notes"),
            ["[Notes]: Application", "[]Shopping list: Window"]
        );
        assert_eq!(rows(&sources, "accent"), ["[]Theme: Setting"]);
        let results = sources.search(Query::new("write"), &[]);
        assert_eq!(
            rows_with_match_in_brackets(&results),
            ["[]Save: The note has no change."]
        );
        assert_eq!(results[0].shortcut.as_deref(), Some("Ctrl+S"));
        assert_eq!(results[0].icon, Icon::Terminal);
    }

    #[test]
    fn given_window_with_empty_title_and_unknown_icon_when_searched_then_defaults() {
        let untitled = ShellWindow {
            icon: "unknown".to_owned(),
            ..window(1, "notes", " ")
        };
        let sources = Sources {
            applications: vec![application("notes", "Notes")],
            snapshot: snapshot_with_first_window_focused(vec![untitled], Vec::new()),
            recent_items: RecentItems::default(),
        };

        let results = sources.search(Query::new("notes"), &[]);

        assert_eq!(
            rows_with_match_in_brackets(&results),
            ["[Notes]: Application", "[Notes]: Window"]
        );
        assert_eq!(results[1].icon, Icon::Window);
    }

    #[test]
    fn given_absent_programs_when_searched_then_reason() {
        let absent = Application {
            is_installed: false,
            ..application("notes", "Notes")
        };
        let sources = Sources {
            applications: vec![absent],
            snapshot: empty_snapshot(),
            recent_items: RecentItems::default(),
        };

        assert_eq!(
            rows(&sources, "note"),
            ["[Note]s: This application is not on the disk."]
        );
        let results = sources.search(Query::new("global scale"), &[]);
        assert_eq!(
            rows_with_match_in_brackets(&results),
            ["[Global scale]: The disk has no settings application."]
        );
        assert_eq!(results[0].icon, Icon::Settings);
    }

    #[test]
    fn given_file_names_when_searched_then_icon_of_the_extension() {
        let paths = owned(&["/a/scale.PNG", "/a.png/scale"]);

        let results = matching_files(&paths, &Needle::new("scale"));

        let icons: Vec<_> = results.iter().map(|result| result.icon).collect();
        assert_eq!(icons, [Icon::Image, Icon::Document]);
    }

    #[test]
    fn given_char_count_when_name_cut_then_its_first_and_last_characters() {
        let results = matching_files(&owned(&["/größe.txt"]), &Needle::new("größe"));
        let [result] = results.as_slice() else {
            panic!("the search finds one file");
        };
        for (max_char_count, head, tail) in [
            (0, ["", "", ""], ["", "", ""]),
            (1, ["", "", ""], ["", "", "t"]),
            (7, ["/", "gr", ""], ["", "", ".txt"]),
            (9, ["/", "grö", ""], ["", "e", ".txt"]),
            (10, ["/", "größ", ""], ["", "e", ".txt"]),
            (11, ["/", "größ", ""], ["", "e", ".txt"]),
            (30, ["/", "größe", ".txt"], ["", "", ""]),
        ] {
            let parts = result
                .name_ends(max_char_count)
                .map(|parts| [parts.before_match, parts.matched, parts.after_match]);
            assert_eq!(parts, [head, tail], "{max_char_count}");
        }
    }

    #[test]
    fn given_recent_items_when_input_empty_then_only_the_items_that_are_there() {
        let mut recent_items = RecentItems::default();
        let commands = [("notes", "save"), ("notes", "gone"), ("music", "save")];
        for (app_id, command_id) in commands {
            recent_items.add_newest(RecentItem::Command {
                app_id: app_id.to_owned(),
                command_id: command_id.to_owned(),
            });
        }
        for app_id in ["gone", "notes"] {
            recent_items.add_newest(RecentItem::Application {
                app_id: app_id.to_owned(),
            });
        }
        for id in [1, 9] {
            recent_items.add_newest(RecentItem::Window(WindowId(id)));
        }
        recent_items.add_newest(RecentItem::Setting(SettingKey::Scale));
        let sources = Sources {
            applications: vec![
                application("notes", "Notes"),
                application(SETTINGS_APP_ID, "Settings"),
            ],
            snapshot: snapshot_with_first_window_focused(
                vec![window(1, "notes", "List")],
                vec![command("Save")],
            ),
            recent_items,
        };

        for input in ["", "  "] {
            assert_eq!(
                rows_with_files(&sources, &["/a.txt"], input),
                [
                    "[]Global scale: Setting",
                    "[]List: Window",
                    "[]Notes: Application",
                    "[]Save: Command",
                ]
            );
        }
    }
}
