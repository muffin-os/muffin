//! This module holds the event loop of one egui window.

use std::time::{Duration, Instant};
use std::{fmt, io};

use egui::{Context, OutputCommand, Pos2, RawInput, Ui, Vec2, ViewportId};
use libinput::DeviceEvent;

use crate::input::frame_end;
use crate::{InputMapper, InputSource, MAX_TEXTURE_SIDE, Painter, Window, WindowRect};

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

/// `App` runs an egui context in one compositor window.
pub struct App {
    ctx: Context,
    window: Window,
    painter: Painter,
    input: InputSource,
    mapper: InputMapper,
    start: Instant,
    /// This is the time of the next frame without input. With `None`, the app
    /// waits for input without a limit.
    repaint_at: Option<Instant>,
    events: Vec<DeviceEvent>,
    /// These are the mapped events that the next frames get before the next wait.
    pending: Vec<egui::Event>,
}

impl App {
    /// `App::open` opens a window of `width` by `height` pixels in the center
    /// of the screen, and it opens the input devices. The first frame does not
    /// wait. The function starts the two input threads of
    /// [`InputSource::open`]. The drop of the `App` does not stop them.
    pub fn open(width: u32, height: u32) -> io::Result<Self> {
        Self::open_for_screen(|_, _| (width, height))
    }

    /// `App::open_for_screen` opens the window and the input devices as
    /// [`App::open`] does. `size` gets the screen width and height and returns
    /// the window width and height. The function starts the two input threads
    /// of [`InputSource::open`]. The drop of the `App` does not stop them.
    pub fn open_for_screen(size: impl FnOnce(u32, u32) -> (u32, u32)) -> io::Result<Self> {
        let window = Window::open(size)?;
        let painter = Painter::new(window.device().clone(), window.texture())?;
        let input = InputSource::open()?;
        let (screen_width, screen_height) = window.screen_size();
        let mapper = InputMapper::new(window.rect(), screen_width, screen_height);
        Ok(Self {
            ctx: Context::default(),
            window,
            painter,
            input,
            mapper,
            start: Instant::now(),
            repaint_at: Some(Instant::now()),
            events: Vec::new(),
            pending: Vec::new(),
        })
    }

    pub fn context(&self) -> &Context {
        &self.ctx
    }

    pub fn window_rect(&self) -> WindowRect {
        self.window.rect()
    }

    /// `App::next_frame` waits for input or for the repaint time of the last
    /// frame. Then it runs `ui`, draws and shows one frame. The wait does not
    /// use the CPU. When input of an earlier wait remains, the frame does
    /// not wait.
    pub fn next_frame(&mut self, ui: impl FnMut(&mut Ui)) -> io::Result<FrameTimes> {
        if self.pending.is_empty() {
            let timeout = self
                .repaint_at
                .map(|at| at.saturating_duration_since(Instant::now()));
            self.input.wait(timeout, &mut self.events)?;
            for event in self.events.drain(..) {
                self.mapper.map(event.event, &mut self.pending);
            }
        }
        let mut raw_input = self.raw_input();
        let end = frame_end(&self.pending);
        raw_input.events.extend(self.pending.drain(..end));
        self.frame(raw_input, ui)
    }

    fn raw_input(&self) -> RawInput {
        let rect = self.window.rect();
        let size = Vec2::new(rect.width as f32, rect.height as f32);
        let mut raw_input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)),
            max_texture_side: Some(MAX_TEXTURE_SIDE),
            time: Some(self.start.elapsed().as_secs_f64()),
            focused: true,
            ..RawInput::default()
        };
        if let Some(viewport) = raw_input.viewports.get_mut(&ViewportId::ROOT) {
            // No DPI value reaches userspace.
            viewport.native_pixels_per_point = Some(1.0);
            viewport.focused = Some(true);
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
                self.mapper.set_clipboard(text);
            }
        }
        let repaint_delay = output
            .viewport_output
            .get(&ViewportId::ROOT)
            .map_or(Duration::MAX, |viewport| viewport.repaint_delay);
        self.repaint_at = Instant::now().checked_add(repaint_delay);

        let started = Instant::now();
        let ppp = output.pixels_per_point;
        let primitives = self.ctx.tessellate(std::mem::take(&mut output.shapes), ppp);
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
