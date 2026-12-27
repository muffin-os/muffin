use egui::{Context, Id};
use egui_muffin::WindowCommand;

/// What the frame asks the program to do with its window. [`crate::runtime`] does it. A
/// program with its own frame loop gets the requests from [`take_window_requests`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowRequests {
    pub title: Option<WindowTitle>,
    pub changed_commands: Option<Vec<WindowCommand>>,
    pub should_show_shortcut_sheet: bool,
    pub should_quit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowTitle {
    pub text: String,
    pub has_unsaved_changes: bool,
}

/// Takes the requests of all frames since the last call.
#[must_use]
pub fn take_window_requests(ctx: &Context) -> WindowRequests {
    ctx.data_mut(|data| data.remove_temp(Id::NULL))
        .unwrap_or_default()
}

pub(super) fn change_requests(ctx: &Context, change: impl FnOnce(&mut WindowRequests)) {
    ctx.data_mut(|data| change(data.get_temp_mut_or_default(Id::NULL)));
}
