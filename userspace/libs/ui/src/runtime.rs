use egui::Context;

use crate::keys::Keys;
use crate::states::Mouse;
use crate::tooltip::Tooltips;

/// Lets the toolkit see the input from the first frame on. The functions that run an application do
/// this. In a program with its own frame loop that does not call this function, a control that
/// appears below a resting cursor can stay without its hover state until the next event.
pub fn prepare_input(ctx: &Context) {
    ctx.plugin_or_default::<Keys>();
    ctx.plugin_or_default::<Mouse>();
    ctx.plugin_or_default::<Tooltips>();
}

#[cfg(target_os = "muffin")]
mod frame_loop {
    use std::io;

    use egui::Ui;
    use egui_muffin::{ActivateEvent, App, LayerRole, WindowOptions};

    use crate::app::{WindowRequests, request_command, take_window_requests};
    use crate::icons::Icon;
    use crate::theme_source::ThemeSource;
    use crate::{audit, probe, style};

    /// Shows the window of the program until the user closes it. The window follows each change of the
    /// settings and the theme of the user.
    pub fn run(probe_name: &'static str, show: impl FnMut(&mut Ui)) -> io::Result<()> {
        run_with(probe_name, WindowOptions::default(), show)
    }

    /// Runs a program that draws an [`AppFrame`](crate::app::AppFrame) in `show`. The window gets the
    /// title and the commands of the frame. The function also returns when the user quits the
    /// application.
    pub fn run_application(
        probe_name: &'static str,
        icon: Icon,
        show: impl FnMut(&mut Ui),
    ) -> io::Result<()> {
        let options = WindowOptions {
            icon: icon.name().to_owned(),
            ..WindowOptions::default()
        };
        run_with(probe_name, options, show)
    }

    fn run_with(
        probe_name: &'static str,
        options: WindowOptions,
        mut show: impl FnMut(&mut Ui),
    ) -> io::Result<()> {
        let source = ThemeSource::system();
        let mut app = App::open_with(options)?;
        // The window gets no event for a change of the settings before its connection, so we
        // read them after it connects.
        style::apply(app.context(), source.load());
        super::prepare_input(app.context());
        probe::install(app.context(), probe_name);
        audit::install(app.context());
        loop {
            app.next_frame(&mut show)?;
            probe::frame_shown(app.context(), app.window_rect());
            let requests = take_window_requests(app.context());
            if app.close_requested() || requests.should_quit {
                return Ok(());
            }
            forward_requests(&mut app, requests)?;
            while let Some(command) = app.take_requested_command_id() {
                request_command(app.context(), command);
            }
            if app.take_config_changed() {
                style::apply(app.context(), source.load());
            }
        }
    }

    fn forward_requests(app: &mut App, requests: WindowRequests) -> io::Result<()> {
        if let Some(title) = requests.title {
            app.set_title(&title.text, title.has_unsaved_changes)?;
        }
        if let Some(commands) = requests.changed_commands {
            app.set_commands(commands)?;
        }
        if requests.should_show_shortcut_sheet {
            let activation = ActivateEvent {
                action: None,
                anchor: None,
            };
            app.activate_role(LayerRole::ShortcutSheet, activation)?;
        }
        Ok(())
    }
}

#[cfg(target_os = "muffin")]
pub use frame_loop::{run, run_application};

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui::{Event, Id, RawInput, Rect, ViewportId, pos2};

    use super::*;
    use crate::overlay::popup_tests::is_tooltip_shown;
    use crate::states::{Control, State};
    use crate::style::tests::{appearance_with, context, window_input};
    use crate::tooltip::Tooltip;

    #[test]
    fn given_first_control_that_appears_below_the_cursor_when_no_event_then_hover_and_tooltip() {
        let rect = Rect::from_min_max(pos2(20.0, 20.0), pos2(100.0, 48.0));
        let ctx = context(appearance_with(""));
        prepare_input(&ctx);
        let state_and_repaint_delay = |time_ms: f64, has_control: bool, events| {
            let input = RawInput {
                time: Some(time_ms / 1000.0),
                events,
                ..window_input()
            };
            let mut state = None;
            let output = ctx.run_ui(input, |ui| {
                if has_control {
                    let control = Control::new(Id::unique("control"), rect).act_on_release(ui);
                    Tooltip::new("Tip").show(ui, &control.response);
                    state = Some(control.state);
                }
            });
            let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
            output.drop_without_applying_deltas();
            (state, repaint_delay)
        };
        state_and_repaint_delay(0.0, false, vec![Event::PointerMoved(rect.center())]);
        state_and_repaint_delay(100.0, false, vec![]);
        assert_eq!(
            state_and_repaint_delay(200.0, false, vec![]),
            (None, Duration::MAX)
        );

        assert_eq!(
            state_and_repaint_delay(1000.0, true, vec![]),
            (Some(State::Default), Duration::ZERO)
        );
        assert_eq!(
            state_and_repaint_delay(1010.0, true, vec![]).0,
            Some(State::Hover)
        );
        state_and_repaint_delay(1400.0, true, vec![]);
        assert!(is_tooltip_shown(&ctx, "control"));
    }
}
