use std::cell::RefCell;
use std::rc::Rc;

use compositor_protocol::shell::{ShellEvent, ShellState};

/// `ShellView` shows the windows, the workspaces, and the status values to the UI code of a
/// [`LayerApp`](crate::LayerApp). Each clone shows the same state.
#[derive(Debug, Clone)]
pub struct ShellView {
    state: Rc<RefCell<Rc<ShellState>>>,
}

impl ShellView {
    pub(crate) fn new(state: ShellState) -> Self {
        Self {
            state: Rc::new(RefCell::new(Rc::new(state))),
        }
    }

    /// The app brings the state up to date in its wait for the next frame. A result from
    /// before the wait keeps the old state.
    pub fn state(&self) -> Rc<ShellState> {
        self.state.borrow().clone()
    }

    pub(crate) fn apply(&self, event: ShellEvent) {
        Rc::make_mut(&mut self.state.borrow_mut()).apply(event);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use compositor_protocol::shell::{Snapshot, StatusChangedEvent};
    use muffin_settings::WorkspaceNumber;

    use super::*;

    #[test]
    fn an_event_changes_the_state_of_each_clone_and_no_result_from_before_it() {
        let view = ShellView::new(ShellState {
            snapshot: Snapshot {
                workspaces: Vec::new(),
                active_workspace: WorkspaceNumber::new(1).unwrap(),
                focused_window: None,
            },
            statuses: BTreeMap::new(),
        });
        let clone = view.clone();
        let before = view.state();

        view.apply(ShellEvent::StatusChanged(StatusChangedEvent {
            key: "count".to_owned(),
            value: Some("1".to_owned()),
        }));

        assert!(before.statuses.is_empty());
        assert_eq!(clone.state().statuses["count"], "1");
    }
}
