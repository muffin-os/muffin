use std::path::Path;
use std::time::{Duration, Instant};
use std::{fmt, io, mem};

use compositor_frame::picture::{Caption, Look, Parts};
use compositor_frame::{CloseTooltip, FramePainter, FrameSizes};
use compositor_popups::placement;
use compositor_protocol::popup::{AnchorRect, PopupPlacement, Side};
use compositor_scene::Screen;
use compositor_scene::stack::{Layer, Opacity, Rank, SurfaceId, SurfaceStack, Texture};
use compositor_seat::FramePart;
use compositor_wm::{ActiveCloseButton, Config};
use gfx::api::Rect;
use muffin_settings::Action;
use muffin_theme::Length;
use muffin_ui::states::State;
use muffin_ui::{format, probe, tooltip};

use super::surface::{ClientSurface, add_hidden_picture, texture_size};
use super::window::Window;
use super::{Client, ClientId, Clients, window_of};
use crate::gfx_error;

pub struct WindowFrame {
    backdrop: SurfaceId,
    rank: Rank,
    tile: Rect,
    sizes: FrameSizes,
    is_full_screen: bool,
    valid_picture: Option<Picture>,
    printed: Option<PrintedPlaces>,
}

#[derive(Clone, Copy, PartialEq)]
struct PrintedPlaces {
    tile: Rect,
    parts: Option<Parts>,
}

#[derive(Clone, Copy)]
enum Picture {
    EmptyContent,
    Frame { look: Look, parts: Parts },
}

impl Picture {
    fn look(self) -> Option<Look> {
        match self {
            Self::EmptyContent => None,
            Self::Frame { look, .. } => Some(look),
        }
    }

    fn parts(self) -> Option<Parts> {
        match self {
            Self::EmptyContent => None,
            Self::Frame { parts, .. } => Some(parts),
        }
    }
}

impl WindowFrame {
    pub fn new(tile: Rect, sizes: FrameSizes, screen: &mut Screen) -> io::Result<Self> {
        let rank = screen.scene_mut().surfaces_mut().next_rank();
        Ok(Self {
            backdrop: add_hidden_picture(tile, Layer::Window, rank, screen)?,
            rank,
            tile,
            sizes,
            is_full_screen: false,
            valid_picture: None,
            printed: None,
        })
    }

    pub fn backdrop(&self) -> &SurfaceId {
        &self.backdrop
    }

    pub fn content(&self) -> Rect {
        if self.is_full_screen {
            self.tile
        } else {
            self.sizes.content(self.tile)
        }
    }

    pub fn part_at(&self, position: (u32, u32)) -> Option<FramePart> {
        if self.is_full_screen {
            Some(FramePart::EmptyContent)
        } else {
            self.sizes.part_at(self.tile, position)
        }
    }

    pub fn set_tile<T: Texture>(&mut self, tile: Rect, stack: &mut SurfaceStack<T>) {
        self.tile = tile;
        if let Some(backdrop) = surface.backdrop() {
            stack.set_place(backdrop, tile);
        }
    }

    pub fn restyle(&mut self, sizes: FrameSizes) {
        self.sizes = sizes;
        self.invalidate_picture();
    }

    pub fn update_full_screen(
        &mut self,
        is_full_screen_window: bool,
        is_hidden: bool,
        screen_bounds: Rect,
    ) {
        // The window management names only the full-screen window of the current workspace. A
        // hidden window of a different workspace stays full screen while its tile is the screen.
        self.is_full_screen =
            is_full_screen_window || is_hidden && self.is_full_screen && self.tile == screen_bounds;
    }

    pub fn invalidate_picture(&mut self) {
        self.valid_picture = None;
    }

    fn replace_backdrop(&mut self, surface: &ClientSurface, screen: &mut Screen) -> io::Result<()> {
        let backdrop = add_hidden_picture(self.tile, Layer::Window, self.rank, screen)?;
        let stack = screen.scene_mut().surfaces_mut();
        surface.show_like_surface(&backdrop, stack);
        stack.remove(mem::replace(&mut self.backdrop, backdrop));
        Ok(())
    }

    pub fn draw(
        &mut self,
        surface: &ClientSurface,
        caption: Caption<'_>,
        look: Look,
        painter: &mut FramePainter,
        screen: &mut Screen,
    ) -> io::Result<()> {
        let look = (!self.is_full_screen).then_some(look);
        let size = self.picture_size();
        let has_size = surface.backdrop().is_some_and(|backdrop| {
            let texture = screen.scene().surfaces().get(backdrop).texture();
            (texture.width(), texture.height()) == size
        });
        if has_size && self.drawn.is_some_and(|drawn| drawn.has_look(look)) {
            return Ok(());
        }
        if !has_tile_size {
            self.replace_backdrop(surface, screen)?;
        }
        let Some(backdrop) = surface.backdrop() else {
            return Ok(());
        };
        let texture = screen.scene().surfaces().get(backdrop).texture();
        self.drawn = Some(match look {
            Some(look) => Picture::Frame {
                look,
                parts: painter.draw_frame(texture, caption, look)?,
            },
            None => {
                painter.draw_empty_content(texture)?;
                Picture::EmptyContent
            }
        });
        let (width, height) = tile_size;
        let full = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        screen
            .scene_mut()
            .surfaces_mut()
            .mark_changed(&self.backdrop, full);
        Ok(())
    }

    pub fn print_changed_places(&mut self, app_id: &str) {
        let parts = self.valid_picture.and_then(Picture::parts);
        let places = PrintedPlaces {
            tile: self.tile,
            parts,
        };
        if self.printed.replace(places) == Some(places) {
            return;
        }
        print_place(&format!("{app_id}-frame"), self.tile);
        print_place(&format!("{app_id}-frame-content"), self.content());
        let Some(Parts {
            title_bar,
            icon,
            visible_title,
            close_button,
        }) = parts
        else {
            return;
        };
        for (name, part) in [
            ("title-bar", title_bar),
            ("icon", icon),
            ("title", visible_title),
            ("close-button", close_button),
        ] {
            let place = Rect {
                x: self.tile.x + part.x,
                y: self.tile.y + part.y,
                ..part
            };
            print_place(&format!("{app_id}-frame-{name}"), place);
        }
    }

    fn close_button(&self) -> Rect {
        self.sizes.close_button(self.tile)
    }

    pub fn close<T>(self, stack: &mut SurfaceStack<T>) {
        stack.remove(self.backdrop);
    }
}

fn print_place(name: &str, place: Rect) {
    probe::print_widget("compositor", name, place.into());
}

struct ShownTooltip {
    surface: SurfaceId,
    close_button: Rect,
}

pub struct Decorations {
    painter: FramePainter,
    sizes: FrameSizes,
    tooltip: CloseTooltip<ClientId>,
    shown_tooltip: Option<ShownTooltip>,
    drop_outline: Option<Rect>,
    is_printing_places: bool,
}

impl Decorations {
    pub fn new(screen: &Screen, config: &Config) -> io::Result<Self> {
        let appearance = config.appearance();
        let sizes = FrameSizes::new(appearance);
        // The painter needs a texture, but it does not draw into this one.
        let target = screen.scene().picture();
        Ok(Self {
            painter: FramePainter::new(screen.device().clone(), target, appearance.clone())?,
            sizes,
            tooltip: CloseTooltip::new(),
            shown_tooltip: None,
            drop_outline: None,
            is_printing_places: probe::is_test_disk(),
        })
    }

    pub fn frame_sizes(&self) -> FrameSizes {
        self.sizes
    }

    fn draw_window_frame(
        &mut self,
        window: &mut Window,
        look: Look,
        screen: &mut Screen,
    ) -> io::Result<()> {
        window.draw_frame(look, &mut self.painter, screen)?;
        if self.is_printing_places {
            window.print_changed_places();
        }
        Ok(())
    }

    fn draw_drop_outline(&self, config: &Config, screen: &mut Screen) -> io::Result<()> {
        let scene = screen.scene_mut();
        match self.drop_outline {
            Some(place) => scene
                .show_drop_outline(place, config.window_border_px(), config.drop_outline_argb())
                .map_err(gfx_error),
            None => {
                scene.hide_drop_outline();
                Ok(())
            }
        }
    }

    fn restyle(&mut self, config: &Config, screen: &mut Screen) {
        self.sizes = FrameSizes::new(config.appearance());
        self.painter.set_appearance(config.appearance().clone());
        self.remove_tooltip(screen);
    }

    pub fn set_drop_outline(&mut self, outline: Option<Rect>) {
        self.drop_outline = outline;
        if self.is_printing_places
            && let Some(outline) = outline
        {
            print_place("drop-outline", outline);
        }
    }

    /// The user pressed a key.
    pub fn press_key(&mut self) {
        self.tooltip.press_key();
    }

    pub fn next_deadline(&self, config: &Config) -> Option<Instant> {
        self.tooltip.deadline(tooltip_delay(config))
    }

    fn remove_tooltip(&mut self, screen: &mut Screen) {
        if let Some(ShownTooltip { surface, .. }) = self.shown_tooltip.take() {
            screen.scene_mut().surfaces_mut().remove(surface);
        }
    }

    fn show_tooltip(
        &mut self,
        close_button: Rect,
        config: &Config,
        screen: &mut Screen,
    ) -> io::Result<()> {
        // The tooltip of a button of `muffin_ui` also has two spaces between the name and the
        // shortcut.
        let text = format!(
            "{}  {}",
            Action::CloseWindow.label(),
            format::shortcut(config.shortcuts().get(Action::CloseWindow))
        );
        let screen_size = (screen.width(), screen.height());
        let (width, height) = self.painter.tooltip_size(&text, screen_size);
        let anchor = AnchorRect {
            x: close_button.x.cast_signed(),
            y: close_button.y.cast_signed(),
            width: close_button.width,
            height: close_button.height,
        };
        let placement = PopupPlacement {
            anchor,
            side: Side::Below,
            gap: config.pixels(Length::Space4),
            width,
            height,
        };
        let place = placement::place(&placement, (0, 0), screen_size);
        let scene = screen.scene_mut();
        let surface = scene
            .add(place, Layer::Tooltip, Opacity::OPAQUE)
            .map_err(gfx_error)?;
        let texture = scene.surfaces().get(&surface).texture();
        self.painter.draw_tooltip(texture, &text)?;
        scene.surfaces_mut().show(&surface);
        self.shown_tooltip = Some(ShownTooltip {
            surface,
            close_button,
        });
        if self.is_printing_places {
            print_place(format_args!("close-tooltip"), place);
        }
        Ok(())
    }

    pub fn set_drop_outline(&mut self, outline: Option<Rect>) {
        self.drop_outline = outline;
        if self.is_printing_places
            && let Some(outline) = outline
        {
            print_place(format_args!("drop-outline"), outline);
        }
    }

    pub fn dismiss_tooltip(&mut self) {
        self.tooltip.dismiss();
    }

    pub fn tooltip_deadline(&self, config: &Config) -> Option<Instant> {
        self.tooltip.appears_at(config.tooltip_delay())
    }

    fn remove_tooltip(&mut self, screen: &mut Screen) {
        if let Some(ShownTooltip { surface, .. }) = self.shown_tooltip.take() {
            screen.scene_mut().surfaces_mut().remove(surface);
        }
    }

    fn update_tooltip(
        &mut self,
        hovered_button_window: Option<ClientId>,
        pointer: (u32, u32),
        now: Instant,
        config: &Config,
        close_button_of: impl Fn(ClientId) -> Option<Rect>,
        screen: &mut Screen,
    ) -> io::Result<()> {
        self.tooltip
            .update(hovered_button_window, pointer, now, config.tooltip_delay());
        let visible_button = self
            .tooltip
            .window_with_visible_tooltip()
            .and_then(close_button_of);
        let shown_button = self
            .shown_tooltip
            .as_ref()
            .map(|tooltip| tooltip.close_button);
        if shown_button == visible_button {
            return Ok(());
        }
        self.remove_tooltip(screen);
        match visible_button {
            Some(close_button) => self.show_tooltip(close_button, config, screen),
            None => Ok(()),
        }
    }

    fn show_tooltip(
        &mut self,
        close_button: Rect,
        config: &Config,
        screen: &mut Screen,
    ) -> io::Result<()> {
        let shortcut = format::shortcut(config.shortcuts().get(Action::CloseWindow));
        let text = tooltip::join_parts(&[&Action::CloseWindow.label(), &shortcut]);
        let screen_size = screen.size();
        let (width, height) = self.painter.tooltip_size(&text, screen_size);
        let anchor = AnchorRect {
            x: close_button.x.cast_signed(),
            y: close_button.y.cast_signed(),
            width: close_button.width,
            height: close_button.height,
        };
        let placement = PopupPlacement {
            anchor,
            side: Side::Below,
            gap: config.appearance().display_pixels(Length::Space4),
            width,
            height,
        };
        let place = placement::place(&placement, (0, 0), screen_size);
        let scene = screen.scene_mut();
        let surface = scene
            .add(place, Layer::Tooltip, Opacity::OPAQUE)
            .map_err(gfx_error)?;
        let texture = scene.surfaces().get(&surface).texture();
        self.painter.draw_tooltip(texture, &text)?;
        scene.surfaces_mut().show(&surface);
        self.shown_tooltip = Some(ShownTooltip {
            surface,
            close_button,
        });
        if self.is_printing_places {
            print_place("close-tooltip", place);
        }
        Ok(())
    }
}

fn close_button_state(active: Option<ActiveCloseButton>, window: ClientId) -> State {
    match active {
        Some(button) if ClientId::from(button.window) == window => {
            if button.is_pressed {
                State::Pressed
            } else {
                State::Hover
            }
        }
        _ => State::Default,
    }
}

impl Clients {
    pub(super) fn restyle_decorations(&mut self, config: &Config, screen: &mut Screen) {
        self.decorations.restyle(config, screen);
        for window in self.clients.values_mut().filter_map(Client::window_mut) {
            window.restyle_frame(self.decorations.frame_sizes());
        }
    }

    pub fn draw_decorations(&mut self, now: Instant, screen: &mut Screen) -> io::Result<()> {
        // A window keeps the look with the focus while one of its menus has the keyboard.
        let focused = self
            .seat
            .keyboard_surface()
            .map(|surface| self.popups.root(surface));
        // The window management gets no position of the pointer while a button is down whose
        // press it does not have. Thus the pointer can be away from the close button.
        let pointer = self.seat.pointer().position();
        let active_button = self.windows.active_close_button().filter(|button| {
            window_of(&self.clients, button.window.into())
                .and_then(|window| window.frame().part_at(pointer))
                == Some(FramePart::CloseButton)
        });
        for (&id, client) in &mut self.clients {
            let Some(window) = client.window_mut() else {
                continue;
            };
            if window.surface().is_hidden() {
                continue;
            }
            let look = Look {
                has_focus: focused == Some(id),
                close_button: close_button_state(active_button, id),
            };
            self.decorations.draw_window_frame(window, look, screen)?;
        }
        let config = self.windows.config();
        self.decorations.draw_drop_outline(config, screen)?;
        let hovered_button_window = active_button.map(|button| ClientId::from(button.window));
        let close_button_of = |id| Some(window_of(&self.clients, id)?.frame().close_button());
        self.decorations.update_tooltip(
            hovered_button_window,
            pointer,
            now,
            config,
            close_button_of,
            screen,
        )
    }
}
