use egui::{Align, Layout, Rect, Response, Ui, UiBuilder, Vec2};
use muffin_theme::{Length, Role, TextStyle};

use crate::audit::{self, Record};
use crate::controls::scrollbar::ScrollView;
use crate::writing::TextKind;
use crate::{style, text};

const MAX_PARAGRAPH_LINE_CHARACTERS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Padding {
    None,
    Space(Length),
}

impl Padding {
    const FORM: Self = Self::Space(Length::Space16);
    const TEXT: Self = Self::Space(Length::Space24);

    fn show(self, ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
        let space = match self {
            Self::None => return contents(ui),
            Self::Space(length) => Vec2::splat(style::appearance(ui.ctx()).length(length)),
        };
        let area = ui.available_rect_before_wrap();
        let min = area.min + space;
        let inner = Rect::from_min_max(min, (area.max - space).max(min));
        let builder = UiBuilder::new()
            .id_salt("padded")
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min));
        let mut inner_ui = ui.new_child(builder);
        contents(&mut inner_ui);
        let used = Rect::from_min_max(area.min, inner_ui.min_rect().max + space);
        ui.advance_cursor_after_rect(used);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ContentLayout {
    padding: Padding,
    is_scrollable: bool,
}

impl ContentLayout {
    pub const SCROLLABLE_FORM: Self = Self {
        padding: Padding::FORM,
        is_scrollable: true,
    };
    pub const SCROLLABLE_TEXT: Self = Self {
        padding: Padding::TEXT,
        is_scrollable: true,
    };

    pub fn show(self, ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
        if self.is_scrollable {
            ScrollView::vertical("content").show(ui, |ui| self.padding.show(ui, contents));
        } else {
            self.padding.show(ui, contents);
        }
    }
}

/// The kind of the content decides the padding around it.
pub struct Content<S> {
    show: fn(&mut S, &mut Ui),
    layout: ContentLayout,
}

impl<S> Content<S> {
    /// This is also the kind for a list.
    pub const fn form(show: fn(&mut S, &mut Ui)) -> Self {
        Self::new(show, Padding::FORM)
    }

    pub const fn text(show: fn(&mut S, &mut Ui)) -> Self {
        Self::new(show, Padding::TEXT)
    }

    pub const fn without_padding(show: fn(&mut S, &mut Ui)) -> Self {
        Self::new(show, Padding::None)
    }

    const fn new(show: fn(&mut S, &mut Ui), padding: Padding) -> Self {
        Self {
            show,
            layout: ContentLayout {
                padding,
                is_scrollable: false,
            },
        }
    }

    #[must_use]
    pub const fn scrollable(mut self) -> Self {
        self.layout.is_scrollable = true;
        self
    }

    pub(super) fn show(&self, ui: &mut Ui, app: &mut S) {
        self.layout.show(ui, |ui| (self.show)(app, ui));
    }
}

/// Shows normal text at the left. A line has a maximum of 80 characters, so the text does
/// not use the full width of a wide window.
pub fn paragraph(ui: &mut Ui, text: &str) -> Response {
    let mut job = text::job(ui.ctx(), text, TextStyle::Body, Role::Text);
    job.wrap.max_width = ui.available_width();
    loop {
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
        let first_excess_glyph_x = galley
            .rows
            .iter()
            .filter_map(|row| row.glyphs.get(MAX_PARAGRAPH_LINE_CHARACTERS))
            .map(|glyph| glyph.pos.x)
            .reduce(f32::min);
        match first_excess_glyph_x {
            // egui lets a line go a little past the width. Without the smaller width, the
            // next step can find the same glyph again, and the loop does not end.
            Some(x) => job.wrap.max_width = x.min(job.wrap.max_width - 1.0),
            None => return ui.label(galley),
        }
    }
}

/// Shows the sentence of a view without contents. The sentence says why the view is empty
/// and what the user can do. A [`List`](crate::controls::list::List) shows such a sentence
/// itself.
pub fn empty_view(ui: &mut Ui, sentence: &str) -> Response {
    let ctx = ui.ctx().clone();
    audit::record(&ctx, || Record::Label {
        kind: TextKind::Message,
        text: sentence.to_owned(),
    });
    ui.label(text::job(&ctx, sentence, TextStyle::Body, Role::TextMuted))
}
