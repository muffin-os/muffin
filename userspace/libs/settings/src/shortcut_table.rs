use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use crate::action::ActionGroup;
use crate::{Action, Modifier, Shortcut};

/// No two actions have the same shortcut.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortcutTable {
    // An action with its default shortcut has no entry, so two tables with the
    // same shortcuts are equal.
    overrides: BTreeMap<Action, Shortcut>,
}

impl ShortcutTable {
    #[must_use]
    pub fn get(&self, action: Action) -> Shortcut {
        self.overrides
            .get(&action)
            .copied()
            .unwrap_or_else(|| action.default_shortcut())
    }

    #[must_use]
    pub fn action(&self, shortcut: Shortcut) -> Option<Action> {
        Action::all().find(|&action| self.get(action) == shortcut)
    }

    /// After an error, the action keeps its old shortcut.
    pub fn set(&mut self, action: Action, shortcut: Shortcut) -> Result<(), ShortcutError> {
        check_super_key(action, shortcut)?;
        self.check_conflict(action, shortcut)?;
        self.store(action, shortcut);
        Ok(())
    }

    // Two changes can exchange the defaults of two actions. If we checked each
    // change alone, the first one would be a conflict. Thus the table gets all
    // changes before we look for conflicts.
    pub(crate) fn from_changes(
        changes: BTreeMap<Action, Shortcut>,
    ) -> (Self, Vec<(Action, ShortcutError)>) {
        let mut table = Self::default();
        let mut refused = Vec::new();
        for (action, shortcut) in changes {
            match check_super_key(action, shortcut) {
                Ok(()) => table.store(action, shortcut),
                Err(error) => refused.push((action, error)),
            }
        }
        // An action that loses its change gets its default again, and a
        // different change can use this default. Thus the search starts again.
        while let Some((action, error)) = table.last_conflicting_override() {
            table.overrides.remove(&action);
            refused.push((action, error));
        }
        (table, refused)
    }

    fn last_conflicting_override(&self) -> Option<(Action, ShortcutError)> {
        // The defaults have no conflict, so each conflict includes an override.
        self.overrides
            .iter()
            .rev()
            .find_map(|(&action, &shortcut)| {
                let error = self.check_conflict(action, shortcut).err()?;
                Some((action, error))
            })
    }

    fn check_conflict(&self, action: Action, shortcut: Shortcut) -> Result<(), ShortcutError> {
        match Action::all().find(|&other| other != action && self.get(other) == shortcut) {
            Some(owner) => Err(ShortcutError::Conflict { shortcut, owner }),
            None => Ok(()),
        }
    }

    fn store(&mut self, action: Action, shortcut: Shortcut) {
        if shortcut == action.default_shortcut() {
            self.overrides.remove(&action);
        } else {
            self.overrides.insert(action, shortcut);
        }
    }
}

// No application has a shortcut with `Super`, so a system shortcut never takes a
// key that the focused application needs.
fn check_super_key(action: Action, shortcut: Shortcut) -> Result<(), ShortcutError> {
    let is_for_application = action.group() == ActionGroup::Application;
    let has_super = shortcut.modifiers.contains(Modifier::Super);
    match (is_for_application, has_super) {
        (true, true) => Err(ShortcutError::ApplicationShortcutWithSuper),
        (false, false) => Err(ShortcutError::SystemShortcutWithoutSuper),
        (true, false) | (false, true) => Ok(()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutError {
    Conflict { shortcut: Shortcut, owner: Action },
    SystemShortcutWithoutSuper,
    ApplicationShortcutWithSuper,
}

impl fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict { shortcut, owner } => {
                write!(f, "{shortcut} is the shortcut of \"{}\"", owner.label())
            }
            Self::SystemShortcutWithoutSuper => {
                f.write_str("a system shortcut must have the Super key")
            }
            Self::ApplicationShortcutWithSuper => {
                f.write_str("an application shortcut must not have the Super key")
            }
        }
    }
}

impl Error for ShortcutError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(text: &str) -> Shortcut {
        text.parse().unwrap()
    }

    #[test]
    fn given_defaults_when_searched_then_each_action_owns_its_shortcut() {
        let table = ShortcutTable::default();

        for action in Action::all() {
            assert_eq!(table.action(table.get(action)), Some(action));
        }
    }

    #[test]
    fn given_lock_screen_shortcut_when_searched_then_no_action() {
        assert_eq!(ShortcutTable::default().action(shortcut("Super+Esc")), None);
    }

    #[test]
    fn given_free_shortcut_when_set_then_only_new_shortcut_starts_action() {
        let mut table = ShortcutTable::default();

        table.set(Action::CloseWindow, shortcut("Super+W")).unwrap();

        assert_eq!(table.action(shortcut("Super+W")), Some(Action::CloseWindow));
        assert_eq!(table.action(shortcut("Super+Q")), None);
    }

    #[test]
    fn given_shortcut_of_other_action_when_set_then_conflict_and_old_value() {
        let mut table = ShortcutTable::default();
        table.set(Action::CloseWindow, shortcut("Super+W")).unwrap();

        let result = table.set(Action::CloseWindow, shortcut("Super+F"));

        assert_eq!(
            result,
            Err(ShortcutError::Conflict {
                shortcut: shortcut("Super+F"),
                owner: Action::FillWorkspace,
            })
        );
        assert_eq!(table.get(Action::CloseWindow), shortcut("Super+W"));
    }

    #[test]
    fn given_own_shortcut_when_set_again_then_no_conflict() {
        let mut table = ShortcutTable::default();

        table.set(Action::CloseWindow, shortcut("Super+Q")).unwrap();

        assert_eq!(table, ShortcutTable::default());
    }

    #[test]
    fn given_super_key_in_incorrect_group_when_set_then_refused() {
        let mut table = ShortcutTable::default();

        assert_eq!(
            table.set(Action::OpenLauncher, shortcut("Ctrl+Space")),
            Err(ShortcutError::SystemShortcutWithoutSuper)
        );
        assert_eq!(
            table.set(Action::QuitApplication, shortcut("Super+X")),
            Err(ShortcutError::ApplicationShortcutWithSuper)
        );
        assert_eq!(table, ShortcutTable::default());
    }

    #[test]
    fn given_changes_that_exchange_two_defaults_when_made_then_both_apply() {
        let (table, refused) = ShortcutTable::from_changes(BTreeMap::from([
            (Action::CloseWindow, shortcut("Super+F")),
            (Action::FillWorkspace, shortcut("Super+Q")),
        ]));

        assert_eq!(refused, []);
        assert_eq!(table.action(shortcut("Super+F")), Some(Action::CloseWindow));
        assert_eq!(
            table.action(shortcut("Super+Q")),
            Some(Action::FillWorkspace)
        );
    }

    #[test]
    fn given_refused_change_whose_default_is_taken_when_made_then_both_get_defaults() {
        // `ResizeWindow` has the shortcut of `OpenLauncher`, so it goes back to
        // `Super+R`. `CloseWindow` then has a conflict with it.
        let (table, refused) = ShortcutTable::from_changes(BTreeMap::from([
            (Action::CloseWindow, shortcut("Super+R")),
            (Action::ResizeWindow, shortcut("Super+Space")),
        ]));

        assert_eq!(table, ShortcutTable::default());
        assert_eq!(
            refused,
            [
                (
                    Action::ResizeWindow,
                    ShortcutError::Conflict {
                        shortcut: shortcut("Super+Space"),
                        owner: Action::OpenLauncher,
                    }
                ),
                (
                    Action::CloseWindow,
                    ShortcutError::Conflict {
                        shortcut: shortcut("Super+R"),
                        owner: Action::ResizeWindow,
                    }
                ),
            ]
        );
    }
}
