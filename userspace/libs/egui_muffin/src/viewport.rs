use std::io;
use std::time::Duration;

use compositor_protocol::seat::{
    FocusEvent, InputSerial, KeyChange, KeyEvent, PointerButtonEvent, SeatEvent,
};
use egui::viewport::ViewportIdPair;
use egui::{Pos2, RawInput, Rect, ViewportInfo};

use crate::MAX_TEXTURE_SIDE;
use crate::pending::{FrameEvents, PendingInput};
use crate::surface::Surface;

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
            event => self.pending.map(event),
        }
    }

    pub(crate) fn last_input_serial(&self) -> Option<InputSerial> {
        self.last_input_serial
    }

    pub(crate) fn push_type_ahead(&mut self, keys: Vec<egui::Event>) {
        self.pending.push_mapped(keys);
    }

    pub(crate) fn into_pending(self) -> Vec<egui::Event> {
        self.pending.into_events()
    }

    pub(crate) fn end_focus_kept_below_menu(&mut self) {
        if self.focus_after_pending == Focus::KeptBelowMenu {
            self.set_focus(Focus::Unfocused);
        }
    }

    pub(crate) fn move_surface(&mut self, old_origin: Pos2, new_origin: Pos2) {
        self.pending.move_surface(old_origin, new_origin);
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
        let current_rect = surface.rect();
        let FrameEvents {
            mut events,
            screen_origin,
        } = self.pending.take_frame(current_rect.screen_origin());
        for event in &mut events {
            match event {
                egui::Event::WindowFocused(has_focus) => self.frame_has_focus = *has_focus,
                egui::Event::Paste(text) => *text = surface.clipboard()?,
                _ => {}
            }
        }
        let frame_rect = Rect::from_min_size(screen_origin, current_rect.size());
        Ok(RawInput {
            events,
            ..self.input_at(frame_rect, ids, since_start)
        })
    }

    pub(crate) fn frame_without_events(
        &self,
        ids: ViewportIdPair,
        surface: &Surface,
        since_start: Duration,
    ) -> RawInput {
        self.input_at(surface.rect().into(), ids, since_start)
    }

    fn input_at(
        &self,
        rect_on_screen: Rect,
        ids: ViewportIdPair,
        since_start: Duration,
    ) -> RawInput {
        let viewport = ViewportInfo {
            parent: Some(ids.parent),
            // No DPI value reaches userspace.
            native_pixels_per_point: Some(1.0),
            focused: Some(self.frame_has_focus),
            inner_rect: Some(rect_on_screen),
            ..ViewportInfo::default()
        };
        RawInput {
            viewport_id: ids.this,
            viewports: std::iter::once((ids.this, viewport)).collect(),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, rect_on_screen.size())),
            max_texture_side: Some(MAX_TEXTURE_SIDE),
            time: Some(since_start.as_secs_f64()),
            focused: self.frame_has_focus,
            ..RawInput::default()
        }
    }
}
