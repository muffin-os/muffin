//! The text styles of `docs/design/typography.md`.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::emath::GUI_ROUNDING;
use egui::response::Flags;
use egui::text::{LayoutJob, LayoutSection, TextFormat, TextWrapping};
use egui::{
    Color32, Context, CursorIcon, FontId, Galley, Painter, PointerButton, Pos2, Rect, Response,
    Sense, Ui, WidgetInfo, pos2, vec2,
};
use muffin_theme::{Length, Role, TextStyle, Theme, Weight};

use crate::states::Control;
use crate::style::Appearance;
use crate::{focus_ring, fonts, style};

const ELLIPSIS: char = '…';

// egui rounds the width of a galley to a multiple of `GUI_ROUNDING`.
const MAX_WIDTH_ROUNDING_ERROR: f32 = GUI_ROUNDING;

#[must_use]
pub fn format(ctx: &Context, style: TextStyle, role: Role) -> TextFormat {
    let appearance = style::appearance(ctx);
    TextFormat {
        line_height: Some(appearance.line_height(style)),
        ..TextFormat::simple(
            font_id(&appearance.theme, style),
            appearance.color(role, style::window_focus(ctx)),
        )
    }
}

/// The [`format`] of `style`, but in the weight 600. An example is the prompt of a
/// terminal, which uses `TextStyle::Code`.
#[must_use]
pub fn strong(ctx: &Context, style: TextStyle, role: Role) -> TextFormat {
    let mut format = format(ctx, style, role);
    let size_points = format.font_id.size;
    format.font_id = fonts::font_id(style.typeface(), Weight::SemiBold, size_points);
    format
}

#[must_use]
pub fn job(ctx: &Context, text: impl Into<String>, style: TextStyle, role: Role) -> LayoutJob {
    LayoutJob::simple_format(text.into(), format(ctx, style, role))
}

/// A text in which each digit has the same width, for clocks, tables, and
/// counters. The width of `14:32` thus stays the same when its digits change.
#[must_use]
pub fn tabular_numbers(ctx: &Context, text: &str, style: TextStyle, role: Role) -> LayoutJob {
    // egui cannot select the digits of a typeface that have equal widths. Thus
    // we put each digit in the center of a cell that is as wide as the widest
    // digit.
    let format = format(ctx, style, role);
    let digit_widths: [f32; 10] = ctx.fonts_mut(|fonts| {
        std::array::from_fn(|digit| {
            fonts.glyph_width(&format.font_id, char::from(b'0' + digit as u8))
        })
    });
    let cell_width = digit_widths.into_iter().fold(0.0, f32::max);

    let mut job = LayoutJob::default();
    let mut add_section = |text: &str, leading_space: f32| {
        let begin = job.text.len();
        job.text.push_str(text);
        job.sections.push(LayoutSection {
            leading_space,
            byte_range: begin.into()..job.text.len().into(),
            format: format.clone(),
        });
    };
    let mut rest = text;
    let mut space_after_previous_part = 0.0;
    while let Some(first) = rest.bytes().next() {
        let (part, side_space) = if first.is_ascii_digit() {
            let width = digit_widths[usize::from(first - b'0')];
            (&rest[..1], (cell_width - width) / 2.0)
        } else {
            let end = rest.find(|c: char| c.is_ascii_digit());
            (&rest[..end.unwrap_or(rest.len())], 0.0)
        };
        add_section(part, space_after_previous_part + side_space);
        space_after_previous_part = side_space;
        rest = &rest[part.len()..];
    }
    // A section without text gives the last cell its full width.
    add_section("", space_after_previous_part);
    job
}

/// Paints a text in the colors that the other functions of this module give it. Returns
/// its place.
pub fn paint(painter: &Painter, min: Pos2, galley: Arc<Galley>) -> Rect {
    let place = Rect::from_min_size(min, galley.size());
    painter.galley(min, galley, Color32::PLACEHOLDER);
    place
}

/// One line of text. A text that is wider than `max_width` ends with `…`.
#[must_use]
pub fn cut_end(
    ctx: &Context,
    text: impl Into<String>,
    style: TextStyle,
    role: Role,
    max_width: f32,
) -> Arc<Galley> {
    // `LayoutJob::effective_wrap_width` of egui adds this tolerance.
    const EGUI_WRAP_TOLERANCE: f32 = 0.5;

    let mut job = job(ctx, text, style, role);
    job.wrap =
        TextWrapping::truncate_at_width(max_width - EGUI_WRAP_TOLERANCE + MAX_WIDTH_ROUNDING_ERROR);
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}

/// One line with a file name. A name that is wider than `max_width` has `…` in the
/// place of its middle, so that the end of the name stays visible.
#[must_use]
pub fn cut_middle(
    ctx: &Context,
    file_name: &str,
    style: TextStyle,
    role: Role,
    max_width: f32,
) -> Arc<Galley> {
    let format = format(ctx, style, role);
    let layout = |text: String| {
        let mut job = LayoutJob::simple_format(text, format.clone());
        // A file name can contain a line break. It is one line also then.
        job.break_on_newline = false;
        ctx.fonts_mut(|fonts| fonts.layout_job(job))
    };
    let fits = |galley: &Galley| galley.size().x <= max_width + MAX_WIDTH_ROUNDING_ERROR;

    let full = layout(file_name.to_owned());
    if fits(&full) {
        return full;
    }

    let cuts = possible_cuts(&full);
    let full_width = full.size().x;
    let max_width_of_parts = max_width - layout(ELLIPSIS.to_string()).size().x;
    let tail_begin = cuts
        .iter()
        .copied()
        .find(|cut| full_width - cut.x <= max_width_of_parts / 2.0)
        .unwrap_or(Cut {
            byte_index: file_name.len(),
            x: full_width,
        });
    let max_head_width = max_width_of_parts - (full_width - tail_begin.x);
    let mut head_ends = cuts
        .iter()
        .rev()
        .filter(|cut| cut.byte_index <= tail_begin.byte_index && cut.x <= max_head_width)
        .map(|cut| cut.byte_index);
    loop {
        let head_end = head_ends.next().unwrap_or(0);
        let (head, tail) = (&file_name[..head_end], &file_name[tail_begin.byte_index..]);
        let galley = layout(format!("{head}{ELLIPSIS}{tail}"));
        // The width of a glyph depends a little on the glyph next to it. Thus the
        // joined text can be wider than the sum of its parts, and we measure it.
        if head_end == 0 || fits(&galley) {
            return galley;
        }
    }
}

#[derive(Clone, Copy)]
struct Cut {
    byte_index: usize,
    x: f32,
}

fn possible_cuts(line: &Galley) -> Vec<Cut> {
    // egui makes one glyph for each character. A character that is a part of
    // the character before it has no width, so a cut before it is not possible.
    line.rows
        .iter()
        .flat_map(|row| &row.glyphs)
        .zip(line.job.text.char_indices())
        .filter(|(glyph, _)| glyph.advance_width > 0.0)
        .map(|(glyph, (byte_index, _))| Cut {
            byte_index,
            x: glyph.pos.x,
        })
        .collect()
}

/// A link that is one line. A text that is too long for its place ends with `…`.
///
/// The user activates the link with the mouse, or with `Space` or `Enter` while
/// the link has the focus. `Response::clicked` is true in the frame in which the
/// button or the key goes up.
pub fn link(ui: &mut Ui, text: &str, style: TextStyle) -> Response {
    let ctx = ui.ctx().clone();
    let galley = cut_end(&ctx, text, style, Role::Link, ui.available_width());
    let size = galley.size();
    // egui takes the focus from a place whose `Sense` is not focusable.
    let (rect, place) = ui.allocate_exact_size(size, Sense::click());
    let link = Control::new(place.id, place.rect)
        .activated_by_enter()
        .act_on_release(ui);
    if ui.is_rect_visible(rect) {
        let color = style::color(&ctx, Role::Link);
        let underline = underline(&style::appearance(&ctx), &galley, rect);
        ui.painter().galley(rect.min, galley, color);
        ui.painter().rect_filled(underline, 0.0, color);
        if link.has_focus {
            focus_ring::outside(ui.painter(), rect);
        }
    }

    let mut response = link.response;
    response.set_intrinsic_size(size);
    // Only the rules of `Control` decide if `clicked` is true. egui sets
    // `CLICKED` also for a release immediately outside the link, and
    // `FAKE_PRIMARY_CLICKED` also for `Space` or `Enter` with a modifier key. For
    // a mouse press that is longer than `max_click_duration`, egui does not set
    // `CLICKED`.
    if response.clicked_by(PointerButton::Primary) {
        response.flags.remove(Flags::CLICKED);
    }
    response
        .flags
        .set(Flags::FAKE_PRIMARY_CLICKED, link.is_activated);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Link, ui.is_enabled(), text));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn underline(appearance: &Appearance, line: &Galley, line_rect: Rect) -> Rect {
    let first_glyph = line.rows.first().and_then(|row| row.glyphs.first());
    let baseline = first_glyph.map_or(line_rect.height(), |glyph| glyph.pos.y);
    let top = line_rect.top() + baseline + appearance.length(Length::Space2);
    Rect::from_min_size(
        pos2(line_rect.left(), top),
        vec2(line_rect.width(), appearance.length(Length::LineWidth)),
    )
}

pub(crate) fn egui_text_styles(theme: &Theme) -> BTreeMap<egui::TextStyle, FontId> {
    [
        (egui::TextStyle::Small, TextStyle::Caption),
        (egui::TextStyle::Body, TextStyle::Body),
        (egui::TextStyle::Button, TextStyle::Body),
        (egui::TextStyle::Heading, TextStyle::Heading),
        (egui::TextStyle::Monospace, TextStyle::Code),
    ]
    .map(|(egui_style, style)| (egui_style, font_id(theme, style)))
    .into()
}

fn font_id(theme: &Theme, style: TextStyle) -> FontId {
    let metrics = theme.text_metrics(style);
    fonts::font_id(style.typeface(), metrics.weight, f32::from(metrics.size))
}

#[cfg(test)]
mod tests {
    use egui::text::{CCursor, CCursorRange};
    use egui::text_selection::visuals::paint_text_selection;
    use egui::{Event, Id, Key, Modifiers, RawInput};
    use muffin_settings::{Choice, Scale};
    use muffin_theme::{Focus, Typeface};

    use super::*;
    use crate::style::tests::{
        appearance_with, context, frame, key_event, window_input, window_input_with,
    };

    fn with_context<T>(measure: impl FnMut(&Context) -> T) -> T {
        with_scale(Scale::Percent100, measure)
    }

    fn with_scale<T>(scale: Scale, mut measure: impl FnMut(&Context) -> T) -> T {
        let mut appearance = appearance_with("");
        appearance.settings.scale = scale;
        frame(&context(appearance), window_input(), |ui| measure(ui.ctx()))
    }

    fn layout(ctx: &Context, job: LayoutJob) -> Arc<Galley> {
        ctx.fonts_mut(|fonts| fonts.layout_job(job))
    }

    fn drawn_text(galley: &Galley) -> String {
        galley.rows.iter().map(|row| row.text()).collect()
    }

    #[test]
    fn given_each_style_and_scale_when_text_laid_out_then_line_height_of_the_token() {
        for &scale in Scale::ALL {
            for style in TextStyle::ALL {
                let (height, size) = with_scale(scale, |ctx| {
                    let galley = layout(ctx, job(ctx, "Muffin", style, Role::Text));
                    let size = galley.job.sections[0].format.font_id.size;
                    (
                        galley.size().y * ctx.pixels_per_point(),
                        size * ctx.pixels_per_point(),
                    )
                });

                let metrics = Theme::default().text_metrics(style);
                let expected = (f32::from(metrics.line_height) * scale.factor()).round();
                assert!((height - expected).abs() < 0.05, "{style:?}: {height}");
                assert_eq!(size, f32::from(metrics.size) * scale.factor());
            }
        }
    }

    #[test]
    fn given_strong_style_when_text_laid_out_then_wider_than_the_regular_weight() {
        let [regular, strong] = with_context(|ctx| {
            [TextStyle::Body, TextStyle::BodyStrong].map(|style| {
                layout(ctx, job(ctx, "Shopping list", style, Role::Text))
                    .size()
                    .x
            })
        });

        assert!(strong > regular, "{strong} and {regular}");
    }

    #[test]
    fn given_each_scale_when_strong_code_laid_out_then_semibold_typeface_in_the_same_cells() {
        for scale in Scale::ALL.iter().copied() {
            with_scale(scale, |ctx| {
                let regular = format(ctx, TextStyle::Code, Role::Text);
                let strong = strong(ctx, TextStyle::Code, Role::Text);
                let metrics = style::appearance(ctx).theme.text_metrics(TextStyle::Code);
                let size = f32::from(metrics.size);

                let semibold = fonts::font_id(Typeface::Code, Weight::SemiBold, size);
                assert_eq!(strong.font_id, semibold);
                assert_ne!(strong.font_id, regular.font_id);
                assert_eq!(strong.line_height, regular.line_height);
                assert_eq!(strong.color, regular.color);
                let [regular, strong] = [regular, strong]
                    .map(|format| layout(ctx, LayoutJob::simple_format("/bin> ".into(), format)));
                assert_eq!(strong.size(), regular.size(), "at {scale:?}");
            });
        }
    }

    #[test]
    fn given_two_numbers_when_laid_out_then_same_width_and_same_separator_position() {
        for style in TextStyle::ALL {
            let [(narrow, narrow_colon), (wide, wide_colon)] = with_context(|ctx| {
                ["11:11", "00:88"].map(|text| {
                    let galley = layout(ctx, tabular_numbers(ctx, text, style, Role::Text));
                    assert_eq!(drawn_text(&galley), text);
                    (galley.size().x, galley.rows[0].glyphs[2].pos.x)
                })
            });

            assert_eq!(narrow, wide, "{style:?}");
            assert_eq!(narrow_colon, wide_colon, "{style:?}");
        }
    }

    #[test]
    fn given_text_without_digits_when_laid_out_as_tabular_numbers_then_equal_to_the_normal_text() {
        for text in ["", "no digit"] {
            let [normal, tabular] = with_context(|ctx| {
                [
                    job(ctx, text, TextStyle::Body, Role::Text),
                    tabular_numbers(ctx, text, TextStyle::Body, Role::Text),
                ]
                .map(|job| layout(ctx, job).size())
            });

            assert_eq!(normal, tabular);
        }
    }

    #[test]
    fn given_text_when_cut_at_the_end_then_fits_and_ends_with_an_ellipsis() {
        let text = "The market closes at 18:00 on Saturday.";
        with_context(|ctx| {
            let cut = |width| cut_end(ctx, text, TextStyle::Body, Role::Text, width);
            let full_width = cut(f32::INFINITY).size().x;

            assert_eq!(drawn_text(&cut(full_width)), text);
            for width in [full_width - 1.0, 100.0, 50.5, 20.0] {
                let galley = cut(width);
                let drawn = drawn_text(&galley);
                let head = drawn.strip_suffix(ELLIPSIS).unwrap();
                assert!(text.starts_with(head), "{drawn}");
                assert!(galley.size().x <= width + GUI_ROUNDING, "{drawn}");
            }
        });
    }

    #[test]
    fn given_file_name_when_cut_in_the_middle_then_fits_and_keeps_its_two_ends() {
        let name = "Quarterly report for the bakery, second version.pdf";
        with_context(|ctx| {
            let cut = |width| cut_middle(ctx, name, TextStyle::Body, Role::Text, width);
            let full_width = cut(f32::INFINITY).size().x;

            assert_eq!(drawn_text(&cut(full_width)), name);
            for width in [full_width - 1.0, 200.0, 120.0, 90.5] {
                let galley = cut(width);
                let drawn = drawn_text(&galley);
                let (head, tail) = drawn.split_once(ELLIPSIS).unwrap();
                assert!(!head.is_empty() && name.starts_with(head), "{drawn}");
                assert!(tail.ends_with(".pdf") && name.ends_with(tail), "{drawn}");
                assert!(galley.size().x <= width + GUI_ROUNDING, "{drawn}");
                let unused_width = width - galley.size().x;
                assert!(unused_width < 20.0, "{drawn}: {unused_width}");
            }
            assert_eq!(drawn_text(&cut(5.0)), ELLIPSIS.to_string());
        });
    }

    #[test]
    fn given_file_name_with_combining_mark_or_line_break_when_cut_then_one_line_of_full_characters()
    {
        with_context(|ctx| {
            for name in [
                "e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}",
                "one\ntwo\nthree\nfour",
            ] {
                for width in 20..60 {
                    let width = width as f32;
                    let galley = cut_middle(ctx, name, TextStyle::Body, Role::Text, width);
                    let drawn = drawn_text(&galley);
                    let (_, tail) = drawn.split_once(ELLIPSIS).unwrap_or(("", &drawn));

                    assert_eq!(galley.rows.len(), 1);
                    assert!(!tail.starts_with('\u{301}'), "{drawn}");
                }
            }
        });
    }

    #[test]
    fn given_selected_text_when_drawn_then_selection_background_and_text_color() {
        let appearance = appearance_with("");
        let color = |role| appearance.color(role, Focus::Focused);
        let expected = [color(Role::Selection), color(Role::Text)];

        let colors = frame(&context(appearance.clone()), window_input(), |ui| {
            let job = job(ui.ctx(), "Muffin", TextStyle::Body, Role::TextMuted);
            let mut galley = layout(ui.ctx(), job);
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(6));
            paint_text_selection(&mut galley, ui.visuals(), &all, None);
            let mesh = &galley.rows[0].visuals.mesh;
            let (background, last_glyph) = (0, mesh.indices.len() - 1);
            [background, last_glyph].map(|index| {
                let vertex = mesh.indices[index] as usize;
                mesh.vertices[vertex].color
            })
        });

        assert_eq!(colors, expected);
    }

    #[test]
    fn given_link_when_shown_then_underline_is_inside_the_line_and_below_the_text() {
        let ctx = context(appearance_with(""));
        let (rect, underline) = frame(&ctx, window_input(), |ui| {
            let rect = link(ui, "Read the guide", TextStyle::Body).rect;
            let underline = ui.ctx().graphics(|graphics| {
                let shapes = graphics.get(ui.layer_id()).unwrap();
                shapes.all_entries().find_map(|shape| match &shape.shape {
                    egui::Shape::Rect(shape) => Some(shape.rect),
                    _ => None,
                })
            });
            (rect, underline.unwrap())
        });

        assert_eq!(underline.x_range(), rect.x_range());
        assert_eq!(underline.height(), 1.0);
        assert!(underline.top() > rect.center().y + 5.0, "{underline}");
        assert!(underline.bottom() <= rect.bottom(), "{underline}");
    }

    #[derive(Debug, PartialEq)]
    struct LinkFrame {
        has_ring: bool,
        is_clicked: bool,
        is_button_activated: bool,
    }

    const NO_ACTION: LinkFrame = LinkFrame {
        has_ring: false,
        is_clicked: false,
        is_button_activated: false,
    };

    fn show_link(ctx: &Context, time_seconds: f64, events: Vec<Event>) -> (Rect, LinkFrame) {
        let input = RawInput {
            time: Some(time_seconds),
            ..window_input_with(events)
        };
        frame(ctx, input, |ui| {
            let link = link(ui, "Read the guide", TextStyle::Body);
            let button = Rect::from_min_size(pos2(200.0, 200.0), vec2(80.0, 28.0));
            let button = Control::new(Id::unique("button"), button)
                .primary()
                .act_on_release(ui);
            let ring_width = style::appearance(ui.ctx()).length(Length::LineFocus);
            let has_ring = ui.ctx().graphics(|graphics| {
                let shapes = graphics.get(ui.layer_id()).unwrap();
                shapes.all_entries().any(|shape| match &shape.shape {
                    egui::Shape::Rect(shape) => {
                        shape.stroke.width == ring_width && shape.rect.contains_rect(link.rect)
                    }
                    _ => false,
                })
            });
            let result = LinkFrame {
                has_ring,
                is_clicked: link.clicked(),
                is_button_activated: button.is_activated,
            };
            (link.rect, result)
        })
    }

    #[test]
    fn given_link_when_reached_by_tab_then_ring_and_click_when_the_key_goes_up() {
        for key in [Key::Space, Key::Enter] {
            let event = |key, pressed| key_event(key, pressed, Modifiers::NONE);
            let ctx = context(appearance_with(""));
            let tab_to_button = vec![event(Key::Tab, true)];
            let frames = [
                vec![],
                vec![event(Key::Tab, true)],
                vec![event(key, true)],
                vec![event(key, false)],
                vec![],
                tab_to_button,
            ]
            .map(|events| show_link(&ctx, 0.0, events).1);

            let with_ring = |is_clicked| LinkFrame {
                has_ring: true,
                is_clicked,
                is_button_activated: false,
            };
            assert_eq!(
                frames,
                [
                    NO_ACTION,
                    with_ring(false),
                    with_ring(false),
                    with_ring(true),
                    with_ring(false),
                    NO_ACTION,
                ],
                "{key:?}"
            );
        }
    }

    #[test]
    fn given_link_when_mouse_button_held_then_click_only_after_a_release_on_the_link() {
        let ctx = context(appearance_with(""));
        let mut time_seconds = 0.0;
        let (rect, _) = show_link(&ctx, time_seconds, vec![]);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let edge = rect.right_center();
        // egui counts a press as a click if it is shorter than 0.8 seconds and
        // moves less than 6 points. The link does not use these limits.
        for (press, release, held_seconds, is_clicked) in [
            (rect.center(), rect.center(), 0.2, true),
            (rect.center(), rect.center(), 2.0, true),
            (rect.center(), rect.max + vec2(100.0, 100.0), 2.0, false),
            (edge - vec2(2.0, 0.0), edge + vec2(2.0, 0.0), 0.2, false),
        ] {
            let events = vec![Event::PointerMoved(press), button(press, true)];
            time_seconds += 10.0;
            let (_, pressed) = show_link(&ctx, time_seconds, events);
            let events = vec![Event::PointerMoved(release), button(release, false)];
            let (_, released) = show_link(&ctx, time_seconds + held_seconds, events);

            assert_eq!(pressed, NO_ACTION);
            assert_eq!(
                released,
                LinkFrame {
                    is_clicked,
                    ..NO_ACTION
                },
                "from {press} to {release} in {held_seconds} s"
            );
        }
    }
}
