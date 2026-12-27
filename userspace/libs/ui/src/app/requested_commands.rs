use std::collections::VecDeque;
use std::{iter, mem};

use egui::{Context, Id};

use super::menus;
use crate::controls::menu::{CommandId, Menu};
use crate::overlay::OverlayHost;

#[derive(Clone, Default)]
struct RequestedCommands {
    /// The ids of the commands. The oldest one is the first one.
    ids: VecDeque<String>,
    /// The number of the oldest commands for which a pass already found an open menu or
    /// dialog.
    blocked_count: usize,
}

/// Starts a command of the menus for a system client, for example for the launcher.
/// [`crate::runtime`] calls this function. A program with its own frame loop calls it for
/// each command of `egui_muffin::App::take_requested_command_id`, and then shows the next frame
/// without a wait.
///
/// Each call of [`AppFrame::show`](super::AppFrame::show) runs a maximum of one command, and
/// the commands run in their sequence. A command has no effect if the menus of its frame do
/// not have it, if it is disabled, or if a menu or a dialog has the keyboard and keeps it in
/// the next frame.
pub fn request_command(ctx: &Context, id: String) {
    ctx.data_mut(|data| {
        let waiting: &mut WaitingCommands = data.get_temp_mut_or_default(Id::NULL);
        waiting.unexamined.push_back(CommandId::new(id));
    });
}

/// Takes the oldest command that is possible in `menus`, and drops the commands before it.
/// If a menu or a dialog has the keyboard, returns no command. It then drops the commands
/// that an earlier pass also did not run for this reason.
pub(super) fn take(ctx: &Context, menus: &[Menu]) -> Option<CommandId> {
    let mut waiting: WaitingCommands = ctx.data_mut(|data| data.remove_temp(Id::NULL))?;
    let command = if OverlayHost::keyboard_layer(ctx).is_some() {
        // The keyboard layer tells only what the user saw after the last frame. The program
        // can end its dialog in this frame, and then a later pass can run the commands. Thus
        // we drop only the commands that the last call also found blocked.
        waiting.blocked = mem::take(&mut waiting.unexamined);
        None
    } else {
        let mut ids = mem::take(&mut waiting.blocked);
        ids.append(&mut waiting.unexamined);
        let command = iter::from_fn(|| ids.pop_front()).find(|id| menus::can_start(menus, id));
        waiting.unexamined = ids;
        command
    };
    let is_command_waiting = !(waiting.blocked.is_empty() && waiting.unexamined.is_empty());
    if command.is_some() || is_command_waiting {
        // The commands do not come with an input event of the window, so egui does not draw
        // the next frame itself. That frame shows what the program changes after
        // `AppFrame::show`, and it can examine the commands that still wait.
        ctx.request_repaint();
    }
    if is_command_waiting {
        ctx.data_mut(|data| data.insert_temp(Id::NULL, waiting));
    }
    command
}
