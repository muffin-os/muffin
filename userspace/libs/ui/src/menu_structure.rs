//! The rules of `docs/design/guidelines/menu-structure.md` for the menus of an
//! application.
//!
//! [`violations`] does not know the meaning of a title or an item. Thus a person must
//! find these errors:
//!
//! - The first title is not the name of the application.
//! - An optional menu is before `Selection` or `Window`, in the place of the
//!   document menu.
//! - A menu has a command that acts on the object of a different menu.
//! - Two commands with different ids do the same.

use std::collections::HashMap;
use std::fmt;

use crate::audit::{MenuEntry, MenuOutline};
use crate::writing::{self, TextKind};

pub const MAX_TITLES: usize = 7;

/// The maximum applies to a menu and to a submenu. A submenu counts as one item of its
/// menu, and a separator does not count.
pub const MAX_ITEMS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardMenu {
    Selection,
    Window,
}

impl StandardMenu {
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Selection => "Selection",
            Self::Window => "Window",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Violation<'a> {
    TooManyTitles {
        title_count: usize,
    },
    TooManyItems {
        menu: &'a str,
        item_count: usize,
    },
    SubmenuInSubmenu {
        outer: &'a str,
        inner: &'a str,
    },
    /// The two menus can be the same menu.
    RepeatedCommand {
        label: &'a str,
        first_menu: &'a str,
        second_menu: &'a str,
    },
    TitleWithoutObject {
        title: &'a str,
    },
    MisplacedMenu(StandardMenu),
}

impl fmt::Display for Violation<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::TooManyTitles { title_count } => write!(
                f,
                "the menu row has {title_count} titles, but it can have a maximum of {MAX_TITLES}"
            ),
            Self::TooManyItems { menu, item_count } => write!(
                f,
                "the menu `{menu}` has {item_count} items, but it can have a maximum of {MAX_ITEMS}"
            ),
            Self::SubmenuInSubmenu { outer, inner } => {
                write!(f, "the submenu `{outer}` contains the submenu `{inner}`")
            }
            Self::RepeatedCommand {
                label,
                first_menu,
                second_menu,
            } => {
                if first_menu == second_menu {
                    write!(f, "the command `{label}` is in `{first_menu}` two times")
                } else {
                    write!(
                        f,
                        "the command `{label}` is in `{first_menu}` and in `{second_menu}`"
                    )
                }
            }
            Self::TitleWithoutObject { title } => {
                write!(f, "the menu title `{title}` names no object")
            }
            Self::MisplacedMenu(menu) => write!(
                f,
                "the menu `{}` is not at its place: `{}` and `{}` come after the application \
                 menu and the document menu, and before all other menus",
                menu.title(),
                StandardMenu::Selection.title(),
                StandardMenu::Window.title()
            ),
        }
    }
}

#[must_use]
pub fn violations(menu_row: &[MenuOutline]) -> Vec<Violation<'_>> {
    let mut examination = Examination::default();
    examination.check_title_count(menu_row);
    examination.check_standard_menus(menu_row);
    for menu in menu_row {
        examination.check_title(&menu.title);
        examination.check_entries(menu, Level::Menu);
    }
    examination.violations
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Menu,
    Submenu,
}

#[derive(Default)]
struct Examination<'a> {
    first_menu_of_command: HashMap<&'a str, &'a str>,
    violations: Vec<Violation<'a>>,
}

impl<'a> Examination<'a> {
    fn check_title_count(&mut self, menu_row: &[MenuOutline]) {
        if menu_row.len() > MAX_TITLES {
            self.violations.push(Violation::TooManyTitles {
                title_count: menu_row.len(),
            });
        }
    }

    fn check_standard_menus(&mut self, menu_row: &[MenuOutline]) {
        const APPLICATION_MENU_INDEX: usize = 0;
        const OPTIONAL_DOCUMENT_MENU_INDEX: usize = 1;

        let index_of = |menu: StandardMenu| {
            menu_row
                .iter()
                .position(|other| other.title == menu.title())
        };
        let is_after_first_menus = |index| {
            index == APPLICATION_MENU_INDEX + 1 || index == OPTIONAL_DOCUMENT_MENU_INDEX + 1
        };
        let selection_index = index_of(StandardMenu::Selection);
        if selection_index.is_some_and(|index| !is_after_first_menus(index)) {
            self.violations
                .push(Violation::MisplacedMenu(StandardMenu::Selection));
        }
        let is_place_of_window = |index| match selection_index {
            Some(selection_index) => index == selection_index + 1,
            None => is_after_first_menus(index),
        };
        if index_of(StandardMenu::Window).is_some_and(|index| !is_place_of_window(index)) {
            self.violations
                .push(Violation::MisplacedMenu(StandardMenu::Window));
        }
    }

    fn check_title(&mut self, title: &'a str) {
        if writing::violations(TextKind::MenuTitle, title, &[])
            .contains(&writing::Violation::MenuTitleWithoutObject)
        {
            self.violations
                .push(Violation::TitleWithoutObject { title });
        }
    }

    fn check_entries(&mut self, menu: &'a MenuOutline, level: Level) {
        if menu.entries.len() > MAX_ITEMS {
            self.violations.push(Violation::TooManyItems {
                menu: &menu.title,
                item_count: menu.entries.len(),
            });
        }
        for entry in &menu.entries {
            match entry {
                MenuEntry::Item {
                    command_id, label, ..
                } => {
                    if let Some(first_menu) = self.first_menu_of_command.get(command_id.as_str()) {
                        self.violations.push(Violation::RepeatedCommand {
                            label,
                            first_menu,
                            second_menu: &menu.title,
                        });
                    } else {
                        self.first_menu_of_command.insert(command_id, &menu.title);
                    }
                }
                MenuEntry::Submenu(submenu) => {
                    if level == Level::Submenu {
                        self.violations.push(Violation::SubmenuInSubmenu {
                            outer: &menu.title,
                            inner: &submenu.title,
                        });
                    }
                    self.check_entries(submenu, Level::Submenu);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(title: &str, labels: &[&str]) -> MenuOutline {
        MenuOutline {
            title: title.to_owned(),
            entries: labels.iter().map(|label| item(label, label)).collect(),
        }
    }

    fn item(command_id: &str, label: &str) -> MenuEntry {
        MenuEntry::Item {
            command_id: command_id.to_owned(),
            kind: TextKind::MenuCommand,
            label: label.to_owned(),
        }
    }

    fn with_submenu(mut menu: MenuOutline, submenu: MenuOutline) -> MenuOutline {
        menu.entries.push(MenuEntry::Submenu(submenu));
        menu
    }

    fn menu_with_item_count(title: &str, item_count: usize) -> MenuOutline {
        let labels: Vec<String> = (0..item_count)
            .map(|index| format!("{title} {index}"))
            .collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        menu(title, &labels)
    }

    fn menu_row(titles: &[&str]) -> Vec<MenuOutline> {
        titles.iter().map(|title| menu(title, &[])).collect()
    }

    #[test]
    fn given_menus_of_the_mock_when_examined_then_accepted() {
        let menus = [
            menu(
                "Notes",
                &["Settings", "Keyboard shortcuts", "About Notes", "Quit"],
            ),
            menu("Note", &["New", "Rename", "Export…", "Undo typing", "Redo"]),
            menu(
                "Selection",
                &["Cut", "Copy", "Paste", "Select all", "Find…"],
            ),
            with_submenu(
                menu("Window", &["Zoom in", "Zoom out", "Sidebar"]),
                menu("Sort by", &["Name", "Date"]),
            ),
        ];

        assert_eq!(violations(&menus), []);
    }

    #[test]
    fn given_number_of_titles_when_examined_then_seven_is_the_maximum() {
        let titles = [
            "Notes",
            "Note",
            "Selection",
            "Window",
            "Go",
            "Layer",
            "Table",
            "Account",
        ];

        assert_eq!(violations(&menu_row(&titles[..7])), []);
        assert_eq!(
            violations(&menu_row(&titles)),
            [Violation::TooManyTitles { title_count: 8 }]
        );
    }

    #[test]
    fn given_items_and_a_submenu_when_examined_then_twelve_together_is_the_maximum() {
        let with_items = |item_count, submenu_item_count| {
            [with_submenu(
                menu_with_item_count("Notes", item_count),
                menu_with_item_count("Sort by", submenu_item_count),
            )]
        };

        assert_eq!(violations(&with_items(11, 12)), []);
        assert_eq!(
            violations(&with_items(12, 1)),
            [Violation::TooManyItems {
                menu: "Notes",
                item_count: 13
            }]
        );
        assert_eq!(
            violations(&with_items(1, 13)),
            [Violation::TooManyItems {
                menu: "Sort by",
                item_count: 13
            }]
        );
    }

    #[test]
    fn given_submenu_in_submenu_when_examined_then_refused() {
        let submenu = with_submenu(menu("Sort by", &["Name"]), menu("Date", &["Day"]));
        let menus = [with_submenu(menu("Notes", &["Quit"]), submenu)];

        assert_eq!(
            violations(&menus),
            [Violation::SubmenuInSubmenu {
                outer: "Sort by",
                inner: "Date"
            }]
        );
    }

    #[test]
    fn given_command_in_two_menus_when_examined_then_its_id_decides() {
        let menu_with_delete = |title: &str, command| MenuOutline {
            title: title.to_owned(),
            entries: vec![item(command, "Delete")],
        };
        let image = || menu_with_delete("Image", "delete-image");
        let repeated = |first_menu, second_menu| Violation::RepeatedCommand {
            label: "Delete",
            first_menu,
            second_menu,
        };

        let different = [image(), menu_with_delete("Layer", "delete-layer")];
        assert_eq!(violations(&different), []);

        let in_two_menus = [image(), menu_with_delete("Layer", "delete-image")];
        assert_eq!(violations(&in_two_menus), [repeated("Image", "Layer")]);

        let in_submenu = [with_submenu(
            image(),
            menu_with_delete("Move", "delete-image"),
        )];
        assert_eq!(violations(&in_submenu), [repeated("Image", "Move")]);

        let mut in_one_menu = image();
        in_one_menu.entries.push(item("delete-image", "Delete"));
        let in_one_menu = [in_one_menu];
        assert_eq!(violations(&in_one_menu), [repeated("Image", "Image")]);
    }

    #[test]
    fn given_title_that_names_no_object_when_examined_then_refused() {
        for title in ["Tools", "Options", "More", "Other", "Advanced"] {
            assert_eq!(
                violations(&menu_row(&["Notes", title])),
                [Violation::TitleWithoutObject { title }]
            );
        }
    }

    #[test]
    fn given_order_of_titles_when_examined_then_as_the_table_of_the_design() {
        use StandardMenu::{Selection, Window};

        let accepted: [&[&str]; 4] = [
            &["Notes", "Selection", "Window"],
            &["Notes", "Note", "Window", "Go"],
            &["Notes", "Window"],
            &["Notes", "Note", "Go"],
        ];
        for titles in accepted {
            assert_eq!(violations(&menu_row(titles)), [], "{titles:?}");
        }
        let refused: [(&[&str], StandardMenu); 6] = [
            (&["Notes", "Note", "Go", "Selection", "Window"], Selection),
            (&["Selection", "Window"], Selection),
            (&["Notes", "Note", "Selection", "Go", "Window"], Window),
            (&["Notes", "Window", "Selection"], Window),
            (&["Notes", "Note", "Go", "Window"], Window),
            (&["Window", "Note"], Window),
        ];
        for (titles, misplaced_menu) in refused {
            assert_eq!(
                violations(&menu_row(titles)),
                [Violation::MisplacedMenu(misplaced_menu)],
                "{titles:?}"
            );
        }
    }
}
