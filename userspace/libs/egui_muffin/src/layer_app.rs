use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};

use compositor_protocol::layer::{
    ActivateEvent, HiddenEvent, LayerEvent, LayerOptions, LayerRole, Placement,
};
use compositor_protocol::window::ScreenRect;
use compositor_protocol::{Event, shell};
use egui::{Context, Rect, Ui};
use kernel_abi::{PollEvents, PollFd};

use crate::frame_loop::FrameLoop;
use crate::layer::LayerSurface;
use crate::surface::wait_readable;
use crate::{FrameTimes, ShellView, WindowRect};

/// `LayerApp` runs an egui context in one layer surface, for example the menu bar or
/// the launcher. It works as [`App`](crate::App) does, also with popups. It has these
/// differences:
///
/// - The surface is hidden until [`LayerApp::show`]. The app also runs its frames
///   while the surface is hidden.
/// - The surface has no title and no commands.
/// - [`LayerApp::take_activation`] tells that the user calls the surface.
/// - [`LayerApp::subscribe_to_shell`] gives the state of the windows and the workspaces.
///
/// ```ignore
/// let mut app = LayerApp::open(options)?;
/// loop {
///     app.next_frame(|ui| launcher.ui(ui))?;
///     if app.take_activation().is_some() {
///         launcher.clear();
///         app.show();
///     }
///     if launcher.is_done {
///         app.hide()?;
///     }
/// }
/// ```
pub struct LayerApp {
    surface: LayerSurface,
    frames: FrameLoop,
    visibility: Visibility,
    activation: Option<ActivateEvent>,
    shell: Option<ShellView>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visibility {
    Hidden,
    VisibleAfterNextFrame,
    Visible,
}

impl LayerState {
    fn apply(&mut self, event: Event) {
        match event {
            Event::Layer(LayerEvent::Activate(event)) => self.activation = Some(event),
            Event::Layer(LayerEvent::Hidden(HiddenEvent {})) => {
                // After a later call of `LayerApp::show`, the event is old.
                if self.visibility == Visibility::Visible {
                    self.visibility = Visibility::Hidden;
                }
            }
            Event::Shell(event) => {
                if let Some(shell) = &self.shell {
                    shell.apply(event);
                }
            }
            _ => {}
        }
    }
}

impl LayerApp {
    /// The new surface is hidden.
    ///
    /// Read the settings after this function returns. The surface gets no event for a change
    /// of the settings that occurs before its connection to the compositor.
    pub fn open(options: LayerOptions) -> io::Result<Self> {
        Ok(Self {
            frames: FrameLoop::new(surface.surface())?,
            surface,
            visibility: Visibility::Hidden,
            activation: None,
            shell: None,
        })
    }

    pub fn context(&self) -> &Context {
        self.frames.context()
    }

    /// Returns the place of the surface on the screen in the last frame, also for a hidden surface.
    pub fn surface_rect(&self) -> WindowRect {
        self.frames.surface().rect()
    }

    /// `rect` is in egui points from the top-left corner of the surface.
    pub fn rect_on_screen(&self, rect: Rect) -> ScreenRect {
        let pixels_per_point = self.context().pixels_per_point();
        let min = (rect.min * pixels_per_point).round();
        let size = (rect.size() * pixels_per_point).round();
        let min_on_screen = self.surface_rect().to_screen(min);
        ScreenRect {
            x: min_on_screen.x as u32,
            y: min_on_screen.y as u32,
            width: size.x as u32,
            height: size.y as u32,
        }
    }

    /// The surface appears with the next frame, so the user never sees an old frame. That frame
    /// does not wait.
    pub fn show(&mut self) {
        if self.state.visibility == Visibility::Hidden {
            self.state.visibility = Visibility::VisibleAfterNextFrame;
            self.frames.request_frame();
        }
    }

    pub fn hide(&mut self) -> io::Result<()> {
        if self.state.visibility == Visibility::Visible {
            self.frames.surface_owner_mut().hide()?;
        }
        self.state.visibility = Visibility::Hidden;
        Ok(())
    }

    /// The compositor can also hide the surface. [`LayerRole`] and
    /// [`KeyboardMode`](crate::KeyboardMode) tell when it does this.
    pub fn is_visible(&self) -> bool {
        self.state.visibility == Visibility::Visible
    }

    /// `LayerApp::set_placement` asks for a new place. A later frame has the new size.
    pub fn set_placement(&mut self, placement: Placement) -> io::Result<()> {
        self.surface.set_placement(placement)
    }

    /// Returns the last activation one time. An app that does not show its hidden surface for the
    /// activation must call [`LayerApp::release_keyboard`].
    pub fn take_activation(&mut self) -> Option<ActivateEvent> {
        self.state.activation.take()
    }

    /// `LayerApp::release_keyboard` gives the keyboard back after an activation. A visible
    /// surface gives it to the focused window. [`LayerApp::hide`] gives it to the surface that
    /// was activated before, if there is one. Without this call, the keys of the user wait for
    /// a surface that the app does not show.
    pub fn release_keyboard(&mut self) -> io::Result<()> {
        self.frames.surface_owner_mut().release_keyboard()
    }

    /// Does the same as [`App::activate_role`](crate::App::activate_role).
    pub fn activate_role(&mut self, role: LayerRole, activation: ActivateEvent) -> io::Result<()> {
        self.frames.surface_mut().activate_role(role, activation)
    }

    /// Each later change of the state starts a frame, also while the surface is hidden. After a
    /// second call, the first [`ShellView`] gets no more changes.
    pub fn subscribe_to_shell(&mut self) -> io::Result<ShellView> {
        let state = shell::subscribe(&mut self.frames.surface().connection_mut())?;
        let view = ShellView::new(state);
        self.state.shell = Some(view.clone());
        Ok(view)
    }

    /// Does the same as [`App::take_config_changed`](crate::App::take_config_changed).
    pub fn take_config_changed(&mut self) -> bool {
        self.frames.take_config_changed()
    }

    /// The next frame does not wait. An app calls this after a change that the UI code shows and
    /// that no event reports.
    pub fn request_frame(&mut self) {
        self.frames.request_frame();
    }

    /// Waits and runs one frame as [`App::next_frame`](crate::App::next_frame) does.
    pub fn next_frame(&mut self, mut ui: impl FnMut(&mut Ui)) -> io::Result<FrameTimes> {
        self.next_frame_with_placement(|root| {
            ui(root);
            None
        })
    }

    /// `LayerApp::next_frame_with_placement` works as [`LayerApp::next_frame`] does, but the
    /// frame has the place that `ui` returns. With `None`, the surface keeps its place.
    ///
    /// When `ui` returns a new place, the function asks the compositor for it before it shows
    /// the frame. Then it runs `ui` one more time, in the new place. This second pass has no
    /// input event, so no key has its effect two times. The input that arrives between the two
    /// passes goes into the next frame. If `ui` gives an action to the program, the program must
    /// thus keep the action of the first pass.
    ///
    /// When the compositor leaves the surface at its place, there is no second pass, and the
    /// frame has the old size. When the second pass returns a different place again, the next
    /// frame starts without a wait and asks for that place. A `ui` that reads new data only in
    /// its first pass avoids this.
    pub fn next_frame_with_placement(
        &mut self,
        ui: impl FnMut(&mut Ui) -> Option<Placement>,
    ) -> io::Result<FrameTimes> {
        self.frames
            .wait_for_input(self.surface.surface_mut(), on_event)?;
        self.run_frame(ui)
    }

    /// Runs one frame as [`LayerApp::next_frame`] does, but only when that function does not
    /// wait. Otherwise it returns `None`. A program with more than one layer surface calls it for
    /// each of them, and then [`wait_for_layers`].
    pub fn next_frame_if_ready(
        &mut self,
        mut ui: impl FnMut(&mut Ui),
    ) -> io::Result<Option<FrameTimes>> {
        self.next_frame_with_placement_if_ready(|root| {
            ui(root);
            None
        })
    }

    /// `LayerApp::next_frame_with_placement_if_ready` runs one frame as
    /// [`LayerApp::next_frame_with_placement`] does, but only when that function does not wait
    /// for the start of the frame. Otherwise it returns `None`.
    pub fn next_frame_with_placement_if_ready(
        &mut self,
        ui: impl FnMut(&mut Ui) -> Option<Placement>,
    ) -> io::Result<Option<FrameTimes>> {
        let on_event = layer_event_handler(
            &mut self.activation,
            &mut self.visibility,
            self.shell.as_ref(),
        );
        if self
            .frames
            .poll_for_input(self.surface.surface_mut(), on_event)?
        {
            self.run_frame(ui).map(Some)
        } else {
            Ok(None)
        }
    }

    /// This function runs one frame with the input that arrived, and shows it in the place
    /// that `ui` returns.
    fn run_frame(
        &mut self,
        mut ui: impl FnMut(&mut Ui) -> Option<Placement>,
    ) -> io::Result<FrameTimes> {
        let mut wanted = None;
        let mut frame = self
            .frames
            .run(self.surface.surface_mut(), |root| wanted = ui(root))?;
        let mut has_new_state = false;
        if let Some(placement) = wanted.filter(|wanted| *wanted != self.placement) {
            let started = Instant::now();
            let old_place = self.surface_rect();
            self.set_placement(placement)?;
            has_new_state = self.receive_events_between_passes()?;
            frame.times.present += started.elapsed();
            if self.surface_rect() != old_place {
                let surface = self.surface.surface();
                self.frames
                    .run_again(&mut frame, surface, |root| wanted = ui(root));
            }
            Event::Shell(event) => {
                if let Some(shell) = &self.shell {
                    shell.apply(event);
                }
            }
            _ => {}
        };
        let times = self
            .frames
            .next_frame(self.surface.surface_mut(), on_event, ui)?;
        self.finish_show()?;
        Ok(times)
    }

    /// `LayerApp::next_frame_if_ready` runs one frame as [`LayerApp::next_frame`] does, but
    /// only when that function does not wait. Otherwise it returns `None`. A program with
    /// more than one layer surface calls it for each of them, and then [`wait_for_layers`].
    pub fn next_frame_if_ready(
        &mut self,
        ui: impl FnMut(&mut Ui),
    ) -> io::Result<Option<FrameTimes>> {
        let on_event = layer_event_handler(
            &mut self.activation,
            &mut self.visibility,
            self.shell.as_ref(),
        );
        let times = self
            .frames
            .next_frame_if_ready(self.surface.surface_mut(), on_event, ui)?;
        if times.is_some() {
            self.finish_show()?;
        }
        Ok(times)
    }

    fn show_surface_if_requested(&mut self) -> io::Result<()> {
        if self.state.visibility == Visibility::VisibleAfterNextFrame {
            self.frames.surface_owner_mut().show()?;
            self.state.visibility = Visibility::Visible;
        }
        Ok(())
    }
}

/// This function returns the handler for the events of the layer surface and of the shell.
fn layer_event_handler<'a>(
    activation: &'a mut Option<ActivateEvent>,
    visibility: &'a mut Visibility,
    shell: Option<&'a ShellView>,
) -> impl FnMut(Event) + 'a {
    move |event| match event {
        Event::Layer(LayerEvent::Activate(event)) => *activation = Some(event),
        // When the app already asked for the surface again, the event is old.
        Event::Layer(LayerEvent::Hidden(HiddenEvent {})) if *visibility == Visibility::Visible => {
            *visibility = Visibility::Hidden;
        }
        Event::Shell(event) => {
            if let Some(shell) = shell {
                shell.apply(event);
            }
        }
        _ => {}
    }
}

/// `wait_for_layers` waits until the compositor sends an event to one of `apps`, until the
/// repaint time of one of them, or until one of `streams` is readable. `streams` are other
/// connections of the program.
///
/// Call this function only after `next_frame_if_ready` returned `None` for each app, and call
/// no function of an app that sends a request between the two. An event that arrives during a
/// request does not end the wait.
pub fn wait_for_layers<'a>(
    apps: impl IntoIterator<Item = &'a mut LayerApp>,
    other_streams: &[BorrowedFd<'_>],
) -> io::Result<()> {
    let mut fds: Vec<_> = other_streams
        .iter()
        .map(|stream| PollFd::new(stream.as_raw_fd(), PollEvents::IN))
        .collect();
    let mut first_repaint_at: Option<Instant> = None;
    for app in apps {
        // The connection already read an event that arrived during a request, so the
        // descriptors do not show that event.
        if app.poll_frame_due()? {
            app.request_frame();
            return Ok(());
        }
        app.frames.add_poll_fds(&mut fds);
        first_repaint_at = [first_repaint_at, app.frames.repaint_at()]
            .into_iter()
            .flatten()
            .min();
    }
    wait_readable(&mut fds, first_repaint_at)?;
    Ok(())
}
