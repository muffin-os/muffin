//! The rules compare tokens and do not know the type of a value. Thus they miss
//! some errors, and they refuse some correct code. Examples:
//!
//! - A radius from a parameter or from a named field, for example `style.radius`,
//!   gives no finding.
//! - A literal of a color, a `CornerRadius`, or a `Shadow` gives no finding of its
//!   own when its first field is a shorthand, for example
//!   `Shadow { color, blur: 8 }`.
//! - `value.set_opacity(…)` gives a finding for each type of `value`, also for a
//!   type of the program. The same applies to the other methods that change a
//!   color.
//! - An imported name has the same meaning in the full file, also if the import is
//!   in one function.
//! - A hexadecimal number with 6 or 8 digits gives a finding in each meaning. The
//!   only exception is `0x10FFFF`, the largest code point.
//! - The texts `color: #000000` and `fill='#f80'` give no finding, but
//!   `color:#000000` and `fill='#ff8800'` give one.

use std::fmt;

use crate::lexer::Token::{Identifier, Number, Punctuation, StringLiteral};
use crate::source_file::{Cursor, SourceFile, TokenSpan};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    HexColor,
    /// This includes the visible named colors of egui, for example `Color32::RED`.
    ColorFromNumbers,
    /// This includes a `CornerRadius` that the program makes itself, because
    /// `Appearance::corner_radius` gives the radius of the design.
    CornerRadius,
    Shadow,
    ItalicText,
    EguiWidget,
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::HexColor => "hex-color",
            Self::ColorFromNumbers => "color-from-numbers",
            Self::CornerRadius => "corner-radius",
            Self::Shadow => "shadow",
            Self::ItalicText => "italic-text",
            Self::EguiWidget => "egui-widget",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finding {
    pub line_number: usize,
    pub rule: Rule,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.line_number, self.rule)
    }
}

const COLOR_CONSTRUCTORS: &[&str] = &[
    "from_additive_luminance",
    "from_additive_rgb",
    "from_additive_srgb",
    "from_black_alpha",
    "from_gray",
    "from_luminance_alpha",
    "from_rgb",
    "from_rgb_additive",
    "from_rgba_premultiplied",
    "from_rgba_unmultiplied",
    "from_rgba_unmultiplied_const",
    "from_srgb",
    "from_srgba_premultiplied",
    "from_srgba_unmultiplied",
    "from_white_alpha",
    "rgb_from_hsv",
];

const COLOR_CHANGING_METHODS: &[&str] = &[
    "gamma_multiply",
    "gamma_multiply_u8",
    "lerp_to_gamma",
    "linear_multiply",
    "multiply_opacity",
    "multiply_with_opacity",
    "set_opacity",
];

const NEVER_VISIBLE_COLORS: &[&str] = &["TRANSPARENT", "PLACEHOLDER"];

const FORBIDDEN_WIDGETS: &[&str] = &[
    "Button",
    "Checkbox",
    "ComboBox",
    "DragValue",
    "Hyperlink",
    "Link",
    "MenuBar",
    "MenuButton",
    "Modal",
    "Popup",
    "ProgressBar",
    "RadioButton",
    "RangeSlider",
    "ScrollArea",
    "Slider",
    "Spinner",
    "SubMenu",
    "SubMenuButton",
    "TextEdit",
    "Tooltip",
    "Window",
];

const FORBIDDEN_WIDGET_METHODS: &[&str] = &[
    "code_editor",
    "container_context_menu",
    "context_menu",
    "drag_angle",
    "drag_angle_tau",
    "hyperlink",
    "hyperlink_to",
    "menu_button",
    "menu_image_button",
    "menu_image_text_button",
    "on_disabled_hover_text",
    "on_disabled_hover_ui",
    "on_hover_text",
    "on_hover_text_at_pointer",
    "on_hover_ui",
    "on_hover_ui_at_pointer",
    "radio_value",
    "selectable_label",
    "selectable_value",
    "show_tooltip_text",
    "show_tooltip_ui",
    "small_button",
    "spinner",
    "text_edit_multiline",
    "text_edit_singleline",
    "toggle_value",
];

// A type of the program can have a method with one of these names, for example
// `dialog.button("Save")`. Thus only the name of the receiver shows a `Ui`.
const FORBIDDEN_WIDGET_METHODS_OF_UI: &[&str] = &["button", "checkbox", "link", "radio"];

const RADIUS_FIELDS: &[&str] = &[
    "corner_radius",
    "menu_corner_radius",
    "window_corner_radius",
];

const SHADOW_FIELDS: &[&str] = &["offset", "blur", "spread", "color"];

const FULL_HEX_COLOR_DIGIT_COUNTS: [usize; 2] = [6, 8];

const LARGEST_CODE_POINT_DIGITS: &str = "10FFFF";

type IdentifierCheck = fn(Cursor<'_, '_>) -> bool;

const IDENTIFIER_CHECKS: [(Rule, IdentifierCheck); 6] = [
    (Rule::HexColor, is_hex_parser_without_hash),
    (Rule::ColorFromNumbers, is_color_from_numbers),
    (Rule::CornerRadius, sets_custom_radius),
    (Rule::Shadow, is_custom_shadow),
    (Rule::ItalicText, makes_text_italic),
    (Rule::EguiWidget, is_forbidden_widget),
];

/// The findings are in the order of the lines.
pub fn findings(source: &str) -> Vec<Finding> {
    let file = SourceFile::new(source);
    let mut findings = Vec::new();
    let mut cursor = file.begin();
    while let Some(line_number) = cursor.line_number() {
        // An import puts nothing on the screen, so only the use of the imported
        // name can break a rule.
        if let Some(end) = cursor.end_of_use_declaration() {
            cursor = end;
            continue;
        }
        if let Some(rule) = broken_rule(cursor) {
            findings.push(Finding { line_number, rule });
        }
        cursor = cursor.ahead(1);
    }
    findings
}

fn broken_rule(cursor: Cursor<'_, '_>) -> Option<Rule> {
    match cursor.token()? {
        StringLiteral(text) => {
            let is_color = has_hex_color(text)
                || text.starts_with('#') && is_argument_of_hex_color_parser(cursor);
            is_color.then_some(Rule::HexColor)
        }
        Number(number) => is_hex_color_number(number).then_some(Rule::HexColor),
        Punctuation(_) => None,
        Identifier(_) => IDENTIFIER_CHECKS
            .into_iter()
            .find_map(|(rule, is_broken_by)| is_broken_by(cursor).then_some(rule)),
    }
}

fn is_argument_of_hex_color_parser(argument: Cursor<'_, '_>) -> bool {
    argument.is_first_argument_of_function("from_hex")
        || argument.is_first_argument_of_macro("hex_color")
}

fn is_hex_parser_without_hash(name: Cursor<'_, '_>) -> bool {
    name.identifier() == Some("from_str_without_hash")
}

fn is_color_from_numbers(name: Cursor<'_, '_>) -> bool {
    let Some(identifier) = name.identifier() else {
        return false;
    };
    if name.is_field_or_method() {
        return name.is_method_call() && COLOR_CHANGING_METHODS.contains(&identifier);
    }
    if COLOR_CONSTRUCTORS.contains(&identifier) {
        return !name.is_function_definition();
    }
    let is_muffin_theme_color = identifier == "Rgb";
    if is_muffin_theme_color {
        return is_literal_with_number(name, "red");
    }
    match name.egui_name() {
        Some("Color32" | "Rgba") => name.associated_item().is_some_and(|item| {
            let is_constant = item.starts_with(|c: char| c.is_ascii_uppercase());
            is_constant && !NEVER_VISIBLE_COLORS.contains(&item)
        }),
        Some("Hsva" | "HsvaGamma") => {
            name.associated_item() == Some("new") || is_literal_with_number(name, "h")
        }
        _ => false,
    }
}

fn is_literal_with_number(type_name: Cursor<'_, '_>, first_field_name: &str) -> bool {
    type_name
        .first_field_unless_shorthand()
        .is_some_and(|field| {
            field.identifier() == Some(first_field_name)
                && field
                    .assigned_value()
                    .is_some_and(|value| value.begin().is_number())
        })
}

fn sets_custom_radius(name: Cursor<'_, '_>) -> bool {
    if makes_corner_radius(name) {
        return true;
    }
    let Some(identifier) = name.identifier() else {
        return false;
    };
    if RADIUS_FIELDS.contains(&identifier)
        && let Some(value) = name.assigned_value()
    {
        return is_custom_radius(value);
    }
    let Some(arguments) = name.call_arguments() else {
        return false;
    };
    let is_method_call = name.is_method_call();
    let is_call_through_path = name.is_call_through_path();
    let is_function_of_rect_shape =
        name.path_parent().and_then(Cursor::egui_name) == Some("RectShape");
    let radius = match (identifier, arguments.as_slice()) {
        ("corner_radius", [radius]) if is_method_call => radius,
        ("rect_filled", [_, radius, _]) if is_method_call || is_call_through_path => radius,
        ("rect_stroke", [_, radius, _, _]) if is_method_call || is_call_through_path => radius,
        ("rect", [_, radius, _, _, _]) if is_method_call => radius,
        ("new", [_, radius, _, _, _]) if is_function_of_rect_shape => radius,
        ("filled", [_, radius, _]) if is_function_of_rect_shape => radius,
        ("stroke", [_, radius, _, _]) if is_function_of_rect_shape => radius,
        _ => return false,
    };
    is_custom_radius(*radius)
}

fn makes_corner_radius(name: Cursor<'_, '_>) -> bool {
    let is_made_from_fields = matches!(
        name.first_field_unless_shorthand()
            .and_then(Cursor::identifier),
        Some("nw" | "ne" | "sw" | "se")
    );
    matches!(name.egui_name(), Some("CornerRadius" | "CornerRadiusF32"))
        && (name.is_path_parent() || is_made_from_fields)
}

fn is_custom_radius(value: TokenSpan<'_, '_>) -> bool {
    let value = value
        .single_token()
        .and_then(Cursor::declared_value)
        .unwrap_or(value);
    let is_from_appearance = value
        .cursors()
        .any(|cursor| cursor.identifier() == Some("corner_radius"));
    // The type name of the `CornerRadius` gives a finding of its own.
    let has_own_finding = value.cursors().any(makes_corner_radius);
    if is_from_appearance || has_own_finding {
        return false;
    }
    value.cursors().any(|cursor| match cursor.token() {
        Some(Number(_)) => true,
        Some(Identifier("Length")) => cursor
            .associated_item()
            .is_some_and(|length| length != "Radius"),
        _ => false,
    })
}

fn is_custom_shadow(name: Cursor<'_, '_>) -> bool {
    if name.egui_name() == Some("Shadow") {
        let is_made_by_function = name
            .associated_item()
            .is_some_and(|item| !matches!(item, "NONE" | "default"));
        let is_made_from_fields = name
            .first_field_unless_shorthand()
            .and_then(Cursor::identifier)
            .is_some_and(|field_name| SHADOW_FIELDS.contains(&field_name));
        return is_made_by_function || is_made_from_fields;
    }
    match name.identifier() {
        // egui draws a shadow as a rectangle with a soft edge, so a program can
        // make a shadow without the type `Shadow`.
        Some("with_blur_width") => name.is_method_call(),
        Some("blur_width") => name
            .assigned_value()
            .is_some_and(|value| !is_declared_type(value, "f32")),
        Some("shadow" | "window_shadow" | "popup_shadow") => name
            .assigned_field()
            .is_some_and(|field_name| SHADOW_FIELDS.contains(&field_name)),
        _ => false,
    }
}

fn makes_text_italic(name: Cursor<'_, '_>) -> bool {
    if name.identifier() != Some("italics") {
        return false;
    }
    name.is_method_call()
        || name.assigned_value().is_some_and(|value| {
            !is_declared_type(value, "bool") && value.begin().identifier() != Some("false")
        })
}

fn is_declared_type(value: TokenSpan<'_, '_>, type_name: &str) -> bool {
    value.begin().identifier() == Some(type_name)
}

fn is_forbidden_widget(name: Cursor<'_, '_>) -> bool {
    let Some(identifier) = name.identifier() else {
        return false;
    };
    if name.is_method_call() {
        let is_called_on_ui = name
            .receiver_name()
            .is_some_and(|receiver| receiver == "ui" || receiver.ends_with("_ui"));
        return FORBIDDEN_WIDGET_METHODS.contains(&identifier)
            || is_called_on_ui && FORBIDDEN_WIDGET_METHODS_OF_UI.contains(&identifier);
    }
    name.is_path_parent()
        && name
            .egui_name()
            .is_some_and(|egui_name| FORBIDDEN_WIDGETS.contains(&egui_name))
}

fn has_hex_color(text: &str) -> bool {
    text.match_indices('#').any(|(index, _)| {
        let before = &text[..index];
        let after = &text[index + 1..];
        let word_len_bytes = after
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(after.len());
        let word = &after[..word_len_bytes];
        let is_full_text = before.is_empty() && word.len() == after.len();
        // The digits in `Order #123456` are a number. A letter shows that the
        // digits are a color.
        let has_letter = word.contains(|c: char| c.is_ascii_alphabetic());
        // An SVG image has `fill='#000000'` and `style='fill:#000000'`.
        let is_markup_value = before.ends_with(['\'', '"', '=', ':']);
        word.chars().all(|c| c.is_ascii_hexdigit())
            && match word.len() {
                3 => is_full_text,
                4 => is_full_text && has_letter,
                digit_count if FULL_HEX_COLOR_DIGIT_COUNTS.contains(&digit_count) => {
                    is_full_text || has_letter || is_markup_value
                }
                _ => false,
            }
    })
}

fn is_hex_color_number(number: &str) -> bool {
    let Some(digits) = number.strip_prefix("0x") else {
        return false;
    };
    let digits: String = digits
        .chars()
        .filter(|c| *c != '_')
        .take_while(char::is_ascii_hexdigit)
        .collect();
    FULL_HEX_COLOR_DIGIT_COUNTS.contains(&digits.len())
        && !digits.eq_ignore_ascii_case(LARGEST_CODE_POINT_DIGITS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EGUI_IMPORTS: &str = "use egui::{epaint::RectShape, *};";

    fn rules_broken_by(function_body: &str) -> Vec<Rule> {
        findings(&format!("{EGUI_IMPORTS} fn show() {{ {function_body} }}"))
            .into_iter()
            .map(|finding| finding.rule)
            .collect()
    }

    #[test]
    fn given_code_that_breaks_a_rule_once_when_examined_then_one_finding() {
        for (rule, codes) in [
            (
                Rule::HexColor,
                [
                    r##"let c = hex_color!("#ff8800");"##,
                    r##"let c = Color32::from_hex("#ff880080");"##,
                    r##"let c = "#f80";"##,
                    r##"let c = "#f808";"##,
                    r##"let c = "#000";"##,
                    r##"let c = "#000000";"##,
                    r##"let c = "#00000080";"##,
                    r##"let c = hex_color!("#0008");"##,
                    r##"let c = Color32::from_hex("#0008");"##,
                    r##"let svg = "<path fill='#000000'/>";"##,
                    r##"let svg = "<path style='fill:#000000'/>";"##,
                    r##"let svg = "<path fill='#ff8800'/>";"##,
                    r##"let svg = r#"fill='#FF8800' x="1""#;"##,
                    "let c = 0xFF_88_00;",
                    "let c = 0xffff_8800_u32;",
                    "let c = HexColor::from_str_without_hash(name);",
                ]
                .as_slice(),
            ),
            (
                Rule::ColorFromNumbers,
                &[
                    "let c = Color32::from_rgb(255, 136, 0);",
                    "let c = egui::Color32::from_gray(80);",
                    "let c = Rgba::from_black_alpha(0.5);",
                    "let c = values.map(Color32::from_gray);",
                    "let c = Hsva::new(0.1, 1.0, 1.0, 1.0);",
                    "let c = Hsva { h: 0.1, s: 1.0, v: 1.0, a: 1.0 };",
                    "let c = Rgb { red: 255, green: 136, blue: 0 };",
                    "let c = Color32::RED;",
                    "let colors = first..Color32::RED;",
                    "let c = color.gamma_multiply(0.5);",
                    "ui.set_opacity(0.5);",
                ],
            ),
            (
                Rule::CornerRadius,
                &[
                    "ui.painter().rect_filled(rect, 4.0, fill);",
                    "ui.painter().rect_filled(rect, 0, fill);",
                    "painter.rect_stroke(rect, 4, (line, color), kind);",
                    "painter.rect(rect, 4.0, fill, stroke, kind);",
                    "painter.rect(rect, 4.0, fill, stroke, kind,);",
                    "painter.add(Shape::rect_filled(rect, 4.0, fill));",
                    "painter.add(RectShape::new(rect, 4.0, fill, stroke, kind));",
                    "painter.add(RectShape::filled(rect, 4.0, fill));",
                    "painter.add(RectShape::stroke(rect, 4.0, stroke, kind));",
                    "painter.rect_filled(rect, CornerRadius::same(4), fill);",
                    "painter.rect_filled(rect, CornerRadius::ZERO, fill);",
                    "painter.rect_filled(rect, CornerRadiusF32::same(3.0), fill);",
                    "painter.rect_filled(rect, epaint::CornerRadiusF32::same(3.0), fill);",
                    "let r = CornerRadiusF32::same(3.0);",
                    "let r = CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 };",
                    "let radius = 4.0; painter.rect_filled(rect, radius, fill);",
                    r#"let radius = 4.0; log("fn"); painter.rect_filled(rect, radius, fill);"#,
                    "let mut radius = 4.0; grow(&mut radius); painter.rect_filled(rect, radius, fill);",
                    "painter.rect_filled(rect, RADIUS, fill); } const RADIUS: f32 = 4.0; fn f() {",
                    "painter.rect_filled(rect, RADIUS, fill); } static mut RADIUS: f32 = 4.0; fn f() {",
                    "painter.rect_filled(rect, a.length(Length::Space4), fill);",
                    "let frame = Frame::new().corner_radius(4);",
                    "visuals.window_corner_radius = 4.into();",
                    "let frame = Frame { corner_radius: 4.into(), ..frame };",
                    "let frame = Frame { fill, corner_radius: 4.into() };",
                ],
            ),
            (
                Rule::Shadow,
                &[
                    "let s = Shadow { offset: [0, 4], blur: 8, spread: 0, color };",
                    "let s = egui::Shadow { blur: 8, ..Shadow::NONE };",
                    "frame.shadow.blur = 8;",
                    "visuals.popup_shadow.offset = [0, 4];",
                    "painter.add(shape.with_blur_width(8.0));",
                ],
            ),
            (
                Rule::ItalicText,
                &[
                    r#"ui.label(RichText::new("Draft").italics());"#,
                    "let format = TextFormat { italics: true, ..format };",
                    "let format = TextFormat { color, italics: true };",
                    "format.italics = is_draft;",
                ],
            ),
            (
                Rule::EguiWidget,
                &[
                    r#"ui.add(Button::new("Save"));"#,
                    r#"ui.add(egui::Slider::new(&mut value, 0..=9));"#,
                    "ui.add(TextEdit::singleline(&mut name));",
                    r#"ui.button("Save");"#,
                    r#"left_ui.checkbox(&mut is_on, "Sidebar");"#,
                    "ui.text_edit_singleline(&mut name);",
                    r#"response.on_hover_text("Search");"#,
                    r#"response.context_menu(|ui| ui.label("Rename"));"#,
                    "ScrollArea::vertical().show(ui, show);",
                    r#"Window::new("Export").show(ctx, show);"#,
                    r#"ComboBox::from_label("Theme").show_ui(ui, show);"#,
                    "ui.selectable_value::<T>(&mut tab, tab, name);",
                ],
            ),
        ] {
            for code in codes {
                assert_eq!(rules_broken_by(code), [rule], "{code}");
            }
        }
    }

    #[test]
    fn given_code_that_the_rules_permit_when_examined_then_no_finding() {
        for (rule, codes) in [
            (
                Rule::HexColor,
                [
                    r#"let label = "Delete note #123"; let count = "3 # 4";"#,
                    r##"let title = "#1 of the list"; let link = "page#settings";"##,
                    r##"let title = "#1234"; let is_same = from_hex == "#1234";"##,
                    r##"let title = "Order #123456"; let next = "#12345678 is late";"##,
                    r##"let svg = "<path fill='#f80'/>";"##,
                    "let last = 0x10FFFF; let last = 0x10_ffff_u32;",
                    "let mask = 0xFF; let address = 0x1000_0000_0000;",
                ]
                .as_slice(),
            ),
            (
                Rule::ColorFromNumbers,
                &[
                    "// Color32::from_rgb(1, 2, 3)\n",
                    "let c = style::color(ctx, Role::Accent);",
                    "let c = Color32::TRANSPARENT;",
                    "let Rgb { red, green, blue } = color;",
                ],
            ),
            (
                Rule::CornerRadius,
                &[
                    "painter.rect_filled(rect, appearance.corner_radius(), fill);",
                    "let radius = appearance.corner_radius(); painter.rect_filled(rect, radius, fill);",
                    "painter.rect_filled(rect, a.length(Length::Radius), fill);",
                    "let frame = Frame::new().corner_radius(appearance.corner_radius());",
                    "let place = rect(0.0, 0.0, 4.0, 4.0); let edge = response.rect.left();",
                    "let r = appearance.corner_radius().nw;",
                    "painter.rect_filled(rect, appearance.corner_radius().at_most(8), fill);",
                    "add_box(ui, 4.0); rect(ui, 4.0, fill, stroke, kind);",
                ],
            ),
            (
                Rule::Shadow,
                &[
                    "let frame = frame.shadow(Shadow::NONE);",
                    "let s = Shadow { color, blur: 8 };",
                ],
            ),
            (
                Rule::ItalicText,
                &["let format = TextFormat { italics: false, ..format };"],
            ),
            (
                Rule::EguiWidget,
                &[
                    r#"ui.label("Name"); ui.separator();"#,
                    r#"dialog.button("Save"); let ButtonKind { width } = kind;"#,
                    r#"muffin_ui::controls::button::Button::new("Save").show(ui);"#,
                ],
            ),
        ] {
            for code in codes {
                assert_eq!(rules_broken_by(code), [], "{rule}: {code}");
            }
        }
    }

    #[test]
    fn given_function_with_radius_as_parameter_when_examined_then_other_functions_do_not_count() {
        let source = "fn a() { let radius = 4.0; } \
                      fn b(radius: CornerRadius) { painter.rect_filled(rect, radius, fill); }";

        assert_eq!(findings(source), []);
    }

    #[test]
    fn given_control_of_the_toolkit_when_examined_then_no_finding_for_its_name() {
        let source = "use egui::Ui; use muffin_ui::controls::button::Button; \
                      fn show(ui: &mut Ui) -> impl Fn() + use<'_> { Button::new(\"Save\").show(ui); \
                      ui.painter().rect_filled(rect, 4.0, fill); }";

        assert_eq!(
            findings(source),
            [Finding {
                line_number: 1,
                rule: Rule::CornerRadius,
            }]
        );
    }

    #[test]
    fn given_findings_on_some_lines_when_examined_then_line_of_each_one() {
        let source =
            "use egui::Color32;\n\nfn f() {\n    Color32::RED;\n    /* \n */ \"#ff8800\";\n}";

        let lines: Vec<_> = findings(source)
            .into_iter()
            .map(|finding| (finding.line_number, finding.rule))
            .collect();

        assert_eq!(lines, [(4, Rule::ColorFromNumbers), (6, Rule::HexColor)]);
    }
}
