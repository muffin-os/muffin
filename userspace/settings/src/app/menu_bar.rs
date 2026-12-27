use std::fmt;

use muffin_settings::{Choice, MenuBarItem, MenuBarItems, Setting, SettingKey, Settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zone {
    Start,
    Center,
    End,
}

impl Zone {
    pub const fn key(self) -> SettingKey {
        match self {
            Self::Start => SettingKey::MenuBarStart,
            Self::Center => SettingKey::MenuBarCenter,
            Self::End => SettingKey::MenuBarEnd,
        }
    }

    fn present_items(self, settings: &Settings) -> &[MenuBarItem] {
        match self {
            Self::Start => &settings.menu_bar_start,
            Self::Center => &settings.menu_bar_center,
            Self::End => &settings.menu_bar_end,
        }
        .as_slice()
    }

    pub fn present_then_absent_items(self, settings: &Settings) -> Vec<ZoneItem> {
        let present = self.present_items(settings);
        let absent = MenuBarItem::ALL
            .iter()
            .filter(|item| !present.contains(item));
        present
            .iter()
            .chain(absent)
            .map(|&item| ZoneItem { zone: self, item })
            .collect()
    }

    fn setting(self, items: MenuBarItems) -> Setting {
        match self {
            Self::Start => Setting::MenuBarStart(items),
            Self::Center => Setting::MenuBarCenter(items),
            Self::End => Setting::MenuBarEnd(items),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveCommand {
    Up,
    Down,
}

impl MoveCommand {
    pub const ALL: [Self; 2] = [Self::Up, Self::Down];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Up => "Move up",
            Self::Down => "Move down",
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Up => "move-up",
            Self::Down => "move-down",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveError {
    NotInZone,
    AlreadyFirst,
    AlreadyLast,
}

impl MoveError {
    pub const fn user_message(self) -> &'static str {
        match self {
            Self::NotInZone => "The zone does not have this item.",
            Self::AlreadyFirst => "This item is the first one.",
            Self::AlreadyLast => "This item is the last one.",
        }
    }
}

// The page shows each item in each zone, also an item that the zone does not have, so
// that the user can add it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ZoneItem {
    pub zone: Zone,
    pub item: MenuBarItem,
}

impl ZoneItem {
    fn index(self, settings: &Settings) -> Option<usize> {
        let items = self.zone.present_items(settings);
        items.iter().position(|item| *item == self.item)
    }

    pub fn is_present(self, settings: &Settings) -> bool {
        self.index(settings).is_some()
    }

    fn move_indexes(
        self,
        settings: &Settings,
        command: MoveCommand,
    ) -> Result<(usize, usize), MoveError> {
        let old = self.index(settings).ok_or(MoveError::NotInZone)?;
        match command {
            MoveCommand::Up if old == 0 => Err(MoveError::AlreadyFirst),
            MoveCommand::Up => Ok((old, old - 1)),
            MoveCommand::Down if old + 1 == self.zone.present_items(settings).len() => {
                Err(MoveError::AlreadyLast)
            }
            MoveCommand::Down => Ok((old, old + 1)),
        }
    }

    pub fn move_error(self, settings: &Settings, command: MoveCommand) -> Option<MoveError> {
        self.move_indexes(settings, command).err()
    }

    pub fn moved(self, settings: &Settings, command: MoveCommand) -> Result<Setting, MoveError> {
        let (old, new) = self.move_indexes(settings, command)?;
        Ok(self.with_edited_zone(settings, |items| items.swap(old, new)))
    }

    pub fn toggled(self, settings: &Settings) -> Setting {
        let index = self.index(settings);
        self.with_edited_zone(settings, |items| match index {
            Some(index) => {
                items.remove(index);
            }
            None => items.push(self.item),
        })
    }

    fn with_edited_zone(
        self,
        settings: &Settings,
        edit: impl FnOnce(&mut Vec<MenuBarItem>),
    ) -> Setting {
        let mut items = self.zone.present_items(settings).to_vec();
        edit(&mut items);
        let items = MenuBarItems::new(items).expect("an edit adds only an absent item");
        self.zone.setting(items)
    }
}

impl fmt::Display for ZoneItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.zone.key(), self.item.id())
    }
}
