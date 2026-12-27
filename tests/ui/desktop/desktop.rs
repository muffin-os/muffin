use muffin_theme::{Base, Length, Role, Scale, Theme};
use test_look::{Look, Screen};
use test_support::screen::{DEFAULT_TOLERANCE, Rect, ScreenProbe};
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use test_support::vnc::Image;
use test_support::{check_eq, host_env};

const PARKED_POINTER: (i32, i32) = DEFAULT_SCREEN.last_pixel();

const WINDOWS: [&str; 2] = ["desktop-one", "desktop-two"];
const NEW_WINDOW_PLACE: &str = ": widget desktop-";
const NEW_HINT_TITLE_PLACE: &str = "desktop: widget hint-title ";

struct Desktop {
    look: Look,
    launcher_key_count: usize,
}

impl Desktop {
    fn new(look: Look) -> Self {
        Self {
            look,
            launcher_key_count: 2,
        }
    }

    fn light() -> Self {
        Self::new(Look::built_in(Base::Light))
    }

    fn pointer_area_at(&self, (x, y): (i32, i32)) -> Rect {
        let side = self.look.length(Length::SizeCursor);
        Rect {
            x,
            y,
            width: side,
            height: side,
        }
    }

    fn check_empty_workspace(&self, ui: &mut UiSession, image: &Image) -> Result<(), String> {
        let screen = Screen::new(image, &self.look);
        let hint = Hint::find(ui, self.launcher_key_count)?;
        hint.check_colors(&screen)?;
        hint.check_places(&self.look)?;
        // A letter can cover a part of the pixel next to its place.
        let covered: Vec<_> = hint
            .parts()
            .map(|part| part.expand(1))
            .chain([ui.widget("bar")?, self.pointer_area_at(PARKED_POINTER)])
            .collect();
        check_pattern_outside(&covered, &screen)
    }

    fn check_no_hint(&self, ui: &mut UiSession, image: &Image) -> Result<(), String> {
        let covered = [ui.widget("bar")?, self.pointer_area_at(PARKED_POINTER)];
        check_pattern_outside(&covered, &Screen::new(image, &self.look))
    }

    fn check_gap(&self, ui: &mut UiSession, image: &Image) -> Result<(), String> {
        let screen = Screen::new(image, &self.look);
        let [left, right] = windows_from_left_to_right(ui)?;
        let shows_pattern =
            |x: i32| (left.y..left.y_end()).all(|y| check_pattern_at((x, y), &screen).is_ok());
        // The space between the contents of two windows also has the frames of the windows,
        // which are not a part of the gap.
        let gap_columns: Vec<_> = (left.x_end()..right.x)
            .filter(|&x| shows_pattern(x))
            .collect();
        if gap_columns.len() != self.look.length(Length::GapWindow) as usize {
            return Err(format!("only the columns {gap_columns:?} show the pattern"));
        }
        if !gap_columns.iter().any(|&x| self.look.has_dots_at(x)) {
            return Err(format!("the columns {gap_columns:?} have no dots"));
        }
        Ok(())
    }
}

fn check_pattern_at(point: (i32, i32), screen: &Screen) -> Result<(), String> {
    screen.check_pixel(point, screen.look.desktop_role_at(point))
}

fn check_pattern_outside(covered: &[Rect], screen: &Screen) -> Result<(), String> {
    points_outside(covered).try_for_each(|point| check_pattern_at(point, screen))
}

fn points_outside(covered: &[Rect]) -> impl Iterator<Item = (i32, i32)> {
    DEFAULT_SCREEN
        .points_by_row()
        .filter(|&point| !covered.iter().any(|rect| rect.contains(point)))
}

fn check_text(screen: &Screen, place: Rect, role: Role) -> Result<(), String> {
    screen.find_ink(place, role, DEFAULT_TOLERANCE).map(drop)
}

struct Hint {
    title: Rect,
    launcher: HintRow,
    shortcut_sheet: HintRow,
}

impl Hint {
    fn find(ui: &mut UiSession, launcher_key_count: usize) -> Result<Self, String> {
        Ok(Self {
            title: ui.widget("hint-title")?,
            launcher: HintRow::find(ui, "hint-launcher", launcher_key_count)?,
            shortcut_sheet: HintRow::find(ui, "hint-shortcut-sheet", 2)?,
        })
    }

    fn parts(&self) -> impl Iterator<Item = Rect> {
        [self.title]
            .into_iter()
            .chain(self.launcher.parts())
            .chain(self.shortcut_sheet.parts())
    }

    fn check_colors(&self, screen: &Screen) -> Result<(), String> {
        check_text(screen, self.title, Role::Text)?;
        self.launcher.check_colors(screen)?;
        self.shortcut_sheet.check_colors(screen)
    }

    fn check_places(&self, look: &Look) -> Result<(), String> {
        let launcher_top = self.launcher.key_cap_top()?;
        let shortcut_sheet_top = self.shortcut_sheet.key_cap_top()?;
        let row_height = look.length(Length::SizeKeyCap);
        check_eq(
            "distance of the rows",
            shortcut_sheet_top.abs_diff(launcher_top),
            row_height + look.length(Length::Space12),
        )?;

        let hint = Rect {
            height: self.title.y.abs_diff(shortcut_sheet_top) + row_height,
            ..self.title
        };
        let (hint_x, hint_y) = hint.center();
        let (x, y) = DEFAULT_SCREEN.center();
        if hint_x.abs_diff(x) > 1 || hint_y.abs_diff(y) > 1 {
            return Err(format!("the center of the hint is ({hint_x},{hint_y})"));
        }
        Ok(())
    }
}

struct HintRow {
    text: Rect,
    key_caps: Vec<Rect>,
}

impl HintRow {
    fn find(ui: &mut UiSession, name: &str, key_count: usize) -> Result<Self, String> {
        Ok(Self {
            text: ui.widget(name)?,
            key_caps: (0..key_count)
                .map(|index| ui.widget(&format!("{name}-key-{index}")))
                .collect::<Result<_, _>>()?,
        })
    }

    fn parts(&self) -> impl Iterator<Item = Rect> {
        [self.text].into_iter().chain(self.key_caps.iter().copied())
    }

    fn check_colors(&self, screen: &Screen) -> Result<(), String> {
        check_text(screen, self.text, Role::TextMuted)?;
        if screen.pixel_count(self.text, Role::Text) > 0 {
            return Err(format!("{} has the color of the title", self.text));
        }
        self.key_caps
            .iter()
            .try_for_each(|&cap| screen.check_key_cap(cap))
    }

    fn key_cap_top(&self) -> Result<i32, String> {
        let mut tops: Vec<_> = self.key_caps.iter().map(|cap| cap.y).collect();
        tops.dedup();
        match tops[..] {
            [top] => Ok(top),
            _ => Err(format!("the key caps of one row have the tops {tops:?}")),
        }
    }
}

fn give_bar_the_keyboard(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.chord(&["meta_l", "b"]),
        &["desktop-bar: focus=true"],
    )
    .map(drop)
}

fn select_and_check_settings(
    ui: &mut UiSession,
    key: &str,
    settings: &str,
    check: impl Fn(&mut UiSession, &Image) -> Result<(), String>,
) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.key(key),
        &[format!("desktop-bar: settings {settings}")],
    )?;
    ui.shot_when(&format!("desktop-{settings}"), check)
        .map(drop)
}

fn check_same_pixels_outside(
    covered: &[Rect],
    before: &Image,
    after: &Image,
) -> Result<(), String> {
    let (before, after) = (ScreenProbe::new(before), ScreenProbe::new(after));
    let changed =
        points_outside(covered).find(|&point| before.color_at(point) != after.color_at(point));
    match changed {
        Some((x, y)) => Err(format!("the pixel ({x},{y}) changed")),
        None => Ok(()),
    }
}

fn check_no_effect_of_the_mouse(
    ui: &mut UiSession,
    desktop: &Desktop,
    before: &Image,
) -> Result<(), String> {
    let target = ui.widget("hint-launcher-key-0")?.center();
    let pointers = [target, PARKED_POINTER].map(|tip| desktop.pointer_area_at(tip));
    ui.move_to(target)?;
    let hover = ui.shot("desktop-hover")?;
    check_same_pixels_outside(&pointers, before, &hover)?;
    for button in [MouseButton::Left, MouseButton::Right] {
        ui.press(button)?;
        let pressed = ui.shot("desktop-pressed")?;
        check_same_pixels_outside(&pointers, before, &pressed)?;
        ui.release(button)?;
    }
    ui.park_pointer()
}

fn change_the_settings(ui: &mut UiSession) -> Result<(), String> {
    let dark = Desktop::new(Look::built_in(Base::Dark));
    select_and_check_settings(ui, "f2", "dark", |ui, image| {
        dark.check_empty_workspace(ui, image)
    })?;
    let light = Desktop::light();
    select_and_check_settings(ui, "f3", "no-hint", |ui, image| {
        light.check_no_hint(ui, image)
    })?;
    let scaled = Desktop {
        look: Look::built_in(Base::Light).with_scale(Scale::Percent150),
        launcher_key_count: 3,
    };
    select_and_check_settings(ui, "f4", "scaled", |ui, image| {
        scaled.check_empty_workspace(ui, image)
    })?;
    let plain_theme = Theme::from_yaml(env!("PLAIN_THEME")).map_err(|e| e.to_string())?;
    let plain = Desktop::new(Look::new(plain_theme));
    select_and_check_settings(ui, "f5", "plain", |ui, image| {
        plain.check_empty_workspace(ui, image)
    })?;
    select_and_check_settings(ui, "f1", "light", |ui, image| {
        light.check_empty_workspace(ui, image)
    })
}

fn windows_from_left_to_right(ui: &mut UiSession) -> Result<[Rect; 2], String> {
    let mut places = ui.widgets(WINDOWS)?;
    places.sort_by_key(|place| place.x);
    Ok(places)
}

fn new_window_place_markers() -> [String; 2] {
    WINDOWS.map(|name| format!("{name}: widget {name} "))
}

fn open_two_windows(ui: &mut UiSession) -> Result<(), String> {
    let [one, two] = WINDOWS.map(|name| format!("{name}: widget {name} "));
    after(ui, |ui| ui.key("f6"), &[&one])?;
    give_bar_the_keyboard(ui)?;
    ui.act_and_wait(
        |ui| ui.key("f6"),
        &[&*new_place_of_one, "desktop-bar: focus=false"],
    )?;
    give_bar_the_keyboard(ui)?;
    ui.act_and_wait(|ui| ui.key("f7"), &[&new_place_of_one, &new_place_of_two])
        .map(drop)
}

fn drag_the_gap_to_a_column_of_dots(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    // The gap is narrower than the distance between two dots, so it can open at a place without
    // a dot.
    let [left, right] = windows_from_left_to_right(ui)?;
    let gap_x = (left.x_end() + right.x) / 2;
    let dots_x = (gap_x + 1..DEFAULT_SCREEN.x_end())
        .find(|&x| look.has_dots_at(x - 1) && look.has_dots_at(x))
        .ok_or("no column of dots is at the right of the gap")?;
    let y = left.center().1;
    ui.move_to((gap_x, y))?;
    ui.press(MouseButton::Left)?;
    ui.act_and_wait(|ui| ui.move_to((dots_x, y)), &new_window_place_markers())?;
    ui.release(MouseButton::Left)?;
    ui.park_pointer()
}

fn use_two_workspaces(ui: &mut UiSession) -> Result<(), String> {
    let desktop = Desktop::light();
    let check_empty = |ui: &mut UiSession, image: &Image| desktop.check_empty_workspace(ui, image);
    let check_gap = |ui: &mut UiSession, image: &Image| desktop.check_gap(ui, image);

    // The titles of the two workspaces have different widths, so each change of the workspace
    // gives the title a new place.
    ui.act_and_wait(|ui| ui.chord(&["meta_l", "2"]), &[NEW_HINT_TITLE_PLACE])?;
    ui.shot_when("desktop-workspace-2", check_empty)?;

    open_two_windows(ui)?;
    drag_the_gap_to_a_column_of_dots(ui, &desktop.look)?;
    ui.shot_when("desktop-gaps", check_gap)?;

    ui.act_and_wait(|ui| ui.chord(&["meta_l", "1"]), &[NEW_HINT_TITLE_PLACE])?;
    ui.shot_when("desktop-workspace-1", check_empty)?;
    ui.chord(&["meta_l", "2"])?;
    ui.shot_when("desktop-gaps-again", check_gap)?;

    ui.act_and_wait(|ui| ui.chord(&["meta_l", "q"]), &[NEW_WINDOW_PLACE])?;
    ui.act_and_wait(|ui| ui.chord(&["meta_l", "q"]), &[NEW_HINT_TITLE_PLACE])?;
    ui.shot_when("desktop-windows-closed", check_empty)
        .map(drop)
}

#[test]
fn the_desktop_has_the_pattern_and_the_hint_of_the_design() {
    UiRun::new("desktop", host_env!())
        .run(|ui| {
            ui.wait_for_lines(
                0,
                &["desktop: ready", "desktop-bar: ready", NEW_HINT_TITLE_PLACE],
            )?;
            ui.park_pointer()?;
            let light = Desktop::light();
            let before = ui.shot_when("desktop-empty-light", |ui, image| {
                light.check_empty_workspace(ui, image)
            })?;
            give_bar_the_keyboard(ui)?;
            check_no_effect_of_the_mouse(ui, &light, &before)?;
            change_the_settings(ui)?;
            use_two_workspaces(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
