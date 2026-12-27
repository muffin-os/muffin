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

struct CursorImages {
    look: CursorLook,
    by_shape: BTreeMap<CursorShape, CursorImage>,
}

impl CursorImages {
    fn new(device: &VirtioDevice, backend: &mut VirtioBackend, look: CursorLook) -> Result<Self> {
        let CursorLook { scale, colors } = look;
        let by_shape = CursorShape::ALL
            .into_iter()
            .map(|shape| {
                let sprite = Sprite::new(shape, scale, colors);
                Ok((shape, CursorImage::new(device, backend, sprite)?))
            })
            .collect::<Result<_>>()?;
        Ok(Self { look, by_shape })
    }

    fn image(&self, shape: CursorShape) -> &CursorImage {
        self.by_shape
            .get(&shape)
            .expect("`CursorImages::new` makes an image of each shape")
    }

    fn visible_part(
        &self,
        cursor: Cursor,
        screen_size: (u32, u32),
    ) -> Option<SurfacePart<'_, VirtioTexture>> {
        let CursorImage { sprite, texture } = self.image(cursor.shape?);
        Some(SurfacePart {
            texture,
            visible: sprite.visible_part_at(cursor.position, screen_size)?,
            opacity: Opacity::OPAQUE,
        })
    }
}

pub struct Screen {
    device: Rc<VirtioDevice>,
    backend: VirtioBackend,
    scene: Scene,
    scanout: Canvas,
    cursor_images: CursorImages,
    cursor: Cursor,
}

impl Screen {
    /// The display shows the scene after the first [`Screen::refresh`], and the cursor after
    /// [`Screen::show_cursor`].
    pub fn open(background_argb: u32, cursor_look: CursorLook) -> Result<Self> {
        let device = VirtioDevice::open_display()?;
        let info = device.info();
        let (width, height) = (info.width, info.height);
        let mut backend = VirtioBackend::new(device.clone());
        let scanout = alloc_texture(&mut backend, width, height)?;
        device.set_scanout(&scanout)?;
        Ok(Self {
            scene: Scene::new(device.clone(), width, height, background_argb)?,
            scanout: Canvas::new(device.clone(), &mut backend, scanout)?,
            cursor_images: CursorImages::new(&device, &mut backend, cursor_look)?,
            device,
            backend,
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
    pub fn size(&self) -> (u32, u32) {
        (self.width(), self.height())
    }

    #[must_use]
    pub fn bounds(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: self.width(),
            height: self.height(),
        }
    }

    #[must_use]
    pub fn device(&self) -> &Rc<VirtioDevice> {
        &self.device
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
        self.cursor_images.look
    }

    pub fn set_cursor_look(&mut self, look: CursorLook) -> Result<()> {
        if look == self.cursor_images.look {
            return Ok(());
        }
        let images = CursorImages::new(&self.device, &mut self.backend, look)?;
        let old_rect = self.cursor_rect();
        self.cursor_images = images;
        self.redraw_cursor(old_rect)
    }

    pub fn show_cursor(&mut self, cursor: Cursor) -> Result<()> {
        if cursor == self.cursor {
            return Ok(());
        }
        let old_rect = self.cursor_rect();
        self.cursor = cursor;
        self.redraw_cursor(old_rect)
    }

    fn redraw_cursor(&mut self, old_rect: Option<Rect>) -> Result<()> {
        let changed_rects: Vec<_> = old_rect.into_iter().chain(self.cursor_rect()).collect();
        self.present(&changed_rects)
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
