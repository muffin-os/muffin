//! This module holds the event loop of one egui surface. A window and a layer
//! surface have the same loop.

use std::time::{Duration, Instant};
use std::{fmt, io, mem};

use compositor_protocol::Event;
use compositor_protocol::seat::{ConfigChangedEvent, SeatEvent};
use compositor_protocol::window::WindowEvent;
use egui::{Context, OutputCommand, Pos2, RawInput, Ui, Vec2, ViewportId};

use crate::cursor::take_cursor_shape;
use crate::input::frame_end;
use crate::surface::Surface;
use crate::{InputMapper, MAX_TEXTURE_SIDE, Painter, WindowRect};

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

/// `FrameLoop` holds an egui context with its input and its painter. The owner gives
/// the same surface to each function.
pub(crate) struct FrameLoop {
    ctx: Context,
    painter: Painter,
    mapper: InputMapper,
    start: Instant,
    repaint_at: Option<Instant>,
    event_buffer: Vec<Event>,
    is_config_changed: bool,
}

impl FrameLoop {
    /// The first frame does not wait.
    pub(crate) fn new(surface: &Surface) -> io::Result<Self> {
        Ok(Self {
            ctx: Context::default(),
            painter: Painter::new(surface.device().clone(), surface.texture())?,
            mapper: InputMapper::new(),
            start: Instant::now(),
            repaint_at: Some(Instant::now()),
            event_buffer: Vec::new(),
            is_config_changed: false,
        })
    }

    pub(crate) fn surface_owner(&self) -> &O {
        &self.surface_owner
    }

    pub(crate) fn surface_owner_mut(&mut self) -> &mut O {
        &mut self.surface_owner
    }

    pub(crate) fn surface(&self) -> &Surface {
        self.surface_owner.as_ref()
    }

    pub(crate) fn surface_mut(&mut self) -> &mut Surface {
        self.surface_owner.as_mut()
    }

    pub(crate) fn context(&self) -> &Context {
        &self.ctx
    }

    /// This function returns the serial of the last input of the surface and its popups.
    pub(crate) fn input_serial(&self) -> Option<InputSerial> {
        self.input.last_input().max(self.popups.borrow().last_input)
    }

    pub(crate) fn repaint_at(&self) -> Option<Instant> {
        self.repaint_at
    }

    pub(crate) fn request_frame(&mut self) {
        self.repaint_at = Some(Instant::now());
    }

    pub(crate) fn take_config_changed(&mut self) -> bool {
        let is_changed = mem::take(&mut self.is_config_changed);
        if is_changed {
            self.request_frame();
        }
        is_changed
    }

    /// This function waits for an event or for the repaint time of the last frame.
    /// Then it runs `ui`, draws and presents one frame. It gives each event that is
    /// only for one kind of surface to `on_event` before the frame.
    pub(crate) fn next_frame(
        &mut self,
        on_event: impl FnMut(Event),
        ui: impl FnMut(&mut Ui),
    ) -> io::Result<FrameTimes> {
        if self.pending.is_empty() {
            self.receive_events(surface, on_event)?;
        }
        let end = frame_end(&self.pending);
        for event in &mut self.pending[..end] {
            match event {
                egui::Event::WindowFocused(has_focus) => self.has_focus = *has_focus,
                egui::Event::Paste(text) => *text = surface.clipboard()?,
                _ => {}
            }
        }
        let mut raw_input = self.raw_input(surface.rect());
        raw_input.events.extend(self.pending.drain(..end));
        self.frame(raw_input, surface, ui)
    }

    fn receive_events(
        &mut self,
        surface: &mut Surface,
        mut on_event: impl FnMut(Event),
    ) -> io::Result<()> {
        surface.wait_events(self.repaint_at, &mut self.events)?;
        let mut configured = None;
        for event in self.events.drain(..) {
            match event {
                Event::Window(WindowEvent::Configure(event)) => configured = Some(event),
                Event::Seat(SeatEvent::ConfigChanged(ConfigChangedEvent {})) => {
                    self.is_config_changed = true;
                }
                Event::Seat(event) => self.mapper.map(event, &mut self.pending),
                other => on_event(other),
            }
        }
        if let Some(event) = configured
            && surface.configure(event)?
        {
            self.painter.set_target(surface.texture())?;
        }
        Ok(())
    }

    fn raw_input(&self, rect: WindowRect) -> RawInput {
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

    fn frame(
        &mut self,
        raw_input: RawInput,
        surface: &mut Surface,
        ui: impl FnMut(&mut Ui),
    ) -> io::Result<FrameTimes> {
        let mut times = FrameTimes::default();
        let started = Instant::now();
        let mut output = self.ctx.run_ui(raw_input, ui);
        times.run = started.elapsed();

        for command in output.platform_output.commands.drain(..) {
            if let OutputCommand::CopyText(text) = command {
                surface.set_clipboard(text)?;
            }
        }
        let shape = take_cursor_shape(&self.ctx, output.platform_output.cursor_icon);
        surface.set_cursor(shape)?;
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
        surface.present(fence)?;
        times.present = started.elapsed();
        Ok(times)
    }
}
