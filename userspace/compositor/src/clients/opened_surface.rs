//! This module holds the one surface that a client can have: a window or a layer
//! surface.

use std::io;
use std::time::Instant;

use compositor_scene::Screen;
use compositor_scene::stack::SurfaceStack;
use gfx::api::Rect;

use super::surface::{ClientSurface, FadeStep, FinishedBuffer};
use super::window::Window;
use crate::gfx_error;

pub enum OpenedSurface {
    Window(Box<Window>),
    Layer(ClientSurface),
}

impl OpenedSurface {
    pub fn surface(&self) -> &ClientSurface {
        match self {
            Self::Window(window) => window.surface(),
            Self::Layer(surface) => surface,
        }
    }

    pub fn surface_mut(&mut self) -> &mut ClientSurface {
        match self {
            Self::Window(window) => window.surface_mut(),
            Self::Layer(surface) => surface,
        }
    }

    pub fn window(&self) -> Option<&Window> {
        match self {
            Self::Window(window) => Some(window),
            Self::Layer(_) => None,
        }
    }

    pub fn window_mut(&mut self) -> Option<&mut Window> {
        match self {
            Self::Window(window) => Some(window),
            Self::Layer(_) => None,
        }
    }

    pub fn hide<T>(&mut self, stack: &mut SurfaceStack<T>) {
        match self {
            Self::Window(window) => window.hide(stack),
            Self::Layer(surface) | Self::Popup(surface) => surface.hide(stack),
        }
    }

    pub fn advance_fade<T>(
        &mut self,
        now: Instant,
        stack: &mut SurfaceStack<T>,
    ) -> Option<FadeStep> {
        match self {
            Self::Window(window) => window.advance_fade(now, stack),
            Self::Layer(surface) | Self::Popup(surface) => surface.advance_fade(now, stack),
        }
    }

    pub fn finish(&mut self, screen: &mut Screen, is_probing: bool) -> io::Result<FinishedBuffer> {
        let surface = self.surface_mut();
        let finished_buffer = surface.finish(screen)?;
        if finished_buffer == FinishedBuffer::Replaced
            && is_probing
            && let Some(shown) = surface.rect_on_screen(screen)
        {
            print_first_pixel("blit", shown, screen)?;
        }
        Ok(finished_buffer)
    }

    pub fn close(self, screen: &mut Screen, is_probing: bool) -> io::Result<()> {
        let surface = match self {
            Self::Window(window) => window.into_surface(),
            Self::Layer(surface) => surface,
        };
        let shown = surface.rect_on_screen(screen);
        surface.close(screen)?;
        if is_probing && let Some(shown) = shown {
            print_first_pixel("closed", shown, screen)?;
        }
        Ok(())
    }
}

fn print_first_pixel(what: &str, rect: Rect, screen: &Screen) -> io::Result<()> {
    if let Some(first) = screen.probe((rect.x, rect.y)).map_err(gfx_error)? {
        println!(
            "compositor: {what} {}x{} first=0x{first:08x}",
            rect.width, rect.height
        );
    }
    Ok(())
}
