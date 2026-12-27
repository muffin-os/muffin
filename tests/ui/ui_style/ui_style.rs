use muffin_settings::Choice;
use muffin_theme::{Base, DesktopPattern, Length, Role, Scale, TextStyle};
use test_look::{ANTIALIASED_TOLERANCE, Look, Screen};
use test_support::host_env;
use test_support::screen::Rect;
use test_support::ui::UiRun;
use test_support::vnc::Image;
use ui_style_parts::{EQUAL_WIDTH_NUMBERS, SPACES, SURFACES};

fn look_in_settings_file() -> Look {
    let base = Base::from_name(env!("UI_STYLE_THEME")).expect("the test has a base theme");
    let scale = muffin_settings::Scale::from_id(env!("UI_STYLE_SCALE_PERCENT"))
        .expect("the test has a step of the scale");
    let scale = Scale::from_factor(scale.factor()).expect("the theme has the same steps");
    Look::built_in(base).with_scale(scale)
}

struct PartRects {
    texts: [Rect; TextStyle::ALL.len()],
    surfaces: [Rect; SURFACES.len()],
    pattern: Rect,
    spaces: [Rect; SPACES.len()],
    numbers: [Rect; EQUAL_WIDTH_NUMBERS.len()],
    link: Rect,
}

fn run_demo() -> Result<(PartRects, Image), String> {
    let name = concat!(env!("UI_STYLE_THEME"), "-", env!("UI_STYLE_SCALE_PERCENT"));
    UiRun::new(name, host_env!()).run(|ui| {
        ui.wait_for("ui-style: ready")?;
        ui.park_pointer()?;
        let image = ui.shot(&format!("ui-style-{name}"))?;
        let rects = PartRects {
            texts: ui.widgets(TextStyle::ALL.map(TextStyle::name))?,
            surfaces: ui.widgets(SURFACES.map(Role::name))?,
            pattern: ui.widget("pattern")?,
            spaces: ui.widgets(SPACES.map(Length::name))?,
            numbers: ui.widgets(EQUAL_WIDTH_NUMBERS)?,
            link: ui.widget("link")?,
        };
        Ok((rects, image))
    })
}

fn check_surface(screen: Screen, role: Role, swatch: Rect) {
    let look = screen.look;
    let side = look.length(Length::Space48);
    assert_eq!((swatch.width, swatch.height), (side, side), "{role:?}");
    screen
        .check_outline(swatch, Role::Border)
        .unwrap_or_else(|e| panic!("the outline of {role:?}: {e}"));
    screen
        .check_fill(swatch.shrink(look.length(Length::LineWidth)), role)
        .unwrap_or_else(|e| panic!("the fill of {role:?}: {e}"));
    for x in [swatch.x - 1, swatch.x_end()] {
        for y in [swatch.y - 1, swatch.y_end()] {
            screen
                .check_pixel((x, y), Role::Surface)
                .unwrap_or_else(|e| panic!("outside a corner of {role:?}: {e}"));
        }
    }
}

fn check_pattern(screen: Screen, swatch: Rect) {
    let look = screen.look;
    assert_eq!(look.theme().desktop_pattern(), DesktopPattern::Dots);
    let area = swatch.shrink(look.length(Length::LineWidth));
    for (x, y) in area.points_by_row() {
        let position_in_pattern = (x - area.x, y - area.y);
        screen
            .check_pixel((x, y), look.desktop_role_at(position_in_pattern))
            .unwrap_or_else(|e| panic!("the pattern at {position_in_pattern:?}: {e}"));
    }
}

fn check_text(screen: Screen, style: TextStyle, line: Rect) {
    assert_eq!(line.height, screen.look.line_height(style), "{style:?}");
    let letters = screen
        .find_ink(line, Role::Text, ANTIALIASED_TOLERANCE)
        .unwrap_or_else(|e| panic!("{style:?}: {e}"));
    assert!(
        letters.width > line.height,
        "only a small part of the sample in {style:?} is visible: {letters:?}"
    );
}

fn check_space(screen: Screen, space: Length, square: Rect) {
    let side = screen.look.length(space);
    assert_eq!((square.width, square.height), (side, side), "{space:?}");
    screen
        .check_fill(square, Role::TextDisabled)
        .unwrap_or_else(|e| panic!("the square of {space:?}: {e}"));
}

fn check_link_underline(screen: Screen, link: Rect) {
    let underline_height = (0..link.height)
        .filter(|&row| {
            screen
                .check_fill(link.rows(row..row + 1), Role::Link)
                .is_ok()
        })
        .count();
    let line_width = screen.look.length(Length::LineWidth);
    assert_eq!(underline_height, line_width as usize);
}

#[test]
fn the_toolkit_draws_the_tokens_of_the_theme() {
    let look = look_in_settings_file();
    let (rects, image) = run_demo().unwrap_or_else(|e| panic!("{e}"));
    let screen = Screen::new(&image, &look);

    for (style, line) in TextStyle::ALL.into_iter().zip(rects.texts) {
        check_text(screen, style, line);
    }
    for (role, swatch) in SURFACES.into_iter().zip(rects.surfaces) {
        check_surface(screen, role, swatch);
    }
    check_pattern(screen, rects.pattern);
    for (space, square) in SPACES.into_iter().zip(rects.spaces) {
        check_space(screen, space, square);
    }
    let [narrow_digits, wide_digits] = rects.numbers;
    assert_eq!(narrow_digits.width, wide_digits.width);
    check_link_underline(screen, rects.link);
}
