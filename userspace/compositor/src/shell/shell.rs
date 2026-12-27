use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use compositor_protocol::shell::{ShellEvent, ShellState, Snapshot, StatusChangedEvent};

struct Status<ClientId> {
    value: String,
    owner: ClientId,
}

/// `Shell` holds the state that a system client can subscribe to.
///
/// Each [`ShellEvent`] that a function returns is for all clients of [`Shell::subscribers`].
pub struct Shell<ClientId> {
    snapshot: Snapshot,
    is_snapshot_old: bool,
    statuses: BTreeMap<String, Status<ClientId>>,
    subscribers: BTreeSet<ClientId>,
}

impl<ClientId: Copy + Ord> Shell<ClientId> {
    #[must_use]
    pub fn new(snapshot: Snapshot) -> Self {
        Self {
            snapshot,
            is_snapshot_old: false,
            statuses: BTreeMap::new(),
            subscribers: BTreeSet::new(),
        }
    }

    pub fn subscribers(&self) -> impl Iterator<Item = ClientId> {
        self.subscribers.iter().copied()
    }

    #[must_use]
    pub fn has_subscribers(&self) -> bool {
        !self.subscribers.is_empty()
    }

    /// The returned state has the snapshot of the last [`Shell::refresh_snapshot`].
    pub fn subscribe(&mut self, id: ClientId) -> ShellState {
        self.subscribers.insert(id);
        ShellState {
            snapshot: self.snapshot.clone(),
            statuses: self
                .statuses
                .iter()
                .map(|(key, status)| (key.clone(), status.value.clone()))
                .collect(),
        }
    }

    pub fn mark_snapshot_old(&mut self) {
        self.is_snapshot_old = true;
    }

    /// Calls `current` only when the snapshot is old.
    pub fn refresh_snapshot(&mut self, current: impl FnOnce() -> Snapshot) -> Option<ShellEvent> {
        if !mem::take(&mut self.is_snapshot_old) {
            return None;
        }
        let snapshot = current();
        if self.snapshot == snapshot {
            return None;
        }
        self.snapshot = snapshot;
        Some(ShellEvent::Snapshot(self.snapshot.clone()))
    }

    /// `None` removes the value. The value goes away with the client that set it last.
    pub fn set_status(
        &mut self,
        owner: ClientId,
        key: String,
        value: Option<String>,
    ) -> Option<ShellEvent> {
        let new = value.clone().map(|value| Status { value, owner });
        let old = match new {
            Some(status) => self.statuses.insert(key.clone(), status),
            None => self.statuses.remove(&key),
        };
        if old.map(|status| status.value) == value {
            return None;
        }
        let event = StatusChangedEvent { key, value };
        Some(ShellEvent::StatusChanged(event))
    }

    pub fn remove_client(&mut self, id: ClientId) -> Vec<ShellEvent> {
        self.subscribers.remove(&id);
        self.statuses
            .extract_if(.., |_, status| status.owner == id)
            .map(|(key, _)| ShellEvent::StatusChanged(StatusChangedEvent { key, value: None }))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use muffin_settings::WorkspaceNumber;

    use super::*;

    fn snapshot(active_workspace: u8) -> Snapshot {
        Snapshot {
            workspaces: Vec::new(),
            active_workspace: WorkspaceNumber::new(active_workspace).unwrap(),
            focused_window: None,
        }
    }

    fn changed(value: Option<&str>) -> ShellEvent {
        ShellEvent::StatusChanged(StatusChangedEvent {
            key: "count".to_owned(),
            value: value.map(str::to_owned),
        })
    }

    fn set(shell: &mut Shell<u8>, owner: u8, value: Option<&str>) -> Option<ShellEvent> {
        shell.set_status(owner, "count".to_owned(), value.map(str::to_owned))
    }

    #[test]
    fn a_subscriber_gets_the_snapshot_and_each_status_value() {
        let mut shell = Shell::new(snapshot(1));
        set(&mut shell, 1, Some("4"));

        let state = shell.subscribe(2);

        assert_eq!(state.snapshot, snapshot(1));
        assert_eq!(state.statuses["count"], "4");
        assert_eq!(shell.subscribers().collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn only_a_different_snapshot_gives_an_event() {
        let mut shell = Shell::<u8>::new(snapshot(1));
        shell.mark_snapshot_old();
        assert_eq!(shell.refresh_snapshot(|| snapshot(1)), None);
        shell.mark_snapshot_old();
        let event = ShellEvent::Snapshot(snapshot(2));
        assert_eq!(shell.refresh_snapshot(|| snapshot(2)), Some(event));
    }

    #[test]
    fn only_an_old_snapshot_is_made_again() {
        let mut shell = Shell::<u8>::new(snapshot(1));
        assert_eq!(shell.refresh_snapshot(|| snapshot(2)), None);
        shell.mark_snapshot_old();
        assert!(shell.refresh_snapshot(|| snapshot(2)).is_some());
        assert_eq!(shell.refresh_snapshot(|| snapshot(3)), None);
    }

    #[test]
    fn only_a_different_status_value_gives_an_event() {
        let mut shell = Shell::new(snapshot(1));
        assert_eq!(set(&mut shell, 1, None), None);
        assert_eq!(set(&mut shell, 1, Some("1")), Some(changed(Some("1"))));
        assert_eq!(set(&mut shell, 1, Some("1")), None);
        assert_eq!(set(&mut shell, 1, Some("2")), Some(changed(Some("2"))));
        assert_eq!(set(&mut shell, 1, None), Some(changed(None)));
        assert_eq!(shell.subscribe(2).statuses, BTreeMap::new());
    }

    #[test]
    fn a_status_value_goes_away_with_the_client_that_set_it_last() {
        let mut shell = Shell::new(snapshot(1));
        shell.subscribe(1);
        shell.subscribe(3);
        set(&mut shell, 1, Some("1"));
        assert_eq!(set(&mut shell, 2, Some("1")), None, "the same value");

        assert_eq!(shell.remove_client(1), []);
        assert_eq!(shell.subscribers().collect::<Vec<_>>(), [3]);
        assert_eq!(shell.remove_client(2), [changed(None)]);
        assert_eq!(shell.subscribe(3).statuses, BTreeMap::new());
    }
}
