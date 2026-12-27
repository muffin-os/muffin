use std::mem;

use egui_muffin::WindowId;
use muffin_settings::SettingKey;

pub const RECENT_ITEMS_PATH: &str = "/var/lib/muffin/launcher-recent";

// We keep more items than the launcher can show, because some items are absent for a time. An
// example is a command of an application that has no window.
const MAX_ITEM_COUNT: usize = 32;

const FIELD_SEPARATOR: char = '\t';

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecentItem {
    Application { app_id: String },
    Window(WindowId),
    Command { app_id: String, command_id: String },
    Setting(SettingKey),
}

#[derive(Debug, Default)]
pub struct RecentItems {
    newest_first: Vec<RecentItem>,
    has_unsaved_changes: bool,
}

impl RecentItems {
    /// `text` is the content of the file at [`RECENT_ITEMS_PATH`]. A line that is not correct has
    /// no effect.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut newest_first = Vec::new();
        for item in text.lines().filter_map(RecentItem::from_line) {
            if newest_first.len() < MAX_ITEM_COUNT && !newest_first.contains(&item) {
                newest_first.push(item);
            }
        }
        Self {
            newest_first,
            has_unsaved_changes: false,
        }
    }

    fn to_text(&self) -> String {
        self.newest_first
            .iter()
            .filter_map(RecentItem::to_line)
            .collect()
    }

    pub(crate) fn take_unsaved_text(&mut self) -> Option<String> {
        mem::take(&mut self.has_unsaved_changes).then(|| self.to_text())
    }

    pub(crate) fn newest_first(&self) -> impl Iterator<Item = &RecentItem> {
        self.newest_first.iter()
    }

    pub(crate) fn add_newest(&mut self, item: RecentItem) {
        self.remove(&item);
        self.newest_first.insert(0, item);
        self.newest_first.truncate(MAX_ITEM_COUNT);
        self.has_unsaved_changes = true;
    }

    pub(crate) fn remove(&mut self, item: &RecentItem) {
        let old_count = self.newest_first.len();
        self.newest_first.retain(|other| other != item);
        self.has_unsaved_changes |= self.newest_first.len() != old_count;
    }
}

impl RecentItem {
    fn from_line(line: &str) -> Option<Self> {
        let (kind, value) = line.split_once(FIELD_SEPARATOR)?;
        match kind {
            "application" => Some(Self::Application {
                app_id: value.to_owned(),
            }),
            "command" => {
                let (app_id, command_id) = value.split_once(FIELD_SEPARATOR)?;
                Some(Self::Command {
                    app_id: app_id.to_owned(),
                    command_id: command_id.to_owned(),
                })
            }
            "setting" => value.parse().ok().map(Self::Setting),
            _ => None,
        }
    }

    fn to_line(&self) -> Option<String> {
        match self {
            Self::Application { app_id } => Some(format!("application{FIELD_SEPARATOR}{app_id}\n")),
            // The id of a window has no meaning after a restart of the system.
            Self::Window(_) => None,
            Self::Command { app_id, command_id } => Some(format!(
                "command{FIELD_SEPARATOR}{app_id}{FIELD_SEPARATOR}{command_id}\n"
            )),
            Self::Setting(key) => Some(format!("setting{FIELD_SEPARATOR}{key}\n")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn application(app_id: &str) -> RecentItem {
        RecentItem::Application {
            app_id: app_id.to_owned(),
        }
    }

    #[test]
    fn given_items_when_added_then_newest_first_and_each_one_time() {
        let mut items = RecentItems::default();
        for app_id in ["a", "b", "a"] {
            items.add_newest(application(app_id));
        }
        assert_eq!(items.newest_first, [application("a"), application("b")]);

        for index in 0..40 {
            items.add_newest(application(&index.to_string()));
        }
        assert_eq!(items.newest_first.len(), MAX_ITEM_COUNT);
        assert_eq!(items.newest_first[0], application("39"));
    }

    #[test]
    fn given_items_when_stored_and_read_then_the_same_without_windows() {
        let command = RecentItem::Command {
            app_id: "my notes".to_owned(),
            command_id: "new-note".to_owned(),
        };
        let mut items = RecentItems::default();
        items.add_newest(RecentItem::Setting(SettingKey::Scale));
        items.add_newest(RecentItem::Window(WindowId(7)));
        items.add_newest(command.clone());
        items.add_newest(application("terminal"));

        let read = RecentItems::from_text(&items.to_text());

        assert_eq!(
            read.newest_first,
            [
                application("terminal"),
                command,
                RecentItem::Setting(SettingKey::Scale)
            ]
        );
    }

    #[test]
    fn given_wrong_lines_when_read_then_only_the_correct_items() {
        let text = "application\tnotes\nsetting\tvolume\nterminal\n\nwindow\t3\n\
                    application\tmusic\napplication\tnotes\n";
        let expected = [application("notes"), application("music")];
        assert_eq!(RecentItems::from_text(text).newest_first, expected);
    }

    #[test]
    fn given_items_when_changed_then_text_to_save_one_time() {
        let mut items = RecentItems::from_text("application\tnotes\n");
        assert_eq!(items.take_unsaved_text(), None);
        items.remove(&application("music"));
        assert_eq!(items.take_unsaved_text(), None);

        items.add_newest(application("music"));
        assert_eq!(
            items.take_unsaved_text().as_deref(),
            Some("application\tmusic\napplication\tnotes\n")
        );
        assert_eq!(items.take_unsaved_text(), None);

        items.remove(&application("notes"));
        assert_eq!(
            items.take_unsaved_text().as_deref(),
            Some("application\tmusic\n")
        );
    }
}
