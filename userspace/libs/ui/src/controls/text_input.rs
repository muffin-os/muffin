//! The text input of `docs/design/components/text-input.md`, with the caret of
//! `docs/design/components/cursor.md`.

use std::sync::Arc;

use egui::epaint::text::PASSWORD_REPLACEMENT_CHAR;
use egui::text::{CCursor, CCursorRange, CharIndex, LayoutJob, TextFormat};
use egui::text_edit::{TextBuffer, TextEdit, TextEditOutput};
use egui::{
    Align2, Color32, Context, Frame, Galley, Id, Key, Margin, Painter, Pos2, Rect, Response,
    StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use muffin_theme::{Focus, Length, Role, TextStyle};

use super::pass_state;
use crate::audit::{self, Availability, ControlName, ControlRecord, Record};
use crate::icons::{self, Icon};
use crate::keys::{self, OwnKeys};
use crate::states::{self, Control, Element, Interaction, State};
use crate::tooltip::Tooltip;
use crate::writing::TextKind;
use crate::{dashed, focus_ring, style, text};

const GAP_ABOVE_AND_BELOW_BOX: Length = Length::Space4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Size {
    #[default]
    Row,
    RowLarge,
    Launcher,
}

impl Size {
    const fn height(self) -> Length {
        match self {
            Self::Row => Length::SizeRow,
            Self::RowLarge => Length::SizeRowLarge,
            Self::Launcher => Length::SizeRowInput,
        }
    }

    const fn text_style(self) -> TextStyle {
        match self {
            Self::Row | Self::RowLarge => TextStyle::Body,
            Self::Launcher => TextStyle::InputLarge,
        }
    }

    const fn caret_height(self) -> f32 {
        // The theme has no token for the height of the caret. The value for the
        // launcher comes from `docs/design/mocks/launcher.svg`.
        match self {
            Self::Row | Self::RowLarge => 18.0,
            Self::Launcher => 24.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum LabelPlace {
    #[default]
    Above,
    Left {
        column_width: f32,
    },
    /// The audit still gets the label.
    Hidden,
}

impl LabelPlace {
    fn control_name(self, label: &str) -> ControlName {
        match self {
            Self::Above | Self::Left { .. } => ControlName::VisibleLabel(label.to_owned()),
            Self::Hidden => ControlName::HiddenLabel(label.to_owned()),
        }
    }

    fn space_at_left(self, appearance: &style::Appearance) -> f32 {
        match self {
            Self::Left { column_width } => column_width + appearance.length(Length::Space8),
            Self::Above | Self::Hidden => 0.0,
        }
    }

    fn lay_out(self, ctx: &Context, label: &str, box_width: f32) -> Option<LabelLayout> {
        let cut_to =
            |max_width| text::cut_end(ctx, label, TextStyle::Caption, Role::TextMuted, max_width);
        match self {
            Self::Above => Some(LabelLayout::Above(cut_to(box_width))),
            Self::Left { column_width } => Some(LabelLayout::Left {
                galley: cut_to(column_width),
                distance_to_box: self.space_at_left(&style::appearance(ctx)),
            }),
            Self::Hidden => None,
        }
    }
}

enum LabelLayout {
    Above(Arc<Galley>),
    Left {
        galley: Arc<Galley>,
        distance_to_box: f32,
    },
}

impl LabelLayout {
    fn space_above_box(&self, appearance: &style::Appearance) -> f32 {
        match self {
            Self::Above(galley) => galley.size().y + appearance.length(GAP_ABOVE_AND_BELOW_BOX),
            Self::Left { .. } => 0.0,
        }
    }

    fn paint(self, painter: &Painter, box_rect: Rect) -> Rect {
        match self {
            Self::Above(galley) => {
                let gap = style::appearance(painter.ctx()).length(GAP_ABOVE_AND_BELOW_BOX);
                let center_y = box_rect.top() - gap - galley.size().y / 2.0;
                paint_text(painter, pos2(box_rect.left(), center_y), galley)
            }
            Self::Left {
                galley,
                distance_to_box,
            } => {
                let left_center = box_rect.left_center() - vec2(distance_to_box, 0.0);
                paint_text(painter, left_center, galley)
            }
        }
    }
}

#[derive(Debug)]
#[must_use = "`show` adds the text input to the window"]
pub struct TextInput<'a> {
    label: &'a str,
    text: &'a mut String,
    id: Option<Id>,
    label_place: LabelPlace,
    size: Size,
    width: Option<f32>,
    placeholder: &'a str,
    icon: Option<Icon>,
    message: Option<&'a str>,
    validation: Validation<'a>,
    disabled_reason: Option<&'a str>,
    esc_action: EscAction<'a>,
    own_keys: OwnKeys,
    is_password: bool,
    has_frame: bool,
}

impl<'a> TextInput<'a> {
    /// If two inputs in one `Ui` have the same label, give them different ids
    /// with [`Self::id`].
    ///
    /// The program can correct `text` in the frame in which the user changed it,
    /// for example remove a letter that is not a digit. After each other change
    /// by the program, the input starts again with the new text: it hides the
    /// error, and `Esc` and `Ctrl`+`Z` do not give back an earlier text.
    pub fn new(label: &'a str, text: &'a mut String) -> Self {
        Self {
            label,
            text,
            id: None,
            label_place: LabelPlace::default(),
            size: Size::default(),
            width: None,
            placeholder: "",
            icon: None,
            message: None,
            validation: Validation::Unchecked,
            disabled_reason: None,
            esc_action: EscAction::RestoreTextBeforeEdit,
            own_keys: OwnKeys::default(),
            is_password: false,
            has_frame: true,
        }
    }

    pub const fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    pub const fn label_place(mut self, place: LabelPlace) -> Self {
        self.label_place = place;
        self
    }

    pub const fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The width does not include a label at the left. Without this call, the
    /// input fills the available width.
    pub const fn width(mut self, points: f32) -> Self {
        self.width = Some(points);
        self
    }

    pub const fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = placeholder;
        self
    }

    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub const fn search(self) -> Self {
        self.icon(Icon::Search)
    }

    pub const fn password(mut self) -> Self {
        self.is_password = true;
        self
    }

    /// The message is below the box. While the input shows an error or the
    /// reason why it is disabled, that text is there instead.
    pub const fn message(mut self, message: &'a str) -> Self {
        self.message = Some(message);
        self
    }

    /// `Some` tells the user how to correct a text that is not valid. The input
    /// shows the error only after the focus left it one time.
    ///
    /// Call this function also while the text is valid, with `None`. The input
    /// then always has space for one line below the box, so an error of one line
    /// does not move the controls below the input.
    pub const fn error(mut self, message: Option<&'a str>) -> Self {
        self.validation = Validation::Checked { error: message };
        self
    }

    /// `Some` disables the input and shows the reason, which is a full sentence,
    /// below the box.
    pub const fn disabled_reason(mut self, reason: Option<&'a str>) -> Self {
        self.disabled_reason = reason;
        self
    }

    /// By default, `Esc` restores the text from the moment when the input got the
    /// focus. If the program saves the text while the input keeps the focus, for
    /// example after `Enter`, give the last saved text here.
    pub const fn text_restored_by_esc(mut self, text: &'a str) -> Self {
        self.esc_action = EscAction::Restore(text);
        self
    }

    /// `Esc` does not change the text, and the program gets the key. Use this for
    /// a surface that closes after `Esc` and that is not an overlay of
    /// `OverlayHost`, for example the launcher.
    pub const fn keep_text_after_esc(mut self) -> Self {
        self.esc_action = EscAction::LeaveKeyToProgram;
        self
    }

    /// While the input has the focus, the program gets these keys, and they do
    /// not change the text.
    pub const fn own_keys(mut self, own_keys: OwnKeys) -> Self {
        self.own_keys = own_keys;
        self
    }

    /// The input has no fill and no focus ring. It has an outline only while it
    /// is disabled or shows an error.
    pub const fn without_frame(mut self) -> Self {
        self.has_frame = false;
        self
    }

    pub fn show(mut self, ui: &mut Ui) -> TextInputOutput {
        let ctx = ui.ctx().clone();
        let id = self
            .id
            .unwrap_or_else(|| ui.make_persistent_id(("text input", self.label)));
        let is_enabled = self.disabled_reason.is_none() && ui.is_enabled();

        let mut state = TextInputState::begin_pass(ui, id, self.text, is_enabled);
        let shown_error = self
            .validation
            .error()
            .filter(|_| is_enabled && state.has_finished_first_edit);
        let message = self.message_below(shown_error);
        let AllocatedInput {
            box_rect,
            label_layout,
            message_galley,
        } = self.allocate(ui, message);
        let label_rect = label_layout.map(|label| label.paint(ui.painter(), box_rect));
        let message_rect =
            message_galley.map(|galley| paint_message(ui.painter(), box_rect, galley));
        let inside = self.lay_out_inside_box(&ctx, box_rect, shown_error.is_some());

        let is_restored = is_enabled && self.restore_text_after_esc(ui, id, &state);
        let eye = inside.eye.map(|place| {
            let control = Control::new(id.with("eye"), place.target)
                .enabled(is_enabled)
                .act_on_press(ui);
            state.is_password_visible ^= control.is_activated;
            EyeButton {
                control,
                square: place.square,
            }
        });

        if self.has_frame && is_enabled {
            let fill = style::color(&ctx, Role::SurfaceSunken);
            let radius = style::appearance(&ctx).corner_radius();
            ui.painter().rect_filled(box_rect, radius, fill);
        }

        let text_role = if is_enabled {
            Role::Text
        } else {
            Role::TextDisabled
        };
        let row_layout = RowLayout {
            format: text::format(&ctx, self.size.text_style(), text_role),
            has_dots: self.is_password && !state.is_password_visible,
        };
        let output = self.edit_text(ui, id, &inside, &row_layout, is_enabled);
        let mut response = output.response.response;
        if is_restored {
            response.mark_changed();
        }
        if is_enabled {
            keys::add_stop(ui, &response, self.own_keys);
        }

        let mut row = TextRow {
            galley: row_layout.lay_out(ui, self.text),
            left_top: output.galley_pos,
            visible_area: output.text_clip_rect,
        };
        let selection = (is_enabled && keys::has_focus(&ctx, id))
            .then(|| output.state.cursor.range(&row.galley))
            .flatten();
        let caret = selection.map(|range| range.primary);
        let caret_index = caret.map(|caret| caret.index);
        state.end_pass(&ctx, self.text, caret_index, response.changed());
        if let Some(caret) = caret {
            // `TextEdit` scrolls a long text before it moves the caret to the
            // pointer. We show the new caret in this frame, and `TextEdit` scrolls
            // to it in the next frame.
            row.scroll_to(caret);
        }
        if let Some(selection) = selection {
            row.paint_selection(ui, selection);
        }
        row.paint(ui);

        self.paint_placeholder_and_icons(ui.painter(), &inside, is_enabled);
        if let Some(eye) = &eye {
            eye.show(ui, state.is_password_visible);
        }
        if !is_enabled {
            dashed::outline(ui.painter(), box_rect);
        } else if let Some(role) = self.outline_role(&response, shown_error.is_some()) {
            paint_outline(ui.painter(), box_rect, role);
        }
        if caret.is_some() && self.has_frame {
            focus_ring::outside(ui.painter(), box_rect);
        }
        let caret_rect = caret.map(|caret| {
            let left_center = pos2(row.caret_x(caret), box_rect.center().y);
            caret_rect(ui, left_center, self.size)
        });
        if let Some(caret_rect) = caret_rect
            && state.animate_caret_visibility(&ctx)
        {
            let painter = ui.painter();
            painter
                .with_clip_rect(box_rect.intersect(painter.clip_rect()))
                .rect_filled(caret_rect, 0.0, ui.visuals().text_cursor.stroke.color);
        }

        self.record(&ctx, message.map(|message| message.text), is_enabled);
        pass_state::keep(&ctx, id, state);
        TextInputOutput {
            response,
            rect: box_rect,
            caret: caret_rect,
            label: label_rect,
            message: message_rect,
            icon: inside.icon.map(|icon| icon.square),
            danger_icon: inside.danger_icon,
            eye: eye.map(|eye| eye.square),
        }
    }

    fn message_below(&self, shown_error: Option<&'a str>) -> Option<Message<'a>> {
        let error = shown_error.map(|text| Message {
            text,
            role: Role::DangerText,
        });
        error.or_else(|| {
            let text = self.disabled_reason.or(self.message)?;
            Some(Message {
                text,
                role: Role::TextMuted,
            })
        })
    }

    fn allocate(&self, ui: &mut Ui, message: Option<Message>) -> AllocatedInput {
        let appearance = style::appearance(ui.ctx());
        let space_at_left = self.label_place.space_at_left(&appearance);
        let width = self
            .width
            .unwrap_or_else(|| ui.available_width() - space_at_left)
            .max(0.0);
        let label_layout = self.label_place.lay_out(ui.ctx(), self.label, width);
        let message_galley = message.map(|message| message.lay_out(ui.painter(), width));

        let space_above = label_layout
            .as_ref()
            .map_or(0.0, |label| label.space_above_box(&appearance));
        let message_height = message_galley.as_ref().map(|galley| galley.size().y);
        let space_below = message_height
            .into_iter()
            .chain(self.validation.min_message_height(&appearance))
            .reduce(f32::max)
            .map_or(0.0, |height| {
                appearance.length(GAP_ABOVE_AND_BELOW_BOX) + height
            });
        let height = appearance.length(self.size.height());
        let size = vec2(space_at_left + width, space_above + height + space_below);
        let (_, all) = ui.allocate_space(size);
        let min = all.min + vec2(space_at_left, space_above);
        AllocatedInput {
            box_rect: appearance
                .scale()
                .round_rect(Rect::from_min_size(min, vec2(width, height))),
            label_layout,
            message_galley,
        }
    }

    fn lay_out_inside_box(&self, ctx: &Context, box_rect: Rect, shows_error: bool) -> InsideBox {
        let appearance = style::appearance(ctx);
        let padding = appearance.length(Length::Space8);
        let side = appearance.length(Length::SizeIcon);
        let square_at = |left: f32| {
            let min = pos2(left, box_rect.center().y - side / 2.0);
            appearance
                .scale()
                .round_rect(Rect::from_min_size(min, Vec2::splat(side)))
        };

        let mut left = box_rect.left() + padding;
        let icon = self.icon.map(|drawing| {
            let square = square_at(left);
            left += side + padding;
            IconPlace { drawing, square }
        });
        let mut right = box_rect.right() - padding;
        let mut take_square_at_right = || {
            let square = square_at(right - side);
            right -= side + padding;
            square
        };
        let eye = self.is_password.then(|| {
            let square = take_square_at_right();
            EyePlace {
                square,
                target: box_rect.with_min_x(square.left() - padding),
            }
        });
        let danger_icon = shows_error.then(&mut take_square_at_right);
        InsideBox {
            text_target: eye.map_or(box_rect, |eye| box_rect.with_max_x(eye.target.left())),
            text_area: Rect::from_x_y_ranges(left..=right.max(left), box_rect.y_range()),
            icon,
            danger_icon,
            eye,
        }
    }

    fn restore_text_after_esc(&mut self, ui: &Ui, id: Id, state: &TextInputState) -> bool {
        let restored = match self.esc_action {
            EscAction::RestoreTextBeforeEdit => state.text_before_edit(),
            EscAction::Restore(text) => Some(text),
            EscAction::LeaveKeyToProgram => None,
        };
        let Some(restored) = restored.filter(|restored| *self.text != **restored) else {
            return false;
        };
        if !keys::has_focus(ui.ctx(), id) || !take_unmodified_esc(ui) {
            return false;
        }
        restored.clone_into(self.text);
        move_caret_to_end(ui.ctx(), id);
        true
    }

    fn edit_text(
        &mut self,
        ui: &mut Ui,
        id: Id,
        inside: &InsideBox,
        row_layout: &RowLayout,
        is_enabled: bool,
    ) -> TextEditOutput {
        let mut layouter = |ui: &Ui, buffer: &dyn TextBuffer, _wrap_width: f32| {
            let mut galley = row_layout.lay_out(ui, buffer.as_str());
            extend_row_to_pointer(ui, &mut galley, inside.text_area.center().y);
            galley
        };
        let mut field = ui.new_child(UiBuilder::new().max_rect(inside.text_target));
        // While a mouse button is down, the row of `TextEdit` can be higher than the
        // row that we paint (see `extend_row_to_pointer`). Its caret is always too
        // high for the design. Thus it paints nothing, and we paint the text, the
        // placeholder, the selection, and the caret.
        field.set_opacity(0.0);
        field.visuals_mut().text_cursor.blink = false;
        TextEdit::singleline(self.text)
            .id(id)
            .password(row_layout.has_dots)
            .layouter(&mut layouter)
            .frame(Frame::NONE.inner_margin(inside.text_margin()))
            .min_size(inside.text_target.size())
            .desired_width(inside.text_target.width())
            .align(Align2::LEFT_CENTER)
            .interactive(is_enabled)
            .return_key(None)
            .show(&mut field)
    }

    fn paint_placeholder_and_icons(&self, painter: &Painter, inside: &InsideBox, is_enabled: bool) {
        let ctx = painter.ctx();
        if self.text.is_empty() && !self.placeholder.is_empty() {
            let role = if is_enabled {
                Role::TextMuted
            } else {
                Role::TextDisabled
            };
            let style = self.size.text_style();
            let width = inside.text_area.width();
            let galley = text::cut_end(ctx, self.placeholder, style, role, width);
            paint_text(painter, inside.text_area.left_center(), galley);
        }
        if let Some(icon) = inside.icon {
            let role = match (is_enabled, self.has_frame) {
                (false, _) => Role::TextDisabled,
                (true, true) => Role::TextMuted,
                (true, false) => Role::Text,
            };
            let color = style::color(ctx, role);
            icons::paint(painter, icon.square, icon.drawing, color);
        }
        if let Some(square) = inside.danger_icon {
            let color = style::color(ctx, Role::DangerText);
            icons::paint(painter, square, Icon::Danger, color);
        }
    }

    fn outline_role(&self, enabled_input: &Response, shows_error: bool) -> Option<Role> {
        if shows_error {
            Some(Role::DangerBorder)
        } else if !self.has_frame {
            None
        } else if is_below_cursor_without_press(enabled_input) {
            Some(Role::Text)
        } else {
            Some(Role::BorderStrong)
        }
    }

    fn record(&self, ctx: &Context, message: Option<&str>, is_enabled: bool) {
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: self.label_place.control_name(self.label),
                availability: if is_enabled {
                    Availability::Enabled
                } else {
                    Availability::Disabled {
                        reason: self.disabled_reason.map(str::to_owned),
                    }
                },
                shortcut: None,
                tooltip: None,
            })
        });
        if let Some(message) = message {
            audit::record(ctx, || Record::Label {
                kind: TextKind::Message,
                text: message.to_owned(),
            });
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Validation<'a> {
    Unchecked,
    Checked { error: Option<&'a str> },
}

impl<'a> Validation<'a> {
    fn min_message_height(self, appearance: &style::Appearance) -> Option<f32> {
        match self {
            Self::Unchecked => None,
            Self::Checked { .. } => Some(appearance.line_height(TextStyle::Caption)),
        }
    }

    const fn error(self) -> Option<&'a str> {
        match self {
            Self::Unchecked => None,
            Self::Checked { error } => error,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum EscAction<'a> {
    RestoreTextBeforeEdit,
    Restore(&'a str),
    LeaveKeyToProgram,
}

#[derive(Debug, Clone)]
pub struct TextInputOutput {
    /// The part of the box that takes the text. `Response::changed` is true after
    /// the user changes the text or restores it with `Esc`. It can also be true
    /// after `Ctrl`+`Z` if only the caret moves.
    pub response: Response,
    /// The box, without the label and the message.
    pub rect: Rect,
    /// The place of the caret, also while the caret blinks and is not visible.
    /// Only the input with the focus of its window has a caret.
    pub caret: Option<Rect>,
    pub label: Option<Rect>,
    pub message: Option<Rect>,
    pub icon: Option<Rect>,
    pub danger_icon: Option<Rect>,
    pub eye: Option<Rect>,
}

impl TextInputOutput {
    /// This is also true in a window without the focus, where the caret is gray.
    #[must_use]
    pub const fn has_focus(&self) -> bool {
        self.caret.is_some()
    }
}

#[derive(Clone, Copy)]
struct Message<'a> {
    text: &'a str,
    role: Role,
}

impl Message<'_> {
    fn lay_out(self, painter: &Painter, max_width: f32) -> Arc<Galley> {
        let mut job = text::job(painter.ctx(), self.text, TextStyle::Caption, self.role);
        job.wrap.max_width = max_width;
        painter.layout_job(job)
    }
}

struct AllocatedInput {
    box_rect: Rect,
    label_layout: Option<LabelLayout>,
    message_galley: Option<Arc<Galley>>,
}

#[derive(Clone, Copy)]
struct IconPlace {
    drawing: Icon,
    square: Rect,
}

#[derive(Clone, Copy)]
struct EyePlace {
    square: Rect,
    target: Rect,
}

struct InsideBox {
    text_target: Rect,
    text_area: Rect,
    icon: Option<IconPlace>,
    danger_icon: Option<Rect>,
    eye: Option<EyePlace>,
}

impl InsideBox {
    fn text_margin(&self) -> Margin {
        Margin {
            left: (self.text_area.left() - self.text_target.left()).round() as i8,
            right: (self.text_target.right() - self.text_area.right()).round() as i8,
            top: 0,
            bottom: 0,
        }
    }
}

struct RowLayout {
    format: TextFormat,
    has_dots: bool,
}

impl RowLayout {
    fn lay_out(&self, ui: &Ui, text: &str) -> Arc<Galley> {
        let shown = if self.has_dots {
            text.chars().map(|_| PASSWORD_REPLACEMENT_CHAR).collect()
        } else {
            text.to_owned()
        };
        let mut job = LayoutJob::simple_format(shown, self.format.clone());
        job.break_on_newline = false;
        job.keep_trailing_whitespace = true;
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    }
}

struct TextRow {
    galley: Arc<Galley>,
    left_top: Pos2,
    visible_area: Rect,
}

impl TextRow {
    fn caret_x(&self, caret: CCursor) -> f32 {
        self.left_top.x + self.galley.pos_from_cursor(caret).min.x
    }

    fn scroll_to(&mut self, caret: CCursor) {
        let caret_x = self.caret_x(caret);
        self.left_top.x += self.visible_area.x_range().clamp(caret_x) - caret_x;
    }

    fn paint_selection(&self, ui: &Ui, selection: CCursorRange) {
        let [first, last] = selection
            .sorted_cursors()
            .map(|cursor| self.galley.pos_from_cursor(cursor));
        let selected = first.union(last).translate(self.left_top.to_vec2());
        let selected = style::appearance(ui.ctx())
            .scale()
            .round_rect(selected)
            .intersect(self.visible_area);
        if selected.is_positive() {
            ui.painter()
                .rect_filled(selected, 0.0, ui.visuals().selection.bg_fill);
        }
    }

    fn paint(&self, ui: &Ui) {
        // Some letters paint a little outside their place in the row, so we let
        // them paint 1 point outside the visible area.
        ui.painter_at(self.visible_area.expand(1.0)).galley(
            self.left_top,
            Arc::clone(&self.galley),
            Color32::PLACEHOLDER,
        );
    }
}

#[derive(Debug, Clone, Default)]
struct TextInputState {
    edit: Option<Edit>,
    has_finished_first_edit: bool,
    text_after_last_pass: String,
    was_changed_by_user: bool,
    is_password_visible: bool,
}

impl TextInputState {
    fn begin_pass(ui: &Ui, id: Id, text: &str, is_enabled: bool) -> Self {
        let ctx = ui.ctx();
        let last = pass_state::take_from_last_pass::<Self>(ctx, id);
        let is_new_text = last
            .as_ref()
            .is_none_or(|last| !last.was_changed_by_user && last.text_after_last_pass != text);
        let mut state = last.unwrap_or_default();
        if is_new_text {
            if let Some(edit) = &mut state.edit {
                text.clone_into(&mut edit.text_before);
            }
            state.has_finished_first_edit = false;
            move_caret_to_end(ctx, id);
            clear_undo_history(ctx, id);
        }

        let should_end_edit = !is_enabled || is_focus_on_neighbor(ui, id);
        if should_end_edit && state.edit.take().is_some() {
            state.has_finished_first_edit = true;
        }
        if is_enabled && keys::has_focus(ctx, id) {
            state.continue_or_start_edit(text);
        }
        state
    }

    fn end_pass(
        &mut self,
        ctx: &Context,
        text: &str,
        caret_index: Option<CharIndex>,
        is_changed: bool,
    ) {
        if let Some(index) = caret_index {
            // The user can give the focus to the input with a press in this pass.
            let edit = self.continue_or_start_edit(text);
            let is_caret_moved = edit.caret.as_ref().is_none_or(|caret| caret.index != index);
            if is_changed || is_caret_moved {
                edit.caret = Some(BlinkingCaret::new(ctx, index));
            }
        } else if let Some(edit) = &mut self.edit {
            edit.caret = None;
        }
        self.was_changed_by_user = is_changed;
        if self.text_after_last_pass != text {
            text.clone_into(&mut self.text_after_last_pass);
        }
    }

    fn continue_or_start_edit(&mut self, text: &str) -> &mut Edit {
        self.edit.get_or_insert_with(|| Edit {
            text_before: text.to_owned(),
            caret: None,
        })
    }

    fn text_before_edit(&self) -> Option<&str> {
        self.edit.as_ref().map(|edit| edit.text_before.as_str())
    }

    fn animate_caret_visibility(&self, ctx: &Context) -> bool {
        let caret = self.edit.as_ref().and_then(|edit| edit.caret.as_ref());
        caret.is_some_and(|caret| caret.animate_visibility(ctx))
    }
}

#[derive(Debug, Clone)]
struct Edit {
    text_before: String,
    // An overlay above the input takes the focus and gives it back. The edit
    // continues without a caret while the overlay is open.
    caret: Option<BlinkingCaret>,
}

#[derive(Debug, Clone)]
struct BlinkingCaret {
    index: CharIndex,
    blink_start_secs: f64,
}

impl BlinkingCaret {
    fn new(ctx: &Context, index: CharIndex) -> Self {
        Self {
            index,
            blink_start_secs: ctx.input(|input| input.time),
        }
    }

    fn animate_visibility(&self, ctx: &Context) -> bool {
        let Some(period) = style::appearance(ctx).times().caret_blink_period else {
            return true;
        };
        if style::window_focus(ctx) == Focus::Unfocused {
            return true;
        }
        let period_secs = period.duration().as_secs_f64();
        let half_secs = period_secs / 2.0;
        let elapsed_secs = (ctx.input(|input| input.time) - self.blink_start_secs).max(0.0);
        let phase_secs = elapsed_secs % period_secs;
        let is_visible = phase_secs < half_secs;
        let phase_end_secs = if is_visible { half_secs } else { period_secs };
        ctx.request_repaint_after_secs((phase_end_secs - phase_secs) as f32);
        is_visible
    }
}

fn is_focus_on_neighbor(ui: &Ui, id: Id) -> bool {
    let ctx = ui.ctx();
    // An overlay above the input is a different layer. The input gets the focus
    // again when the overlay closes, so the user did not leave it.
    ctx.memory(|memory| memory.focused())
        .filter(|focus| *focus != id)
        .and_then(|focus| ctx.read_response(focus))
        .is_some_and(|response| response.layer_id == ui.layer_id())
}

fn is_below_cursor_without_press(response: &Response) -> bool {
    let ctx = &response.ctx;
    states::is_hit_by_cursor(ctx, response.id) && !ctx.input(|input| input.pointer.primary_down())
}

fn extend_row_to_pointer(ui: &Ui, galley: &mut Arc<Galley>, row_center_y: f32) {
    // If the pointer is more than 5 points above or below the row, epaint takes
    // the start or the end of the text as its position. The box can be higher
    // than that, and the user can leave the box while the button is down.
    let pointer = ui.input(|input| {
        let pointer = &input.pointer;
        (pointer.any_down() || pointer.any_released())
            .then(|| pointer.interact_pos())
            .flatten()
    });
    let Some(pointer) = pointer else {
        return;
    };
    let distance = (pointer.y - row_center_y).abs();
    for row in &mut Arc::make_mut(galley).rows {
        row.pos.y -= distance;
        Arc::make_mut(&mut row.row).size.y += 2.0 * distance;
    }
}

fn take_unmodified_esc(ui: &Ui) -> bool {
    ui.input_mut(|input| {
        let event_count = input.events.len();
        input
            .events
            .retain(|event| keys::pressed_key_without_modifiers(event) != Some(Key::Escape));
        input.events.len() < event_count
    })
}

fn move_caret_to_end(ctx: &Context, id: Id) {
    if let Some(mut state) = TextEdit::load_state(ctx, id) {
        // Without a range, egui puts the caret at the end.
        state.cursor.set_char_range(None);
        state.store(ctx, id);
    }
}

fn clear_undo_history(ctx: &Context, id: Id) {
    if let Some(mut state) = TextEdit::load_state(ctx, id) {
        state.clear_undoer();
        state.store(ctx, id);
    }
}

fn caret_rect(ui: &Ui, left_center: Pos2, input_size: Size) -> Rect {
    let scale = style::appearance(ui.ctx()).scale();
    let width = ui.visuals().text_cursor.stroke.width;
    let size = vec2(width, scale.round(input_size.caret_height()));
    scale.round_rect(Align2::LEFT_CENTER.anchor_size(left_center, size))
}

fn paint_text(painter: &Painter, left_center: Pos2, galley: Arc<Galley>) -> Rect {
    let place = Align2::LEFT_CENTER.anchor_size(left_center, galley.size());
    let place = style::appearance(painter.ctx()).scale().round_rect(place);
    painter.galley(place.min, galley, Color32::PLACEHOLDER);
    place
}

fn paint_message(painter: &Painter, box_rect: Rect, galley: Arc<Galley>) -> Rect {
    let gap = style::appearance(painter.ctx()).length(GAP_ABOVE_AND_BELOW_BOX);
    let center_y = box_rect.bottom() + gap + galley.size().y / 2.0;
    paint_text(painter, pos2(box_rect.left(), center_y), galley)
}

fn paint_outline(painter: &Painter, box_rect: Rect, role: Role) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    painter.rect_stroke(
        box_rect,
        appearance.corner_radius(),
        (
            appearance.length(Length::LineWidth),
            style::color(ctx, role),
        ),
        StrokeKind::Inside,
    );
}

struct EyeButton {
    control: Interaction,
    square: Rect,
}

impl EyeButton {
    fn show(&self, ui: &Ui, is_password_visible: bool) {
        let Self { control, square } = self;
        let ctx = ui.ctx();
        let painter = ui.painter();
        let appearance = style::appearance(ctx);
        // The target of the mouse reaches the outline of the input. The fill and the
        // ring are around the icon, so that they do not cover that outline.
        if let Some(fill) = Element::NoFill.fill(ctx, control.state) {
            let area = square.expand(appearance.length(Length::Space4));
            painter.rect_filled(area, appearance.corner_radius(), fill);
        }
        let color = style::color(ctx, Element::NoFill.text_role(control.state));
        icons::paint(painter, *square, Icon::Eye, color);
        if control.state == State::Disabled {
            dashed::below_icon(painter, *square);
        }
        if control.has_focus {
            focus_ring::outside(painter, *square);
        }
        let name = if is_password_visible {
            "Hide the password"
        } else {
            "Show the password"
        };
        Tooltip::new(name).show(ui, &control.response);
        audit::record(ctx, || Record::IconWithoutLabel {
            icon: Icon::Eye,
            tooltip: Some(name.to_owned()),
        });
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui::epaint::RectShape;
    use egui::text::TextFormat;
    use egui::{CursorIcon, Event, Modifiers, OutputCommand, RawInput, Shape, Stroke};
    use muffin_settings::{Choice, Scale};

    use super::*;
    use crate::controls::testing::{assert_near, painted_rects};
    use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
    use crate::style::Appearance;
    use crate::style::tests::{
        appearance_with, button_event, context, frame, key_event, window_input, window_input_with,
    };

    const ERROR: &str = "Use no spaces.";
    const DISABLED_REASON: &str = "Stop the server first.";
    const OUTSIDE: Pos2 = pos2(400.0, 390.0);
    const SAVE_BUTTON: Rect = Rect::from_min_max(pos2(400.0, 200.0), pos2(480.0, 228.0));
    const INPUT_WIDTH: f32 = 200.0;
    const TEXT_PADDING: f32 = 8.0;
    const FOCUS_RING_OUTSET: f32 = 4.0;
    const EYE_FILL_OUTSET: f32 = 4.0;
    const DISTANCE_INTO_THE_TEXT: f32 = 60.0;
    const MAX_LETTER_WIDTH: f32 = 10.0;
    const BLINK_PERIOD: Duration = Duration::from_secs(1);
    const SIZES: [Size; 3] = [Size::Row, Size::RowLarge, Size::Launcher];

    type Configure = for<'a> fn(TextInput<'a>) -> TextInput<'a>;

    #[derive(Clone, Copy)]
    struct OpenOverlay {
        kind: OverlayKind,
        is_added_before_inputs: bool,
    }

    struct Form {
        ctx: Context,
        appearance: Appearance,
        time_secs: f64,
        has_window_focus: bool,
        name: String,
        folder: String,
        name_input_size: Size,
        configure_name_input: Configure,
        overlay: Option<OpenOverlay>,
        shows_name_input: bool,
        is_ui_enabled: bool,
        painted_texts: Vec<String>,
    }

    struct FormFrame {
        name_input: Option<TextInputOutput>,
        name_shapes: Vec<Shape>,
        folder_rect: Rect,
        is_save_activated: bool,
        copied: Vec<String>,
        cursor: CursorIcon,
    }

    impl Form {
        fn new(name: &str, configure: Configure) -> Self {
            Self::with_appearance(appearance_with(""), name, configure)
        }

        fn with_size(name: &str, size: Size) -> Self {
            let mut form = Self::new(name, |input| input);
            form.name_input_size = size;
            form
        }

        fn with_appearance(appearance: Appearance, name: &str, configure: Configure) -> Self {
            let mut form = Self {
                ctx: context(appearance.clone()),
                appearance,
                time_secs: 0.0,
                has_window_focus: true,
                name: name.to_owned(),
                folder: String::new(),
                name_input_size: Size::default(),
                configure_name_input: configure,
                overlay: None,
                shows_name_input: true,
                is_ui_enabled: true,
                painted_texts: Vec::new(),
            };
            // egui finds the control below the cursor with the places of the last frame.
            form.run(vec![]);
            form
        }

        fn run(&mut self, events: Vec<Event>) -> FormFrame {
            self.run_after(1.0, events)
        }

        fn run_after(&mut self, seconds: f64, events: Vec<Event>) -> FormFrame {
            self.time_secs += seconds;
            let input = RawInput {
                time: Some(self.time_secs),
                focused: self.has_window_focus,
                ..window_input_with(events)
            };
            let ctx = self.ctx.clone();
            let mut frame = None;
            let mut output = ctx.run_ui(input, |ui| frame = Some(self.show(ui)));
            let shapes = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            let texts = shapes.into_iter().filter_map(|shape| match shape.shape {
                Shape::Text(shape) => Some(shape.galley.text().to_owned()),
                _ => None,
            });
            self.painted_texts = texts.collect();
            frame.unwrap()
        }

        fn show(&mut self, ui: &mut Ui) -> FormFrame {
            if !self.is_ui_enabled {
                ui.disable();
            }
            let overlay = self.overlay;
            if let Some(overlay) = overlay.filter(|overlay| overlay.is_added_before_inputs) {
                self.show_overlay(ui, overlay.kind);
            }
            let error = self.name.contains(' ').then_some(ERROR);
            let name_input = self.shows_name_input.then(|| {
                let input = TextInput::new("Name", &mut self.name)
                    .size(self.name_input_size)
                    .width(INPUT_WIDTH)
                    .error(error);
                (self.configure_name_input)(input).show(ui)
            });
            let name_shapes = shapes_in_layer(ui);
            let folder = TextInput::new("Folder", &mut self.folder)
                .width(INPUT_WIDTH)
                .show(ui);
            let save = Control::new(Id::unique("save"), SAVE_BUTTON)
                .primary()
                .act_on_release(ui);
            if let Some(overlay) = overlay.filter(|overlay| !overlay.is_added_before_inputs) {
                self.show_overlay(ui, overlay.kind);
            }
            let copied = ui.ctx().output(|output| {
                let texts = output.commands.iter().filter_map(|command| match command {
                    OutputCommand::CopyText(text) => Some(text.clone()),
                    _ => None,
                });
                texts.collect()
            });
            FormFrame {
                name_input,
                name_shapes,
                folder_rect: folder.rect,
                is_save_activated: save.is_activated,
                copied,
                cursor: ui.ctx().output(|output| output.cursor_icon),
            }
        }

        fn show_overlay(&mut self, ui: &Ui, kind: OverlayKind) {
            let overlay = Overlay {
                id: Id::unique("overlay"),
                name: "overlay",
                kind,
                place: OverlayPlace::TopLeftAt(pos2(300.0, 100.0)),
                size: vec2(100.0, 80.0),
            };
            if OverlayHost::show(ui, overlay, |_| {}).is_none() {
                self.overlay = None;
            }
        }

        fn click(&mut self, position: Pos2) -> FormFrame {
            self.run(vec![
                Event::PointerMoved(position),
                button_event(position, true),
            ]);
            self.run(vec![button_event(position, false)])
        }

        fn press_and_release(&mut self, key: Key) -> FormFrame {
            self.run(vec![key_event(key, true, Modifiers::NONE)]);
            self.run(vec![key_event(key, false, Modifiers::NONE)])
        }

        fn press_shift_tab(&mut self) -> FormFrame {
            self.run(vec![key_event(Key::Tab, true, Modifiers::SHIFT)])
        }

        fn select_all(&mut self) -> FormFrame {
            self.run(vec![key_event(Key::A, true, Modifiers::COMMAND)])
        }

        fn type_text(&mut self, text: &str) -> FormFrame {
            self.run(vec![Event::Text(text.to_owned())])
        }

        fn focus_name(&mut self) -> FormFrame {
            self.press_and_release(Key::Tab);
            let frame = self.run(vec![]);
            assert!(frame.name_input().has_focus());
            frame
        }

        fn color(&self, role: Role) -> Color32 {
            self.appearance.color(role, Focus::Focused)
        }

        fn outline_stroke(&self, role: Role) -> Stroke {
            Stroke::new(1.0, self.color(role))
        }

        fn focus_ring_stroke(&self, role: Role) -> Stroke {
            Stroke::new(2.0, self.color(role))
        }
    }

    impl FormFrame {
        fn name_input(&self) -> &TextInputOutput {
            self.name_input.as_ref().unwrap()
        }

        fn shows_error(&self) -> bool {
            self.name_input().danger_icon.is_some()
        }

        fn rects(&self) -> impl Iterator<Item = &RectShape> {
            painted_rects(&self.name_shapes)
        }

        fn fill_of(&self, rect: Rect) -> Option<Color32> {
            self.rects()
                .find(|shape| shape.rect == rect && shape.fill != Color32::TRANSPARENT)
                .map(|shape| shape.fill)
        }

        fn line_around(&self, rect: Rect) -> Option<Stroke> {
            self.rects()
                .find(|shape| shape.rect == rect && !shape.stroke.is_empty())
                .map(|shape| shape.stroke)
        }

        fn focus_ring(&self) -> Option<Stroke> {
            self.line_around(self.name_input().rect.expand(FOCUS_RING_OUTSET))
        }

        fn visible_caret_color(&self) -> Option<Color32> {
            self.fill_of(self.name_input().caret?)
        }

        fn text_format(&self, text: &str) -> Option<&TextFormat> {
            self.name_shapes.iter().find_map(|shape| match shape {
                Shape::Text(shape) if shape.galley.text() == text => {
                    Some(&shape.galley.job.sections[0].format)
                }
                _ => None,
            })
        }

        fn text_color(&self, text: &str) -> Option<Color32> {
            self.text_format(text).map(|format| format.color)
        }

        fn selection_rect(&self, form: &Form) -> Option<Rect> {
            let color = form.color(Role::Selection);
            self.rects()
                .find(|shape| shape.fill == color)
                .map(|shape| shape.rect)
        }

        fn has_icon(&self, form: &Form, square: Rect, icon: Icon, role: Role) -> bool {
            let ctx = context(form.appearance.clone());
            let drawing = frame(&ctx, window_input(), |ui| {
                let earlier_shape_count = shapes_in_layer(ui).len();
                icons::paint(ui.painter(), square, icon, form.color(role));
                shapes_in_layer(ui).split_off(earlier_shape_count)
            });
            assert!(!drawing.is_empty());
            let mut parts = self.name_shapes.windows(drawing.len());
            parts.any(|part| part == drawing)
        }

        fn has_dashed_line_at(&self, left_top: Pos2) -> bool {
            self.name_shapes.iter().any(|shape| match shape {
                Shape::Mesh(mesh) => {
                    let bounds = mesh.calc_bounds();
                    bounds.min == left_top && bounds.height() == 1.0
                }
                _ => false,
            })
        }
    }

    fn shapes_in_layer(ui: &Ui) -> Vec<Shape> {
        ui.ctx().graphics(|graphics| {
            let layer = graphics.get(ui.layer_id());
            let shapes = layer.into_iter().flat_map(|layer| layer.all_entries());
            shapes.map(|shape| shape.shape.clone()).collect()
        })
    }

    fn text_area_of(box_rect: Rect) -> Rect {
        box_rect.shrink2(vec2(TEXT_PADDING, 0.0))
    }

    fn top_middle_and_bottom_y(box_rect: Rect) -> [f32; 3] {
        [
            box_rect.top() + 0.5,
            box_rect.center().y,
            box_rect.bottom() - 0.5,
        ]
    }

    fn text_wider_than_the_input() -> String {
        "wide ".repeat(20)
    }

    fn appearance_with_blinking_caret() -> Appearance {
        appearance_with(&format!("time.caret-blink: {}", BLINK_PERIOD.as_millis()))
    }

    #[test]
    fn given_each_size_when_shown_then_box_text_and_caret_have_the_size_of_the_design() {
        for (size, height, caret_height, style) in [
            (Size::Row, 28.0, 18.0, TextStyle::Body),
            (Size::RowLarge, 36.0, 18.0, TextStyle::Body),
            (Size::Launcher, 44.0, 24.0, TextStyle::InputLarge),
        ] {
            let mut form = Form::with_size("", size);

            let frame = form.focus_name();

            assert_eq!(frame.folder_rect.height(), 28.0, "the default size");
            let input = frame.name_input();
            let caret = input.caret.unwrap();
            assert_eq!(input.rect.size(), vec2(INPUT_WIDTH, height), "{size:?}");
            assert_eq!(caret.size(), vec2(2.0, caret_height), "{size:?}");
            assert_eq!(caret.left(), input.rect.left() + 8.0);
            assert_eq!(caret.center().y, input.rect.center().y);

            let frame = form.type_text("Muffin");
            let format = frame.text_format("Muffin").unwrap();
            let metrics = form.appearance.theme.text_metrics(style);
            assert_eq!(format.font_id.size, f32::from(metrics.size), "{size:?}");
            let line_height = f32::from(metrics.line_height);
            assert_eq!(format.line_height, Some(line_height), "{size:?}");
        }
    }

    #[test]
    fn given_each_scale_when_shown_then_edges_are_on_full_pixels() {
        for &scale in Scale::ALL {
            let mut appearance = appearance_with("");
            appearance.settings.scale = scale;
            let mut form =
                Form::with_appearance(appearance, "Muf fin", |input| input.password().search());
            form.focus_name();
            form.press_and_release(Key::Tab);
            form.press_shift_tab();
            let frame = form.run(vec![]);
            let input = frame.name_input();
            let factor = scale.factor();

            let height = input.rect.height() * factor;
            assert_near(height, (28.0 * factor).round(), &format!("{scale:?}"));
            for part in [
                Some(input.rect),
                input.caret,
                input.icon,
                input.danger_icon,
                input.eye,
            ] {
                let part = part.unwrap() * factor;
                for edge in [part.left(), part.right(), part.top(), part.bottom()] {
                    assert_near(edge, edge.round(), &format!("{scale:?} {part:?}"));
                }
            }
        }
    }

    #[test]
    fn given_label_and_message_when_shown_then_above_and_below_with_a_gap_of_4_pixels() {
        const MESSAGE: &str = "The name is visible to all.";
        let mut form = Form::new("", |input| input.message(MESSAGE));
        let muted = form.color(Role::TextMuted);

        let frame = form.run(vec![]);

        let input = frame.name_input();
        let (label, message) = (input.label.unwrap(), input.message.unwrap());
        assert_eq!(label.height(), 16.0);
        assert_eq!(label.left_bottom(), input.rect.left_top() - vec2(0.0, 4.0));
        assert_eq!(message.height(), 16.0);
        assert_eq!(
            message.left_top(),
            input.rect.left_bottom() + vec2(0.0, 4.0)
        );
        assert_eq!(frame.text_color("Name"), Some(muted));
        assert_eq!(frame.text_color(MESSAGE), Some(muted));
        assert!(frame.folder_rect.top() > message.bottom());
    }

    #[test]
    fn given_label_at_the_left_when_shown_then_box_after_the_column() {
        const COLUMN_WIDTH: f32 = 80.0;
        let mut form = Form::new("", |input| {
            input.label_place(LabelPlace::Left {
                column_width: COLUMN_WIDTH,
            })
        });

        let frame = form.run(vec![]);

        let input = frame.name_input();
        let label = input.label.unwrap();
        assert_eq!(input.rect.width(), INPUT_WIDTH);
        assert_eq!(label.left() + COLUMN_WIDTH + 8.0, input.rect.left());
        assert_eq!(label.center().y, input.rect.center().y);
    }

    #[test]
    fn given_long_message_when_shown_then_all_words_are_below_the_box() {
        let mut form = Form::new("", |input| {
            input.message("The name can have letters, digits, and lines, but no spaces.")
        });

        let frame = form.run(vec![]);

        let message = frame.name_input().message.unwrap();
        assert!(message.width() <= INPUT_WIDTH, "{message}");
        assert_eq!(message.height(), 32.0);
        assert!(frame.folder_rect.top() > message.bottom());
    }

    #[test]
    fn given_cursor_when_above_the_input_then_outline_has_the_text_color() {
        let mut form = Form::new("Muffin", |input| input);
        let outline = Some(form.outline_stroke(Role::BorderStrong));
        let hover_outline = Some(form.outline_stroke(Role::Text));
        let ring = Some(form.focus_ring_stroke(Role::AccentBorder));
        let frame = form.run(vec![]);
        let rect = frame.name_input().rect;
        let fill = Some(form.color(Role::SurfaceSunken));
        assert_eq!(frame.line_around(rect), outline);
        assert_eq!(frame.fill_of(rect), fill);
        assert_eq!(frame.text_color("Muffin"), Some(form.color(Role::Text)));

        let frame = form.run(vec![Event::PointerMoved(rect.center())]);
        assert_eq!(frame.line_around(rect), hover_outline);
        assert_eq!(frame.fill_of(rect), fill);
        assert_eq!(frame.focus_ring(), None);
        assert_eq!(frame.cursor, CursorIcon::Text);

        let frame = form.run(vec![button_event(rect.center(), true)]);
        assert_eq!(frame.line_around(rect), outline);
        assert_eq!(frame.focus_ring(), ring);

        let frame = form.run(vec![button_event(rect.center(), false)]);
        assert_eq!(frame.line_around(rect), hover_outline);

        let frame = form.run(vec![Event::PointerMoved(OUTSIDE)]);
        assert_eq!(frame.line_around(rect), outline);
        assert_eq!(frame.focus_ring(), ring);
    }

    #[test]
    fn given_press_outside_when_cursor_moves_above_the_input_then_no_hover_outline() {
        let mut form = Form::new("Muffin", |input| input);
        let rect = form.run(vec![]).name_input().rect;
        form.run(vec![
            Event::PointerMoved(OUTSIDE),
            button_event(OUTSIDE, true),
        ]);

        let frame = form.run(vec![Event::PointerMoved(rect.center())]);

        let outline = form.outline_stroke(Role::BorderStrong);
        assert_eq!(frame.line_around(rect), Some(outline));
    }

    #[test]
    fn given_press_when_inside_the_text_then_caret_at_the_cursor() {
        let mut form = Form::new("Muffin", |input| input);
        let rect = form.run(vec![]).name_input().rect;

        let left_padding = rect.left_center() + vec2(1.0, 0.0);
        let frame = form.click(left_padding);
        assert!(frame.name_input().has_focus());
        let caret = frame.name_input().caret.unwrap();
        assert_eq!(caret.left(), text_area_of(rect).left());
        form.type_text("a");
        assert_eq!(form.name, "aMuffin");

        let right_padding = rect.right_center() - vec2(1.0, 0.0);
        form.click(right_padding);
        form.type_text("s");
        assert_eq!(form.name, "aMuffins");
    }

    #[test]
    fn given_each_size_when_pressed_at_an_edge_then_caret_as_in_the_middle() {
        for size in SIZES {
            let mut form = Form::with_size("Muffin Bread", size);
            let rect = form.run(vec![]).name_input().rect;
            let cursor_x = rect.left() + DISTANCE_INTO_THE_TEXT;
            let [top, middle, bottom] = top_middle_and_bottom_y(rect).map(|y| {
                form.click(OUTSIDE);
                let position = pos2(cursor_x, y);
                form.run(vec![Event::PointerMoved(position)]);
                let pressed = form.run(vec![button_event(position, true)]);
                let released = form.run(vec![button_event(position, false)]);
                assert_eq!(pressed.name_input().caret, released.name_input().caret);
                assert_eq!(pressed.selection_rect(&form), None);
                pressed.name_input().caret.unwrap()
            });
            let distance_to_cursor = (middle.left() - cursor_x).abs();
            assert!(distance_to_cursor < MAX_LETTER_WIDTH, "{size:?} {middle}");
            assert_eq!([top, bottom], [middle; 2], "{size:?}");
        }
    }

    #[test]
    fn given_each_size_when_double_clicked_at_an_edge_then_word_at_the_cursor() {
        for size in SIZES {
            let mut form = Form::with_size("Muffin Bread", size);
            let rect = form.run(vec![]).name_input().rect;
            for y in top_middle_and_bottom_y(rect) {
                let position = pos2(rect.left() + 85.0, y);
                form.run(vec![Event::PointerMoved(position)]);
                for pressed in [true, false, true, false] {
                    let delay_between_button_events_secs = 0.05;
                    form.run_after(
                        delay_between_button_events_secs,
                        vec![button_event(position, pressed)],
                    );
                }

                let copied = form.run(vec![Event::Copy]).copied;

                assert_eq!(copied, ["Bread"], "{size:?} {y}");
            }
        }
    }

    #[test]
    fn given_each_size_when_drag_leaves_the_row_then_selection_ends_at_the_cursor() {
        for size in SIZES {
            let mut form = Form::with_size("Muffin Bread", size);
            let text_metrics = form.appearance.theme.text_metrics(size.text_style());
            let rect = form.run(vec![]).name_input().rect;
            let text_area = text_area_of(rect);
            let start = text_area.left_center() + vec2(1.0, 0.0);
            let cursor_x = rect.left() + DISTANCE_INTO_THE_TEXT;
            let [top_y, middle_y, bottom_y] = top_middle_and_bottom_y(rect);
            let [middle, others @ ..] = [
                middle_y,
                top_y,
                bottom_y,
                rect.top() - 40.0,
                rect.bottom() + 40.0,
            ]
            .map(|y| {
                form.run(vec![Event::PointerMoved(start)]);
                form.run(vec![button_event(start, true)]);
                let end = pos2(cursor_x, y);
                let selection = form
                    .run(vec![Event::PointerMoved(end)])
                    .selection_rect(&form)
                    .unwrap();
                let released = form
                    .run(vec![button_event(end, false)])
                    .selection_rect(&form);
                assert_eq!(released, Some(selection));
                selection
            });

            assert_eq!(middle.left(), text_area.left());
            assert!((middle.right() - cursor_x).abs() < MAX_LETTER_WIDTH);
            assert_eq!(middle.height(), f32::from(text_metrics.line_height));
            assert_eq!(others, [middle; 4], "{size:?}");
        }
    }

    #[test]
    fn given_long_text_when_drag_leaves_the_box_then_caret_and_selection_stay_in_the_text_area() {
        let mut form = Form::new(&text_wider_than_the_input(), |input| input);
        let rect = form.run(vec![]).name_input().rect;
        let text_area = text_area_of(rect);
        let start = rect.left_center() + vec2(DISTANCE_INTO_THE_TEXT, 0.0);
        form.run(vec![Event::PointerMoved(start)]);
        form.run(vec![button_event(start, true)]);

        let distances = [30.0, 40.0, 50.0];
        let right_of_the_box = distances.map(|distance| rect.right() + distance);
        let left_of_the_box = distances.map(|distance| rect.left() - distance);
        for x in right_of_the_box.into_iter().chain(left_of_the_box) {
            let frame = form.run(vec![Event::PointerMoved(pos2(x, rect.center().y))]);

            let caret = frame.name_input().caret.unwrap();
            assert!(
                text_area.x_range().contains(caret.left()),
                "{x}: {caret}, {text_area}"
            );
            let selection = frame.selection_rect(&form);
            assert!(
                selection.is_none_or(|selection| text_area.contains_rect(selection)),
                "{x}: {selection:?}, {text_area}"
            );
        }
    }

    #[test]
    fn given_scrolled_text_when_all_selected_then_selection_fills_the_text_area() {
        let mut form = Form::new(&text_wider_than_the_input(), |input| input);
        let rect = form.focus_name().name_input().rect;
        form.run(vec![key_event(Key::End, true, Modifiers::NONE)]);

        let frame = form.select_all();

        let selection = frame.selection_rect(&form).unwrap();
        assert_eq!(selection.x_range(), text_area_of(rect).x_range());
    }

    #[test]
    fn given_empty_input_when_letter_typed_then_text_in_the_same_frame() {
        let mut form = Form::new("", |input| input.placeholder("muffin"));
        let frame = form.focus_name();
        assert_eq!(
            frame.text_color("muffin"),
            Some(form.color(Role::TextMuted))
        );
        let before = frame.name_input().caret.unwrap();

        let frame = form.type_text("a");

        assert!(frame.name_input().response.changed());
        assert_eq!(frame.text_color("a"), Some(form.color(Role::Text)));
        assert_eq!(frame.text_color("muffin"), None);
        assert!(frame.name_input().caret.unwrap().left() > before.left());

        let frame = form.run(vec![key_event(Key::Backspace, true, Modifiers::NONE)]);
        assert_eq!(frame.name_input().caret, Some(before));
        assert!(frame.text_color("muffin").is_some());
    }

    #[test]
    fn given_text_wider_than_the_input_when_typed_then_caret_stays_in_the_box() {
        let mut form = Form::new("", |input| input);
        form.focus_name();

        let frame = form.type_text(&text_wider_than_the_input());

        let input = frame.name_input();
        let caret = input.caret.unwrap();
        assert!(input.rect.shrink(1.0).contains_rect(caret), "{caret}");
        assert!(
            caret.right() > text_area_of(input.rect).right() - 2.0,
            "{caret}"
        );
        assert!(frame.visible_caret_color().is_some());
        let frame = form.run(vec![key_event(Key::Home, true, Modifiers::NONE)]);
        let input = frame.name_input();
        assert_eq!(input.caret.unwrap().left(), text_area_of(input.rect).left());
    }

    #[test]
    fn given_window_without_focus_when_input_has_the_focus_then_gray_ring_and_gray_caret() {
        let mut form = Form::new("", |input| input);
        let frame = form.focus_name();
        assert_eq!(
            frame.visible_caret_color(),
            Some(form.color(Role::AccentBorder))
        );

        form.has_window_focus = false;
        let frame = form.run(vec![Event::WindowFocused(false)]);

        let gray = Role::BorderStrong;
        assert_eq!(frame.visible_caret_color(), Some(form.color(gray)));
        assert_eq!(frame.focus_ring(), Some(form.focus_ring_stroke(gray)));
    }

    #[test]
    fn given_blink_time_when_time_passes_then_caret_blinks_until_a_key_press() {
        let is_visible = |appearance: Appearance, has_window_focus, seconds: f64| {
            let mut form = Form::with_appearance(appearance, "", |input| input);
            form.focus_name();
            form.type_text("a");
            form.has_window_focus = has_window_focus;
            form.run_after(seconds, vec![])
                .visible_caret_color()
                .is_some()
        };

        for seconds in [0.1, 0.4, 0.6, 0.9, 1.1, 60.6] {
            assert!(is_visible(appearance_with(""), true, seconds), "{seconds}");
        }
        let blinking = appearance_with_blinking_caret;
        let five_periods_secs = 5.0 * BLINK_PERIOD.as_secs_f64();
        for (seconds, is_on) in [(0.1, true), (0.4, true), (0.6, false), (0.9, false)] {
            assert_eq!(is_visible(blinking(), true, seconds), is_on, "{seconds}");
            let later_secs = five_periods_secs + seconds;
            assert_eq!(is_visible(blinking(), true, later_secs), is_on, "{seconds}");
            assert!(is_visible(blinking(), false, seconds), "{seconds}");
            let mut reduced_motion = blinking();
            reduced_motion.settings.is_motion_reduced = true;
            assert!(is_visible(reduced_motion, true, seconds), "{seconds}");
        }
    }

    #[test]
    fn given_blink_time_when_caret_changes_then_next_frame_after_one_half_of_the_period() {
        let mut form = Form::with_appearance(appearance_with_blinking_caret(), "", |input| input);
        form.focus_name();
        form.type_text("a");
        // egui asks for one more frame after the events of the last frame.
        form.run_after(BLINK_PERIOD.as_secs_f64(), vec![]);
        let elapsed_secs = 0.1;
        let input = RawInput {
            time: Some(form.time_secs + elapsed_secs),
            ..window_input()
        };

        let mut output = form.ctx.run_ui(input, |ui| {
            let _output = TextInput::new("Name", &mut form.name)
                .width(INPUT_WIDTH)
                .show(ui);
        });

        let delays: Vec<_> = std::mem::take(&mut output.viewport_output)
            .into_values()
            .map(|viewport| viewport.repaint_delay.as_secs_f64())
            .collect();
        output.drop_without_applying_deltas();
        let [delay] = delays[..] else {
            panic!("{delays:?}")
        };
        let expected = BLINK_PERIOD.as_secs_f64() / 2.0 - elapsed_secs;
        assert!((delay - expected).abs() < 0.001, "{delay}");
    }

    #[test]
    fn given_text_not_valid_when_focus_leaves_then_error_and_not_before() {
        let mut form = Form::new("", |input| input);
        form.focus_name();
        form.type_text("Muf fin");
        let frame = form.run(vec![]);
        assert!(!frame.shows_error());
        assert_eq!(frame.name_input().message, None);
        let folder_rect = frame.folder_rect;

        let frame = form.run(vec![key_event(Key::Tab, true, Modifiers::NONE)]);
        let input = frame.name_input();
        assert!(frame.shows_error());
        let outline = Some(form.outline_stroke(Role::DangerBorder));
        assert_eq!(frame.line_around(input.rect), outline);
        assert_eq!(frame.text_color(ERROR), Some(form.color(Role::DangerText)));
        let icon = input.danger_icon.unwrap();
        assert_eq!(icon.size(), Vec2::splat(16.0));
        assert_eq!(icon.right(), input.rect.right() - 8.0);
        assert_eq!(input.message.unwrap().top(), input.rect.bottom() + 4.0);
        assert_eq!(
            frame.folder_rect, folder_rect,
            "the error does not move the next input"
        );

        let center = input.rect.center();
        let rect = input.rect;
        let frame = form.run(vec![Event::PointerMoved(center)]);
        assert_eq!(frame.line_around(rect), outline);
        let frame = form.click(center);
        assert!(frame.shows_error() && frame.name_input().has_focus());
        assert_eq!(frame.line_around(rect), outline);

        form.select_all();
        form.type_text("Muffin");
        assert!(!form.run(vec![]).shows_error());
    }

    #[test]
    fn given_text_not_valid_when_focus_leaves_with_the_mouse_then_error() {
        let mut form = Form::new("", |input| input);
        form.focus_name();
        let folder_rect = form.type_text("Muf fin").folder_rect;

        assert!(form.click(SAVE_BUTTON.center()).is_save_activated);
        form.click(OUTSIDE);
        assert!(!form.run(vec![]).shows_error(), "the input keeps the focus");

        let frame = form.click(folder_rect.center());
        assert!(frame.shows_error() && !frame.name_input().has_focus());
    }

    #[test]
    fn given_first_edit_when_menu_or_dialog_opens_and_closes_then_same_edit() {
        for (kind, is_added_before_inputs) in [
            (OverlayKind::Menu, false),
            (OverlayKind::Dialog, false),
            (OverlayKind::Dialog, true),
        ] {
            let mut form = Form::new("Muffin", |input| input);
            form.focus_name();
            form.type_text(" s");
            form.overlay = Some(OpenOverlay {
                kind,
                is_added_before_inputs,
            });
            assert!(!form.run(vec![]).shows_error());
            for _ in 0..3 {
                let frame = form.run(vec![]);
                assert!(!frame.name_input().has_focus() && !frame.shows_error());
            }

            for (text, effect) in [
                ("Muffin s", "the first press closes the overlay"),
                ("Muffin", "the second press restores the text"),
            ] {
                let frame = form.press_and_release(Key::Escape);
                assert!(form.overlay.is_none());
                assert_eq!(form.name, text, "{effect}");
                assert!(frame.name_input().has_focus() && !frame.shows_error());
            }
        }
    }

    #[test]
    fn given_error_when_program_replaces_the_text_then_no_error_until_the_focus_leaves_again() {
        let mut form = Form::new("", |input| input);
        form.focus_name();
        form.type_text("a b");
        assert!(form.press_and_release(Key::Tab).shows_error());

        form.name = "c d".to_owned();
        assert!(!form.run(vec![]).shows_error());
        form.press_shift_tab();
        assert!(!form.run(vec![]).shows_error());
        form.run(vec![key_event(Key::Z, true, Modifiers::COMMAND)]);
        assert_eq!(form.name, "c d", "undo keeps the text of the program");
        assert!(form.press_and_release(Key::Tab).shows_error());
    }

    #[test]
    fn given_input_when_it_disappears_and_appears_then_new_input() {
        let mut form = Form::new("", |input| input.password());
        form.focus_name();
        form.type_text("a b");
        let eye = form.press_and_release(Key::Tab).name_input().eye.unwrap();
        let frame = form.click(eye.center());
        assert!(frame.shows_error() && frame.text_color("a b").is_some());

        form.shows_name_input = false;
        form.run(vec![]);
        form.shows_name_input = true;
        let frame = form.run(vec![]);

        assert!(!frame.shows_error());
        assert!(frame.text_color("a b").is_none());
    }

    #[test]
    fn given_program_that_corrects_the_text_when_user_types_then_same_edit() {
        let mut form = Form::new("12", |input| input);
        form.focus_name();
        for text in ["3", "x", "4"] {
            form.type_text(text);
            form.name.retain(|c| c.is_ascii_digit());
        }
        assert_eq!(form.name, "1234");

        form.press_and_release(Key::Escape);

        assert_eq!(form.name, "12");
    }

    #[test]
    fn given_changed_text_when_esc_pressed_then_old_text_and_the_caret_at_its_end() {
        let mut form = Form::new("Muffin", |input| input);
        form.focus_name();
        form.type_text(" of today");
        form.run(vec![key_event(Key::Home, true, Modifiers::NONE)]);

        let frame = form.run(vec![key_event(Key::Escape, true, Modifiers::NONE)]);

        assert_eq!(form.name, "Muffin");
        assert!(frame.name_input().response.changed() && frame.name_input().has_focus());
        let program_gets_esc = |form: &Form| {
            let ctx = &form.ctx;
            ctx.input(|input| input.key_pressed(Key::Escape))
        };
        assert!(!program_gets_esc(&form));
        form.run(vec![key_event(Key::Escape, false, Modifiers::NONE)]);
        form.type_text("s");
        assert_eq!(form.name, "Muffins");

        form.press_and_release(Key::Escape);
        assert_eq!(form.name, "Muffin");
        let frame = form.run(vec![key_event(Key::Escape, true, Modifiers::NONE)]);
        assert!(program_gets_esc(&form), "the text has no change");
        assert!(!frame.name_input().response.changed() && frame.name_input().has_focus());
    }

    #[test]
    fn given_input_that_the_user_left_when_esc_pressed_then_text_stays() {
        let mut form = Form::new("Muffin", |input| input);
        form.focus_name();
        form.type_text("s");
        form.press_and_release(Key::Tab);

        form.press_and_release(Key::Escape);
        assert_eq!(form.name, "Muffins");

        form.press_shift_tab();
        form.press_and_release(Key::Escape);
        assert_eq!(form.name, "Muffins", "the text from the second focus");
    }

    #[test]
    fn given_saved_text_when_esc_pressed_then_saved_text() {
        let mut form = Form::new("Muffin", |input| input.text_restored_by_esc("Bread"));
        form.focus_name();

        form.press_and_release(Key::Escape);

        assert_eq!(form.name, "Bread");
    }

    #[test]
    fn given_input_of_the_launcher_when_esc_pressed_then_text_stays_and_program_gets_the_key() {
        let mut form = Form::new("", |input| input.keep_text_after_esc());
        form.focus_name();
        form.type_text("mu");

        form.run(vec![key_event(Key::Escape, true, Modifiers::NONE)]);

        assert_eq!(form.name, "mu");
        assert!(form.ctx.input(|input| input.key_pressed(Key::Escape)));
    }

    #[test]
    fn given_enter_when_pressed_in_the_input_then_primary_button_and_focus_stays() {
        let mut form = Form::new("", |input| input);
        form.focus_name();
        form.type_text("a");

        for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
            form.run(vec![key_event(Key::Enter, true, modifiers)]);
            let frame = form.run(vec![key_event(Key::Enter, false, modifiers)]);
            assert_eq!(frame.is_save_activated, modifiers == Modifiers::NONE);
            assert!(frame.name_input().has_focus());
        }
        form.type_text("b");
        assert_eq!(form.name, "ab");
    }

    #[test]
    fn given_own_keys_when_pressed_then_program_gets_them_and_next_letter_is_in_the_text() {
        let mut form = Form::new("", |input| {
            input.own_keys(OwnKeys {
                uses_enter: true,
                uses_tab: true,
            })
        });
        form.focus_name();

        for own_key in [Key::Enter, Key::Tab] {
            let pressed = form.run(vec![
                key_event(own_key, true, Modifiers::NONE),
                Event::Text("a".to_owned()),
            ]);
            assert!(form.ctx.input(|input| input.key_pressed(own_key)));
            assert!(pressed.name_input().has_focus());
            assert!(
                !form
                    .run(vec![key_event(own_key, false, Modifiers::NONE)])
                    .is_save_activated
            );
        }
        assert_eq!(form.name, "aa");
    }

    #[test]
    fn given_password_when_shown_then_dots_until_the_eye_is_pressed() {
        const PASSWORD: &str = "öl 12";
        let mut form = Form::new(PASSWORD, |input| input.password());
        let dots = "•••••";
        let frame = form.focus_name();
        assert_eq!(frame.text_color(dots), Some(form.color(Role::Text)));
        assert!(frame.text_color(PASSWORD).is_none());
        let input = frame.name_input();
        let eye = input.eye.unwrap();
        assert_eq!(eye.size(), Vec2::splat(16.0));
        assert_eq!(eye.right(), input.rect.right() - 8.0);

        form.select_all();
        assert!(form.run(vec![Event::Copy]).copied.is_empty());

        let frame = form.run(vec![
            Event::PointerMoved(eye.center()),
            button_event(eye.center(), true),
        ]);
        assert!(frame.text_color(PASSWORD).is_some() && frame.name_input().has_focus());
        form.run(vec![button_event(eye.center(), false)]);
        assert_eq!(form.run(vec![Event::Copy]).copied, [PASSWORD]);
        assert!(form.click(eye.center()).text_color(dots).is_some());

        let has_tooltip = |form: &Form| {
            let mut texts = form.painted_texts.iter();
            texts.any(|text| text == "Show the password")
        };
        form.run(vec![Event::PointerMoved(OUTSIDE)]);
        assert!(!has_tooltip(&form));
        form.press_and_release(Key::Tab);
        form.run(vec![]);
        assert!(has_tooltip(&form));
        let frame = form.press_and_release(Key::Space);
        assert!(frame.text_color(PASSWORD).is_some() && !frame.name_input().has_focus());
        assert_eq!(form.name, PASSWORD);
        let ring = form.focus_ring_stroke(Role::AccentBorder);
        assert_eq!(frame.line_around(eye.expand(FOCUS_RING_OUTSET)), Some(ring));
        assert_eq!(frame.focus_ring(), None);
    }

    #[test]
    fn given_cursor_when_above_the_eye_then_button_has_the_hover_state_and_not_the_input() {
        let mut form = Form::new("", |input| input.password());
        let frame = form.run(vec![]);
        let (rect, eye) = (frame.name_input().rect, frame.name_input().eye.unwrap());

        let frame = form.run(vec![Event::PointerMoved(eye.center())]);

        let fill = frame.fill_of(eye.expand(EYE_FILL_OUTSET));
        assert_eq!(fill, Some(form.color(Role::Fill)));
        let outline = form.outline_stroke(Role::BorderStrong);
        assert_eq!(frame.line_around(rect), Some(outline));
        assert_eq!(frame.cursor, CursorIcon::Default);
    }

    #[test]
    fn given_icons_when_shown_then_text_between_them() {
        let mut form = Form::new("a ".repeat(100).as_str(), |input| input.search().password());
        form.focus_name();
        form.press_and_release(Key::Tab);
        form.press_shift_tab();
        form.run(vec![key_event(Key::Home, true, Modifiers::NONE)]);
        let at_start = form.run(vec![]);
        form.run(vec![key_event(Key::End, true, Modifiers::NONE)]);
        let at_end = form.run(vec![]);

        let input = at_start.name_input();
        let icon = input.icon.unwrap();
        assert_eq!(icon.left(), input.rect.left() + 8.0);
        assert_eq!(icon.size(), Vec2::splat(16.0));
        assert_eq!(icon.center().y, input.rect.center().y);
        assert_eq!(input.caret.unwrap().left(), icon.right() + 8.0);
        let danger = input.danger_icon.unwrap();
        let eye = input.eye.unwrap();
        assert_eq!(danger.right() + 8.0, eye.left());
        assert!(at_start.has_icon(&form, icon, Icon::Search, Role::TextMuted));
        assert!(at_start.has_icon(&form, danger, Icon::Danger, Role::DangerText));
        assert!(at_start.has_icon(&form, eye, Icon::Eye, Role::Text));
        let caret = at_end.name_input().caret.unwrap();
        assert!((caret.left() - (danger.left() - 8.0)).abs() <= 1.0);
    }

    #[test]
    fn given_disabled_input_when_used_then_no_change_and_the_reason_is_visible() {
        let mut form = Form::new("Muf fin", |input| input);
        form.focus_name();
        form.configure_name_input = |input| input.disabled_reason(Some(DISABLED_REASON));

        let frame = form.type_text("a");
        let input = frame.name_input();
        assert!(!input.has_focus() && !frame.shows_error());
        assert_eq!(frame.fill_of(input.rect), None);
        assert_eq!(frame.line_around(input.rect), None);
        let disabled = form.color(Role::TextDisabled);
        assert_eq!(frame.text_color("Muf fin"), Some(disabled));
        assert!(frame.text_color(DISABLED_REASON).is_some());
        assert!(frame.text_color(ERROR).is_none());
        let has_dashes = |frame: &FormFrame| {
            let mut shapes = frame.name_shapes.iter();
            shapes.any(|shape| {
                matches!(shape, Shape::Mesh(mesh) if mesh.calc_bounds() == frame.name_input().rect)
            })
        };
        assert!(has_dashes(&frame));

        let center = input.rect.center();
        form.click(center);
        let frame = form.type_text("a");
        assert!(!frame.name_input().has_focus());
        assert_eq!(frame.cursor, CursorIcon::Default);
        form.press_and_release(Key::Tab);
        form.type_text("b");
        assert_eq!([&form.name, &form.folder], ["Muf fin", "b"]);

        form.configure_name_input = |input| input;
        let frame = form.run(vec![]);
        assert!(!has_dashes(&frame));
        assert!(frame.shows_error());
    }

    #[test]
    fn given_disabled_input_before_an_enabled_one_when_tab_pressed_then_not_a_stop() {
        let mut form = Form::new("Muffin", |input| {
            input.disabled_reason(Some(DISABLED_REASON))
        });
        form.run(vec![]);
        form.press_and_release(Key::Tab);
        form.type_text("b");
        assert_eq!([&form.name, &form.folder], ["Muffin", "b"]);
    }

    #[test]
    fn given_disabled_password_when_eye_pressed_then_dots_stay() {
        let mut form = Form::new("Muffin", |input| {
            input
                .password()
                .search()
                .disabled_reason(Some(DISABLED_REASON))
        });
        let frame = form.run(vec![]);
        let (icon, eye) = (
            frame.name_input().icon.unwrap(),
            frame.name_input().eye.unwrap(),
        );

        let frame = form.click(eye.center());

        assert!(frame.text_color("••••••").is_some());
        assert_eq!(frame.fill_of(eye.expand(EYE_FILL_OUTSET)), None);
        assert!(frame.has_icon(&form, eye, Icon::Eye, Role::TextDisabled));
        assert!(frame.has_icon(&form, icon, Icon::Search, Role::TextDisabled));
        let line = eye.left_bottom() + vec2(0.0, 2.0);
        assert!(frame.has_dashed_line_at(line));
        form.configure_name_input = |input| input.password();
        assert!(!form.run(vec![]).has_dashed_line_at(line));
    }

    #[test]
    fn given_disabled_ui_when_used_then_disabled_input() {
        let mut form = Form::new("", |input| input.placeholder("muffin"));
        form.focus_name();
        form.is_ui_enabled = false;

        form.type_text("a");
        let center = form.run(vec![]).name_input().rect.center();
        form.click(center);
        let frame = form.type_text("a");

        assert_eq!(form.name, "");
        assert!(!frame.name_input().has_focus());
        assert_eq!(frame.fill_of(frame.name_input().rect), None);
        let disabled = form.color(Role::TextDisabled);
        assert_eq!(frame.text_color("muffin"), Some(disabled));
    }

    #[test]
    fn given_input_without_frame_when_focused_then_only_text_and_caret() {
        let mut form = Form::new("", |input| {
            input
                .size(Size::Launcher)
                .label_place(LabelPlace::Hidden)
                .search()
                .without_frame()
        });

        let frame = form.focus_name();

        let input = frame.name_input();
        assert_eq!(input.label, None);
        assert!(frame.visible_caret_color().is_some());
        assert_eq!(frame.fill_of(input.rect), None);
        assert_eq!(frame.line_around(input.rect), None);
        assert_eq!(frame.focus_ring(), None);
    }

    #[test]
    fn given_selected_text_when_shown_then_selection_color_behind_it() {
        let mut form = Form::new("Muffin", |input| input);
        form.focus_name();
        assert_eq!(form.run(vec![]).selection_rect(&form), None);
        let frame = form.select_all();
        let selection = frame.selection_rect(&form).unwrap();
        let rect = frame.name_input().rect;
        assert_eq!(selection.left(), text_area_of(rect).left());
        assert_eq!(selection.center().y, rect.center().y);
    }
}
