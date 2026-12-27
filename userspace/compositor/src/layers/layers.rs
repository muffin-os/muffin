use compositor_protocol::layer::{
    KeyboardMode, Layer, LayerOptions, LayerRole, MAX_FADE_TIME, Placement,
};
use gfx::api::Rect;

use crate::placement;

struct Entry<Id> {
    id: Id,
    options: LayerOptions,
    is_visible: bool,
}

impl<Id> Entry<Id> {
    fn is_launcher_or_sheet(&self) -> bool {
        matches!(
            self.options.role,
            LayerRole::Launcher | LayerRole::ShortcutSheet
        )
    }
}

/// `Layers` holds all layer surfaces of one screen, also the hidden ones.
///
/// A function that changes a surface has no effect for an unknown `Id`.
pub struct Layers<Id> {
    screen: Rect,
    // The surface that its client opened or showed last is at the end, because an activation and
    // the keyboard go to the newest surface.
    entries: Vec<Entry<Id>>,
    has_full_screen_window: bool,
}

impl<Id: Copy + Eq> Layers<Id> {
    #[must_use]
    pub fn new(screen_width: u32, screen_height: u32) -> Self {
        Self {
            screen: Rect {
                x: 0,
                y: 0,
                width: screen_width,
                height: screen_height,
            },
            entries: Vec::new(),
            has_full_screen_window: false,
        }
    }

    /// The new surface is hidden. It replaces a surface with the same `id`. A fade time longer
    /// than [`MAX_FADE_TIME`] becomes [`MAX_FADE_TIME`].
    pub fn add(&mut self, id: Id, options: LayerOptions) {
        self.remove(id);
        self.entries.push(Entry {
            id,
            options: LayerOptions {
                fade_time: options.fade_time.min(MAX_FADE_TIME),
                ..options
            },
            is_visible: false,
        });
    }

    pub fn remove(&mut self, id: Id) {
        self.entries.retain(|entry| entry.id != id);
    }

    #[must_use]
    pub fn options(&self, id: Id) -> Option<&LayerOptions> {
        self.entry(id).map(|entry| &entry.options)
    }

    #[must_use]
    pub fn options(&self, id: Id) -> &LayerOptions {
        &self.entries[self.index(id)].options
    }

    /// Returns the time of the fade that starts when the surface becomes visible.
    /// This time is the `fade_time` of the options, but not longer than
    /// [`MAX_FADE_TIME`].
    #[must_use]
    pub fn fade_time(&self, id: Id) -> Duration {
        self.options(id).fade_time.min(MAX_FADE_TIME)
    }

    pub fn set_placement(&mut self, id: Id, placement: Placement) {
        if let Some(entry) = self.entry_mut(id) {
            entry.options.placement = placement;
        }
    }

    /// A surface is visible from [`Layers::show`] to [`Layers::hide`], also while a window in the
    /// full screen covers it.
    #[must_use]
    pub fn is_visible(&self, id: Id) -> bool {
        self.entry(id).is_some_and(|entry| entry.is_visible)
    }

    /// A window in the full screen covers each surface of [`Layer::Bar`]. Such a surface stays
    /// visible for its client, and it keeps its exclusive zone.
    pub fn set_full_screen_window(&mut self, has_full_screen_window: bool) {
        self.has_full_screen_window = has_full_screen_window;
    }

    /// Returns also the hidden surfaces.
    pub fn covered(&self) -> impl Iterator<Item = Id> {
        self.entries
            .iter()
            .filter(|entry| self.is_entry_covered(entry))
            .map(|entry| entry.id)
    }

    #[must_use]
    pub fn is_covered(&self, id: Id) -> bool {
        self.entry(id)
            .is_some_and(|entry| self.is_entry_covered(entry))
    }

    #[must_use]
    pub fn is_on_screen(&self, id: Id) -> bool {
        self.is_visible(id) && !self.is_covered(id)
    }

    /// Returns the surface that becomes hidden, because the screen shows only one launcher or
    /// one shortcut sheet.
    pub fn show(&mut self, id: Id) -> Option<Id> {
        let index = self.entries.iter().position(|entry| entry.id == id)?;
        let mut shown = self.entries.remove(index);
        let replaced = self.entries.iter_mut().find(|entry| {
            entry.is_visible && entry.is_launcher_or_sheet() && shown.is_launcher_or_sheet()
        });
        let replaced = replaced.map(|entry| {
            entry.is_visible = false;
            entry.id
        });
        shown.is_visible = true;
        self.entries.push(shown);
        replaced
    }

    pub fn hide(&mut self, id: Id) {
        if let Some(entry) = self.entry_mut(id) {
            entry.is_visible = false;
        }
    }

    #[must_use]
    pub fn surface_with_exclusive_keyboard(&self) -> Option<Id> {
        self.visible()
            .rfind(|entry| {
                entry.options.keyboard_mode == KeyboardMode::Exclusive
                    && !self.is_entry_covered(entry)
            })
            .map(|entry| entry.id)
    }

    #[must_use]
    pub fn surface_to_hide_on_press_outside(&self) -> Option<Id> {
        self.visible()
            .find(|entry| entry.options.role == LayerRole::Launcher)
            .map(|entry| entry.id)
    }

    /// Returns the visible surface that its client showed last. When all surfaces with `role`
    /// are hidden, this is the one that its client opened or showed last.
    #[must_use]
    pub fn activation_target(&self, role: LayerRole) -> Option<Id> {
        let has_role = |entry: &&Entry<Id>| entry.options.role == role;
        self.visible()
            .rfind(has_role)
            .or_else(|| self.entries.iter().rfind(has_role))
            .map(|entry| entry.id)
    }

    /// Returns the screen without the exclusive zones of the visible surfaces. When the zones
    /// cover the full screen, one pixel remains.
    #[must_use]
    pub fn work_area(&self) -> Rect {
        let zones = self
            .visible()
            .filter_map(|entry| entry.options.placement.bounds.exclusive_zone());
        placement::work_area(self.screen, zones)
    }

    #[must_use]
    pub fn rect(&self, id: Id) -> Option<Rect> {
        self.options(id)
            .map(|options| self.place(&options.placement))
    }

    #[must_use]
    pub fn place(&self, placement: &Placement) -> Rect {
        placement::place(placement, self.screen, self.work_area())
    }

    fn is_entry_covered(&self, entry: &Entry<Id>) -> bool {
        self.has_full_screen_window && entry.options.layer == Layer::Bar
    }

    fn visible(&self) -> impl DoubleEndedIterator<Item = &Entry<Id>> {
        self.entries.iter().filter(|entry| entry.is_visible)
    }

    fn entry(&self, id: Id) -> Option<&Entry<Id>> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    fn entry_mut(&mut self, id: Id) -> Option<&mut Entry<Id>> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use compositor_protocol::layer::{Anchor, Bounds, Edge, ExclusiveZone};

    use super::*;

    type Names = Layers<&'static str>;

    fn options(role: LayerRole, keyboard_mode: KeyboardMode) -> LayerOptions {
        LayerOptions {
            role,
            layer: Layer::Overlay,
            placement: Placement {
                bounds: Bounds::WorkArea,
                horizontal: Anchor::Fill,
                vertical: Anchor::Fill,
            },
            keyboard_mode,
            fade_time: Duration::ZERO,
        }
    }

    fn hidden_layers(surfaces: &[(&'static str, LayerRole, KeyboardMode)]) -> Names {
        let mut layers = Layers::new(100, 80);
        for &(name, role, keyboard_mode) in surfaces {
            layers.add(name, options(role, keyboard_mode));
        }
        layers
    }

    #[test]
    fn the_launcher_and_the_sheet_hide_each_other() {
        let mut layers = hidden_layers(&[
            ("bar", LayerRole::Bar, KeyboardMode::OnActivation),
            ("launcher", LayerRole::Launcher, KeyboardMode::Exclusive),
            ("sheet", LayerRole::ShortcutSheet, KeyboardMode::Exclusive),
        ]);
        assert_eq!(layers.surface_with_exclusive_keyboard(), None);
        assert_eq!(layers.show("bar"), None);
        assert_eq!(layers.show("launcher"), None);
        assert_eq!(layers.surface_with_exclusive_keyboard(), Some("launcher"));
        assert_eq!(layers.surface_to_hide_on_press_outside(), Some("launcher"));

        assert_eq!(layers.show("sheet"), Some("launcher"));
        assert!(!layers.is_visible("launcher"));
        assert!(layers.is_visible("bar"));
        assert_eq!(layers.surface_with_exclusive_keyboard(), Some("sheet"));
        assert_eq!(layers.surface_to_hide_on_press_outside(), None);

        assert_eq!(layers.show("launcher"), Some("sheet"));
        layers.hide("launcher");
        assert_eq!(layers.surface_with_exclusive_keyboard(), None);
    }

    #[test]
    fn an_activation_goes_to_the_surface_that_became_visible_last() {
        let mode = KeyboardMode::OnActivation;
        let role = LayerRole::Notification;
        let mut layers = hidden_layers(&[("old", role, mode), ("new", role, mode)]);
        assert_eq!(layers.activation_target(LayerRole::Bar), None);
        assert_eq!(layers.activation_target(role), Some("new"));
        layers.show("new");
        layers.show("old");
        assert_eq!(layers.activation_target(role), Some("old"));
        layers.hide("old");
        assert_eq!(layers.activation_target(role), Some("new"));
        layers.remove("new");
        assert_eq!(layers.activation_target(role), Some("old"));
    }

    #[test]
    fn no_fade_is_longer_than_100_ms() {
        let mut layers = Layers::new(100, 80);
        for (millis, expected_millis) in [(0, 0), (80, 80), (100, 100), (101, 100)] {
            layers.add(
                millis,
                LayerOptions {
                    fade_time: Duration::from_millis(millis),
                    ..options(LayerRole::Notification, KeyboardMode::OnActivation)
                },
            );
            assert_eq!(
                layers.options(millis).unwrap().fade_time,
                Duration::from_millis(expected_millis)
            );
        }
    }

    #[test]
    fn only_a_visible_bar_decreases_the_work_area() {
        let mut layers =
            hidden_layers(&[("sheet", LayerRole::ShortcutSheet, KeyboardMode::Exclusive)]);
        let bar = |depth| Placement {
            bounds: Bounds::Screen {
                exclusive_zone: Some(ExclusiveZone {
                    edge: Edge::Top,
                    depth,
                }),
            },
            horizontal: Anchor::Fill,
            vertical: Anchor::Start {
                margin: 0,
                length: depth,
            },
        };
        layers.add(
            "bar",
            LayerOptions {
                placement: bar(28),
                ..options(LayerRole::Bar, KeyboardMode::Never)
            },
        );
        let below = |y| Rect {
            x: 0,
            y,
            width: 100,
            height: 80 - y,
        };
        assert_eq!(layers.work_area(), below(0));

        layers.show("bar");
        assert_eq!(layers.work_area(), below(28));
        assert_eq!(layers.rect("sheet"), Some(below(28)));
        layers.set_placement("bar", bar(10));
        assert_eq!(layers.work_area(), below(10));
        assert_eq!(
            layers.rect("bar"),
            Some(Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 10,
            })
        );
        layers.remove("bar");
        assert_eq!(layers.work_area(), below(0));
    }

    #[test]
    fn a_window_in_the_full_screen_covers_only_the_surfaces_of_the_bar_layer() {
        let mut layers =
            hidden_layers(&[("launcher", LayerRole::Launcher, KeyboardMode::Exclusive)]);
        let bar = LayerOptions {
            layer: Layer::Bar,
            ..options(LayerRole::Bar, KeyboardMode::Exclusive)
        };
        layers.add("bar", bar);
        layers.show("launcher");
        layers.show("bar");
        assert_eq!(layers.surface_with_exclusive_keyboard(), Some("bar"));

        layers.set_full_screen_window(true);
        assert_eq!(layers.covered().collect::<Vec<_>>(), ["bar"]);
        assert!(layers.is_visible("bar") && !layers.is_on_screen("bar"));
        assert!(layers.is_on_screen("launcher"));
        assert_eq!(layers.surface_with_exclusive_keyboard(), Some("launcher"));

        layers.set_full_screen_window(false);
        assert!(layers.is_on_screen("bar"));
    }

    #[test]
    fn an_unknown_surface_has_no_options_and_no_place() {
        let mut layers = hidden_layers(&[("bar", LayerRole::Bar, KeyboardMode::Never)]);
        layers.show("bar");
        let options = *layers.options("bar").unwrap();
        layers.set_placement("unknown", options.placement);
        layers.hide("unknown");
        assert_eq!(layers.show("unknown"), None);
        assert_eq!(layers.options("unknown"), None);
        assert_eq!(layers.rect("unknown"), None);
        assert!(!layers.is_visible("unknown") && !layers.is_covered("unknown"));
        assert!(layers.is_visible("bar"));
    }

    #[test]
    fn a_new_surface_replaces_the_surface_with_the_same_id() {
        let mut layers = hidden_layers(&[("bar", LayerRole::Bar, KeyboardMode::Never)]);
        layers.show("bar");
        layers.add("bar", options(LayerRole::Launcher, KeyboardMode::Never));
        assert!(layers.has_role("bar", LayerRole::Launcher));
        assert!(!layers.is_visible("bar"));
        layers.remove("bar");
        assert_eq!(layers.options("bar"), None);
    }
}
