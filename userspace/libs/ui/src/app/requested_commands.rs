use std::collections::VecDeque;
use std::{iter, mem};

use egui::{Context, Id};

use super::menus;
use crate::controls::menu::{CommandId, Menu};
use crate::overlay::OverlayHost;

/// The ids of the commands that no frame examined. The oldest one is the first one.
#[derive(Clone, Default)]
struct RequestedCommands(VecDeque<String>);

/// Starts a command of the menus for a system client, for example for the launcher.
/// [`crate::runtime`] calls this function. A program with its own frame loop calls it for
/// each command of `egui_muffin::App::take_requested_command_id`, and then shows the next frame
/// without a wait.
///
/// One call of [`AppFrame::show`](super::AppFrame::show) runs a maximum of one of these
/// commands, and they run in their sequence. A command that is absent or disabled in the
/// menus of its frame has no effect.
/// If a menu or a dialog has the keyboard, the frame drops all commands that wait, as
/// [`take_shortcut`](super::take_shortcut) ignores a shortcut then.
pub fn request_command(ctx: &Context, id: String) {
    ctx.data_mut(|data| {
        let RequestedCommands(ids) = data.get_temp_mut_or_default(Id::NULL);
        ids.push_back(id);
    });
}

/// Takes the oldest command that is possible in `menus`, and drops the commands before it.
/// If a menu or a dialog has the keyboard, drops all commands.
pub(super) fn take(ctx: &Context, menus: &[Menu]) -> Option<CommandId> {
    let requested: Option<RequestedCommands> = ctx.data_mut(|data| data.remove_temp(Id::NULL));
    let RequestedCommands(mut ids) = requested?;
    if OverlayHost::keyboard_layer(ctx).is_some() {
        return None;
    }
    let command = iter::from_fn(|| ids.pop_front()).find(|id| menus::can_run_command(menus, id))?;
    if !ids.is_empty() {
        ctx.data_mut(|data| data.insert_temp(Id::NULL, RequestedCommands(ids)));
    }
    // The command does not come with an input event of the window, so egui does not draw the
    // next frame itself. That frame shows what the program changes after this one, and it
    // runs the next command.
    ctx.request_repaint();
    Some(CommandId::new(command))
}
