use std::time::Duration;

use muffin_theme::{Base, Length, Role};
use test_look::{ANTIALIASED_TOLERANCE, Look, ROW_COUNT_PER_WHEEL_STEP, Screen, check_shot};
use test_support::screen::Rect;
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

const EMPTY_TRACK_HEIGHT: u32 = 2;
const FILLED_TRACK_HEIGHT: u32 = 4;
const SLIDER_THUMB_WIDTH: u32 = 12;
const SLIDER_THUMB_HEIGHT: u32 = 20;

const MIN_SCROLL_THUMB_HEIGHT: u32 = 32;

const PROGRESS_SQUARE_FROM_CURSOR_TIP: (i32, i32) = (15, 13);

#[derive(Debug, Clone, Copy)]
struct ShownSlider {
    control: Rect,
    track: Rect,
    thumb: Rect,
    value_text: Rect,
}

impl ShownSlider {
    fn find(ui: &mut UiSession, name: &str) -> Result<Self, String> {
        Ok(Self {
            control: ui.widget(name)?,
            track: ui.widget(&format!("{name}-track"))?,
            thumb: ui.widget(&format!("{name}-thumb"))?,
            value_text: ui.widget(&format!("{name}-text"))?,
        })
    }

    fn thumb_center_x(&self, percent: i32) -> i32 {
        let travel = (self.track.width - SLIDER_THUMB_WIDTH) as i32;
        self.track.x + SLIDER_THUMB_WIDTH as i32 / 2 + travel * percent / 100
    }

    fn check_sizes(&self, look: &Look) -> Result<(), String> {
        let Self {
            control,
            track,
            thumb,
            value_text,
        } = *self;
        check_eq(
            "the height of the slider",
            control.height,
            look.length(Length::SizeRow),
        )?;
        check_eq("the height of the track", track.height, EMPTY_TRACK_HEIGHT)?;
        check_eq(
            "the size of the thumb",
            (thumb.width, thumb.height),
            (SLIDER_THUMB_WIDTH, SLIDER_THUMB_HEIGHT),
        )?;
        let gap = look.length(Length::Space8) as i32;
        check_eq(
            "the left edge of the text",
            value_text.x,
            control.x_end() + gap,
        )?;
        let center_y = control.center().1;
        check_eq(
            "the vertical center of the track",
            track.center().1,
            center_y,
        )?;
        check_eq(
            "the vertical center of the thumb",
            thumb.center().1,
            center_y,
        )
    }

    fn track_before_thumb(&self) -> Rect {
        self.track.screen_columns(self.track.x..self.thumb.x)
    }

    fn track_after_thumb(&self) -> Rect {
        self.track
            .screen_columns(self.thumb.x_end()..self.track.x_end())
    }

    fn check_enabled(&self, screen: &Screen, thumb_fill: Role) -> Result<(), String> {
        let extra_height = (FILLED_TRACK_HEIGHT - EMPTY_TRACK_HEIGHT) / 2;
        let filled = Rect {
            y: self.track.y - extra_height as i32,
            height: FILLED_TRACK_HEIGHT,
            ..self.track_before_thumb()
        };
        let empty = self.track_after_thumb();
        for (part, role) in [(filled, Role::AccentBorder), (empty, Role::BorderStrong)] {
            screen.check_fill(part, role)?;
            screen.check_fill(part.screen_rows(part.y - 1..part.y), Role::Surface)?;
            screen.check_fill(part.rows_below(0..1), Role::Surface)?;
        }
        screen.check_outline(self.thumb, Role::AccentBorder)?;
        let line = screen.look.length(Length::LineWidth);
        screen.check_fill(self.thumb.shrink(line), thumb_fill)?;
        self.check_value_text(screen, Role::Text)
    }

    fn check_disabled(&self, screen: &Screen) -> Result<(), String> {
        let line = screen.look.length(Length::LineWidth);
        let thumb_sides = self.thumb.sides(line);
        for part in [
            self.track_before_thumb(),
            self.track_after_thumb(),
            thumb_sides.top,
            thumb_sides.left,
        ] {
            screen.check_dashed_line(part, Role::Surface)?;
        }
        screen.check_fill(self.thumb.shrink(line), Role::Surface)?;
        screen.check_no_enabled_text(self.value_text)?;
        self.check_value_text(screen, Role::TextDisabled)
    }

    fn check_value_text(&self, screen: &Screen, role: Role) -> Result<(), String> {
        screen
            .find_ink(self.value_text, role, ANTIALIASED_TOLERANCE)
            .map(drop)
    }
}

#[derive(Debug, Clone, Copy)]
struct VerticalScrollbar {
    view: Rect,
    track: Rect,
    thumb: Rect,
}

impl VerticalScrollbar {
    fn find(ui: &mut UiSession, view_name: &str) -> Result<Self, String> {
        Ok(Self {
            view: ui.widget(view_name)?,
            track: ui.widget(&format!("{view_name}-vertical-track"))?,
            thumb: ui.widget(&format!("{view_name}-vertical-thumb"))?,
        })
    }

    fn check_place(&self, look: &Look, thumb_width: u32) -> Result<(), String> {
        let Self { view, track, thumb } = *self;
        check_eq(
            "the width of the track",
            track.width,
            look.length(Length::SizeScrollbar),
        )?;
        check_eq("the right edge of the track", track.x_end(), view.x_end())?;
        look.check_vertical_scroll_thumb(view, thumb, thumb_width)?;
        if thumb.height < MIN_SCROLL_THUMB_HEIGHT {
            return Err(format!("{thumb:?} is too short"));
        }
        let margin = look.length(Length::Space2) as i32;
        if thumb.y < track.y + margin || thumb.y_end() > track.y_end() - margin {
            return Err(format!("{thumb:?} is not in {track:?}"));
        }
        Ok(())
    }

    fn check_at_rest(&self, screen: &Screen) -> Result<(), String> {
        screen.check_fill(self.thumb, Role::BorderStrong)?;
        check_eq(
            "the pixels of the empty track",
            screen.pixel_count(self.track, Role::SurfaceSunken),
            self.track.area() - self.thumb.area(),
        )
    }
}

#[derive(Debug, Clone, Copy)]
struct ShownProgressBar {
    track: Rect,
    filled_part: Rect,
}

impl ShownProgressBar {
    fn find(ui: &mut UiSession, name: &str) -> Result<Self, String> {
        Ok(Self {
            track: ui.widget(name)?,
            filled_part: ui.widget(&format!("{name}-filled-part"))?,
        })
    }

    fn check(&self, screen: &Screen) -> Result<(), String> {
        let Self { track, filled_part } = *self;
        screen.check_fill(filled_part, Role::AccentBorder)?;
        for part in [
            track.screen_columns(track.x..filled_part.x),
            track.screen_columns(filled_part.x_end()..track.x_end()),
        ] {
            check_eq(
                "the accent pixels beside the filled part",
                screen.pixel_count(part, Role::AccentBorder),
                0,
            )?;
            check_eq(
                "the pixels of the empty track",
                screen.pixel_count(part, Role::FillHover),
                part.area(),
            )?;
        }
        Ok(())
    }
}

fn check_all_controls_at_rest(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    let volume = ShownSlider::find(ui, "volume")?;
    let balance = ShownSlider::find(ui, "balance")?;
    volume.check_sizes(look)?;
    balance.check_sizes(look)?;

    let list_scrollbar = VerticalScrollbar::find(ui, "list")?;
    list_scrollbar.check_place(look, look.scroll_thumb_thickness_at_rest())?;
    let table = ui.widget("table")?;
    let table_track = ui.widget("table-horizontal-track")?;
    let table_thumb = ui.widget("table-horizontal-thumb")?;
    check_eq(
        "the bottom edge of the track of the table",
        table_track.y_end(),
        table.y_end(),
    )?;
    check_eq(
        "the height of the thumb of the table",
        table_thumb.height,
        look.scroll_thumb_thickness_at_rest(),
    )?;

    let progress = ShownProgressBar::find(ui, "progress-known")?;
    check_eq(
        "the height of the progress bar",
        progress.track.height,
        look.length(Length::SizeProgress),
    )?;
    check_eq(
        "the width of the filled part at 40 %",
        progress.filled_part.width,
        progress.track.width * 2 / 5,
    )?;

    check_shot(ui, shot, look, [], |screen, []| {
        volume.check_enabled(screen, Role::Accent)?;
        balance
            .check_disabled(screen)
            .map_err(|e| format!("the disabled slider: {e}"))?;
        list_scrollbar.check_at_rest(screen)?;
        // The focus ring of the table can cover a part of its track.
        screen.check_fill(table_thumb, Role::BorderStrong)?;
        progress.check(screen)
    })
}

fn wait_for_frame_with(ui: &mut UiSession, change: &str, thumb: &str) -> Result<(), String> {
    ui.wait_for(change)?;
    // After each frame, a program prints the new places in the order of the names.
    // The place of the thumb is the last one that changes, so all places are from
    // the new frame after this line.
    ui.wait_for(&format!("widget {thumb}"))
}

fn wait_for_volume(ui: &mut UiSession, volume: u8) -> Result<(), String> {
    wait_for_frame_with(ui, &format!("volume={volume}"), "volume-thumb")
}

fn wait_for_new_list_offset(ui: &mut UiSession) -> Result<(), String> {
    wait_for_frame_with(ui, "list offset=", "list-vertical-thumb")
}

fn wait_for_list_offset(ui: &mut UiSession, offset: u32) -> Result<(), String> {
    wait_for_frame_with(ui, &format!("list offset={offset}"), "list-vertical-thumb")
}

fn check_slider_mouse(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let slider = ShownSlider::find(ui, "volume")?;
    // The pointer covers no pixel of the thumb here.
    let y = slider.track.y_end() + 1;
    ui.move_to((slider.thumb_center_x(100), y))?;
    let line = look.length(Length::LineWidth);
    check_shot(ui, "slider-hover", look, [], |screen, []| {
        screen.check_fill(slider.thumb.shrink(line), Role::AccentHover)
    })?;

    ui.press(MouseButton::Left)?;
    wait_for_volume(ui, 100)?;
    ui.move_to((slider.thumb_center_x(70), y))?;
    wait_for_volume(ui, 70)?;
    let y_below_slider = slider.control.y_end() + 8;
    ui.move_to((slider.thumb_center_x(60), y_below_slider))?;
    wait_for_volume(ui, 60)?;
    let slider = ShownSlider::find(ui, "volume")?;
    check_shot(ui, "slider-pressed", look, [], |screen, []| {
        slider.check_enabled(screen, Role::AccentPressed)
    })?;
    ui.release(MouseButton::Left)?;
    ui.move_to((slider.thumb_center_x(20), y_below_slider))?;
    check_shot(ui, "slider-released", look, [], |screen, []| {
        slider.check_enabled(screen, Role::Accent)
    })
}

fn check_tooltip_of_disabled_slider(ui: &mut UiSession) -> Result<(), String> {
    let balance = ui.widget("balance")?;
    ui.move_to(balance.center())?;
    ui.wait_for("widget tooltip")
}

fn check_scrollbar_mouse(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    check_wide_thumb_on_hover(ui, look)?;
    check_track_click_and_wheel(ui, look)?;
    check_thumb_drag(ui, look)
}

fn check_wide_thumb_on_hover(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let track = ui.widget("list-vertical-track")?;
    ui.move_to((track.x, track.y_end() - 24))?;
    let thumb_x = track.x + look.length(Length::Space2) as i32;
    ui.wait_for(&format!("list-vertical-thumb x={thumb_x} "))?;
    let scrollbar = VerticalScrollbar::find(ui, "list")?;
    scrollbar.check_place(look, look.wide_scroll_thumb_thickness())?;
    check_shot(ui, "scrollbar-hover", look, [], |screen, []| {
        screen.check_fill(scrollbar.thumb, Role::BorderStrong)
    })
}

fn check_track_click_and_wheel(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let page = ui.widget("list")?.height;
    let wheel_step = ROW_COUNT_PER_WHEEL_STEP * look.length(Length::SizeRow);
    let last_row = ui.widget("last-row")?;
    ui.click(MouseButton::Left)?;
    wait_for_list_offset(ui, page)?;
    ui.wheel_down(1)?;
    wait_for_list_offset(ui, page + wheel_step)?;
    check_eq(
        "the top edge of the last row",
        ui.widget("last-row")?.y,
        last_row.y - (page + wheel_step) as i32,
    )?;
    ui.wheel_up(1)?;
    wait_for_list_offset(ui, page)
}

fn check_thumb_drag(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    const DISTANCE: i32 = 10;
    const POINTER_ROW_COUNT: u32 = 2;

    let before = VerticalScrollbar::find(ui, "list")?;
    // The pointer covers only the last rows of the thumb here.
    let start = (
        before.thumb.center().0,
        before.thumb.y_end() - POINTER_ROW_COUNT as i32,
    );
    ui.move_to(start)?;
    ui.press(MouseButton::Left)?;
    ui.move_to((start.0, start.1 + DISTANCE))?;
    wait_for_new_list_offset(ui)?;
    let dragged = VerticalScrollbar::find(ui, "list")?;
    check_eq(
        "the top edge of the dragged thumb",
        dragged.thumb.y,
        before.thumb.y + DISTANCE,
    )?;
    dragged.check_place(look, look.wide_scroll_thumb_thickness())?;
    let visible_part = dragged.thumb.without_last_rows(POINTER_ROW_COUNT);
    check_shot(ui, "scrollbar-pressed", look, [], |screen, []| {
        screen.check_fill(visible_part, Role::AccentBorder)
    })?;
    ui.release(MouseButton::Left)
}

fn check_slider_keys(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    ui.key("tab")?;
    ui.wait_for("focus volume")?;
    for (key, value) in [("home", 0), ("right", 1), ("end", 100), ("left", 99)] {
        ui.key(key)?;
        wait_for_volume(ui, value)?;
    }
    ui.chord(&["shift", "down"])?;
    wait_for_volume(ui, 89)?;
    let slider = ShownSlider::find(ui, "volume")?;
    check_shot(ui, "slider-focus", look, [], |screen, []| {
        // The track goes through the gap between the thumb and the ring, so the gap
        // does not have the color of the surface everywhere.
        let ring = look.focus_ring_around(slider.thumb);
        screen.check_border(ring, look.length(Length::LineFocus), Role::AccentBorder)
    })
}

fn check_scroll_view_keys(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    // The disabled slider is between `volume` and `list`, and `Tab` does not stop
    // there.
    ui.key("tab")?;
    ui.wait_for("focus list")?;
    let view = ui.widget("list")?;
    ui.key("home")?;
    wait_for_list_offset(ui, 0)?;
    ui.key("pgdn")?;
    wait_for_list_offset(ui, view.height)?;
    ui.key("pgup")?;
    wait_for_list_offset(ui, 0)?;
    ui.key("end")?;
    wait_for_new_list_offset(ui)?;
    let last_row = ui.widget("last-row")?;
    check_eq(
        "the bottom edge of the last row",
        last_row.y_end(),
        view.y_end(),
    )?;
    check_shot(ui, "scroll-view-focus", look, [], |screen, []| {
        screen.check_inner_focus_ring(view, Role::AccentBorder)?;
        let inside = view.shrink(look.length(Length::LineFocus));
        check_eq(
            "the accent pixels in the view",
            screen.pixel_count(inside, Role::AccentBorder),
            0,
        )
    })?;
    ui.key("tab")?;
    ui.wait_for("focus table")
}

fn check_jumps_of_unknown_progress(ui: &mut UiSession) -> Result<(), String> {
    const SEGMENT_COUNT: u32 = 4;

    let track = ui.widget("progress-unknown")?;
    let segment_width = track.width / SEGMENT_COUNT;
    for index in (0..SEGMENT_COUNT).chain([0]) {
        let left = track.x + (index * segment_width) as i32;
        ui.wait_for(&format!("progress-unknown-filled-part x={left} "))?;
    }
    check_eq(
        "the width of the segment",
        ui.widget("progress-unknown-filled-part")?.width,
        segment_width,
    )
}

fn check_progress_after_the_delay(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let known = ui.widget("progress-known")?;
    let empty_place = (known.x_end() + 16, known.y);
    let progress_square = (
        empty_place.0 + PROGRESS_SQUARE_FROM_CURSOR_TIP.0,
        empty_place.1 + PROGRESS_SQUARE_FROM_CURSOR_TIP.1,
    );
    ui.move_to(empty_place)?;
    check_shot(ui, "progress-bar-before", look, [], |screen, []| {
        screen.check_pixel(progress_square, Role::Surface)
    })?;
    ui.key("f8")?;
    ui.wait_for("work waited ms=")?;
    let waited = ui
        .values_after(0, "work waited ms=")
        .pop()
        .ok_or("no line with the time")?;
    let waited_ms: u64 = waited.parse().map_err(|e| format!("{waited:?}: {e}"))?;
    // The program starts its clock a little after the start of the frame, from which
    // the toolkit counts the delay. It also prints only full milliseconds. Thus the
    // printed time can be shorter than the delay by a part of a millisecond.
    if Duration::from_millis(waited_ms + 1) < look.theme().times().progress_delay {
        return Err(format!("the progress bar is visible after {waited_ms} ms"));
    }
    ui.wait_for("widget progress-work-filled-part")?;
    let work = ShownProgressBar::find(ui, "progress-work")?;
    check_shot(ui, "progress-bar", look, [], |screen, []| {
        work.check(screen)?;
        screen.check_pixel(progress_square, Role::Accent)
    })?;
    ui.key("f9")?;
    ui.wait_for("work ended")?;
    check_shot(ui, "progress-bar-after", look, [], |screen, []| {
        screen.check_fill(work.track, Role::Surface)?;
        screen.check_pixel(progress_square, Role::Surface)
    })
}

fn check_reduced_motion(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let progress = ShownProgressBar::find(ui, "progress-unknown")?;
    check_eq(
        "the left edge of the segment",
        progress.filled_part.x,
        progress.track.x,
    )?;
    let line_count = ui.count_lines_with("progress-unknown-filled-part");
    ui.sleep(Duration::from_secs(1))?;
    check_eq(
        "the number of positions of the segment",
        ui.count_lines_with("progress-unknown-filled-part"),
        line_count,
    )?;
    check_shot(ui, "progress-bar-reduced-motion", look, [], |screen, []| {
        progress.check(screen)
    })
}

fn check_audit_records(ui: &mut UiSession) -> Result<(), String> {
    ui.request_audit_records("range-controls")?;
    for (name, availability) in [
        ("\"Volume\"", "availability: Enabled"),
        ("\"Balance\"", "reason: Some(\"No sound device.\")"),
        ("\"Copy\"", "availability: Enabled"),
        ("\"Search\"", "availability: Enabled"),
    ] {
        ui.check_audit_record(&["Control", name, availability])?;
    }
    Ok(())
}

#[test]
fn the_slider_the_scrollbar_and_the_progress_bar_have_the_look_and_the_behavior_of_the_design() {
    UiRun::new("range_controls", host_env!())
        .run(|ui| {
            ui.wait_for("range-controls: ready")?;
            check_audit_records(ui)?;
            let light = Look::built_in(Base::Light);
            check_all_controls_at_rest(ui, "range-controls-light", &light)?;
            check_slider_mouse(ui, &light)?;
            check_tooltip_of_disabled_slider(ui)?;
            check_scrollbar_mouse(ui, &light)?;
            check_slider_keys(ui, &light)?;
            check_scroll_view_keys(ui, &light)?;
            check_jumps_of_unknown_progress(ui)?;
            check_progress_after_the_delay(ui, &light)?;

            ui.select_dark_theme("range-controls")?;
            let dark = Look::built_in(Base::Dark);
            check_all_controls_at_rest(ui, "range-controls-dark", &dark)?;
            check_reduced_motion(ui, &dark)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
