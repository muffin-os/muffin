use std::collections::BTreeMap;
use std::rc::Rc;

use compositor_cursor::Cursor;
use compositor_cursor::sprite::{CursorColors, Sprite};
use compositor_protocol::seat::CursorShape;
use gfx::api::{CommandRecorder, GfxQueue, Rect};
use gfx::backend::virtio::{VirtioBackend, VirtioDevice, VirtioTexture};
use gfx::error::Result;

use crate::Scene;
use crate::canvas::Canvas;
use crate::scene::alloc_texture;
use crate::stack::{Opacity, SurfacePart};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorLook {
    pub scale: f32,
    pub colors: CursorColors,
}

struct CursorImage {
    sprite: Sprite,
    texture: VirtioTexture,
}

impl CursorImage {
    fn new(device: &VirtioDevice, backend: &mut VirtioBackend, sprite: Sprite) -> Result<Self> {
        let side_px = sprite.side_px();
        let mut texture = alloc_texture(backend, side_px, side_px)?;
        texture.pixels_mut().copy_from_slice(sprite.pixels());
        let full = Rect {
            x: 0,
            y: 0,
            width: side_px,
            height: side_px,
        };
        device.upload(&texture, full)?;
        Ok(Self { sprite, texture })
    }
}

pub struct Screen {
    device: Rc<VirtioDevice>,
    backend: VirtioBackend,
    scene: Scene,
    scanout: VirtioTexture,
    scanout_queue: VirtioQueue,
    /// This draws the cursor, which has transparent pixels.
    blender: Blender,
    /// Each shape has an entry.
    cursor_images: BTreeMap<CursorShape, CursorImage>,
    cursor: Cursor,
}

impl Screen {
    /// Opens the display. The first [`Screen::refresh`] draws the picture. The
    /// cursor is hidden until [`Screen::show_cursor`]. `cursor_scale` multiplies
    /// the size of the cursor in the design.
    pub fn open(cursor_scale: f32, cursor_colors: CursorColors) -> Result<Self> {
        let device = VirtioDevice::open_display()?;
        let info = device.info();
        let (width, height) = (info.width, info.height);
        let mut backend = VirtioBackend::new(device.clone());
        let scanout = alloc_texture(&mut backend, width, height)?;
        device.set_scanout(&scanout)?;
        let cursor_images = CursorShape::ALL
            .into_iter()
            .map(|shape| {
                let sprite = Sprite::new(shape, cursor_scale, cursor_colors);
                Ok((shape, CursorImage::new(&device, &mut backend, sprite)?))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            scene: Scene::new(device.clone(), width, height)?,
            scanout_queue: VirtioQueue::new(device.clone(), &scanout)?,
            blender: Blender::new(&mut backend, &scanout)?,
            device,
            backend,
            scanout,
            cursor_images,
            cursor: Cursor {
                position: (0, 0),
                shape: None,
            },
        })
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        self.scanout.texture().width()
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.scanout.texture().height()
    }

    #[must_use]
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// A change of the scene is on the display after [`Screen::refresh`].
    pub fn scene_mut(&mut self) -> &mut Scene {
        &mut self.scene
    }

    #[must_use]
    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    pub fn wait_fence(&self, fence: u64) -> Result<()> {
        self.device.wait_fence(fence)
    }

    pub fn refresh(&mut self) -> Result<()> {
        let changed_rects = self.scene.redraw()?;
        self.present(&changed_rects)
    }

    #[must_use]
    pub fn cursor_look(&self) -> CursorLook {
        self.cursor_look
    }

    /// Changes the size and the colors of the cursor. A visible cursor changes
    /// immediately.
    pub fn set_cursor_look(&mut self, look: CursorLook) -> Result<()> {
        if look == self.cursor_look {
            return Ok(());
        }
        let images = cursor_images(&self.device, &mut self.backend, look)?;
        let before = self.cursor_placement();
        self.cursor_images = images;
        self.cursor_look = look;
        self.show_cursor_change(before)
    }

    pub fn show_cursor(&mut self, cursor: Cursor) -> Result<()> {
        if cursor == self.cursor {
            return Ok(());
        }
        let old_rect = self.cursor_rect();
        self.cursor = cursor;
        let after = self.cursor_placement();
        let changed: Vec<_> = before
            .into_iter()
            .chain(after)
            .map(Placement::on_screen)
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        self.show(&changed)
    }

    /// Returns the screen position of the first pixel of the cursor with the color `argb`.
    /// Returns `None` when the cursor is hidden, when no pixel has that color, or when that
    /// pixel is not on the screen.
    #[must_use]
    pub fn find_in_cursor(&self, argb: u32) -> Option<(u32, u32)> {
        let sprite = &self.cursor_images.image(self.cursor.shape?).sprite;
        sprite
            .visible_part_at(self.cursor.position, self.size())?
            .screen_position_of(sprite.first_pixel_of(argb)?)
    }

    /// Reads one pixel of the display back from the device. Returns `None` for
    /// a pixel outside the display.
    pub fn probe(&self, (x, y): (u32, u32)) -> Result<Option<u32>> {
        if x >= self.width() || y >= self.height() {
            return Ok(None);
        }
        let rect = Rect {
            x,
            y,
            width: 1,
            height: 1,
        };
        self.device.read_back(self.scanout.texture(), rect)?;
        let index = y as usize * self.width() as usize + x as usize;
        Ok(Some(self.scanout.texture().pixels()[index]))
    }

    fn cursor_rect(&self) -> Option<Rect> {
        self.cursor_images
            .visible_part(self.cursor, self.size())
            .map(|part| part.visible.screen_rect())
    }

    fn present(&mut self, changed_rects: &[Rect]) -> Result<()> {
        if changed_rects.is_empty() {
            return Ok(());
        }
        let cursor = self
            .cursor_images
            .visible_part(self.cursor, self.size())
            .filter(|cursor| {
                let cursor_rect = cursor.visible.screen_rect();
                changed_rects
                    .iter()
                    .any(|rect| rect.intersects(cursor_rect))
            });
        let cursor_rect = cursor.as_ref().map(|cursor| cursor.visible.screen_rect());
        // The blend of the cursor uses the pixels below it. Without a copy of its full area, a
        // cursor that is only partly in a changed rectangle blends with its own old pixels.
        let _fence = self.scanout.queue().submit(|rec| {
            for &rect in changed_rects.iter().chain(&cursor_rect) {
                rec.blit(self.scene.picture(), rect, rect.x, rect.y)?;
            }
            Ok(())
        })?;
        if let Some(cursor) = cursor {
            // `Canvas::draw` copies an opaque part. With a copy, the transparent pixels around
            // the cursor are black on the display.
            self.scanout.blend(&mut self.backend, &cursor)?;
        }
        self.scanout.queue().present()
    }
}
