use super::*;
use crate::menu_structure;

const REASON: &str = "This note has no older version.";

fn note_menu() -> Menu {
    let command = |label: &'static str| Command::new(label, label);
    let folders = Submenu::new(
        "Move to",
        [
            command("Garden").into(),
            SubmenuEntry::Separator,
            command("Kitchen").into(),
        ],
    );
    Menu::new(
        "Note",
        [
            command("New").shortcut("Ctrl+N".parse().unwrap()).into(),
            command("Open").into(),
            Entry::Separator,
            command("Rename").shortcut("F2".parse().unwrap()).into(),
            folders.into(),
            Entry::Separator,
            command("Pin").switch(true).into(),
            command("Restore").disabled(REASON).into(),
        ],
    )
}

#[test]
fn given_menus_when_outline_made_then_structure_rules_apply_to_it() {
    let menus = [
        note_menu(),
        Menu::new(
            "Selection",
            [
                Command::new("Garden", "Garden").into(),
                Command::new("Settings", "Settings").view().into(),
            ],
        ),
    ];
    let outline: Vec<MenuOutline> = menus.iter().map(Menu::outline).collect();

    let item = |label: &str, kind| MenuEntry::Item {
        command_id: label.to_owned(),
        kind,
        label: label.to_owned(),
    };
    assert_eq!(outline[0].entries[0], item("New", TextKind::MenuCommand));
    assert_eq!(outline[0].entries[4], item("Pin", TextKind::MenuSwitch));
    assert_eq!(outline[1].entries[1], item("Settings", TextKind::MenuView));
    let repeated = menu_structure::Violation::RepeatedCommand {
        label: "Garden",
        first_menu: "Move to",
        second_menu: "Selection",
    };
    assert_eq!(menu_structure::violations(&outline), [repeated]);
}
