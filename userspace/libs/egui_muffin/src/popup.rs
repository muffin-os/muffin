use std::cell::RefCell;
use std::num::NonZeroUsize;
use std::rc::Rc;
use std::time::Duration;
use std::{io, mem};

use compositor_protocol::popup::{
    AnchorRect, ClosedEvent, OpenPopupRequest, OpenPopupResponse, PopupEvent, PopupKind,
    PopupPlacement, PopupRequest, PopupResponse, SetPopupPlacementRequest,
    SetPopupPlacementResponse, Side,
};
use compositor_protocol::window::{
    DestroyRequest, DestroyResponse, WindowEvent, WindowRequest, WindowResponse,
};
use compositor_protocol::{Connection, Event};
use egui::viewport::{ImmediateViewport, ViewportIdPair};
use egui::{Context, FullOutput, Id, Rect, Ui, Vec2, ViewportBuilder, ViewportId};
use gfx::backend::virtio::{VirtioDevice, VirtioQueue};
use kernel_abi::PollFd;

use crate::WindowRect;
use crate::frame_loop::Presenter;
use crate::surface::{Surface, call, call_popup, surface_id, unexpected};
use crate::type_ahead::type_ahead_for_parent;
use crate::viewport::ViewportInput;

thread_local! {
    static POPUPS_OF_RUNNING_UI_CODE: RefCell<Option<Rc<RefCell<Popups>>>> =
        const { RefCell::new(None) };
}

/// `Popup` is a surface next to a rectangle of its parent, for example a menu or a
/// tooltip. It can extend out of the parent, and the compositor keeps it on the screen.
///
/// The UI code calls [`Popup::show`] in each frame in which the popup is open. A frame without
/// the call closes the popup.
///
/// ```ignore
/// app.next_frame(|ui| {
///     let title = ui.button("File");
///     is_open |= title.is_pointer_button_down_on();
///     if is_open {
///         let menu = Popup {
///             id: ui.id().with("menu"),
///             kind: PopupKind::Menu,
///             anchor_px: title.rect * ui.ctx().pixels_per_point(),
///             side: Side::Below,
///             gap_px: 0,
///             size_px: vec2(200.0, 120.0),
///         };
///         is_open = menu.show(ui.ctx(), |ui| items(ui)).is_some();
///     }
/// })?;
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Popup {
    /// The id must be the same in each frame in which the popup is open.
    pub id: Id,
    pub kind: PopupKind,
    /// The popup is next to this rectangle of the parent.
    pub anchor_px: Rect,
    pub side: Side,
    pub gap_px: u32,
    /// The compositor makes a popup that is larger than the screen smaller.
    pub size_px: Vec2,
}

#[derive(Debug, Clone, Copy)]
pub struct PopupOutput<R> {
    pub inner: R,
    /// This is the place of the popup on the screen. A new placement of this frame changes it in
    /// a later frame.
    pub rect: WindowRect,
}

impl Popup {
    /// Opens the popup when it is not open, and runs `contents` in its full area. `ctx` is the
    /// context of the parent, which can be a different popup.
    ///
    /// The result is `None` when the compositor closed the popup, for example because the user
    /// pressed outside or because the parent is hidden. The owner must then stop its calls,
    /// because a call in the next frame opens a new popup. The result is also `None` after a
    /// failed request to the compositor. The `next_frame` of the app then returns the error.
    ///
    /// The compositor does not close a popup at Esc. `contents` gets the key, and the owner
    /// stops its calls. The parent then gets the later keys.
    ///
    /// While a [`PopupKind::Menu`] is open, its parent keeps the focus, but it gets no key.
    ///
    /// # Panics
    ///
    /// The function panics outside the UI code of [`App::next_frame`] and
    /// [`LayerApp::next_frame`].
    ///
    /// [`App::next_frame`]: crate::App::next_frame
    /// [`LayerApp::next_frame`]: crate::LayerApp::next_frame
    pub fn show<R>(
        &self,
        ctx: &Context,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> Option<PopupOutput<R>> {
        let popups = popups_of_running_ui_code();
        let rect = popups.borrow_mut().prepare_pass(self, ctx.viewport_id())?;

        let mut contents = Some(contents);
        let mut inner = None;
        ctx.set_embed_viewports(false);
        ctx.show_viewport_immediate(self.viewport_id(), ViewportBuilder::default(), |ui, _| {
            if let Some(contents) = contents.take() {
                inner = Some(contents(ui));
            }
        });
        inner.map(|inner| PopupOutput { inner, rect })
    }

    fn viewport_id(&self) -> ViewportId {
        ViewportId(self.id)
    }

    fn placement(&self) -> PopupPlacement {
        let anchor = Rect::from_min_max(self.anchor_px.min.round(), self.anchor_px.max.round());
        PopupPlacement {
            anchor: AnchorRect {
                x: anchor.min.x as i32,
                y: anchor.min.y as i32,
                width: anchor.width() as u32,
                height: anchor.height() as u32,
            },
            side: self.side,
            gap: self.gap_px,
            width: self.size_px.x.ceil() as u32,
            height: self.size_px.y.ceil() as u32,
        }
    }
}

fn popups_of_running_ui_code() -> Rc<RefCell<Popups>> {
    POPUPS_OF_RUNNING_UI_CODE
        .with_borrow(Clone::clone)
        .expect("only the UI code of an app shows a popup")
}

pub(crate) fn run_ui_code_with_popups<R>(
    popups: &Rc<RefCell<Popups>>,
    run_ui_code: impl FnOnce() -> R,
) -> R {
    POPUPS_OF_RUNNING_UI_CODE.set(Some(popups.clone()));
    let result = run_ui_code();
    POPUPS_OF_RUNNING_UI_CODE.set(None);
    result
}

pub(crate) fn run_popup_viewport(ctx: &Context, mut viewport: ImmediateViewport<'_>) {
    // Only the viewport of `Popup::show` has a surface. egui must embed each other viewport.
    ctx.set_embed_viewports(true);
    let id = viewport.ids.this;
    let popups = popups_of_running_ui_code();
    let raw_input = popups.borrow_mut().popup_mut(id).frame_input.take();
    // `Popup::show` can run the UI code of the popup only one time. When the code asks for a
    // second pass, we ask for a second pass of the parent, which calls `Popup::show` again.
    let max_passes =
        ctx.options_mut(|options| mem::replace(&mut options.max_passes, NonZeroUsize::MIN));
    let output = ctx.run_ui(raw_input, |ui| (viewport.viewport_ui_cb)(ui));
    ctx.options_mut(|options| options.max_passes = max_passes);
    if output.platform_output.requested_discard() {
        ctx.request_discard("a popup needs a second pass");
    }
    popups.borrow_mut().add_output(id, output);
}

struct OpenPopup {
    ids: ViewportIdPair,
    kind: PopupKind,
    placement: PopupPlacement,
    surface: Surface,
    render_queue: VirtioQueue,
    input: ViewportInput,
    /// This is the input of the current frame. The first pass of the frame takes its
    /// events.
    raw_input: egui::RawInput,
    /// This is the result of the current frame. The textures are in
    /// [`Popups::textures`].
    pub(crate) output: Option<FullOutput>,
    /// The UI code showed the popup in the last pass.
    is_shown: bool,
    /// The compositor closed the popup.
    is_closed: bool,
}

impl OpenPopup {
    fn open(
        popup: &Popup,
        parent: ViewportId,
        parent_connection: &RefCell<Connection>,
        device: Rc<VirtioDevice>,
        since_start: Duration,
    ) -> io::Result<Self> {
        let placement = popup.placement();
        let parent_surface = surface_id(&mut parent_connection.borrow_mut())?;
        let mut connection = Connection::open()?;
        let request = PopupRequest::OpenPopup(OpenPopupRequest {
            parent: parent_surface,
            kind: popup.kind,
            placement,
        });
        match call_popup(&mut connection, request)? {
            PopupResponse::OpenPopup(OpenPopupResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        let surface = Surface::with_device(connection, device)?;
        let mut open = Self {
            ids: ViewportIdPair::from_self_and_parent(popup.viewport_id(), parent),
            kind: popup.kind,
            placement,
            render_queue: surface.new_render_queue()?,
            surface,
            input: ViewportInput::default(),
            frame_input: egui::RawInput::default(),
            frame_output: None,
            was_shown_in_last_pass: false,
            was_closed_by_compositor: false,
        };
        // The compositor already gave the focus to a menu. Without this read, the first frame
        // of the menu does not have the focus.
        open.receive_events(false)?;
        open.start_frame(since_start)?;
        Ok(open)
    }

    fn receive_events(&mut self, has_open_child_menu: bool) -> io::Result<bool> {
        let mut events = Vec::new();
        self.surface.receive_events_and_answer_pings(&mut events)?;
        let has_events = !events.is_empty();
        let mut last_configure = None;
        for event in events {
            match event {
                Event::Window(WindowEvent::Configure(event)) => last_configure = Some(event),
                Event::Popup(PopupEvent::Closed(ClosedEvent {})) => {
                    self.was_closed_by_compositor = true;
                }
                Event::Seat(event) => self.input.push(event, has_open_child_menu),
                Event::Window(_) | Event::Layer(_) | Event::Shell(_) => {}
            }
        }
        if let Some(event) = last_configure
            && self.surface.configure(event)?
        {
            self.render_queue = self.surface.new_render_queue()?;
        }
        if !has_open_child_menu {
            self.input.end_focus_kept_below_menu();
        }
        Ok(has_events)
    }

    fn start_frame(&mut self, since_start: Duration) -> io::Result<()> {
        self.frame_input = self
            .input
            .take_frame(self.ids, &mut self.surface, since_start)?;
        self.frame_output = None;
        Ok(())
    }

    fn is_open_menu_on(&self, parent: ViewportId) -> bool {
        self.ids.parent == parent && self.kind == PopupKind::Menu && !self.was_closed_by_compositor
    }

    fn show_in_pass(&mut self) -> Option<WindowRect> {
        if self.was_closed_by_compositor {
            return None;
        }
        self.was_shown_in_last_pass = true;
        Some(self.surface.rect())
    }

    fn present(&mut self, presenter: &mut Presenter<'_>) -> io::Result<()> {
        match self.frame_output.take() {
            Some(output) => {
                presenter.present(&mut self.surface, Some(&mut self.render_queue), output)
            }
            None => Ok(()),
        }
    }

    fn set_placement(&mut self, placement: PopupPlacement) -> io::Result<()> {
        if self.placement == placement {
            return Ok(());
        }
        let request = PopupRequest::SetPopupPlacement(SetPopupPlacementRequest { placement });
        match call_popup(&mut self.surface.connection_mut(), request)? {
            PopupResponse::SetPopupPlacement(SetPopupPlacementResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        self.placement = placement;
        Ok(())
    }

    fn close_and_take_keys_for_parent(mut self) -> io::Result<Vec<egui::Event>> {
        let request = WindowRequest::Destroy(DestroyRequest {});
        match call(&mut self.surface.connection_mut(), request)? {
            WindowResponse::Destroy(DestroyResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        // The compositor sends the keys to the popup until it answers `Destroy`.
        self.receive_events(false)?;
        if self.was_closed_by_compositor {
            return Ok(Vec::new());
        }
        let events = mem::take(&mut self.frame_input.events);
        Ok(type_ahead_for_parent(
            events.into_iter().chain(self.input.into_pending()),
        ))
    }
}

pub(crate) struct Popups {
    root_connection: Rc<RefCell<Connection>>,
    device: Rc<VirtioDevice>,
    /// A popup is after its parent.
    pub(crate) open: Vec<OpenPopup>,
    /// These are the changes of the egui textures in the passes of the popups, in
    /// sequence.
    pub(crate) textures: TexturesDelta,
    /// This is the time of the current frame, in seconds since the start of the app.
    seconds: f64,
    /// `Popup::show` cannot return an error. The frame loop returns it after the frame.
    error: Option<io::Error>,
}

impl Popups {
    pub(crate) fn new(root: &Surface) -> Self {
        Self {
            root_connection: root.connection().clone(),
            device: root.device().clone(),
            open: Vec::new(),
            textures: TexturesDelta::default(),
            seconds: 0.0,
            error: None,
        }
    }

    pub(crate) fn has_open_menu_on(&self, parent: ViewportId) -> bool {
        self.open.iter().any(|popup| popup.is_open_menu_on(parent))
    }

    pub(crate) fn has_popup_closed_by_compositor(&self) -> bool {
        self.open.iter().any(|popup| popup.was_closed_by_compositor)
    }

    pub(crate) fn last_input_serial(&self) -> Option<InputSerial> {
        self.last_input_serial
    }

    pub(crate) fn poll_fds(&self) -> impl Iterator<Item = PollFd> {
        self.open.iter().map(|popup| popup.surface.poll_fd())
    }

    pub(crate) fn has_pending_input(&self) -> bool {
        self.open.iter().any(|popup| popup.input.has_pending())
    }

    pub(crate) fn receive_events(&mut self) -> io::Result<bool> {
        let mut has_events = false;
        for index in 0..self.open.len() {
            let has_open_child_menu = self.has_open_menu_on(self.open[index].ids.this);
            let popup = &mut self.open[index];
            events.has_events |= popup.receive_events(has_child)?;
            events.has_closed |= popup.is_closed;
            if !has_child {
                popup.input.end_kept_focus();
            }
        }
        Ok(has_events)
    }

    pub(crate) fn start_frame(&mut self, since_start: Duration) -> io::Result<()> {
        self.frame_since_start = since_start;
        self.open
            .iter_mut()
            .try_for_each(|popup| popup.start_frame(since_start))
    }

    fn prepare_pass(&mut self, popup: &Popup, parent: ViewportId) -> Option<WindowRect> {
        if self.show_error.is_some() {
            return None;
        }
        match self.open_or_place(popup, parent) {
            Ok(open) => open.show_in_pass(),
            Err(e) => {
                self.show_error = Some(e);
                None
            }
        }
    }

    fn open_or_place(&mut self, popup: &Popup, parent: ViewportId) -> io::Result<&mut OpenPopup> {
        let index = match self.index_of(popup.viewport_id()) {
            Some(index) => {
                self.open[index].set_placement(popup.placement())?;
                index
            }
            None => {
                let parent_connection = self
                    .index_of(parent)
                    .map_or(&self.root_connection, |index| {
                        self.open[index].surface.connection()
                    });
                let open = OpenPopup::open(
                    popup,
                    parent,
                    parent_connection,
                    self.device.clone(),
                    self.frame_since_start,
                )?;
                self.open.push(open);
                self.open.len() - 1
            }
        };
        Ok(&mut self.open[index])
    }

    fn index_of(&self, id: ViewportId) -> Option<usize> {
        self.open.iter().position(|popup| popup.ids.this == id)
    }

    fn popup_mut(&mut self, id: ViewportId) -> &mut OpenPopup {
        let index = self
            .index_of(id)
            .expect("`Popup::show` opens the popup before its pass");
        &mut self.open[index]
    }

    fn add_output(&mut self, id: ViewportId, output: FullOutput) {
        match &mut self.popup_mut(id).frame_output {
            Some(earlier) => earlier.append(output),
            earlier @ None => *earlier = Some(output),
        }
    }

    pub(crate) fn take_show_error(&mut self) -> io::Result<()> {
        self.show_error.take().map_or(Ok(()), Err)
    }

    pub(crate) fn start_pass(&mut self) {
        for popup in &mut self.open {
            popup.was_shown_in_last_pass = false;
        }
    }

    pub(crate) fn close_popups_not_shown_in_last_pass(
        &mut self,
        root_input: &mut ViewportInput,
    ) -> io::Result<()> {
        let (shown, mut not_shown): (Vec<_>, Vec<_>) = self
            .open
            .drain(..)
            .partition(|popup| popup.was_shown_in_last_pass);
        self.open = shown;
        // A parent opens before its child. We close the child first, because its keys go to
        // the parent.
        while let Some(popup) = not_shown.pop() {
            let parent = popup.ids.parent;
            let keys = popup.close_and_take_keys_for_parent()?;
            self.open
                .iter_mut()
                .chain(&mut not_shown)
                .find(|popup| popup.ids.this == parent)
                .map_or(&mut *root_input, |popup| &mut popup.input)
                .push_type_ahead(keys);
        }
        Ok(())
    }

    pub(crate) fn present(&mut self, presenter: &mut Presenter<'_>) -> io::Result<()> {
        self.open
            .iter_mut()
            .try_for_each(|popup| popup.present(presenter))
    }
}
