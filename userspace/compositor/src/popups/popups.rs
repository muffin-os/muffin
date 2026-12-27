use std::error::Error;
use std::{fmt, iter};

use compositor_protocol::popup::{PopupKind, PopupPlacement};
use gfx::api::Rect;

use crate::placement;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidParent {
    OnItself,
    Tooltip,
    ChildMenu,
}

impl fmt::Display for InvalidParent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OnItself => "the parent of the popup is the popup itself or a popup on it",
            Self::Tooltip => "the parent of the popup is a tooltip",
            Self::ChildMenu => "the parent of the menu is a child menu",
        })
    }
}

impl Error for InvalidParent {}

#[derive(Debug, Clone, Copy)]
pub struct Popup<Id> {
    pub id: Id,
    /// This is an open popup, or a surface that is not a popup.
    pub parent: Id,
    pub kind: PopupKind,
    pub placement: PopupPlacement,
}

/// The menus are a chain: a maximum of one menu is on a surface that is not a popup, and
/// a maximum of one menu is on that menu.
pub struct Popups<Id> {
    screen_size: (u32, u32),
    popups_parents_first: Vec<Popup<Id>>,
}

impl<Id: Copy + Eq> Popups<Id> {
    #[must_use]
    pub fn new(screen_width: u32, screen_height: u32) -> Self {
        Self {
            screen_size: (screen_width, screen_height),
            popups_parents_first: Vec::new(),
        }
    }

    pub fn check_parent(&self, parent: Id, kind: PopupKind) -> Result<(), InvalidParent> {
        let Some(parent) = self.popup(parent) else {
            return Ok(());
        };
        match (parent.kind, kind) {
            (PopupKind::Tooltip, _) => Err(InvalidParent::Tooltip),
            (PopupKind::Menu, PopupKind::Menu) if self.is_open(parent.parent) => {
                Err(InvalidParent::ChildMenu)
            }
            (PopupKind::Menu, _) => Ok(()),
        }
    }

    /// Returns the popups that the new one closes, a child before its parent. They include an
    /// open popup with the same `id`.
    pub fn open(&mut self, popup: Popup<Id>) -> Result<Vec<Id>, InvalidParent> {
        let Popup {
            id, parent, kind, ..
        } = popup;
        if parent == id || self.ancestors(parent).any(|ancestor| ancestor == id) {
            return Err(InvalidParent::OnItself);
        }
        self.check_parent(parent, kind)?;
        let mut closed = self.close(id);
        let replaced = self.popups_parents_first.iter().find(|open| match kind {
            PopupKind::Menu => open.kind == PopupKind::Menu && open.id != parent,
            PopupKind::Tooltip => open.kind == PopupKind::Tooltip && open.parent == parent,
        });
        if let Some(replaced) = replaced.map(|open| open.id) {
            closed.extend(self.close(replaced));
        }
        self.popups_parents_first.push(popup);
        Ok(closed)
    }

    /// Closes each popup that is on the surface `id`, and the popup `id` itself when it
    /// is an open popup. Returns them, a child before its parent.
    pub fn close(&mut self, id: Id) -> Vec<Id> {
        let mut closed = Vec::new();
        self.popups_parents_first.retain(|popup| {
            let is_closed = popup.id == id || popup.parent == id || closed.contains(&popup.parent);
            if is_closed {
                closed.push(popup.id);
            }
            !is_closed
        });
        closed.reverse();
        closed
    }

    #[must_use]
    pub fn is_open(&self, id: Id) -> bool {
        self.popup(id).is_some()
    }

    /// Has no effect when `id` is not an open popup.
    pub fn set_placement(&mut self, id: Id, placement: PopupPlacement) {
        if let Some(popup) = self
            .popups_parents_first
            .iter_mut()
            .find(|popup| popup.id == id)
        {
            popup.placement = placement;
        }
    }

    pub fn iter_parents_first(&self) -> impl Iterator<Item = &Popup<Id>> {
        self.popups_parents_first.iter()
    }

    #[must_use]
    pub fn place(&self, placement: &PopupPlacement, parent_origin_on_screen: (u32, u32)) -> Rect {
        placement::place(placement, parent_origin_on_screen, self.screen_size)
    }

    #[must_use]
    pub fn menu_with_keyboard(&self) -> Option<Id> {
        self.menus().next_back()
    }

    /// The child of the returned menu closes with it.
    #[must_use]
    pub fn menu_to_close_on_press(&self, pressed: Option<Id>) -> Option<Id> {
        // The menus are one chain, so a press on one of them keeps all of them open.
        let is_on_menu = self.menus().any(|menu| pressed == Some(menu));
        self.first_menu().filter(|_| !is_on_menu)
    }

    /// Returns the open menu that is not on a different menu.
    #[must_use]
    pub fn first_menu(&self) -> Option<Id> {
        self.menus().next()
    }

    /// Returns the surface at the start of the chain that contains `id`. For a surface that is
    /// not an open popup, this is the surface itself.
    #[must_use]
    pub fn root(&self, id: Id) -> Id {
        self.ancestors(id).last().unwrap_or(id)
    }

    fn ancestors(&self, id: Id) -> impl Iterator<Item = Id> {
        let parent = |id| self.popup(id).map(|popup| popup.parent);
        iter::successors(parent(id), move |&ancestor| parent(ancestor))
    }

    fn menus(&self) -> impl DoubleEndedIterator<Item = Id> {
        self.popups_parents_first
            .iter()
            .filter(|popup| popup.kind == PopupKind::Menu)
            .map(|popup| popup.id)
    }

    fn popup(&self, id: Id) -> Option<&Popup<Id>> {
        self.popups_parents_first
            .iter()
            .find(|popup| popup.id == id)
    }
}

#[cfg(test)]
mod tests {
    use compositor_protocol::popup::{AnchorRect, Side};

    use super::*;

    const PLACEMENT: PopupPlacement = PopupPlacement {
        anchor: AnchorRect {
            x: 10,
            y: 20,
            width: 60,
            height: 28,
        },
        side: Side::Below,
        gap: 0,
        width: 200,
        height: 120,
    };

    fn open(
        popups: &mut Popups<&'static str>,
        id: &'static str,
        parent: &'static str,
        kind: PopupKind,
    ) -> Vec<&'static str> {
        popups
            .open(Popup {
                id,
                parent,
                kind,
                placement: PLACEMENT,
            })
            .unwrap()
    }

    fn menu_with_child_and_tooltips() -> Popups<&'static str> {
        let mut popups = Popups::new(800, 600);
        for (id, parent, kind) in [
            ("menu", "window", PopupKind::Menu),
            ("menu tooltip", "menu", PopupKind::Tooltip),
            ("child", "menu", PopupKind::Menu),
            ("child tooltip", "child", PopupKind::Tooltip),
        ] {
            assert_eq!(open(&mut popups, id, parent, kind), Vec::<&str>::new());
        }
        popups
    }

    #[test]
    fn the_keyboard_goes_through_the_menus_from_the_top() {
        let mut popups = menu_with_child_and_tooltips();
        assert_eq!(popups.menu_with_keyboard(), Some("child"));
        assert_eq!(popups.close("child"), ["child tooltip", "child"]);
        assert_eq!(popups.menu_with_keyboard(), Some("menu"));
        assert_eq!(popups.close("menu"), ["menu tooltip", "menu"]);
        assert_eq!(popups.menu_with_keyboard(), None);

        open(&mut popups, "tooltip", "window", PopupKind::Tooltip);
        assert_eq!(
            popups.menu_with_keyboard(),
            None,
            "a tooltip takes no input"
        );
    }

    #[test]
    fn a_press_outside_the_menus_closes_the_first_menu() {
        let popups = menu_with_child_and_tooltips();
        assert_eq!(popups.menu_to_close_on_press(Some("window")), Some("menu"));
        assert_eq!(popups.menu_to_close_on_press(None), Some("menu"));
        assert_eq!(popups.menu_to_close_on_press(Some("menu")), None);
        assert_eq!(popups.menu_to_close_on_press(Some("child")), None);

        let mut popups = Popups::new(800, 600);
        open(&mut popups, "tooltip", "window", PopupKind::Tooltip);
        assert_eq!(popups.menu_to_close_on_press(Some("window")), None);
    }

    #[test]
    fn the_popups_of_a_surface_close_with_it() {
        let mut popups = menu_with_child_and_tooltips();
        open(&mut popups, "tooltip", "bar", PopupKind::Tooltip);
        assert_eq!(
            popups.close("window"),
            ["child tooltip", "child", "menu tooltip", "menu"]
        );
        assert!(popups.is_open("tooltip"));
        assert_eq!(popups.close("window"), Vec::<&str>::new());
    }

    #[test]
    fn a_new_menu_closes_each_menu_that_is_not_its_parent() {
        let mut popups = menu_with_child_and_tooltips();
        assert_eq!(
            open(&mut popups, "second child", "menu", PopupKind::Menu),
            ["child tooltip", "child"]
        );
        assert_eq!(
            open(&mut popups, "other menu", "bar", PopupKind::Menu),
            ["second child", "menu tooltip", "menu"]
        );
        assert_eq!(popups.menu_with_keyboard(), Some("other menu"));
    }

    #[test]
    fn a_new_tooltip_closes_only_the_tooltip_of_the_same_parent() {
        let mut popups = menu_with_child_and_tooltips();
        assert_eq!(
            open(&mut popups, "new", "child", PopupKind::Tooltip),
            ["child tooltip"]
        );
        assert!(popups.is_open("menu tooltip"));
    }

    #[test]
    fn a_menu_has_one_level_of_child_menus() {
        let popups = menu_with_child_and_tooltips();
        assert_eq!(
            popups.check_parent("child", PopupKind::Menu),
            Err(InvalidParent::ChildMenu)
        );
        assert_eq!(popups.check_parent("child", PopupKind::Tooltip), Ok(()));
        for kind in [PopupKind::Menu, PopupKind::Tooltip] {
            assert_eq!(
                popups.check_parent("menu tooltip", kind),
                Err(InvalidParent::Tooltip)
            );
        }
    }

    #[test]
    fn a_popup_belongs_to_the_surface_below_its_chain() {
        let popups = menu_with_child_and_tooltips();
        for surface in ["child tooltip", "child", "menu", "window"] {
            assert_eq!(popups.root(surface), "window");
        }
        assert_eq!(popups.root("bar"), "bar");
    }

    #[test]
    fn a_parent_comes_before_its_popups() {
        let popups = menu_with_child_and_tooltips();
        assert!(
            popups
                .iter_parents_first()
                .map(|popup| (popup.id, popup.parent))
                .eq([
                    ("menu", "window"),
                    ("menu tooltip", "menu"),
                    ("child", "menu"),
                    ("child tooltip", "child"),
                ])
        );
    }

    #[test]
    fn a_popup_with_an_invalid_parent_does_not_open() {
        let mut popups = menu_with_child_and_tooltips();
        for (parent, error) in [
            ("new", InvalidParent::OnItself),
            ("child", InvalidParent::ChildMenu),
            ("child tooltip", InvalidParent::Tooltip),
        ] {
            let popup = Popup {
                id: "new",
                parent,
                kind: PopupKind::Menu,
                placement: PLACEMENT,
            };
            assert_eq!(popups.open(popup), Err(error));
        }
        assert!(!popups.is_open("new"));
        assert!(popups.is_open("child tooltip"));
    }

    #[test]
    fn a_surface_does_not_open_as_a_popup_on_its_own_popup() {
        let mut popups = menu_with_child_and_tooltips();
        for (id, parent) in [("menu", "child"), ("window", "menu"), ("window", "child")] {
            let popup = Popup {
                id,
                parent,
                kind: PopupKind::Tooltip,
                placement: PLACEMENT,
            };
            assert_eq!(popups.open(popup), Err(InvalidParent::OnItself));
        }
        assert_eq!(
            popups.close("window"),
            ["child tooltip", "child", "menu tooltip", "menu"]
        );
    }

    #[test]
    fn a_popup_replaces_the_popup_with_the_same_id() {
        let mut popups = menu_with_child_and_tooltips();
        assert_eq!(
            open(&mut popups, "child", "window", PopupKind::Tooltip),
            ["child tooltip", "child"]
        );
        assert_eq!(popups.root("child"), "window");
        assert_eq!(popups.menu_with_keyboard(), Some("menu"));
    }

    #[test]
    fn a_popup_moves_with_its_parent_and_its_placement() {
        let mut popups = menu_with_child_and_tooltips();
        let position = |popups: &Popups<_>, origin| {
            let menu = popups.popup("menu").unwrap();
            let rect = popups.place(&menu.placement, origin);
            (rect.x, rect.y)
        };
        assert_eq!(position(&popups, (100, 100)), (110, 148));
        assert_eq!(position(&popups, (200, 150)), (210, 198));
        popups.set_placement(
            "menu",
            PopupPlacement {
                gap: 4,
                ..PLACEMENT
            },
        );
        assert_eq!(position(&popups, (100, 100)), (110, 152));
    }
}
