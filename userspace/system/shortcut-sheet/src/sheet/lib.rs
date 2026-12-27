//! The shortcut sheet of `docs/design/behaviors/keyboard.md`.

mod list;
mod rows;
#[cfg(test)]
mod tests;

use egui::{
    Context, Event, Key, Modifiers, Plugin, Pos2, RawInput, Rect, Stroke, StrokeKind, Ui,
    UiBuilder, pos2, vec2,
};
use egui_muffin::WindowCommand;
use list::List;
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::scrollbar::ScrollView;
use muffin_ui::controls::text_input::{LabelPlace, TextInput};
use muffin_ui::style::Appearance;
use muffin_ui::writing::TextKind;
use muffin_ui::{keys, probe, style, text};

const TITLE: &str = "Keyboard shortcuts";
const SEARCH: &str = "Search the shortcuts";

// The theme has no tokens for these widths. They come from `docs/design/mocks/shortcut-sheet.svg`.
const SEARCH_WIDTH: f32 = 240.0;
const KEYS_WIDTH: f32 = 216.0;

const BORDER_WIDTH: Length = Length::LineWindow;

/// Prepares `ctx` for [`expect_keyboard`]. Call this function before `style::apply`.
pub fn install_expected_keyboard(ctx: &Context) {
    ctx.add_plugin(ExpectedKeyboard::default());
}

/// The next frames show the sheet as a place that has the keyboard, for example with a
/// border and a caret in the accent. This continues until the compositor tells that the
/// sheet got or lost the keyboard, or until [`Sheet::reset`].
///
/// The compositor shows the first frame of the sheet before it gives the sheet the
/// keyboard. Thus call this function directly before the sheet appears. If not, the first
/// visible frame has a gray border.
pub fn expect_keyboard(ctx: &Context) {
    set_expected(ctx, true);
}

fn set_expected(ctx: &Context, is_expected: bool) {
    ctx.with_plugin(|keyboard: &mut ExpectedKeyboard| keyboard.is_expected = is_expected);
}

#[derive(Default)]
struct ExpectedKeyboard {
    is_expected: bool,
}

impl Plugin for ExpectedKeyboard {
    fn debug_name(&self) -> &'static str {
        "shortcut sheet keyboard"
    }

    fn input_hook(&mut self, _ctx: &Context, input: &mut RawInput) {
        let is_focus_event = |event: &Event| matches!(event, Event::WindowFocused(_));
        if input.events.iter().any(is_focus_event) {
            self.is_expected = false;
        }
        // The compositor shows the first frame of the sheet before it gives the sheet the
        // keyboard. That frame would have a gray border and a gray caret.
        input.focused |= self.is_expected;
    }
}

fn is_press(event: &Event) -> bool {
    matches!(
        event,
        Event::Key { pressed: true, .. }
            | Event::Text(_)
            | Event::Copy
            | Event::Cut
            | Event::Paste(_)
    )
}

pub struct Sheet {
    query: String,
    stage: Stage,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Stage {
    /// The next frame is empty. The search field thus forgets its state, for example the
    /// caret and the undo steps.
    #[default]
    Reset,
    /// The search field gets the focus.
    TakesFocus,
    /// The user can type.
    Ready,
}

impl Sheet {
    /// Prepares the sheet for its next use. Call this function after the sheet
    /// disappears.
    pub fn reset(&mut self, ctx: &Context) {
        *self = Self::default();
        // The sheet can disappear before it gets the keyboard. If the hidden sheet still
        // expected it, a caret that blinks would ask for frames.
        set_expected(ctx, false);
    }

    /// Tells if the search field got the focus after the last reset. Before that, keep
    /// the sheet hidden and draw the next frame.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.stage == Stage::Ready
    }

    /// Draws the sheet in all of `ui`. The first frame after the start or after
    /// [`Sheet::reset`] is empty. `commands` has the commands of the focused window.
    /// Returns `true` when the user presses `Esc`.
    pub fn show(&mut self, ui: &mut Ui, commands: &[WindowCommand]) -> bool {
        if self.stage == Stage::Reset {
            self.stage = Stage::TakesFocus;
            ui.ctx().request_repaint();
            return;
        }
        let ctx = ui.ctx().clone();
        let appearance = style::appearance(&ctx);
        let sheet = ui.max_rect();
        let border_width = appearance.length(BORDER_WIDTH);
        paint_surface(ui);
        probe::widget(&ctx, "sheet", sheet);

        let padding = appearance.length(Length::Space32);
        let header = Rect::from_min_max(
            sheet.min + vec2(padding, padding),
            pos2(
                sheet.right() - padding,
                sheet.top() + padding + appearance.length(Length::SizeRow),
            ),
        );
        let search_width = appearance.scale().round(SEARCH_WIDTH).min(header.width());
        let search_place = header.with_min_x(header.right() - search_width);
        let max_title_width =
            search_place.left() - header.left() - appearance.length(Length::Space16);
        show_title(ui, TITLE, TextStyle::Heading, header.min, max_title_width);
        let search = TextInput::new(SEARCH, &mut self.query)
            .label_place(LabelPlace::Hidden)
            .placeholder(SEARCH)
            .search()
            .width(search_width)
            .keep_text_after_esc()
            .show(&mut ui.new_child(UiBuilder::new().max_rect(search_place)));
        probe::widget(&ctx, "search", search.rect);

        let view = Rect::from_min_max(
            pos2(
                sheet.left() + border_width,
                header.bottom() + appearance.length(Length::Space16),
            ),
            sheet.max - vec2(border_width, border_width),
        );
        let is_first_full_frame = self.visibility.preparation() == Preparation::NeedsFocusInSearch;
        let should_scroll_to_top = search.response.changed() || is_first_full_frame;
        let list = List::new(&ctx, focused_window_commands, &self.query);
        let shown = ScrollView::vertical("shortcuts").show(
            &mut ui.new_child(UiBuilder::new().max_rect(view)),
            |ui| {
                if should_scroll_to_top {
                    let top = Rect::from_min_size(ui.cursor().min, vec2(1.0, 1.0));
                    ui.scroll_to_rect(top, None);
                }
                list.show(ui, header.x_range());
            },
        );
        probe::widget(&ctx, "shortcuts", shown.response.rect);

        let is_scrollable = shown.vertical.is_some();
        let is_list_focused = is_scrollable && keys::has_focus(&ctx, shown.response.id);
        if search.has_focus() {
            self.visibility.set_preparation(Preparation::Ready);
        } else if !is_list_focused {
            search.response.request_focus();
            ctx.request_repaint();
        }
        self.is_escape_pressed |= is_escape_pressed(ui);
    }
}

fn is_escape_pressed(ui: &Ui) -> bool {
    ui.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                    ..
                }
            )
        })
    })
}

fn paint_surface(ui: &Ui) {
    let ctx = ui.ctx();
    let appearance = style::appearance(ctx);
    ui.painter().rect(
        ui.max_rect(),
        appearance.corner_radius(),
        style::color(ctx, Role::Surface),
        Stroke::new(
            appearance.length(BORDER_WIDTH),
            style::color(ctx, Role::AccentBorder),
        ),
        StrokeKind::Inside,
    );
}

fn show_title(ui: &Ui, title: &str, style: TextStyle, min: Pos2, max_width: f32) -> Rect {
    let ctx = ui.ctx();
    let galley = text::cut_end(ctx, title, style, Role::Text, max_width);
    audit::record(ctx, || Record::Label {
        kind: TextKind::MenuView,
        text: title.to_owned(),
    });
    text::paint(ui.painter(), min, galley)
}
