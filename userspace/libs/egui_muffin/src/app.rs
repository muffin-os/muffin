use std::collections::VecDeque;
use std::io;

use compositor_protocol::Event;
use compositor_protocol::layer::{ActivateEvent, LayerRole};
use compositor_protocol::seat::InputSerial;
use compositor_protocol::window::{
    CloseRequestedEvent, CommandRequestedEvent, WindowCommand, WindowEvent,
};
use egui::{Context, Ui};

use crate::frame_loop::FrameLoop;
use crate::{FrameTimes, Window, WindowOptions, WindowRect};

/// `App` runs an egui context in one compositor window. The cursor above the window follows the
/// cursor icon of egui. The UI code shows a menu or a tooltip with [`Popup`](crate::Popup).
pub struct App {
    frames: FrameLoop<Window>,
    is_close_requested: bool,
    requested_command_ids: VecDeque<String>,
    last_command_input: Option<InputSerial>,
}

impl App {
    /// Opens a window with [`WindowOptions::default`].
    pub fn open() -> io::Result<Self> {
        Self::open_with(WindowOptions::default())
    }

    /// The first window of the program gets the focus. A later window does not take the focus
    /// from a different window. For a window that the user asked for, use
    /// [`App::open_for_input`].
    pub fn open_with(options: WindowOptions) -> io::Result<Self> {
        Self::with_window(Window::open(options)?)
    }

    /// The window is the answer to `input`, for example to a press on a button, and gets the
    /// focus. The app takes `input` from [`App::last_input_serial`] of the window that got it.
    pub fn open_for_input(options: WindowOptions, input: InputSerial) -> io::Result<Self> {
        Self::with_window(Window::open_for_input(options, input)?)
    }

    fn with_window(window: Window) -> io::Result<Self> {
        Ok(Self {
            frames: FrameLoop::new(window)?,
            is_close_requested: false,
            requested_command_ids: VecDeque::new(),
            last_command_input: None,
        })
    }

    /// The last input is a key event or a button event of the window or its popups, or the
    /// input that started a command of [`App::take_requested_command_id`]. The result is `None`
    /// before the first input.
    pub fn last_input_serial(&self) -> Option<InputSerial> {
        self.frames.last_input_serial().max(self.last_command_input)
    }

    pub fn context(&self) -> &Context {
        self.frames.context()
    }

    /// `App::window_rect` returns the place of the window on the screen in the
    /// last frame. The compositor can change it before each frame.
    pub fn window_rect(&self) -> WindowRect {
        self.frames.surface().rect()
    }

    /// `App::screen_origin` returns the screen position of the top-left corner
    /// of the content of the window, in display pixels. The app adds it to a
    /// position in the content to report where a part is on the screen.
    pub fn screen_origin(&self) -> Pos2 {
        self.window_rect().screen_origin()
    }

    /// Sends only a change, so an app can call it for each frame.
    pub fn set_title(&mut self, title: &str, has_unsaved_changes: bool) -> io::Result<()> {
        self.frames
            .surface_owner_mut()
            .set_title(title, has_unsaved_changes)
    }

    /// `commands` replace all earlier commands of the window. The function sends only a change,
    /// as [`App::set_title`] does.
    pub fn set_commands(&mut self, commands: Vec<WindowCommand>) -> io::Result<()> {
        self.frames.surface_owner_mut().set_commands(commands)
    }

    /// `App::set_full_screen` starts or ends the full screen of the window. In the full
    /// screen, the window covers the screen and the menu bar. A start has no effect when the
    /// window does not have the focus of its workspace. The full screen also ends when a
    /// different window of the workspace gets the focus, when the window moves to a
    /// different workspace, with the shortcut that fills the workspace, and with the shortcut
    /// that moves the focus to the menu bar.
    /// [`App::window_rect`] shows the change after a later frame.
    pub fn set_full_screen(&mut self, is_full_screen: bool) -> io::Result<()> {
        self.frames
            .surface_owner_mut()
            .set_full_screen(is_full_screen)
    }

    /// Returns `true` when the user asked to close the window during the wait of the last frame.
    /// The window stays open until the app drops the `App`, so an app can ignore the request.
    pub fn close_requested(&self) -> bool {
        self.is_close_requested
    }

    /// Takes the oldest command that the user started in a system client, for example in the
    /// launcher. The next frame then does not wait, so that it can show the result of the
    /// command.
    pub fn take_requested_command_id(&mut self) -> Option<String> {
        let id = self.requested_command_ids.pop_front()?;
        self.frames.request_frame();
        Some(id)
    }

    /// Returns `true` one time after the settings or the theme changed. The next frame then does
    /// not wait, so that it can show the change.
    pub fn take_config_changed(&mut self) -> bool {
        self.frames.take_config_changed()
    }

    /// The call has no effect when no program has a layer surface with the role `role`, or when
    /// a window in the full screen covers that surface.
    pub fn activate_role(&mut self, role: LayerRole, activation: ActivateEvent) -> io::Result<()> {
        self.frames.surface_mut().activate_role(role, activation)
    }

    /// Waits for an event of the compositor or for the repaint time of the last frame. Then it
    /// runs `ui`, and draws and shows one frame. The first frame does not wait. `ui` can run more
    /// than one time for a frame.
    pub fn next_frame(&mut self, ui: impl FnMut(&mut Ui)) -> io::Result<FrameTimes> {
        self.is_close_requested = false;
        let on_event = |event| match event {
            Event::Window(WindowEvent::CloseRequested(CloseRequestedEvent {})) => {
                self.is_close_requested = true;
            }
            Event::Window(WindowEvent::CommandRequested(CommandRequestedEvent {
                command_id,
                input,
            })) => {
                self.requested_command_ids.push_back(command_id);
                self.last_command_input = input;
            }
            _ => {}
        };
        self.frames.next_frame(on_event, ui)
    }
}
