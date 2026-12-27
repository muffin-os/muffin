use compositor_protocol::shell::{FocusedWindow, ShellWindow, Snapshot, WindowId, Workspace};
use compositor_protocol::window::WindowCommand;
use muffin_wm::workspace::{self, WorkspaceCell};

#[must_use]
pub fn snapshot(
    state: &workspace::Snapshot,
    describe_window: impl Fn(WindowId) -> ShellWindow,
    commands_of_window: impl Fn(WindowId) -> Vec<WindowCommand>,
) -> Snapshot {
    let workspace = |cell: &WorkspaceCell| Workspace {
        number: cell.number,
        windows: cell
            .windows
            .iter()
            .map(|id| describe_window(WindowId(id.0)))
            .collect(),
        needs_attention: cell.needs_attention,
    };
    Snapshot {
        workspaces: state.workspaces().iter().map(workspace).collect(),
        active_workspace: state.active_workspace(),
        focused_window: state.focused_window().map(|focused| {
            let id = WindowId(focused.window.0);
            FocusedWindow {
                id,
                commands: commands_of_window(id),
                fills_workspace: focused.fill_position.is_some(),
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use muffin_settings::{Action, FocusMode, TilingLayout, WorkspaceNumber};
    use muffin_wm::controller::{Controller, Screen, WindowSettings};
    use muffin_wm::layout::{self, Rect, Spacing};
    use muffin_wm::workspace::{ApplicationId, DisplayId, NewWindow, OpenedBy, WindowDescription};

    use super::*;

    fn controller() -> Controller {
        let bounds = Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 800,
        };
        let screen = Screen {
            bounds,
            work_area: bounds,
        };
        let settings = WindowSettings {
            tiling: TilingLayout::Dwindle,
            focus_mode: FocusMode::Press,
            spacing: Spacing { gap: 4, border: 2 },
            scale: 1.0,
        };
        Controller::new(DisplayId(0), screen, settings)
    }

    fn open(controller: &mut Controller, id: u64, opened_by: OpenedBy) {
        let window = NewWindow {
            id: layout::WindowId(id),
            description: WindowDescription {
                application: ApplicationId("app".to_owned()),
                title: String::new(),
            },
            opened_by,
        };
        controller.open_window(window).unwrap();
    }

    fn workspace_number(number: u8) -> WorkspaceNumber {
        WorkspaceNumber::new(number).unwrap()
    }

    fn window(id: WindowId) -> ShellWindow {
        ShellWindow {
            id,
            title: format!("title {}", id.0),
            app_id: "app".to_owned(),
            icon: "terminal".to_owned(),
        }
    }

    fn commands(id: WindowId) -> Vec<WindowCommand> {
        vec![WindowCommand {
            id: id.0.to_string(),
            label: String::new(),
            other_names: Vec::new(),
            shortcut: None,
            disabled_reason: None,
        }]
    }

    fn workspace(number: u8, ids: &[u64]) -> Workspace {
        Workspace {
            number: workspace_number(number),
            windows: ids.iter().map(|&id| window(WindowId(id))).collect(),
            needs_attention: false,
        }
    }

    #[test]
    fn a_snapshot_has_the_data_of_the_window_on_each_workspace() {
        let mut controller = controller();
        for id in 1..=3 {
            open(&mut controller, id, OpenedBy::User);
        }
        controller.run_action(Action::MoveWindowToWorkspace(workspace_number(2)));
        controller.run_action(Action::FocusWindow(muffin_settings::Direction::Left));

        let snapshot = snapshot(controller.snapshot(), window, commands);

        let expected = [workspace(1, &[1, 2]), workspace(2, &[3])];
        assert_eq!(snapshot.workspaces, expected);
        assert_eq!(snapshot.active_workspace, workspace_number(1));
        let focused = FocusedWindow {
            id: WindowId(1),
            commands: commands(WindowId(1)),
            fills_workspace: false,
        };
        assert_eq!(snapshot.focused_window, Some(focused));
        assert_eq!(snapshot.fill_position(), None);
    }

    #[test]
    fn a_snapshot_has_the_attention_of_a_window() {
        let mut controller = controller();
        open(&mut controller, 1, OpenedBy::User);
        open(&mut controller, 2, OpenedBy::Application);

        let snapshot = snapshot(controller.snapshot(), window, commands);

        assert!(snapshot.workspaces[0].needs_attention);
    }

    #[test]
    fn the_fill_position_of_a_snapshot_is_the_one_of_the_controller() {
        let mut controller = controller();
        for id in 1..=3 {
            open(&mut controller, id, OpenedBy::User);
        }
        controller.run_action(Action::FillWorkspace);
        for _ in 1..=3 {
            controller.run_action(Action::FocusWindow(muffin_settings::Direction::Right));
            let state = controller.snapshot();
            let focused = state.focused_window().unwrap();
            assert!(focused.fill_position.is_some());

            let snapshot = snapshot(state, window, commands);

            assert_eq!(snapshot.fill_position(), focused.fill_position);
        }
    }

    #[test]
    fn an_empty_workspace_has_no_focused_window() {
        let snapshot = snapshot(controller().snapshot(), window, commands);

        assert_eq!(snapshot.workspaces, [workspace(1, &[])]);
        assert_eq!(snapshot.active_workspace, workspace_number(1));
        assert_eq!(snapshot.focused_window, None);
    }
}
