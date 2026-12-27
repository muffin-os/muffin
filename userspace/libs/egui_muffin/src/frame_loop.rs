use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{fmt, io, mem};

use compositor_protocol::Event;
use compositor_protocol::seat::{ConfigChangedEvent, InputSerial, SeatEvent};
use compositor_protocol::window::WindowEvent;
use egui::viewport::ViewportIdPair;
use egui::{Context, FullOutput, OutputCommand, RawInput, Ui, ViewportId};
use gfx::backend::virtio::VirtioQueue;
use kernel_abi::PollFd;

use crate::cursor::{cursor_shape, take_progress_request};
use crate::popup::{Popups, run_popup_viewport, run_ui_code_with_popups};
use crate::surface::{Surface, wait_readable};
use crate::textures::TextureChangesOfAllPasses;
use crate::viewport::ViewportInput;
use crate::{Painter, WindowRect};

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

/// `Frame` is the result of the UI code for one frame that is not on the screen yet.
pub(crate) struct Frame {
    output: FullOutput,
    pub(crate) times: FrameTimes,
}

impl Frame {
    fn append_run(&mut self, later: Self) {
        self.output.append(later.output);
        self.times.run += later.times.run;
    }
}

pub(crate) struct FrameLoop<O> {
    surface_owner: O,
    ctx: Context,
    painter: Painter,
    input: ViewportInput,
    popups: Rc<RefCell<Popups>>,
    start: Instant,
    repaint_at: Option<Instant>,
    event_buffer: Vec<Event>,
    is_config_changed: bool,
}

impl<O: AsRef<Surface> + AsMut<Surface>> FrameLoop<O> {
    pub(crate) fn new(surface_owner: O) -> io::Result<Self> {
        Context::set_immediate_viewport_renderer(run_popup_viewport);
        let ctx = Context::default();
        ctx.add_plugin(TextureChangesOfAllPasses::default());
        let surface = surface_owner.as_ref();
        Ok(Self {
            ctx,
            painter: Painter::new(surface.device().clone(), surface.texture())?,
            input: ViewportInput::default(),
            popups: Rc::new(RefCell::new(Popups::new(surface))),
            surface_owner,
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

    pub(crate) fn last_input_serial(&self) -> Option<InputSerial> {
        let popups = self.popups.borrow();
        self.input
            .last_input_serial()
            .max(popups.last_input_serial())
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

    pub(crate) fn next_frame(
        &mut self,
        on_event: impl FnMut(Event),
        ui: impl FnMut(&mut Ui),
    ) -> io::Result<FrameTimes> {
        if !self.has_pending_input() {
            self.receive_events(surface, on_event)?;
        }
        self.frame_with_input(surface, ui)
    }

    /// This function works as `next_frame` does, but it does not wait. It returns `None`
    /// when no event arrived, no input of an earlier wait remains, and the repaint time of
    /// the last frame is later.
    pub(crate) fn next_frame_if_ready(
        &mut self,
        mut on_event: impl FnMut(Event),
        ui: impl FnMut(&mut Ui),
    ) -> io::Result<Option<FrameTimes>> {
        let is_repaint_time = self.repaint_at.is_some_and(|at| at <= Instant::now());
        let is_ready = self.has_pending_input()
            || self.receive_arrived_events(surface, &mut on_event)?
            || is_repaint_time;
        if !is_ready {
            return Ok(None);
        }
        self.frame_with_input(surface, ui).map(Some)
    }

    pub(crate) fn add_poll_fds(&self, fds: &mut Vec<PollFd>) {
        fds.push(self.surface().poll_fd());
        fds.extend(self.popups.borrow().poll_fds());
    }

    /// This function runs one frame with the input that arrived.
    fn frame_with_input(
        &mut self,
        surface: &mut Surface,
        ui: impl FnMut(&mut Ui),
    ) -> io::Result<FrameTimes> {
        let seconds = self.start.elapsed().as_secs_f64();
        let raw_input = self
            .input
            .take_frame(ViewportIdPair::ROOT, surface, since_start)?;
        self.popups.borrow_mut().start_frame(since_start)?;
        Ok(self.run_ui(raw_input, ui))
    }

    /// This function runs `ui` again for `frame`, without an event and with the place that
    /// the surface has now. The screen shows only the shapes of this pass.
    pub(crate) fn run_again(&self, frame: &mut Frame, surface: &Surface, ui: impl FnMut(&mut Ui)) {
        let seconds = self.start.elapsed().as_secs_f64();
        let raw_input = self
            .input
            .frame_without_events(ViewportIdPair::ROOT, surface, seconds);
        let Frame { output, times } = self.run_ui(raw_input, ui);
        frame.output.append(output);
        frame.times.run += times.run;
    }

    fn run_ui(&self, raw_input: RawInput, mut ui: impl FnMut(&mut Ui)) -> Frame {
        let started = Instant::now();
        let output = popup::run_with(&self.popups, || {
            self.ctx.run_ui(raw_input, |root| {
                self.popups.borrow_mut().start_pass();
                ui(root);
            })
        });
        let times = FrameTimes {
            run: started.elapsed(),
            ..FrameTimes::default()
        };
        Frame { output, times }
    }

    fn has_pending_input(&self) -> bool {
        self.input.has_pending() || self.popups.borrow().has_pending_input()
    }

    fn receive_events(&mut self, on_event: &mut impl FnMut(Event)) -> io::Result<bool> {
        let mut has_events = self.receive_surface_events(on_event)?;
        has_events |= self.popups.borrow_mut().receive_events()?;
        if self.popups.borrow().has_popup_closed_by_compositor() {
            // The keyboard goes back to the parent when its menu closes, but the focus event can
            // arrive after our first read. If the frame runs without it, the parent loses its
            // focused look for one frame. The compositor sends it before the event of the closed
            // popup, so a second read always finds it.
            self.receive_surface_events(on_event)?;
        }
        if !self.popups.borrow().has_open_menu_on(ViewportId::ROOT) {
            self.input.end_focus_kept_below_menu();
        }
        Ok(has_events || self.has_pending_input())
    }

    pub(crate) fn receive_surface_events(
        &mut self,
        on_event: &mut impl FnMut(Event),
    ) -> io::Result<bool> {
        let has_open_menu = self.popups.borrow().has_open_menu_on(ViewportId::ROOT);
        let surface = self.surface_owner.as_mut();
        let mut events = mem::take(&mut self.event_buffer);
        surface.receive_events_and_answer_pings(&mut events)?;
        let has_events = !events.is_empty();
        let mut last_configure = None;
        let mut origin = surface.rect().screen_origin();
        for event in events.drain(..) {
            match event {
                Event::Window(WindowEvent::Configure(event)) => {
                    let new_origin = WindowRect::from(event).screen_origin();
                    self.input.move_surface(origin, new_origin);
                    origin = new_origin;
                    last_configure = Some(event);
                }
                Event::Seat(SeatEvent::ConfigChanged(ConfigChangedEvent {})) => {
                    self.is_config_changed = true;
                }
                Event::Seat(event) => self.input.push(event, has_open_menu),
                other => on_event(other),
            }
        }
        self.event_buffer = events;
        if let Some(event) = last_configure
            && surface.configure(event)?
        {
            self.painter.set_target(surface.texture())?;
        }
        Ok(has_events)
    }

    /// This function draws `frame` and presents the surface and its popups.
    pub(crate) fn show(&mut self, surface: &mut Surface, frame: Frame) -> io::Result<FrameTimes> {
        let Frame { output, mut times } = frame;
        let mut popups = self.popups.borrow_mut();
        let mut textures = TextureChangesOfAllPasses::take(&self.ctx);
        let started = Instant::now();
        self.painter.set_textures(&mut textures)?;
        times.paint += started.elapsed();
        popups.take_show_error()?;
        popups.close_popups_not_shown_in_last_pass(&mut self.input)?;
        self.repaint_at = output
            .viewport_output
            .values()
            .map(|viewport| viewport.repaint_delay)
            .min()
            .and_then(|delay| Instant::now().checked_add(delay));

        let mut presenter = Presenter {
            is_progress_requested: take_progress_request(&self.ctx),
            ctx: &self.ctx,
            painter: &mut self.painter,
            times,
        };
        presenter.present(self.surface_owner.as_mut(), None, output)?;
        popups.present(&mut presenter)?;
        let times = presenter.times;
        self.painter.free_textures(&mut textures);
        Ok(times)
    }
}

pub(crate) struct Presenter<'a> {
    ctx: &'a Context,
    painter: &'a mut Painter,
    is_progress_requested: bool,
    times: FrameTimes,
}

impl Presenter<'_> {
    pub(crate) fn present(
        &mut self,
        surface: &mut Surface,
        popup_queue: Option<&mut VirtioQueue>,
        output: FullOutput,
    ) -> io::Result<()> {
        for command in output.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                surface.set_clipboard(text)?;
            }
        }
        surface.set_cursor(cursor_shape(
            self.is_progress_requested,
            output.platform_output.cursor_icon,
        ))?;

        let started = Instant::now();
        let ppp = output.pixels_per_point;
        let primitives = self.ctx.tessellate(output.shapes, ppp);
        self.times.tessellate += started.elapsed();

        let started = Instant::now();
        let clear = self.ctx.global_style().visuals.panel_fill;
        let fence = match popup_queue {
            Some(queue) => self
                .painter
                .draw_with_queue(queue, ppp, &primitives, clear)?,
            None => self.painter.draw(ppp, &primitives, clear)?,
        };
        self.times.paint += started.elapsed();

        let started = Instant::now();
        surface.present(fence)?;
        self.times.present += started.elapsed();
        Ok(())
    }
}
