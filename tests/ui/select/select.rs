use muffin_theme::{Base, Length, Role, TextStyle};
use test_look::{Look, ROW_COUNT_PER_WHEEL_STEP, Screen, check_shot, check_side_bearing};
use test_support::screen::Rect;
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

const MAX_VISIBLE_ROW_COUNT: u32 = 10;

// In the dark theme, the label of a disabled option differs by only 19 from the fill
// that its row has as the current row. Thus `ANTIALIASED_TOLERANCE` finds the fill as a
// part of the label.
const INK_TOLERANCE: u8 = 12;

const COLOR_COUNT: u32 = 6;
const CITY_COUNT: u32 = 16;
const SELECTED_CITY_INDEX: u32 = 7;

#[derive(Debug, Clone, Copy, PartialEq)]
struct List {
    place: Rect,
    option_count: u32,
}

impl List {
    fn below(select: Rect, option_count: u32, look: &Look) -> Self {
        let row_count = option_count.min(MAX_VISIBLE_ROW_COUNT);
        let height = row_count * look.length(Length::SizeRow) + 2 * look.length(Length::Space4);
        Self {
            place: select.rows_below(0..height),
            option_count,
        }
    }

    fn above(select: Rect, option_count: u32, look: &Look) -> Self {
        let below = Self::below(select, option_count, look);
        Self {
            place: Rect {
                y: select.y - below.place.height as i32,
                ..below.place
            },
            ..below
        }
    }

    fn row(&self, visible_index: u32, look: &Look) -> Rect {
        let scrollbar_width = if self.option_count > MAX_VISIBLE_ROW_COUNT {
            look.length(Length::SizeScrollbar)
        } else {
            0
        };
        let line = look.length(Length::LineWidth);
        let height = look.length(Length::SizeRow);
        let top = look.length(Length::Space4) + visible_index * height;
        self.place
            .rows(top..top + height)
            .columns(line..self.place.width - line - scrollbar_width)
    }

    fn check_outline_and_padding(&self, screen: &Screen) -> Result<(), String> {
        screen.check_outline(self.place, Role::BorderStrong)?;
        let line = screen.look.length(Length::LineWidth);
        let padding = screen.look.length(Length::Space4);
        screen.check_fill(
            self.place.shrink(line).rows(0..padding - line),
            Role::SurfaceRaised,
        )
    }

    fn check_rows_with_current(
        &self,
        screen: &Screen,
        current_index: u32,
        selected_index: u32,
    ) -> Result<(), String> {
        for index in 0..self.option_count.min(MAX_VISIBLE_ROW_COUNT) {
            let state = if index == current_index {
                RowState::Current
            } else {
                RowState::AtRest
            };
            let row = self.row(index, screen.look);
            check_row(screen, row, state, index == selected_index)
                .map_err(|e| format!("row {index}: {e}"))?;
        }
        Ok(())
    }

    fn check_thumb(
        &self,
        screen: &Screen,
        thumb: Rect,
        width: u32,
        role: Role,
    ) -> Result<(), String> {
        let look = screen.look;
        let inside = self.place.shrink(look.length(Length::LineWidth));
        look.check_vertical_scroll_thumb(inside, thumb, width)?;
        screen.check_fill(thumb, role)
    }
}

#[derive(Debug, Clone, Copy)]
enum RowState {
    AtRest,
    Current,
    Pressed,
    Disabled,
    CurrentDisabled,
}

impl RowState {
    fn fill_role(self) -> Role {
        match self {
            Self::AtRest | Self::Disabled => Role::SurfaceRaised,
            Self::Current => Role::Accent,
            Self::Pressed => Role::AccentPressed,
            Self::CurrentDisabled => Role::Fill,
        }
    }

    fn bar_role(self) -> Role {
        match self {
            Self::AtRest | Self::Disabled => self.fill_role(),
            Self::Current | Self::Pressed => Role::OnAccent,
            Self::CurrentDisabled => Role::BorderStrong,
        }
    }

    fn label_role(self) -> Role {
        match self {
            Self::AtRest => Role::Text,
            Self::Current | Self::Pressed => Role::OnAccent,
            Self::Disabled | Self::CurrentDisabled => Role::TextDisabled,
        }
    }
}

fn check_row(screen: &Screen, row: Rect, state: RowState, is_selected: bool) -> Result<(), String> {
    let look = screen.look;
    let fill = state.fill_role();
    let bar_width = look.length(Length::Space2);
    let padding = look.length(Length::Space12);
    let label_left = padding + look.length(Length::Space24);
    screen.check_fill(row.columns(0..bar_width), state.bar_role())?;
    screen.check_fill(row.columns(bar_width..padding), fill)?;
    screen.check_fill(row.last_columns(padding), fill)?;

    let check_mark_column = row.columns(padding..label_left);
    if is_selected {
        screen.find_ink(check_mark_column, state.label_role(), INK_TOLERANCE)?;
    } else {
        screen.check_fill(check_mark_column, fill)?;
    }

    let label_area = row.columns(label_left..row.width / 2);
    let letters = screen.find_ink(label_area, state.label_role(), INK_TOLERANCE)?;
    check_label_start(screen, label_area, fill)?;
    match state {
        RowState::Disabled | RowState::CurrentDisabled => {
            let below_letters = look
                .centered_line_box(row, TextStyle::Body)
                .last_rows(look.length(Length::LineWidth))
                .screen_columns(letters.x + 2..letters.x_end() - 2);
            screen.check_dashed_line(below_letters, fill)
        }
        RowState::AtRest | RowState::Current | RowState::Pressed => Ok(()),
    }
}

fn check_label_start(screen: &Screen, label_area: Rect, fill: Role) -> Result<(), String> {
    let fill = Some(screen.look.color(fill));
    let has_letter =
        |x: i32| (label_area.y..label_area.y_end()).any(|y| screen.probe.color_at((x, y)) != fill);
    let start = (label_area.x..label_area.x_end())
        .find(|&x| has_letter(x))
        .ok_or_else(|| format!("no letter is in {label_area}"))?;
    check_side_bearing("left", start - label_area.x)
}

fn check_label_and_arrow(
    screen: &Screen,
    select: Rect,
    fill: Role,
    label_role: Role,
) -> Result<(), String> {
    let look = screen.look;
    check_eq(
        "the height of the select",
        select.height,
        look.length(Length::SizeRow),
    )?;
    let line = look.length(Length::LineWidth);
    let padding = look.length(Length::Space8);
    let inside = select.rows(line..select.height - line);
    screen.check_fill(inside.columns(line..padding), fill)?;
    let right_padding = select.width - padding..select.width - line;
    screen.check_fill(inside.columns(right_padding), fill)?;

    let label_area = inside.columns(padding..select.width / 2);
    screen.find_ink(label_area, label_role, INK_TOLERANCE)?;
    check_label_start(screen, label_area, fill)?;

    let icon_side = look.length(Length::SizeIcon);
    let icon_area = look.icon_in_row(select, select.width - padding - icon_side);
    let arrow = screen.find_ink(icon_area, label_role, INK_TOLERANCE)?;
    if !(icon_side / 3..=icon_side / 2 + 1).contains(&arrow.width) {
        return Err(format!("the arrow is at {arrow:?}"));
    }
    Ok(())
}

fn check_enabled_select(
    screen: &Screen,
    select: Rect,
    fill: Role,
    has_focus: bool,
) -> Result<(), String> {
    screen.check_outline(select, Role::BorderStrong)?;
    check_label_and_arrow(screen, select, fill, Role::Text)?;
    if has_focus {
        screen.check_focus_ring(select, Role::Surface)
    } else {
        screen.check_no_focus_ring(select, Role::Surface)
    }
}

fn check_disabled_select(screen: &Screen, select: Rect) -> Result<(), String> {
    screen.check_dashed_outline(select, Role::Surface)?;
    check_label_and_arrow(screen, select, Role::Surface, Role::TextDisabled)
}

fn pointer_target(part: Rect) -> (i32, i32) {
    // The pointer covers no label, no arrow, and no edge of a select or a row here.
    (part.x + part.width as i32 * 3 / 5, part.y + 3)
}

fn wait_for_focus_after_list(ui: &mut UiSession, name: &str) -> Result<(), String> {
    ui.wait_for(&format!("focus {name}"))?;
    ui.wait_for_closed_popups()
}

fn open_with_mouse(ui: &mut UiSession, name: &str) -> Result<Rect, String> {
    let select = ui.widget(name)?;
    ui.move_to(pointer_target(select))?;
    ui.press(MouseButton::Left)?;
    ui.wait_for("widget select-list ")?;
    ui.release(MouseButton::Left)?;
    ui.widget("select-list")
}

fn close_with_escape(ui: &mut UiSession, name: &str) -> Result<(), String> {
    ui.key("esc")?;
    wait_for_focus_after_list(ui, name)
}

fn check_states(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    let accent = ui.widget("accent")?;
    let city = ui.widget("city")?;
    let size = ui.widget("size")?;
    let layout = ui.widget("layout")?;
    open_with_mouse(ui, "city")?;
    close_with_escape(ui, "city")?;
    let list_line_count = ui.count_lines_with("widget select-list ");
    ui.move_to(pointer_target(layout))?;
    ui.click(MouseButton::Left)?;
    ui.move_to(pointer_target(accent))?;
    check_shot(ui, shot, look, [], |screen, []| {
        check_enabled_select(screen, accent, Role::FillHover, false)?;
        check_enabled_select(screen, city, Role::Fill, true)?;
        check_enabled_select(screen, size, Role::Fill, false)?;
        check_disabled_select(screen, layout)
    })?;
    check_eq(
        "the number of lists after a click on the disabled select",
        ui.count_lines_with("widget select-list "),
        list_line_count,
    )
}

fn check_mouse(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    const SAGE_INDEX: u32 = 3;

    let accent = ui.widget("accent")?;
    let list = List::below(accent, COLOR_COUNT, look);
    let place = open_with_mouse(ui, "accent")?;
    check_eq("the place of the list", place, list.place)?;
    let sage = ui.widget(&format!("option-{SAGE_INDEX}"))?;
    check_eq("the place of Sage", sage, list.row(SAGE_INDEX, look))?;
    ui.move_to(pointer_target(sage))?;
    check_shot(ui, shot, look, [], |screen, []| {
        screen.check_outline(accent, Role::BorderStrong)?;
        check_label_and_arrow(screen, accent, Role::FillPressed, Role::Text)?;
        list.check_outline_and_padding(screen)?;
        list.check_rows_with_current(screen, SAGE_INDEX, 0)
    })?;

    let change_count = ui.count_lines_with("value accent=");
    ui.press(MouseButton::Left)?;
    check_shot(ui, &format!("{shot}-pressed"), look, [], |screen, []| {
        check_row(screen, sage, RowState::Pressed, false)
    })?;
    check_eq(
        "the number of changes before the release",
        ui.count_lines_with("value accent="),
        change_count,
    )?;
    ui.release(MouseButton::Left)?;
    ui.wait_for("value accent=Sage")?;
    wait_for_focus_after_list(ui, "accent")?;
    check_shot(ui, &format!("{shot}-closed"), look, [], |screen, []| {
        check_enabled_select(screen, accent, Role::Fill, true)?;
        screen.check_fill(sage.columns(0..sage.width / 2), Role::Surface)
    })?;
    ui.key("p")?;
    ui.wait_for("value accent=Peach")
}

fn check_long_list(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    const VISIBLE_INDEX_OF_SELECTED: u32 = 5;

    let city = ui.widget("city")?;
    let list = List::below(city, CITY_COUNT, look);
    open_with_mouse(ui, "accent")?;
    close_with_escape(ui, "accent")?;
    ui.key("tab")?;
    ui.wait_for("focus city")?;
    ui.key("spc")?;
    ui.wait_for("widget select-list ")?;
    ui.wait_for("widget select-track ")?;
    check_eq(
        "the place of the list",
        ui.widget("select-list")?,
        list.place,
    )?;
    check_eq(
        "the place of the selected option",
        ui.widget(&format!("option-{SELECTED_CITY_INDEX}"))?,
        list.row(VISIBLE_INDEX_OF_SELECTED, look),
    )?;
    let thumb = ui.widget("select-thumb")?;
    check_shot(ui, shot, look, [], |screen, []| {
        list.check_outline_and_padding(screen)?;
        list.check_rows_with_current(screen, VISIBLE_INDEX_OF_SELECTED, VISIBLE_INDEX_OF_SELECTED)?;
        let width = look.scroll_thumb_thickness_at_rest();
        list.check_thumb(screen, thumb, width, Role::BorderStrong)
    })?;

    ui.key("end")?;
    ui.key("up")?;
    ui.wait_for(&format!("widget option-{} ", CITY_COUNT - 1))?;
    ui.move_to(thumb.center())?;
    check_shot(ui, &format!("{shot}-end"), look, [], |screen, []| {
        let second_last_row = list.row(MAX_VISIBLE_ROW_COUNT - 2, look);
        check_row(screen, second_last_row, RowState::Current, false)
    })?;

    drag_thumb_to_the_start(ui, shot, &list, look)?;
    check_wheel_and_click_without_a_move(ui, shot, &list, look)?;
    ui.key("h")?;
    ui.wait_for("value city=Helsinki")
}

fn drag_thumb_to_the_start(
    ui: &mut UiSession,
    shot: &str,
    list: &List,
    look: &Look,
) -> Result<(), String> {
    let thumb = ui.widget("select-thumb")?;
    let x = thumb.center().0;
    ui.move_to((x, thumb.y + 4))?;
    ui.press(MouseButton::Left)?;
    let above_list = (x, list.place.y - 24);
    ui.move_to(above_list)?;
    check_shot(
        ui,
        &format!("{shot}-drag"),
        look,
        ["select-thumb", "option-0"],
        |screen, [thumb, first_option]| {
            let width = look.wide_scroll_thumb_thickness();
            list.check_thumb(screen, thumb, width, Role::AccentBorder)?;
            check_eq(
                "the place of the first option",
                first_option,
                list.row(0, look),
            )
        },
    )?;
    ui.release(MouseButton::Left)
}

fn check_wheel_and_click_without_a_move(
    ui: &mut UiSession,
    shot: &str,
    list: &List,
    look: &Look,
) -> Result<(), String> {
    const VISIBLE_INDEX: u32 = 2;

    let row = list.row(VISIBLE_INDEX, look);
    ui.move_to(pointer_target(row))?;
    ui.wheel_down(1)?;
    check_shot(ui, &format!("{shot}-wheel"), look, [], |screen, []| {
        check_row(screen, row, RowState::Current, false)
    })?;
    let option_index = VISIBLE_INDEX + ROW_COUNT_PER_WHEEL_STEP;
    check_eq(
        "the place of the option below the pointer",
        ui.widget(&format!("option-{option_index}"))?,
        row,
    )?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("value city=Florence")?;
    wait_for_focus_after_list(ui, "city")
}

fn check_keyboard(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    const SIZE_COUNT: u32 = 5;

    let size = ui.widget("size")?;
    let list = List::below(size, SIZE_COUNT, look);
    let [tiny, small, medium] = [0, 1, 2].map(|index| list.row(index, look));
    ui.key("tab")?;
    ui.wait_for("focus size")?;
    // `Small` is disabled, so the first arrow key selects the option after it.
    ui.key("down")?;
    ui.wait_for("value size=Medium")?;
    ui.key("spc")?;
    ui.key("up")?;
    ui.wait_for("widget tooltip ")?;
    check_shot(
        ui,
        shot,
        look,
        ["select-list", "tooltip"],
        |screen, [place, tooltip]| {
            check_eq("the place of the list", place, list.place)?;
            check_row(screen, small, RowState::CurrentDisabled, false)?;
            check_row(screen, medium, RowState::AtRest, true)?;
            let gap = look.length(Length::Space4) as i32;
            check_eq(
                "the left edge of the tooltip",
                tooltip.x,
                small.x_end() + gap,
            )?;
            check_eq(
                "the vertical center of the tooltip",
                tooltip.center().1,
                small.center().1,
            )?;
            screen.check_outline(tooltip, Role::BorderStrong)
        },
    )?;
    let change_count = ui.count_lines_with("value size=");
    ui.key("ret")?;
    ui.key("up")?;
    check_shot(ui, &format!("{shot}-other"), look, [], |screen, []| {
        check_row(screen, small, RowState::Disabled, false)?;
        check_row(screen, tiny, RowState::Current, false)
    })?;
    close_with_escape(ui, "size")?;
    check_eq(
        "the number of changes after Enter on a disabled option and Esc",
        ui.count_lines_with("value size="),
        change_count,
    )?;

    // We do not wait between the keys. The list must get the keys that come
    // before its first frame.
    ui.key("spc")?;
    ui.key("home")?;
    ui.key("ret")?;
    ui.wait_for("value size=Tiny")?;
    ui.wait_for_closed_popups()
}

fn check_list_above_at_the_bottom_edge(
    ui: &mut UiSession,
    shot: &str,
    look: &Look,
) -> Result<(), String> {
    let edge = ui.widget("edge")?;
    let list = List::above(edge, COLOR_COUNT, look);
    let place = open_with_mouse(ui, "edge")?;
    check_eq("the place of the list", place, list.place)?;
    check_shot(ui, shot, look, [], |screen, []| {
        list.check_outline_and_padding(screen)?;
        check_row(screen, list.row(0, look), RowState::Current, true)
    })?;
    ui.key("esc")?;
    ui.wait_for_closed_popups()
}

fn check_audit_records(ui: &mut UiSession) -> Result<(), String> {
    const LABEL_ONLY_IN_OPEN_LIST: &str = "text: \"Huge\"";

    let first_line = ui.request_audit_records("select-demo")?;
    ui.check_audit_record(&["Control", "\"Accent color\"", "availability: Enabled"])?;
    ui.check_audit_record(&["Label", "\"Peach\""])?;
    ui.check_audit_record(&[
        "Control",
        "\"Keyboard layout\"",
        "reason: Some(\"The system has only one layout.\")",
    ])?;
    ui.check_no_line(first_line, LABEL_ONLY_IN_OPEN_LIST)?;
    let size = ui.widget("size")?;
    ui.move_to(pointer_target(size))?;
    ui.click(MouseButton::Left)?;
    ui.wait_for(LABEL_ONLY_IN_OPEN_LIST)?;
    ui.check_audit_record(&[
        "Control",
        "\"Small\"",
        "reason: Some(\"This typeface has no small size.\")",
    ])?;
    close_with_escape(ui, "size")?;
    ui.key("f7")
}

#[test]
fn a_select_and_its_list_have_the_look_and_the_behavior_of_the_design() {
    UiRun::new("select", host_env!())
        .run(|ui| {
            ui.wait_for("select-demo: ready")?;
            let light = Look::built_in(Base::Light);
            check_states(ui, "select-light", &light)?;
            check_mouse(ui, "select-open", &light)?;
            check_long_list(ui, "select-open-scroll", &light)?;
            check_keyboard(ui, "select-disabled-option", &light)?;
            check_list_above_at_the_bottom_edge(ui, "select-open-above", &light)?;
            check_audit_records(ui)?;

            ui.select_dark_theme("select-demo")?;
            let dark = Look::built_in(Base::Dark);
            check_states(ui, "select-dark", &dark)?;
            check_mouse(ui, "select-open-dark", &dark)?;
            check_long_list(ui, "select-open-scroll-dark", &dark)?;
            check_keyboard(ui, "select-disabled-option-dark", &dark)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
