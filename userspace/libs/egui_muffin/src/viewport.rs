use std::io;
use std::time::Duration;

use compositor_protocol::seat::{
    FocusEvent, InputSerial, KeyChange, KeyEvent, PointerButtonEvent, SeatEvent,
};
use egui::viewport::ViewportIdPair;
use egui::{Pos2, RawInput, Rect, ViewportInfo};

use crate::input::frame_end;
use crate::surface::Surface;
use crate::{InputMapper, MAX_TEXTURE_SIDE};

#[derive(Default)]
pub(crate) struct ViewportInput {
    pending: PendingInput,
    focus_after_pending: Focus,
    frame_has_focus: bool,
    last_input_serial: Option<InputSerial>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Focus {
    #[default]
    Unfocused,
    // A menu on the surface has the keyboard. The surface keeps its focus, so that a window
    // has its focused look below its own menu.
    KeptBelowMenu,
    WithKeyboard,
}

impl ViewportInput {
    pub(crate) fn push(&mut self, event: SeatEvent, has_open_menu: bool) {
        if let SeatEvent::Key(KeyEvent { serial, .. })
        | SeatEvent::PointerButton(PointerButtonEvent { serial, .. }) = event
        {
            self.last_input_serial = Some(serial);
        }
        match event {
            SeatEvent::Focus(FocusEvent { has_focus: true }) => self.set_focus(Focus::WithKeyboard),
            SeatEvent::Focus(FocusEvent { has_focus: false }) => {
                if has_open_menu && self.focus_after_pending != Focus::Unfocused {
                    self.set_focus(Focus::KeptBelowMenu);
                } else {
                    self.set_focus(Focus::Unfocused);
                }
            }
            // The user can still hold the key that opened a menu. A canceled key takes the focus
            // from the surface for a moment, which can close the menu. Thus the surface gets a
            // normal release of that key.
            SeatEvent::Key(key) if key.change == KeyChange::Canceled && !has_open_menu => {
                self.pending.cancel_key(key);
            }
            event => self.mapper.map(event, &mut self.pending),
        }
    }

    pub(crate) fn last_input_serial(&self) -> Option<InputSerial> {
        self.last_input_serial
    }

    pub(crate) fn push_type_ahead(&mut self, keys: Vec<egui::Event>) {
        self.pending.extend(keys);
    }

    pub(crate) fn into_pending(self) -> Vec<egui::Event> {
        self.pending
    }

    pub(crate) fn end_focus_kept_below_menu(&mut self) {
        if self.focus_after_pending == Focus::KeptBelowMenu {
            self.set_focus(Focus::Unfocused);
        }
    }

    /// This function adapts the events that no frame got to a new place of the surface, as
    /// [`PendingInput::move_surface`] tells.
    pub(crate) fn move_surface(&mut self, old: Pos2, new: Pos2) {
        self.pending.move_surface(old, new);
    }

    fn set_focus(&mut self, focus: Focus) {
        let had_focus = self.focus_after_pending != Focus::Unfocused;
        let has_focus = focus != Focus::Unfocused;
        self.focus_after_pending = focus;
        if has_focus != had_focus {
            self.pending.map(SeatEvent::Focus(FocusEvent { has_focus }));
        }
    }

    pub(crate) fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(crate) fn take_frame(
        &mut self,
        ids: ViewportIdPair,
        surface: &mut Surface,
        since_start: Duration,
    ) -> io::Result<RawInput> {
        let end = frame_end(&self.pending);
        for event in &mut self.pending[..end] {
            match event {
                egui::Event::WindowFocused(has_focus) => self.frame_has_focus = *has_focus,
                egui::Event::Paste(text) => *text = surface.clipboard()?,
                _ => {}
            }
        }
        let origin = earlier_origin.unwrap_or(surface.rect().to_screen(Pos2::ZERO));
        Ok(RawInput {
            events,
            ..self.input_at(origin, ids, surface, seconds)
        })
    }

    /// This function returns the input of a pass of a frame of `surface`, without the events.
    /// The events that no frame got stay for the next frame. `seconds` is the time since the
    /// start of the app.
    pub(crate) fn frame_without_events(
        &self,
        ids: ViewportIdPair,
        surface: &Surface,
        seconds: f64,
    ) -> RawInput {
        let origin = surface.rect().to_screen(Pos2::ZERO);
        self.input_at(origin, ids, surface, seconds)
    }

    /// This function returns the input without events for a surface whose top-left corner is at
    /// `origin` on the screen, in display pixels.
    fn input_at(
        &self,
        origin: Pos2,
        ids: ViewportIdPair,
        surface: &Surface,
        seconds: f64,
    ) -> RawInput {
        let viewport = ViewportInfo {
            parent: Some(ids.parent),
            // No DPI value reaches userspace.
            native_pixels_per_point: Some(1.0),
            focused: Some(self.has_focus),
            // This is the place on the screen, in display pixels.
            inner_rect: Some(egui::Rect::from_min_size(rect.to_screen(Pos2::ZERO), size)),
            ..ViewportInfo::default()
        };
        Ok(RawInput {
            viewport_id: ids.this,
            viewports: std::iter::once((ids.this, viewport)).collect(),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, rect_on_screen.size())),
            max_texture_side: Some(MAX_TEXTURE_SIDE),
            time: Some(since_start.as_secs_f64()),
            focused: self.frame_has_focus,
            ..RawInput::default()
        })
    }
}
