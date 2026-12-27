//! This test changes the settings with the settings application. A second window prints
//! the values that it gets and shows two colors of the theme.

use std::time::Duration;

use muffin_theme::{Base, Length, Role, Scale, Theme};
use test_look::{Look, check_shot};
use test_support::screen::Rect;
use test_support::ui::{POPUP_CLOSED, UiRun, UiSession};
use test_support::{check_eq, host_env};

const CLOSE_WINDOW: &str = "shortcut.close-window";

const LETTER_TOLERANCE: u8 = 12;

const PAGE_COUNT_OF_LONGEST_LIST: usize = 8;
const MAX_SCROLL_STEPS: usize = 100;
const SCROLL_POLL_INTERVAL: Duration = Duration::from_millis(100);

struct Section {
    name: &'static str,
    part_on_page: &'static str,
    // The audit examines the options of a select only while its list is open. Two selects with
    // the same options give the same findings, so we open one select of each list of options.
    selects_with_distinct_options: &'static [&'static str],
}

const CLOSED_SECTIONS: [Section; 9] = [
    Section {
        name: "Windows",
        part_on_page: "setting-window.layout",
        selects_with_distinct_options: &["setting-window.layout", "setting-window.focus"],
    },
    Section {
        name: "MenuBar",
        part_on_page: "menu-bar.start-launcher",
        selects_with_distinct_options: &[],
    },
    Section {
        name: "Notifications",
        part_on_page: "setting-notification.time",
        selects_with_distinct_options: &["setting-notification.corner"],
    },
    Section {
        name: "Launcher",
        part_on_page: "setting-launcher.results",
        selects_with_distinct_options: &[],
    },
    Section {
        name: "Desktop",
        part_on_page: "setting-workspace.hint",
        selects_with_distinct_options: &[],
    },
    Section {
        name: "Menus",
        part_on_page: "setting-window.menu-row",
        selects_with_distinct_options: &["setting-window.menu-row"],
    },
    Section {
        name: "DateAndTime",
        part_on_page: "setting-format.date",
        selects_with_distinct_options: &["setting-format.time", "setting-format.date"],
    },
    Section {
        name: "Motion",
        part_on_page: "setting-motion.reduce",
        selects_with_distinct_options: &[],
    },
    Section {
        name: "Keyboard",
        part_on_page: "setting-keyboard.layout",
        // A shortcut of the system and a shortcut of an application have different
        // modifier keys.
        selects_with_distinct_options: &[
            "setting-keyboard.layout",
            "modifiers-shortcut.focus-window-left",
            "key-shortcut.focus-window-left",
            "modifiers-shortcut.cancel",
        ],
    },
];

fn choose_option(
    ui: &mut UiSession,
    select: &str,
    keys_to_option: &[&str],
    line_after_change: &str,
) -> Result<(), String> {
    open_list(ui, select)?;
    ui.act_and_wait(
        |ui| {
            for key in keys_to_option {
                ui.key(key)?;
            }
            ui.key("ret")
        },
        &[POPUP_CLOSED, line_after_change],
    )?;
    Ok(())
}

fn open_list(ui: &mut UiSession, select: &str) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.click_widget(select),
        &["settings: widget select-list"],
    )?;
    Ok(())
}

fn wait_for_scaled_windows_side_by_side(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let row_height = look.length(Length::SizeRow);
    ui.wait_until("the two windows have the new scale", |ui| {
        let Ok([square, select]) = ui.widgets(["neighbor-surface", "setting-theme"]) else {
            return false;
        };
        square.height == row_height && select.height == row_height && square.x_end() < select.x
    })
}

fn check_setting_row(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let row_height = look.length(Length::SizeRow);
    let gap = look.length(Length::Space8);
    let [accent, reset_accent, scale] =
        ui.widgets(["setting-accent", "reset-accent", "setting-scale"])?;
    check_eq("height of the select", accent.height, row_height)?;
    let expected_reset = Rect {
        x: accent.x_end() + gap as i32,
        width: reset_accent.width,
        ..accent
    };
    check_eq("button `Reset`", reset_accent, expected_reset)?;
    check_eq(
        "corner of the next row",
        scale.top_left(),
        (accent.x, accent.y_end() + gap as i32),
    )
}

fn check_colors(ui: &mut UiSession, shot_name: &str, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    check_shot(
        ui,
        shot_name,
        look,
        [
            "section-Appearance",
            "section-Windows",
            "setting-accent",
            "content",
            "neighbor-surface",
            "neighbor-accent",
        ],
        |screen,
         [
            open_section,
            other_section,
            select,
            content,
            surface,
            accent,
        ]| {
            let right_of_text = |row: Rect| row.last_columns(20).columns(0..4).rows(4..8);
            let page_padding = content.columns(0..8).rows(0..8);
            for (area, role) in [
                (right_of_text(open_section), Role::Accent),
                (right_of_text(other_section), Role::SurfaceRaised),
                (page_padding, Role::Surface),
                (surface, Role::Surface),
                (accent, Role::AccentBorder),
            ] {
                screen
                    .check_fill(area, role)
                    .map_err(|error| format!("{role:?}: {error}"))?;
            }
            screen
                .check_outline(select, Role::BorderStrong)
                .map_err(|error| format!("select: {error}"))
        },
    )
}

fn check_error_message(
    ui: &mut UiSession,
    shot_name: &str,
    message: &str,
    look: &Look,
) -> Result<(), String> {
    check_shot(ui, shot_name, look, [message], |screen, [area]| {
        let letters = screen.find_ink(area, Role::DangerText, LETTER_TOLERANCE)?;
        if letters.width <= area.width / 2 {
            return Err(format!(
                "only a part of the message is visible: {letters:?}"
            ));
        }
        Ok(())
    })
}

fn change_appearance(ui: &mut UiSession) -> Result<(), String> {
    let light = Look::built_in(Base::Light);
    let dark = Look::built_in(Base::Dark);
    wait_for_scaled_windows_side_by_side(ui, &light)?;
    check_setting_row(ui, &light)?;
    check_colors(ui, "settings-appearance-light", &light)?;
    check_error_message(ui, "settings-refused-theme", "refused-broken", &light)?;

    choose_option(ui, "setting-theme", &["down"], "neighbor: theme=dark ")?;
    check_colors(ui, "settings-appearance-dark", &dark)?;

    // The hues are in the sequence of the palette, so `Sage` is the fourth one.
    let to_sage = ["down", "down", "down"];
    choose_option(ui, "setting-accent", &to_sage, "neighbor: theme=Custom ")?;
    let sage = Theme::from_yaml("name: x\nbase: dark\naccent: sage\n")
        .map_err(|error| error.to_string())?;
    let sage = Look::new(sage);
    check_colors(ui, "settings-accent-sage", &sage)?;

    choose_option(ui, "setting-scale", &["end"], " scale=2 ")?;
    let large_sage = sage.clone().with_scale(Scale::Percent200);
    wait_for_scaled_windows_side_by_side(ui, &large_sage)?;
    ui.park_pointer()?;
    ui.shot("settings-scale-200")?;
    ui.act_and_wait(|ui| ui.click_widget("reset-scale"), &[" scale=1 "])?;
    wait_for_scaled_windows_side_by_side(ui, &sage)
}

fn show_all_sections(ui: &mut UiSession) -> Result<(), String> {
    ui.click_widget("section-Appearance")?;
    ui.park_pointer()?;
    ui.shot("settings-section-Appearance")?;
    for section in &CLOSED_SECTIONS {
        ui.act_and_wait(
            |ui| ui.click_widget(&format!("section-{}", section.name)),
            &[format!("settings: widget {} ", section.part_on_page)],
        )?;
        ui.park_pointer()?;
        ui.shot(&format!("settings-section-{}", section.name))?;
        for select in section.selects_with_distinct_options {
            scroll_to(ui, select)?;
            page_through_list(ui, select)?;
        }
    }
    Ok(())
}

fn scroll_to(ui: &mut UiSession, part: &str) -> Result<(), String> {
    let content = ui.widget("content")?;
    // The page gets the wheel only while the pointer is above it.
    ui.move_to((content.x + 20, content.center().1))?;
    let mut last_place = None;
    for _ in 0..MAX_SCROLL_STEPS {
        let place = ui.widget(part)?;
        let is_fully_visible = content.y <= place.y && place.y_end() <= content.y_end();
        if !is_fully_visible {
            ui.wheel_down(1)?;
        } else if last_place == Some(place) {
            return Ok(());
        }
        last_place = Some(place);
        ui.sleep(SCROLL_POLL_INTERVAL)?;
    }
    Err(format!("the page does not scroll to {part}"))
}

fn page_through_list(ui: &mut UiSession, select: &str) -> Result<(), String> {
    open_list(ui, select)?;
    ui.act_and_wait(
        |ui| {
            for _ in 0..PAGE_COUNT_OF_LONGEST_LIST {
                ui.key("pgdn")?;
            }
            ui.key("esc")
        },
        &[POPUP_CLOSED],
    )?;
    Ok(())
}

fn give_shortcut_of_different_command(ui: &mut UiSession) -> Result<(), String> {
    let conflict = format!("conflict-{CLOSE_WINDOW}");
    let first_line_index =
        ui.act_and_wait(|ui| ui.key("f"), &[format!("settings: widget {conflict} ")])?;
    let look = Look::built_in(Base::Dark);
    check_error_message(ui, "settings-shortcut-conflict", &conflict, &look)?;
    // The neighbor prints a line for each change of a setting.
    ui.check_no_line(first_line_index, "neighbor: ")
}

fn change_shortcut(ui: &mut UiSession) -> Result<(), String> {
    ui.click_widget("neighbor-surface")?;
    ui.act_and_wait(
        |ui| ui.key("f5"),
        &[
            "settings: ready",
            &format!("settings: widget modifiers-{CLOSE_WINDOW} "),
        ],
    )?;
    ui.key("tab")?;
    give_shortcut_of_different_command(ui)?;

    let select_free_modifiers = |ui: &mut UiSession| {
        ui.chord(&["shift", "tab"])?;
        ui.key("down")
    };
    ui.act_and_wait(select_free_modifiers, &[" close-window=Super+Ctrl+F "])?;
    let press_reset_button = |ui: &mut UiSession| {
        ui.key("tab")?;
        ui.key("tab")?;
        ui.key("spc")
    };
    ui.act_and_wait(press_reset_button, &[" close-window=Super+Q "])?;
    Ok(())
}

fn reset_all_with_command_search(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.chord(&["ctrl", "slash"]),
        &["settings: widget command-search-input"],
    )?;
    ui.type_text("reset all")?;
    ui.act_and_wait(
        |ui| ui.key("ret"),
        &[POPUP_CLOSED, "settings: widget reset-all "],
    )?;
    ui.shot("settings-reset-all")?;
    ui.act_and_wait(
        |ui| ui.click_widget("reset-all"),
        &["neighbor: theme=light ", " default=true"],
    )?;
    Ok(())
}

#[test]
fn the_application_changes_the_settings_of_each_window() {
    UiRun::new("settings_app", host_env!())
        .run(|ui| {
            ui.wait_for("neighbor: ready")?;
            ui.wait_for("settings: ready")?;
            change_appearance(ui)?;
            show_all_sections(ui)?;
            change_shortcut(ui)?;
            reset_all_with_command_search(ui)?;

            if ui.count_lines_with("neighbor: ready") != 1 {
                return Err("the second window started again".to_owned());
            }
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
