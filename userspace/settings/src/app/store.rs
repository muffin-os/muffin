use std::path::{Path, PathBuf};
use std::{fmt, io, mem};

use muffin_settings::{LoadedSettings, Setting, SettingKey, Settings, ShortcutError};

#[derive(Debug)]
pub enum ApplyError {
    NotStored {
        directory: PathBuf,
        reason: io::Error,
    },
    // The file has the change, so the other programs get it with their next read.
    NotAnnounced(io::Error),
}

impl ApplyError {
    pub fn user_message(&self) -> String {
        match self {
            Self::NotStored { directory, reason } => not_stored_message(directory, reason),
            Self::NotAnnounced(_) => "The other windows did not get the change. \
                 They get it with the next change or at their next start."
                .to_owned(),
        }
    }
}

fn not_stored_message(directory: &Path, reason: &io::Error) -> String {
    let directory = directory.display();
    match reason.kind() {
        io::ErrorKind::NotFound => format!(
            "The change is not stored, because the disk has no folder \"{directory}\". \
             The system cannot make this folder, so use a disk that has it."
        ),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => format!(
            "The change is not stored, because the disk does not permit changes in the folder \
             \"{directory}\". Use a disk that permits them."
        ),
        io::ErrorKind::StorageFull => "The change is not stored, because the disk is full. \
             Use a disk with more space."
            .to_owned(),
        _ => format!(
            "The change is not stored, because the system cannot write a file in the folder \
             \"{directory}\". Change the setting again."
        ),
    }
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStored { reason, .. } => write!(f, "the change is not stored: {reason}"),
            Self::NotAnnounced(reason) => write!(f, "no message to the compositor: {reason}"),
        }
    }
}

#[derive(Debug)]
pub enum SetError {
    RefusedShortcut(ShortcutError),
    NotApplied(ApplyError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reload {
    SettingsChanged,
    SettingsUnchanged,
}

pub struct Store {
    file: PathBuf,
    loaded: LoadedSettings,
    announce_change: Box<dyn FnMut() -> io::Result<()>>,
}

impl Store {
    pub fn new(file: PathBuf, announce_change: impl FnMut() -> io::Result<()> + 'static) -> Self {
        let loaded = Settings::load(&file).unwrap_or_else(|_| LoadedSettings {
            settings: Settings::default(),
            refused: Vec::new(),
        });
        Self {
            file,
            loaded,
            announce_change: Box::new(announce_change),
        }
    }

    pub const fn settings(&self) -> &Settings {
        &self.loaded.settings
    }

    pub fn has_refused_value(&self, key: SettingKey) -> bool {
        self.loaded.refused.iter().any(|value| value.key == key)
    }

    pub fn differs_from_default(&self, key: SettingKey) -> bool {
        self.has_refused_value(key) || self.settings().get(key) != key.default_value()
    }

    pub fn take_announced_settings(&mut self, settings: Settings) {
        let refused = Settings::load(&self.file).map_or_else(|_| Vec::new(), |file| file.refused);
        self.loaded = LoadedSettings { settings, refused };
    }

    pub fn reload(&mut self) -> Reload {
        let Ok(loaded) = Settings::load(&self.file) else {
            return Reload::SettingsUnchanged;
        };
        let old = mem::replace(&mut self.loaded, loaded);
        if self.loaded.settings == old.settings {
            Reload::SettingsUnchanged
        } else {
            Reload::SettingsChanged
        }
    }

    pub fn set(&mut self, setting: Setting) -> Result<(), SetError> {
        // A different program can store a change before its message arrives here, so the
        // settings of the last message can be old.
        let mut settings = Settings::load(&self.file)
            .map_or_else(|_| self.loaded.settings.clone(), |file| file.settings);
        settings.set(setting).map_err(SetError::RefusedShortcut)?;
        self.apply(settings).map_err(SetError::NotApplied)
    }

    pub fn reset_all(&mut self) -> Result<(), ApplyError> {
        self.apply(Settings::default())
    }

    fn apply(&mut self, settings: Settings) -> Result<(), ApplyError> {
        settings
            .store(&self.file)
            .map_err(|reason| ApplyError::NotStored {
                directory: self.file.parent().unwrap_or(&self.file).to_owned(),
                reason,
            })?;
        self.loaded = LoadedSettings {
            settings,
            refused: Vec::new(),
        };
        self.announce()
    }

    pub fn announce(&mut self) -> Result<(), ApplyError> {
        (self.announce_change)().map_err(ApplyError::NotAnnounced)
    }
}
