//! This program draws a small `Scene` on `/dev/render0` and reads the picture
//! back. No client of the compositor can ask for a layer or an opacity, so only
//! this program proves that the device draws them.
//!
//! An opaque window and a notification with an opacity overlap. The top-left
//! quarter of the notification has a different color, so a wrong offset into
//! the texture changes the picture. A popup covers the full picture, but it is
//! hidden.

use std::io;
use std::rc::Rc;

use compositor_scene::stack::{Layer, Opacity, SurfaceId};
use compositor_scene::{BACKGROUND, Scene};
use gfx::api::{CommandRecorder, GfxQueue, Rect};
use gfx::backend::virtio::{VirtioDevice, VirtioQueue, VirtioRecorder, VirtioTexture};
use gfx::error::GfxError;
use muffin_theme::Role;
use raw_client::gfx_error;
use test_guest::exit_on_error;

const PICTURE: DiagonalSquare = DiagonalSquare { begin: 0, side: 64 };
const WINDOW: DiagonalSquare = DiagonalSquare { begin: 8, side: 32 };
const NOTIFICATION: DiagonalSquare = DiagonalSquare {
    begin: 24,
    side: 32,
};
// The top-left quarter of the notification has a different color, so a wrong offset into the
// texture changes the picture.
const QUARTER_IN_NOTIFICATION: DiagonalSquare = DiagonalSquare { begin: 0, side: 16 };
const QUARTER: DiagonalSquare = DiagonalSquare {
    begin: NOTIFICATION.begin,
    side: QUARTER_IN_NOTIFICATION.side,
};
const _: () = assert!(
    QUARTER.end() == WINDOW.end(),
    "only the quarter of the notification overlaps the window"
);
const BEFORE_WINDOW: Point = WINDOW
    .pixel_before()
    .expect("the window should not begin at the edge of the picture");
const BEFORE_NOTIFICATION: Point = NOTIFICATION
    .pixel_before()
    .expect("the notification should not begin at the edge of the picture");
const LAST_OF_QUARTER: Point = QUARTER
    .last_pixel()
    .expect("the quarter should have pixels");
const LAST_OF_NOTIFICATION: Point = NOTIFICATION
    .last_pixel()
    .expect("the notification should have pixels");
const LAST_OF_PICTURE: Point = PICTURE
    .last_pixel()
    .expect("the picture should have pixels");
const CHANGED_PIXELS_BESIDE_CORNER: u32 = 4;
const NOTIFICATION_OPACITY: Opacity = Opacity(96);
// The device can round each channel up or down.
const CHANNEL_TOLERANCE: u8 = 2;

type Point = (u32, u32);

#[derive(Clone, Copy)]
struct DiagonalSquare {
    begin: u32,
    side: u32,
}

impl DiagonalSquare {
    const fn end(self) -> u32 {
        self.begin + self.side
    }

    const fn first_pixel(self) -> Point {
        (self.begin, self.begin)
    }

    const fn last_pixel(self) -> Option<Point> {
        if self.side == 0 {
            return None;
        }
        let last = self.end() - 1;
        Some((last, last))
    }

    const fn pixel_before(self) -> Option<Point> {
        match self.begin.checked_sub(1) {
            Some(before) => Some((before, before)),
            None => None,
        }
    }

    const fn pixel_after(self) -> Point {
        (self.end(), self.end())
    }

    fn row_major_index(self, (x, y): Point) -> Option<usize> {
        let offset = |coordinate: u32| {
            coordinate
                .checked_sub(self.begin)
                .filter(|&offset| offset < self.side)
                .map(u64::from)
        };
        let (column, row) = (offset(x)?, offset(y)?);
        usize::try_from(row * u64::from(self.side) + column).ok()
    }

    const fn rect(self) -> Rect {
        Rect {
            x: self.begin,
            y: self.begin,
            width: self.side,
            height: self.side,
        }
    }
}

struct ExpectedPixel {
    point: Point,
    argb: u32,
}

const fn pixel(point: Point, argb: u32) -> ExpectedPixel {
    ExpectedPixel { point, argb }
}

fn argb(role: Role) -> u32 {
    scene_colors::argb(scene_colors::color(role))
}

fn background() -> u32 {
    argb(Role::Desktop)
}

fn window_color() -> u32 {
    argb(Role::Accent)
}

fn notification_color() -> u32 {
    argb(Role::InfoBorder)
}

fn quarter_color() -> u32 {
    argb(Role::DangerBorder)
}

fn notification_blended(notification: u32, below: u32) -> u32 {
    let opacity = f32::from(NOTIFICATION_OPACITY.0) / f32::from(u8::MAX);
    let (notification, below) = (notification.to_be_bytes(), below.to_be_bytes());
    u32::from_be_bytes(std::array::from_fn(|channel| {
        let mixed = f32::from(notification[channel]) * opacity
            + f32::from(below[channel]) * (1.0 - opacity);
        mixed.round() as u8
    }))
}

fn quarter_on_window() -> u32 {
    notification_blended(quarter_color(), window_color())
}

fn quarter_on_background() -> u32 {
    notification_blended(quarter_color(), background())
}

fn notification_on_background() -> u32 {
    notification_blended(notification_color(), background())
}

struct Probe {
    device: Rc<VirtioDevice>,
    scene: Scene,
    notification: SurfaceId,
}

impl Probe {
    fn new() -> io::Result<Self> {
        let device = VirtioDevice::open_render().map_err(gfx_error)?;
        let picture = PICTURE.rect();
        let mut scene = Scene::new(device.clone(), picture.width, picture.height, background())
            .map_err(gfx_error)?;
        // The notification is the older surface, so only its layer puts it above the window.
        let notification = scene
            .add(
                NOTIFICATION.rect(),
                Layer::Notification,
                NOTIFICATION_OPACITY,
            )
            .map_err(gfx_error)?;
        Ok(Self {
            device,
            scene,
            notification,
        })
    }

    fn add_opaque(
        &mut self,
        place: DiagonalSquare,
        layer: Layer,
        color: u32,
    ) -> io::Result<SurfaceId> {
        let id = self
            .scene
            .add(place.rect(), layer, Opacity::OPAQUE)
            .map_err(gfx_error)?;
        self.fill(&id, color)?;
        Ok(id)
    }

    fn draw_into(
        &self,
        id: &SurfaceId,
        commands: impl FnOnce(&mut VirtioRecorder) -> Result<(), GfxError>,
    ) -> io::Result<()> {
        let _fence = VirtioQueue::new(self.device.clone(), self.texture(id))
            .and_then(|mut queue| queue.submit(commands))
            .map_err(gfx_error)?;
        Ok(())
    }

    fn fill(&self, id: &SurfaceId, color: u32) -> io::Result<()> {
        self.draw_into(id, |rec| {
            rec.clear(color);
            Ok(())
        })
    }

    fn texture(&self, id: &SurfaceId) -> &VirtioTexture {
        self.scene.surfaces().get(id).texture()
    }

    fn redraw_and_check(&mut self, step: &str, expected: &[ExpectedPixel]) -> io::Result<()> {
        self.scene.redraw().map_err(gfx_error)?;
        let picture = self.scene.picture();
        self.device
            .read_back(picture, PICTURE.rect())
            .map_err(gfx_error)?;
        for &ExpectedPixel {
            point: (x, y),
            argb,
        } in expected
        {
            let found = PICTURE
                .row_major_index((x, y))
                .and_then(|index| picture.pixels().get(index).copied())
                .ok_or_else(|| {
                    io::Error::other(format!("{step}: pixel ({x},{y}) is outside the picture"))
                })?;
            let is_match = found.to_be_bytes().into_iter().zip(argb.to_be_bytes()).all(
                |(found_channel, expected_channel)| {
                    found_channel.abs_diff(expected_channel) <= CHANNEL_TOLERANCE
                },
            );
            if !is_match {
                return Err(io::Error::other(format!(
                    "{step}: pixel ({x},{y}) is 0x{found:08x}, expected 0x{argb:08x}"
                )));
            }
        }
        Ok(())
    }

    fn paint_notification(&self, quarter_source: &SurfaceId) -> io::Result<()> {
        self.fill(&self.notification, notification_color())?;
        let quarter = QUARTER_IN_NOTIFICATION.rect();
        self.draw_into(&self.notification, |rec| {
            rec.blit(self.texture(quarter_source), quarter, quarter.x, quarter.y)
        })
    }

    fn show_and_check(&mut self, window: &SurfaceId) -> io::Result<()> {
        let surfaces = self.scene.surfaces_mut();
        surfaces.show(&self.notification);
        surfaces.show(window);
        self.redraw_and_check(
            "all surfaces",
            &[
                pixel(PICTURE.first_pixel(), background()),
                pixel(BEFORE_WINDOW, background()),
                pixel(WINDOW.first_pixel(), window_color()),
                pixel(BEFORE_NOTIFICATION, window_color()),
                pixel(QUARTER.first_pixel(), quarter_on_window()),
                pixel(LAST_OF_QUARTER, quarter_on_window()),
                pixel(QUARTER.pixel_after(), notification_on_background()),
                pixel(LAST_OF_NOTIFICATION, notification_on_background()),
                pixel(NOTIFICATION.pixel_after(), background()),
                pixel(LAST_OF_PICTURE, background()),
            ],
        )
    }

    fn change_part_of_notification_and_check(&mut self) -> io::Result<()> {
        // If the scene blends this part a second time on the old picture, its colors are wrong.
        let across_quarter_corner = DiagonalSquare {
            begin: QUARTER_IN_NOTIFICATION.end() - CHANGED_PIXELS_BESIDE_CORNER,
            side: 2 * CHANGED_PIXELS_BESIDE_CORNER,
        };
        self.scene
            .surfaces_mut()
            .mark_changed(&self.notification, across_quarter_corner.rect());
        let ((last, _), end) = (LAST_OF_QUARTER, QUARTER.end());
        self.redraw_and_check(
            "a part of the notification",
            &[
                pixel((last, last), quarter_on_window()),
                pixel((end, end), notification_on_background()),
                pixel((end, last), notification_on_background()),
                pixel((last, end), notification_on_background()),
            ],
        )
    }

    fn remove_window_and_check(&mut self, window: SurfaceId) -> io::Result<()> {
        self.scene.surfaces_mut().remove(window);
        self.redraw_and_check(
            "a removed window",
            &[
                pixel(PICTURE.first_pixel(), background()),
                pixel(BEFORE_WINDOW, background()),
                pixel(WINDOW.first_pixel(), background()),
                pixel(QUARTER.first_pixel(), quarter_on_background()),
                pixel(LAST_OF_QUARTER, quarter_on_background()),
                pixel(QUARTER.pixel_after(), notification_on_background()),
                pixel(NOTIFICATION.pixel_after(), background()),
                pixel(LAST_OF_PICTURE, background()),
            ],
        )
    }
}

fn run() -> Result<(), String> {
    let window_color = argb(Role::Accent);
    let notification_color = argb(Role::InfoBorder);
    let quarter_color = argb(Role::DangerBorder);
    let quarter_on_window = blended(quarter_color, window_color);
    let quarter_on_background = blended(quarter_color, BACKGROUND);
    let notification_on_background = blended(notification_color, BACKGROUND);

    let device = VirtioDevice::open_render().map_err(gfx_error)?;
    let mut scene = Scene::new(device.clone(), PICTURE.width, PICTURE.height).map_err(gfx_error)?;
    // The notification is the older surface, so only its layer puts it above
    // the window.
    let notification = scene
        .add(NOTIFICATION, Layer::Notification, NOTIFICATION_OPACITY)
        .map_err(gfx_error)?;
    let window = scene
        .add(WINDOW, Layer::Window, Opacity::OPAQUE)
        .map_err(gfx_error)?;
    let popup = scene
        .add(PICTURE, Layer::Menu, Opacity::OPAQUE)
        .map_err(gfx_error)?;
    let mut probe = Probe { device, scene };
    probe.fill(&window, window_color)?;
    probe.fill(&popup, quarter_color)?;
    probe.fill(&notification, notification_color)?;
    probe.draw_into(&notification, |rec| {
        rec.blit(probe.texture(&popup), QUARTER, QUARTER.x, QUARTER.y)
    })?;

    probe.scene.surfaces_mut().show(&notification);
    probe.scene.surfaces_mut().show(&window);
    let window_end = WINDOW.x + WINDOW.width;
    let notification_end = NOTIFICATION.x + NOTIFICATION.width;
    let quarter_end = NOTIFICATION.x + QUARTER.width;
    let outside = [
        (diagonal(0), BACKGROUND),
        (diagonal(WINDOW.x - 1), BACKGROUND),
        (diagonal(notification_end), BACKGROUND),
        (diagonal(PICTURE.width - 1), BACKGROUND),
    ];
    probe.scene.redraw().map_err(gfx_error)?;
    probe.check("all surfaces", &outside)?;
    probe.check(
        "all surfaces",
        &[
            (diagonal(WINDOW.x), window_color),
            (diagonal(NOTIFICATION.x - 1), window_color),
            (diagonal(NOTIFICATION.x), quarter_on_window),
            (diagonal(window_end - 1), quarter_on_window),
            (diagonal(window_end), notification_on_background),
            (diagonal(notification_end - 1), notification_on_background),
        ],
    )?;

    // The changed rectangle starts inside the quarter and ends outside it. A
    // second blend on the old picture gives a wrong color too.
    let across_quarter = Rect {
        x: QUARTER.width - 4,
        y: QUARTER.height - 4,
        width: 8,
        height: 8,
    };
    probe
        .scene
        .surfaces_mut()
        .mark_changed(&notification, across_quarter);
    probe.scene.redraw().map_err(gfx_error)?;
    probe.check(
        "a part of the notification",
        &[
            (diagonal(quarter_end - 1), quarter_on_window),
            (diagonal(quarter_end), notification_on_background),
            // These two pixels are next to the quarter, one on each axis.
            ((quarter_end, quarter_end - 1), notification_on_background),
            ((quarter_end - 1, quarter_end), notification_on_background),
        ],
    )?;

    probe.scene.surfaces_mut().remove(window);
    probe.scene.redraw().map_err(gfx_error)?;
    probe.check("a removed window", &outside)?;
    probe.check(
        "a removed window",
        &[
            (diagonal(WINDOW.x), BACKGROUND),
            (diagonal(NOTIFICATION.x), quarter_on_background),
            (diagonal(quarter_end - 1), quarter_on_background),
            (diagonal(quarter_end), notification_on_background),
        ],
    )
}

fn main() {
    exit_on_error("composition-probe", run());
    println!("composition-probe: ok");
}
