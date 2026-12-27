//! This module holds the event loop of one egui window.

use std::time::{Duration, Instant};
use std::{fmt, io, mem};

use compositor_protocol::Event;
use compositor_protocol::seat::{ConfigChangedEvent, SeatEvent};
use compositor_protocol::window::{CloseRequestedEvent, WindowCommand, WindowEvent};
use egui::{Context, OutputCommand, Pos2, RawInput, Ui, Vec2, ViewportId};

use crate::cursor::take_cursor_shape;
use crate::input::frame_end;
use crate::{
    InputMapper, MAX_TEXTURE_SIDE, Painter, Window, WindowOptions, WindowRect, screen_size,
};

/// `FrameTimes` holds the time of each step of one frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameTimes {
    /// This is the time of `Context::run_ui`, which also runs the app code.
    pub run: Duration,
    pub tessellate: Duration,
    /// This is the time of the texture uploads, the buffer writes and the virgl submit.
    pub paint: Duration,
    /// This is the time of the `Damage` and `Finish` round trips to the compositor.
    pub present: Duration,
}

impl FrameTimes {
    pub fn total(&self) -> Duration {
        self.run + self.tessellate + self.paint + self.present
    }
}

/// This implementation writes the times in microseconds, for example
/// `total=900us run=500us tessellate=100us paint=200us present=100us`.
impl fmt::Display for FrameTimes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "total={}us run={}us tessellate={}us paint={}us present={}us",
            self.total().as_micros(),
            self.run.as_micros(),
            self.tessellate.as_micros(),
            self.paint.as_micros(),
            self.present.as_micros(),
        )
    }
}

/// `App` runs an egui context in one compositor window. The cursor above the
/// window has the shape that agrees with the cursor icon of egui. The UI code
/// asks for the shape `progress` with [`crate::request_progress_cursor`].
pub struct App {
    ctx: Context,
    window: Window,
    painter: Painter,
    mapper: InputMapper,
    start: Instant,
    /// This is the time of the next frame without an event. With `None`, the app
    /// waits for an event without a limit.
    repaint_at: Option<Instant>,
    events: Vec<Event>,
    /// These are the mapped events that the next frames get before the next wait.
    pending: Vec<egui::Event>,
    /// This is the window focus after the events of the last frame.
    has_focus: bool,
    is_close_requested: bool,
    is_config_changed: bool,
}

impl App {
    /// `App::open` opens a window that prefers a size of `width` by `height`
    /// pixels. The first frame does not wait.
    pub fn open(width: u32, height: u32) -> io::Result<Self> {
        Self::open_with(WindowOptions::new(width, height))
    }

    /// `App::open_for_screen` opens the window as [`App::open`] does. `size`
    /// gets the screen width and height and returns the width and the height
    /// that the window prefers.
    pub fn open_for_screen(size: impl FnOnce(u32, u32) -> (u32, u32)) -> io::Result<Self> {
        let (screen_width, screen_height) = screen_size()?;
        let (width, height) = size(screen_width, screen_height);
        Self::open(width, height)
    }

    /// `App::open_with` opens the window as [`App::open`] does. The compositor
    /// decides the size of the window, and [`App::window_rect`] gives it.
    pub fn open_with(options: WindowOptions) -> io::Result<Self> {
        let window = Window::open(options)?;
        let painter = Painter::new(window.device().clone(), window.texture())?;
        Ok(Self {
            ctx: Context::default(),
            window,
            painter,
            mapper: InputMapper::new(),
            start: Instant::now(),
            repaint_at: Some(Instant::now()),
            events: Vec::new(),
            pending: Vec::new(),
            has_focus: false,
            is_close_requested: false,
            is_config_changed: false,
        })
    }

    pub fn context(&self) -> &Context {
        &self.ctx
    }

    /// `App::window_rect` returns the place of the window on the screen in the
    /// last frame. The compositor can change it before each frame.
    pub fn window_rect(&self) -> WindowRect {
        self.window.surface().rect()
    }

    /// `App::screen_origin` returns the screen position of the top-left corner
    /// of the content of the window, in display pixels. The app adds it to a
    /// position in the content to report where a part is on the screen.
    pub fn screen_origin(&self) -> Pos2 {
        self.window.surface().rect().to_screen(Pos2::ZERO)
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
        self.window.set_full_screen(is_full_screen)
    }

    /// Returns `true` when the user asked to close the window during the wait of the last frame.
    /// The window stays open until the app drops the `App`, so an app can ignore the request.
    pub fn close_requested(&self) -> bool {
        self.is_close_requested
    }

    /// `App::take_requested_command` returns the [`WindowCommand::id`] of the oldest command
    /// that the user started in a system client, for example in the launcher. It returns each
    /// command one time. The app does the command as if the user started it in the window.
    /// The next frame then does not wait, so that it can show the result.
    pub fn take_requested_command(&mut self) -> Option<String> {
        let command = self.requested_commands.pop_front()?;
        self.frames.skip_wait();
        Some(command)
    }

    /// Returns `true` one time after the settings or the theme changed. The next frame then does
    /// not wait, so that it can show the change.
    pub fn take_config_changed(&mut self) -> bool {
        let is_changed = mem::take(&mut self.is_config_changed);
        if is_changed {
            self.repaint_at = Some(Instant::now());
        }
        is_changed
    }

    /// Waits for an event of the compositor or for the repaint time of the last frame. Then it
    /// runs `ui`, and draws and shows one frame. The first frame does not wait. `ui` can run more
    /// than one time for a frame.
    pub fn next_frame(&mut self, ui: impl FnMut(&mut Ui)) -> io::Result<FrameTimes> {
        self.is_close_requested = false;
        if self.pending.is_empty() {
            self.receive_events()?;
        }
        let end = frame_end(&self.pending);
        for event in &mut self.pending[..end] {
            match event {
                egui::Event::WindowFocused(has_focus) => self.has_focus = *has_focus,
                egui::Event::Paste(text) => *text = self.window.clipboard()?,
                _ => {}
            }
        }
        let mut raw_input = self.raw_input();
        raw_input.events.extend(self.pending.drain(..end));
        self.frame(raw_input, ui)
    }

    fn receive_events(&mut self) -> io::Result<()> {
        self.window.wait_events(self.repaint_at, &mut self.events)?;
        let mut configured = None;
        for event in self.events.drain(..) {
            match event {
                Event::Window(WindowEvent::Configure(event)) => configured = Some(event),
                Event::Window(WindowEvent::CloseRequested(CloseRequestedEvent {})) => {
                    self.is_close_requested = true;
                }
                // `Window` answers it.
                Event::Window(WindowEvent::Ping(_)) => {}
                Event::Seat(SeatEvent::ConfigChanged(ConfigChangedEvent {})) => {
                    self.is_config_changed = true;
                }
                Event::Seat(event) => self.mapper.map(event, &mut self.pending),
            }
        }
        if let Some(event) = configured
            && self.window.configure(event)?
        {
            self.painter.set_target(self.window.texture())?;
        }
        Ok(())
    }

    fn raw_input(&self) -> RawInput {
        let rect = self.window.rect();
        let size = Vec2::new(rect.width as f32, rect.height as f32);
        let mut raw_input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)),
            max_texture_side: Some(MAX_TEXTURE_SIDE),
            time: Some(self.start.elapsed().as_secs_f64()),
            focused: self.has_focus,
            ..RawInput::default()
        };
        if let Some(viewport) = raw_input.viewports.get_mut(&ViewportId::ROOT) {
            // No DPI value reaches userspace.
            viewport.native_pixels_per_point = Some(1.0);
            viewport.focused = Some(self.has_focus);
        }
        raw_input
    }

    fn frame(&mut self, raw_input: RawInput, ui: impl FnMut(&mut Ui)) -> io::Result<FrameTimes> {
        let mut times = FrameTimes::default();
        let started = Instant::now();
        let mut output = self.ctx.run_ui(raw_input, ui);
        times.run = started.elapsed();

        for command in output.platform_output.commands.drain(..) {
            if let OutputCommand::CopyText(text) = command {
                self.window.set_clipboard(text)?;
            }
        }
        let shape = take_cursor_shape(&self.ctx, output.platform_output.cursor_icon);
        self.window.set_cursor(shape)?;
        let repaint_delay = output
            .viewport_output
            .get(&ViewportId::ROOT)
            .map_or(Duration::MAX, |viewport| viewport.repaint_delay);
        self.repaint_at = Instant::now().checked_add(repaint_delay);

        let started = Instant::now();
        let ppp = output.pixels_per_point;
        let primitives = self.ctx.tessellate(mem::take(&mut output.shapes), ppp);
        times.tessellate = started.elapsed();

        let started = Instant::now();
        let clear = self.ctx.global_style().visuals.panel_fill;
        let fence = self
            .painter
            .paint(ppp, &primitives, &mut output.textures_delta, clear)?;
        times.paint = started.elapsed();

        let started = Instant::now();
        self.window.present(fence)?;
        times.present = started.elapsed();
        Ok(times)
    }
}
