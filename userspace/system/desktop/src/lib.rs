//! The desktop of `docs/design/components/desktop.md`.

use std::sync::Arc;

use egui::{Context, Galley, Rect, Ui, UiBuilder, pos2, vec2};
use egui_muffin::Snapshot;
use muffin_settings::{Action, Shortcut, WorkspaceNumber};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::controls::key_cap;
use muffin_ui::{format, pattern, probe, style, text};

pub fn show(ui: &mut Ui, snapshot: &Snapshot) {
    pattern::paint_desktop(ui.painter(), ui.max_rect());
    let has_window = snapshot.focused_window.is_some();
    if !has_window && style::appearance(ui.ctx()).settings.shows_workspace_hint {
        show_hint(ui, snapshot.active_workspace);
    }
}

struct HintRow {
    probe_name: &'static str,
    shortcut: Shortcut,
    text: Arc<Galley>,
}

fn hint_rows(ctx: &Context, max_width: f32) -> [HintRow; 2] {
    let shortcuts = &style::appearance(ctx).settings.shortcuts;
    [
        (Action::OpenLauncher, "Open the launcher", "hint-launcher"),
        (
            Action::ShowShortcutSheet,
            "Show all shortcuts",
            "hint-shortcut-sheet",
        ),
    ]
    .map(|(action, text, probe_name)| HintRow {
        probe_name,
        shortcut: shortcuts.get(action),
        text: text::cut_end(ctx, text, TextStyle::Body, Role::TextMuted, max_width),
    })
}

fn show_hint(ui: &mut Ui, workspace: WorkspaceNumber) {
    let ctx = ui.ctx().clone();
    let appearance = style::appearance(&ctx);
    let scale = appearance.scale();
    let desktop = ui.max_rect();
    let title = text::cut_end(
        &ctx,
        format!("Workspace {workspace} is empty"),
        TextStyle::Title,
        Role::Text,
        desktop.width(),
    );
    let rows = hint_rows(&ctx, desktop.width());

    let max_keys_width = rows
        .iter()
        .map(|row| key_caps_width(ui, row.shortcut))
        .fold(0.0, f32::max);
    let max_text_width = rows.iter().map(|row| row.text.size().x).fold(0.0, f32::max);
    let key_cap_height = appearance.length(Length::SizeKeyCap);
    let row_height = rows
        .iter()
        .map(|row| row.text.size().y)
        .fold(key_cap_height, f32::max);
    let distance_between_row_tops = row_height + appearance.length(Length::Space12);
    let text_offset_x = max_keys_width + appearance.length(Length::Space8);
    let rows_offset_y = title.size().y + appearance.length(Length::Space16);

    let hint_size = vec2(
        text_offset_x + max_text_width,
        rows_offset_y + (rows.len() - 1) as f32 * distance_between_row_tops + row_height,
    );
    let hint_min = desktop.center() - hint_size / 2.0;
    let left = scale.round(hint_min.x);
    let top = scale.round(hint_min.y);

    let title_left = scale.round(desktop.center().x - title.size().x / 2.0);
    let title_place = text::paint(ui.painter(), pos2(title_left, top), title);
    probe::widget(&ctx, "hint-title", title_place);

    for (index, row) in rows.into_iter().enumerate() {
        let row_top = top + rows_offset_y + index as f32 * distance_between_row_tops;
        let centered_top = |height: f32| scale.round(row_top + (row_height - height) / 2.0);

        let keys_place = Rect::from_min_size(
            pos2(left, centered_top(key_cap_height)),
            vec2(max_keys_width, key_cap_height),
        );
        let mut keys_ui = ui.new_child(UiBuilder::new().max_rect(keys_place));
        let key_caps = show_key_caps(&mut keys_ui, row.shortcut);
        for (key_index, key_cap) in key_caps.into_iter().enumerate() {
            let probe_name = format!("{}-key-{key_index}", row.probe_name);
            probe::widget(&ctx, &probe_name, key_cap);
        }

        let text_min = pos2(
            scale.round(left + text_offset_x),
            centered_top(row.text.size().y),
        );
        let text_place = text::paint(ui.painter(), text_min, row.text);
        probe::widget(&ctx, row.probe_name, text_place);
    }
}

fn show_key_caps(ui: &mut Ui, shortcut: Shortcut) -> Vec<Rect> {
    ui.horizontal_top(|ui| key_cap::show_keys(ui, &format::key_names(shortcut)))
        .inner
}

fn key_caps_width(ui: &mut Ui, shortcut: Shortcut) -> f32 {
    let mut measuring_ui = ui.new_child(UiBuilder::new().sizing_pass().invisible());
    show_key_caps(&mut measuring_ui, shortcut)
        .into_iter()
        .reduce(Rect::union)
        .map_or(0.0, |key_caps| key_caps.width())
}

#[cfg(test)]
mod tests {
    use std::mem;

    use egui::text::TextFormat;
    use egui::{Pos2, RawInput, Shape};
    use egui_muffin::{FocusedWindow, ShellWindow, WindowId, Workspace};
    use muffin_settings::{Scale, Settings};
    use muffin_theme::{Base, Focus, Theme};
    use muffin_ui::style::Appearance;

    use super::*;

    const SCREEN_PIXELS: Rect = Rect::from_min_max(Pos2::ZERO, pos2(1280.0, 800.0));

    fn appearance(base: Base, scale: Scale) -> Appearance {
        Appearance {
            settings: Settings {
                scale,
                ..Settings::default()
            },
            theme: Theme::built_in(base),
        }
    }

    fn empty_workspace(number: u8) -> Snapshot {
        let number = WorkspaceNumber::new(number).unwrap();
        Snapshot {
            workspaces: vec![Workspace {
                number,
                windows: Vec::new(),
                needs_attention: false,
            }],
            active_workspace: number,
            focused_window: None,
        }
    }

    fn workspace_with_window() -> Snapshot {
        let window = ShellWindow {
            id: WindowId(1),
            title: "Garden".to_owned(),
            app_id: "notes".to_owned(),
            icon: "file".to_owned(),
        };
        let mut snapshot = empty_workspace(1);
        snapshot.focused_window = Some(FocusedWindow {
            id: window.id,
            commands: Vec::new(),
            fills_workspace: false,
        });
        snapshot.workspaces[0].windows.push(window);
        snapshot
    }

    #[derive(Debug)]
    struct PaintedText {
        words: String,
        format: TextFormat,
        pixels: Rect,
    }

    struct Painted {
        ctx: Context,
        desktop_pixels: Rect,
        key_cap_pixels: Vec<Rect>,
        texts: Vec<PaintedText>,
    }

    impl Painted {
        fn new(appearance: Appearance, snapshot: &Snapshot) -> Self {
            let ctx = Context::default();
            let desktop_color = appearance.color(Role::Desktop, Focus::Unfocused);
            style::apply(&ctx, appearance);
            let input = RawInput {
                screen_rect: Some(SCREEN_PIXELS),
                focused: false,
                ..RawInput::default()
            };
            let mut output = ctx.run_ui(input, |ui| show(ui, snapshot));
            let pixels_per_point = output.pixels_per_point;
            let shapes = mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();

            let mut fills = Vec::new();
            let mut texts = Vec::new();
            for shape in shapes {
                match shape.shape {
                    Shape::Rect(shape) => fills.push((shape.rect * pixels_per_point, shape.fill)),
                    Shape::Text(shape) => texts.push(PaintedText {
                        words: shape.galley.job.text.clone(),
                        format: shape.galley.job.sections[0].format.clone(),
                        pixels: Rect::from_min_size(shape.pos, shape.galley.size())
                            * pixels_per_point,
                    }),
                    _ => {}
                }
            }
            let (desktop, fill) = fills.remove(0);
            assert_eq!(fill, desktop_color);
            Self {
                ctx,
                // At a scale of 150 %, the multiplication has a small error.
                desktop_pixels: Rect::from_min_max(desktop.min.round(), desktop.max.round()),
                key_cap_pixels: fills.into_iter().map(|(rect, _)| rect).collect(),
                texts,
            }
        }

        fn words(&self) -> Vec<&str> {
            self.texts.iter().map(|text| text.words.as_str()).collect()
        }
    }

    #[test]
    fn given_empty_workspace_when_shown_then_title_and_two_shortcuts() {
        for (number, title) in [(3, "Workspace 3 is empty"), (10, "Workspace 10 is empty")] {
            let appearance = appearance(Base::Light, Scale::Percent100);

            let painted = Painted::new(appearance, &empty_workspace(number));

            assert_eq!(
                painted.words(),
                [
                    title,
                    "Super",
                    "Space",
                    "Open the launcher",
                    "Super",
                    "/",
                    "Show all shortcuts",
                ]
            );
        }
    }

    #[test]
    fn given_changed_shortcuts_when_shown_then_hint_has_their_keys() {
        let mut appearance = appearance(Base::Light, Scale::Percent100);
        let shortcuts = &mut appearance.settings.shortcuts;
        for (action, shortcut) in [
            (Action::OpenLauncher, "Super+Shift+P"),
            (Action::ShowShortcutSheet, "Super+PageUp"),
        ] {
            shortcuts.set(action, shortcut.parse().unwrap()).unwrap();
        }

        let painted = Painted::new(appearance, &empty_workspace(1));

        assert_eq!(
            painted.words()[1..],
            [
                "Super",
                "Shift",
                "P",
                "Open the launcher",
                "Super",
                "Page Up",
                "Show all shortcuts",
            ]
        );
    }

    #[test]
    fn given_window_or_setting_that_hides_the_hint_when_shown_then_only_the_pattern() {
        for (snapshot, workspace_hint) in [
            (workspace_with_window(), true),
            (workspace_with_window(), false),
            (empty_workspace(1), false),
        ] {
            let mut appearance = appearance(Base::Light, Scale::Percent100);
            appearance.settings.shows_workspace_hint = workspace_hint;

            let painted = Painted::new(appearance, &snapshot);

            let case = format!("{snapshot:?}, setting: {workspace_hint}");
            assert_eq!(painted.words(), [""; 0], "{case}");
            assert_eq!(painted.key_cap_pixels, [], "{case}");
            assert_eq!(painted.desktop_pixels, SCREEN_PIXELS, "{case}");
        }
    }

    #[test]
    fn given_hint_when_shown_then_each_text_has_its_style_and_color() {
        for base in [Base::Light, Base::Dark] {
            let appearance = appearance(base, Scale::Percent100);

            let painted = Painted::new(appearance, &empty_workspace(1));

            for text in &painted.texts {
                let (style, role) = match text.words.as_str() {
                    "Workspace 1 is empty" => (TextStyle::Title, Role::Text),
                    "Open the launcher" | "Show all shortcuts" => {
                        (TextStyle::Body, Role::TextMuted)
                    }
                    _ => (TextStyle::Caption, Role::Text),
                };
                let expected = text::format(&painted.ctx, style, role);
                assert_eq!(text.format, expected, "{}", text.words);
            }
        }
    }

    #[test]
    fn given_scale_when_shown_then_sizes_and_distances_are_full_display_pixels() {
        for scale in [Scale::Percent100, Scale::Percent150, Scale::Percent200] {
            let appearance = appearance(Base::Light, scale);
            let theme = appearance.theme.clone();
            let pixels = |length| (f32::from(theme.length(length)) * scale.factor()).round();

            let painted = Painted::new(appearance, &empty_workspace(1));

            assert_eq!(painted.desktop_pixels, SCREEN_PIXELS);
            let [
                title,
                launcher_super,
                launcher_space,
                launcher_text,
                sheet_super,
                sheet_slash,
                sheet_text,
            ] = &painted.texts[..]
            else {
                panic!("{:?}", painted.texts);
            };
            let [
                launcher_super_cap,
                launcher_space_cap,
                sheet_super_cap,
                sheet_slash_cap,
            ] = painted.key_cap_pixels[..]
            else {
                panic!("{:?}", painted.key_cap_pixels);
            };
            // egui rounds the size of a text to 1/32 point.
            let is_near = |a: f32, b: f32| (a - b).abs() < 0.1;
            // A part that starts at a full pixel can have its center beside the exact center.
            let is_centered = |a: f32, b: f32| (a - b).abs() <= 1.0;

            for (cap, key) in [
                (launcher_super_cap, launcher_super),
                (launcher_space_cap, launcher_space),
                (sheet_super_cap, sheet_super),
                (sheet_slash_cap, sheet_slash),
            ] {
                assert!(is_near(cap.height(), pixels(Length::SizeKeyCap)), "{cap}");
                for edge in [cap.min.x, cap.min.y, cap.max.x, cap.max.y] {
                    assert!(is_near(edge, edge.round()), "{cap}");
                }
                let left_padding = key.pixels.left() - cap.left();
                let right_padding = cap.right() - key.pixels.right();
                let padding = pixels(Length::Space8);
                assert!(is_near(left_padding, padding), "{cap}");
                let padding_rounded_up_to_pixel = padding - 0.1..padding + 1.0;
                assert!(
                    padding_rounded_up_to_pixel.contains(&right_padding),
                    "{cap}"
                );
            }
            for (left_cap, right_cap) in [
                (launcher_super_cap, launcher_space_cap),
                (sheet_super_cap, sheet_slash_cap),
            ] {
                let gap = right_cap.left() - left_cap.right();
                assert!(is_near(gap, pixels(Length::Space4)), "{gap}");
                assert_eq!(left_cap.top(), right_cap.top());
            }

            let row_gap = sheet_super_cap.top() - launcher_super_cap.bottom();
            assert!(is_near(row_gap, pixels(Length::Space12)), "{row_gap}");
            let widest_keys_right = launcher_space_cap.right();
            for (first_cap, text) in [
                (launcher_super_cap, launcher_text),
                (sheet_super_cap, sheet_text),
            ] {
                assert!(is_near(first_cap.left(), launcher_super_cap.left()));
                assert!(is_centered(first_cap.center().y, text.pixels.center().y));
                let gap = text.pixels.left() - widest_keys_right;
                assert!(is_near(gap, pixels(Length::Space8)), "{gap}");
            }

            let title_gap = launcher_super_cap.top() - title.pixels.bottom();
            assert!(is_near(title_gap, pixels(Length::Space16)), "{title_gap}");
            let screen_center = SCREEN_PIXELS.center();
            let rows = launcher_super_cap
                .union(launcher_text.pixels)
                .union(sheet_text.pixels);
            let hint_center_y = title.pixels.top().midpoint(sheet_slash_cap.bottom());
            assert!(is_centered(title.pixels.center().x, screen_center.x));
            assert!(is_centered(rows.center().x, screen_center.x));
            assert!(is_centered(hint_center_y, screen_center.y));
        }
    }
}
