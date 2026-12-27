use std::mem;

use compositor_cursor::sprite::VisiblePart;
use gfx::api::Rect;

/// A surface on a higher layer covers all surfaces on the layers below it. The
/// variants are in the order from the bottom to the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Background,
    Window,
    Bar,
    Notification,
    Overlay,
    Menu,
    Tooltip,
}

/// The value goes from 0 for an invisible surface to 255 for an opaque one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opacity(pub u8);

impl Opacity {
    pub const OPAQUE: Self = Self(u8::MAX);

    #[must_use]
    pub fn is_opaque(self) -> bool {
        self == Self::OPAQUE
    }
}

pub trait Texture {
    fn size_px(&self) -> (u32, u32);
}

#[derive(Debug)]
pub struct Surface<T> {
    texture: T,
    place: Rect,
    layer: Layer,
    opacity: Opacity,
    is_visible: bool,
}

impl<T: Texture> Surface<T> {
    /// The new surface is hidden until [`SurfaceStack::show`].
    #[must_use]
    pub fn new(texture: T, (x, y): (u32, u32), layer: Layer, opacity: Opacity) -> Self {
        let (width, height) = texture.size_px();
        Self {
            texture,
            place: Rect {
                x,
                y,
                width,
                height,
            },
            layer,
            opacity,
            is_visible: false,
        }
    }

    #[must_use]
    pub fn clip(&self, texture_rect: Rect) -> Option<Rect> {
        let (width, height) = self.texture.size_px();
        texture_rect.intersection(Rect {
            x: 0,
            y: 0,
            width,
            height,
        })
    }

    fn place_cut_to_texture(&self, place: Rect) -> Rect {
        let (texture_width, texture_height) = self.texture.size_px();
        Rect {
            width: place.width.min(texture_width),
            height: place.height.min(texture_height),
            ..place
        }
    }
}

impl<T> Surface<T> {
    #[must_use]
    pub fn texture(&self) -> &T {
        &self.texture
    }

    fn screen_rect_of(&self, texture_rect: Rect) -> Rect {
        Rect {
            x: self.place.x.saturating_add(texture_rect.x),
            y: self.place.y.saturating_add(texture_rect.y),
            ..texture_rect
        }
    }

    fn visible_rect_in(&self, screen_rect: Rect) -> Option<Rect> {
        self.is_visible
            .then(|| self.place.intersection(screen_rect))
            .flatten()
    }

    fn takes_input_at(&self, pixel: Rect) -> bool {
        self.is_visible && self.layer.takes_input() && self.place.intersects(pixel)
    }

    fn hides_all_below_in(&self, screen_rect: Rect) -> bool {
        self.is_visible
            && self.opacity.is_opaque()
            && self.place.intersection(screen_rect) == Some(screen_rect)
    }

    fn visible_part_in(&self, screen_rect: Rect) -> Option<SurfacePart<'_, T>> {
        let visible = self.visible_rect_in(screen_rect)?;
        Some(SurfacePart {
            texture: &self.texture,
            visible: VisiblePart {
                source: Rect {
                    x: visible.x - self.place.x,
                    y: visible.y - self.place.y,
                    ..visible
                },
                screen_position: (visible.x, visible.y),
            },
            opacity: self.opacity,
        })
    }
}

#[derive(Debug)]
pub struct SurfacePart<'a, T> {
    pub texture: &'a T,
    pub visible: VisiblePart,
    pub opacity: Opacity,
}

// We do not derive `Clone`, because `SurfaceStack::remove` takes the id. With a copy, an id without
// a surface could exist.
#[derive(Debug, PartialEq, Eq)]
pub struct SurfaceId(u64);

/// This is the position of a surface in its layer. A surface with a higher rank
/// is above a surface with a lower rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rank(u64);

#[derive(Debug)]
struct Entry<T> {
    id: SurfaceId,
    rank: Rank,
    surface: Surface<T>,
}

#[derive(Debug)]
pub struct SurfaceStack<T> {
    screen: Rect,
    entries_from_bottom: Vec<Entry<T>>,
    next_id: u64,
    next_rank: u64,
    changed_rects: Vec<Rect>,
}

impl<T> SurfaceStack<T> {
    #[must_use]
    pub fn new(screen_width: u32, screen_height: u32) -> Self {
        Self {
            screen: Rect {
                x: 0,
                y: 0,
                width: screen_width,
                height: screen_height,
            },
            entries_from_bottom: Vec::new(),
            next_id: 0,
            next_rank: 0,
            changed_rects: Vec::new(),
        }
    }

    #[must_use]
    pub fn screen(&self) -> Rect {
        self.screen
    }

    /// Puts `surface` above the other surfaces of its layer.
    pub fn add(&mut self, surface: Surface<T>) -> SurfaceId {
        let rank = self.next_rank();
        self.add_at(rank, surface)
    }

    /// Returns a rank that is higher than all earlier ones.
    pub fn next_rank(&mut self) -> Rank {
        let rank = Rank(self.next_rank);
        self.next_rank += 1;
        rank
    }

    /// Puts `surface` at `rank` in its layer. More than one surface can have the
    /// same rank. The last one of them is on top.
    pub fn add_at(&mut self, rank: Rank, surface: Surface<T>) -> SurfaceId {
        let id = self.next_id;
        self.next_id += 1;
        let index = self
            .entries_from_bottom
            .partition_point(|below| (below.surface.layer, below.rank) <= (surface.layer, rank));
        self.entries_from_bottom.insert(
            index,
            Entry {
                id: SurfaceId(id),
                rank,
                surface,
            },
        );
        SurfaceId(id)
    }

    pub fn remove(&mut self, id: SurfaceId) {
        self.mark_fully_changed(&id);
        self.entries_from_bottom.remove(self.index(&id));
    }

    #[must_use]
    pub fn get(&self, id: &SurfaceId) -> &Surface<T> {
        &self.entries_from_bottom[self.index(id)].surface
    }

    fn get_mut(&mut self, id: &SurfaceId) -> &mut Surface<T> {
        let index = self.index(id);
        &mut self.entries_from_bottom[index].surface
    }

    /// Returns the top surface that takes the input at the pixel `(x, y)` of the
    /// screen. This is a visible surface. A surface on [`Layer::DropOutline`] or
    /// [`Layer::Tooltip`] takes no input, so the result is the surface below it.
    #[must_use]
    pub fn input_target_at(&self, (x, y): (u32, u32)) -> Option<&SurfaceId> {
        let pixel = Rect {
            x,
            y,
            width: 1,
            height: 1,
        };
        self.entries_from_bottom
            .iter()
            .rfind(|Entry { surface, .. }| {
                surface.is_visible
                    && surface.layer.takes_input()
                    && intersection(surface.rect, pixel).is_some()
            })
            .map(|entry| &entry.id)
    }

    pub fn show(&mut self, id: &SurfaceId) {
        self.get_mut(id).is_visible = true;
        self.mark_fully_changed(id);
    }

    pub fn hide(&mut self, id: &SurfaceId) {
        self.mark_fully_changed(id);
        self.get_mut(id).is_visible = false;
    }

    /// An invisible surface with an opacity of 0 is different from a hidden one:
    /// [`SurfaceStack::input_target_at`] finds it.
    pub fn set_opacity(&mut self, id: &SurfaceId, opacity: Opacity) {
        self.get_mut(id).opacity = opacity;
        self.mark_fully_changed(id);
    }

    /// Puts a surface at `place` on the screen. The texture starts at the
    /// top-left corner of `place`, and the edges of `place` cut it off. A texture
    /// that is smaller than `place` covers only a part of it.
    pub fn set_place(&mut self, id: &SurfaceId, place: Rect)
    where
        T: Texture,
    {
        let before = self.rect_on_screen(id);
        let surface = self.get_mut(id);
        let clipped_place = surface.place_cut_to_texture(place);
        if surface.place == clipped_place {
            return;
        }
        surface.place = clipped_place;
        self.changed_rects.extend(before);
        self.mark_fully_changed(id);
    }

    pub fn mark_fully_changed(&mut self, id: &SurfaceId) {
        self.changed_rects.extend(self.rect_on_screen(id));
    }

    pub fn mark_changed(&mut self, id: &SurfaceId, texture_rect: Rect) {
        let surface = self.get(id);
        let screen_rect = Rect {
            x: surface.place.x.saturating_add(texture_rect.x),
            y: surface.place.y.saturating_add(texture_rect.y),
            ..texture_rect
        };
        let changed = self
            .rect_on_screen(id)
            .and_then(|visible| screen_rect.intersection(visible));
        self.changed_rects.extend(changed);
    }

    /// Returns `None` when no pixel of the surface is on the screen.
    #[must_use]
    pub fn rect_on_screen(&self, id: &SurfaceId) -> Option<Rect> {
        self.get(id).visible_rect_in(self.screen)
    }

    #[must_use]
    pub fn take_changed_rects(&mut self) -> Vec<Rect> {
        mem::take(&mut self.changed_rects)
    }

    /// Returns the parts of the visible surfaces in `screen_rect`, from the bottom to the top.
    /// The result leaves out each surface below one that hides it.
    pub fn parts_in(&self, screen_rect: Rect) -> impl Iterator<Item = SurfacePart<'_, T>> {
        let lowest_index = self
            .entries_from_bottom
            .iter()
            .rposition(|entry| entry.surface.hides_all_below_in(screen_rect))
            .unwrap_or(0);
        self.entries_from_bottom[lowest_index..]
            .iter()
            .filter_map(move |entry| entry.surface.visible_part_in(screen_rect))
    }

    fn index(&self, id: &SurfaceId) -> usize {
        self.entries_from_bottom
            .iter()
            .position(|entry| entry.id == *id)
            .expect("each id has a surface until `remove` takes the id")
    }
}

trait RectExt {
    fn intersection(self, other: Self) -> Option<Rect>;
}

impl RectExt for Rect {
    fn intersection(self, other: Self) -> Option<Rect> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let x_end = (self.x.saturating_add(self.width)).min(other.x.saturating_add(other.width));
        let y_end = (self.y.saturating_add(self.height)).min(other.y.saturating_add(other.height));
        self.intersects(other).then(|| Rect {
            x,
            y,
            width: x_end - x,
            height: y_end - y,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = rect(0, 0, 100, 80);

    const fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    struct NamedTexture {
        name: &'static str,
        size: (u32, u32),
    }

    impl Texture for NamedTexture {
        fn size_px(&self) -> (u32, u32) {
            self.size
        }
    }

    type NamedStack = SurfaceStack<NamedTexture>;

    fn stack_with_visible_background() -> NamedStack {
        let mut stack = SurfaceStack::new(SCREEN.width, SCREEN.height);
        show_new(&mut stack, "background", SCREEN, Layer::Background);
        let _ = stack.take_changed_rects();
        stack
    }

    fn surface(
        name: &'static str,
        place: Rect,
        layer: Layer,
        opacity: Opacity,
    ) -> Surface<NamedTexture> {
        let texture = NamedTexture {
            name,
            size: (place.width, place.height),
        };
        Surface::new(texture, (place.x, place.y), layer, opacity)
    }

    fn show_new(
        stack: &mut NamedStack,
        name: &'static str,
        place: Rect,
        layer: Layer,
    ) -> SurfaceId {
        let id = stack.add(surface(name, place, layer, Opacity::OPAQUE));
        stack.show(&id);
        id
    }

    fn names_in(stack: &NamedStack, rect: Rect) -> Vec<&'static str> {
        stack.parts_in(rect).map(|part| part.texture.name).collect()
    }

    #[test]
    fn the_layer_sets_the_order_before_the_age() {
        let mut stack = stack_with_visible_background();
        let place = rect(10, 10, 20, 20);
        for (name, layer) in [
            ("tooltip", Layer::Tooltip),
            ("menu", Layer::Menu),
            ("overlay", Layer::Overlay),
            ("notification", Layer::Notification),
            ("bar", Layer::Bar),
            ("old window", Layer::Window),
            ("new window", Layer::Window),
        ] {
            show_new(&mut stack, name, place, layer);
        }

        assert_eq!(
            names_in(&stack, SCREEN),
            [
                "background",
                "old window",
                "new window",
                "bar",
                "notification",
                "overlay",
                "menu",
                "tooltip",
            ]
        );
    }

    #[test]
    fn a_reserved_rank_keeps_its_position() {
        let mut stack = stack_with_visible_background();
        let place = rect(10, 10, 20, 20);
        let window = |name| surface(name, place, Layer::Window, Opacity::OPAQUE);
        let lower = stack.next_rank();
        let upper = stack.next_rank();
        assert!(upper > lower);
        for (rank, name) in [(upper, "upper"), (lower, "old lower"), (lower, "new lower")] {
            let id = stack.add_at(rank, window(name));
            stack.show(&id);
        }
        assert_eq!(
            names_in(&stack, SCREEN),
            ["background", "old lower", "new lower", "upper"]
        );
    }

    #[test]
    fn a_removed_surface_uncovers_the_surfaces_below_it() {
        let mut stack = stack_with_visible_background();
        show_new(&mut stack, "lower", rect(10, 10, 40, 40), Layer::Window);
        let upper = show_new(&mut stack, "upper", rect(30, 30, 40, 40), Layer::Window);
        let _ = stack.take_changed_rects();

        stack.remove(upper);

        let changed = stack.take_changed_rects();
        assert_eq!(changed, [rect(30, 30, 40, 40)]);
        let parts: Vec<_> = stack
            .parts_in(changed[0])
            .map(|part| {
                let VisiblePart {
                    source,
                    screen_position,
                } = part.visible;
                (part.texture.name, source, screen_position)
            })
            .collect();
        assert_eq!(
            parts,
            [
                ("background", rect(30, 30, 40, 40), (30, 30)),
                ("lower", rect(20, 20, 20, 20), (30, 30)),
            ]
        );
    }

    #[test]
    fn a_hidden_surface_has_no_part_and_no_change() {
        let mut stack = stack_with_visible_background();
        let window = rect(10, 10, 20, 20);
        let id = stack.add(surface("window", window, Layer::Window, Opacity::OPAQUE));
        stack.mark_changed(&id, rect(0, 0, 5, 5));

        assert_eq!(stack.rect_on_screen(&id), None);
        assert_eq!(names_in(&stack, SCREEN), ["background"]);
        assert_eq!(names_in(&stack, window), ["background"]);
        assert_eq!(stack.take_changed_rects(), []);

        stack.show(&id);
        assert_eq!(stack.take_changed_rects(), [window]);

        stack.mark_changed(&id, rect(1, 2, 5, 5));
        assert_eq!(stack.take_changed_rects(), [rect(11, 12, 5, 5)]);
    }

    #[test]
    fn a_surface_that_hides_or_moves_uncovers_its_old_place() {
        let mut stack = stack_with_visible_background();
        let old_place = rect(10, 10, 20, 20);
        let new_place = rect(15, 40, 20, 20);
        let id = show_new(&mut stack, "bar", old_place, Layer::Bar);
        let _ = stack.take_changed_rects();

        stack.set_place(&id, new_place);
        assert_eq!(stack.take_changed_rects(), [old_place, new_place]);
        assert_eq!(names_in(&stack, new_place), ["bar"]);
        assert_eq!(names_in(&stack, old_place), ["background"]);

        stack.hide(&id);
        assert_eq!(stack.take_changed_rects(), [new_place]);
        assert_eq!(names_in(&stack, new_place), ["background"]);

        stack.set_place(&id, old_place);
        assert_eq!(stack.take_changed_rects(), [], "a hidden surface");
        stack.show(&id);
        assert_eq!(stack.take_changed_rects(), [old_place]);
    }

    #[test]
    fn a_surface_takes_input_before_it_is_opaque() {
        let mut stack = stack_with_visible_background();
        let place = rect(10, 10, 20, 20);
        let id = stack.add(surface(
            "notification",
            place,
            Layer::Notification,
            Opacity(0),
        ));
        stack.show(&id);
        assert_eq!(stack.input_target_at((10, 10)), Some(&id));
        assert_eq!(names_in(&stack, place), ["background", "notification"]);
        let _ = stack.take_changed_rects();

        stack.set_opacity(&id, Opacity::OPAQUE);
        assert_eq!(stack.take_changed_rects(), [place]);
        assert_eq!(names_in(&stack, place), ["notification"]);
    }

    #[test]
    fn the_top_visible_surface_covers_a_pixel() {
        let mut stack = stack_with_visible_background();
        let window = show_new(&mut stack, "window", rect(10, 10, 20, 20), Layer::Window);
        let bar = stack.add(surface(
            "bar",
            rect(0, 0, 100, 15),
            Layer::Bar,
            Opacity::OPAQUE,
        ));
        assert_eq!(stack.input_target_at((10, 10)), Some(&window));

        stack.show(&bar);
        assert_eq!(stack.input_target_at((10, 14)), Some(&bar));
        assert_eq!(stack.input_target_at((10, 15)), Some(&window));
        let background = stack.input_target_at((30, 15)).unwrap();
        assert_eq!(stack.get(background).texture().name, "background");
        assert_eq!(stack.input_target_at((SCREEN.width, 0)), None);
    }

    #[test]
    fn a_drop_outline_and_a_tooltip_take_no_input() {
        let mut stack = stack_with_visible_background();
        let window = show_new(&mut stack, "window", rect(0, 0, 50, 50), Layer::Window);
        show_new(&mut stack, "outline", rect(0, 0, 20, 2), Layer::DropOutline);
        assert_eq!(names_in(&stack, rect(0, 0, 1, 1)), ["outline"]);
        assert_eq!(stack.input_at((0, 0)), Some(&window));
        show_new(&mut stack, "tooltip", rect(0, 0, 20, 20), Layer::Tooltip);
        assert_eq!(names_in(&stack, rect(0, 0, 1, 1)), ["tooltip"]);
        assert_eq!(stack.input_target_at((0, 0)), Some(&window));

        let menu = show_new(&mut stack, "menu", rect(0, 0, 10, 10), Layer::Menu);
        assert_eq!(stack.input_target_at((0, 0)), Some(&menu));
    }

    #[test]
    fn a_place_smaller_than_the_texture_cuts_the_surface_off() {
        let mut stack = stack();
        let large = rect(10, 10, 30, 20);
        let small = rect(10, 10, 12, 20);
        let id = show_new(&mut stack, "window", large, Layer::Window);
        let _ = stack.take_changed();

        stack.set_place(&id, small);
        assert_eq!(stack.take_changed(), [large, small]);
        let right_of_place = rect(22, 10, 18, 20);
        assert_eq!(names_in(&stack, right_of_place), ["background"]);
        assert_eq!(stack.input_at((21, 10)), Some(&id));
        assert_ne!(stack.input_at((22, 10)), Some(&id));

        stack.mark_changed(&id, rect(10, 0, 20, 5));
        assert_eq!(stack.take_changed(), [rect(20, 10, 2, 5)]);

        // The texture does not become larger than it is.
        stack.set_place(&id, rect(10, 10, 60, 60));
        assert_eq!(stack.take_changed(), [small, large]);

        stack.set_place(&id, rect(10, 10, 0, 20));
        assert_eq!(stack.take_changed(), [large]);
        assert_eq!(names_in(&stack, SCREEN), ["background"]);
        assert_eq!(stack.rect_on_screen(&id), None);
    }

    #[test]
    fn a_place_smaller_than_the_texture_cuts_the_surface_off() {
        let mut stack = stack_with_visible_background();
        let large = rect(10, 10, 30, 20);
        let small = rect(10, 10, 12, 20);
        let id = show_new(&mut stack, "window", large, Layer::Window);
        let _ = stack.take_changed_rects();

        stack.set_place(&id, small);
        assert_eq!(stack.take_changed_rects(), [large, small]);
        let right_of_place = rect(22, 10, 18, 20);
        assert_eq!(names_in(&stack, right_of_place), ["background"]);
        assert_eq!(stack.input_target_at((21, 10)), Some(&id));
        assert_ne!(stack.input_target_at((22, 10)), Some(&id));

        stack.mark_changed(&id, rect(10, 0, 20, 5));
        assert_eq!(stack.take_changed_rects(), [rect(20, 10, 2, 5)]);

        stack.set_place(&id, rect(10, 10, 60, 60));
        assert_eq!(stack.take_changed_rects(), [small, large]);

        stack.set_place(&id, rect(10, 10, 0, 20));
        assert_eq!(stack.take_changed_rects(), [large]);
        assert_eq!(names_in(&stack, SCREEN), ["background"]);
        assert_eq!(stack.rect_on_screen(&id), None);
    }

    #[test]
    fn the_screen_edge_cuts_a_changed_rectangle() {
        let mut stack = stack_with_visible_background();
        let corner = show_new(&mut stack, "corner", rect(90, 70, 40, 40), Layer::Window);
        assert_eq!(stack.take_changed_rects(), [rect(90, 70, 10, 10)]);
        stack.mark_changed(&corner, rect(20, 0, 5, 5));
        assert_eq!(stack.take_changed_rects(), [], "right of the screen");

        let far = show_new(
            &mut stack,
            "far",
            rect(u32::MAX, 0, u32::MAX, 5),
            Layer::Window,
        );
        stack.mark_changed(&far, rect(1, 0, 1, 1));
        stack.remove(far);
        assert_eq!(stack.take_changed_rects(), [], "at the largest position");
    }

    #[test]
    fn only_an_opaque_surface_hides_the_surfaces_below_it() {
        let mut stack = stack_with_visible_background();
        show_new(&mut stack, "window", rect(10, 10, 40, 40), Layer::Window);
        let inside = rect(20, 20, 5, 5);
        assert_eq!(names_in(&stack, inside), ["window"]);
        assert_eq!(
            names_in(&stack, rect(5, 20, 10, 5)),
            ["background", "window"],
            "the window covers only a part"
        );

        let fading = stack.add(surface(
            "fading",
            rect(10, 10, 40, 40),
            Layer::Notification,
            Opacity(254),
        ));
        stack.show(&fading);
        assert_eq!(names_in(&stack, inside), ["window", "fading"]);
    }
}
