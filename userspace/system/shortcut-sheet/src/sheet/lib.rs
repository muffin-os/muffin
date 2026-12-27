//! The shortcut sheet of `docs/design/behaviors/keyboard.md`.

mod list;
mod rows;
#[cfg(test)]
mod tests;

use std::mem;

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

// The program can be slow, so the events of one use of the sheet can arrive after the sheet
// disappeared, or while it appears again. Without this filter, these letters are in the search of
// the next use.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PressFilter {
    #[default]
    AcceptsAll,
    IgnoresAll,
    IgnoresUntilKeyboardArrives,
}

#[derive(Default)]
struct Keyboard {
    is_expected: bool,
    press_filter: PressFilter,
}

impl Keyboard {
    fn set_expected(ctx: &Context, is_expected: bool) {
        ctx.with_plugin(|keyboard: &mut Self| keyboard.is_expected = is_expected);
    }

    fn set_press_filter(ctx: &Context, press_filter: PressFilter) {
        ctx.with_plugin(|keyboard: &mut Self| keyboard.press_filter = press_filter);
    }
}

impl Plugin for Keyboard {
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
        input.events.retain(|event| {
            if self.press_filter == PressFilter::IgnoresUntilKeyboardArrives
                && *event == Event::WindowFocused(true)
            {
                self.press_filter = PressFilter::AcceptsAll;
            }
            self.press_filter == PressFilter::AcceptsAll || !is_press_or_text(event)
        });
    }
}

fn is_press_or_text(event: &Event) -> bool {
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
    visibility: Visibility,
    is_escape_pressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Visibility {
    Hidden {
        preparation: Preparation,
        should_appear: bool,
    },
    Visible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preparation {
    // egui forgets the caret and the undo steps of a text input that is absent in one frame.
    NeedsEmptyFrame,
    NeedsFocusInSearch,
    Ready,
}

impl Visibility {
    const UNPREPARED: Self = Self::Hidden {
        preparation: Preparation::NeedsEmptyFrame,
        should_appear: false,
    };

    const fn preparation(self) -> Preparation {
        match self {
            Self::Hidden { preparation, .. } => preparation,
            Self::Visible => Preparation::Ready,
        }
    }

    const fn is_ready_to_appear(self) -> bool {
        matches!(
            self,
            Self::Hidden {
                preparation: Preparation::Ready,
                should_appear: true,
            }
        )
    }

    const fn set_preparation(&mut self, new: Preparation) {
        if let Self::Hidden { preparation, .. } = self {
            *preparation = new;
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SurfaceState {
    pub is_visible: bool,
    pub was_called_since_last_frame: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceChange {
    Show,
    Hide,
}

impl Sheet {
    /// Also gives `ctx` the appearance. The program must not do this before it makes the sheet.
    #[must_use]
    pub fn new(ctx: &Context, appearance: Appearance) -> Self {
        // The plugins get the input in the order in which we add them. `Keyboard` changes the
        // focus from which the plugin of `style::apply` selects the colors, so it comes first.
        ctx.add_plugin(Keyboard::default());
        style::apply(ctx, appearance);
        Self {
            query: String::new(),
            visibility: Visibility::UNPREPARED,
            is_escape_pressed: false,
        }
    }

    /// Returns the change that the program must do to the surface before the next frame. Call
    /// this function after each frame.
    ///
    /// The hidden sheet appears after a call of the user, and the visible sheet disappears after a
    /// call or after `Esc`. When `Esc` and a call come in one frame, the sheet disappears and then
    /// appears again. It can need some frames before it appears.
    #[must_use = "the program shows or hides the surface"]
    pub fn finish_frame(&mut self, ctx: &Context, surface: SurfaceState) -> Option<SurfaceChange> {
        let is_closed_by_escape = mem::take(&mut self.is_escape_pressed);
        let stays_visible = surface.is_visible && !is_closed_by_escape;
        if stays_visible && !surface.was_called_since_last_frame {
            if self.visibility != Visibility::Visible {
                self.visibility = Visibility::Visible;
                Keyboard::set_press_filter(ctx, PressFilter::IgnoresUntilKeyboardArrives);
            }
            return None;
        }

        // The compositor can also hide the sheet.
        if surface.is_visible || self.visibility == Visibility::Visible {
            self.reset(ctx);
        }
        Keyboard::set_press_filter(ctx, PressFilter::IgnoresAll);
        if let Visibility::Hidden { should_appear, .. } = &mut self.visibility {
            *should_appear |= surface.was_called_since_last_frame && !stays_visible;
        }

        if surface.is_visible {
            return Some(SurfaceChange::Hide);
        }
        if !self.visibility.is_ready_to_appear() {
            return None;
        }
        self.visibility = Visibility::Hidden {
            preparation: Preparation::Ready,
            should_appear: false,
        };
        Keyboard::set_expected(ctx, true);
        Some(SurfaceChange::Show)
    }

    fn reset(&mut self, ctx: &Context) {
        self.query.clear();
        self.visibility = Visibility::UNPREPARED;
        // The sheet can disappear before it gets the keyboard. A caret that blinks in the hidden
        // sheet would then ask for frames.
        Keyboard::set_expected(ctx, false);
    }

    pub fn show(&mut self, ui: &mut Ui, focused_window_commands: &[WindowCommand]) {
        if self.visibility.preparation() == Preparation::NeedsEmptyFrame {
            self.visibility
                .set_preparation(Preparation::NeedsFocusInSearch);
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
