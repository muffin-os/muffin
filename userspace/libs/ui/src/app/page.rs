use egui::{Align, Layout, Rect, Ui, UiKind};
use muffin_theme::{Length, Role, TextStyle};

use super::areas::{FreeSpace, area_ui, paint_and_probe_area, show_top_bar};
use super::content::{ContentLayout, paragraph};
use crate::controls::button::Button;
use crate::{fonts, probe, style, text};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum View {
    #[default]
    Document,
    Page(Page),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Settings,
    About,
}

pub(super) struct PageOutput {
    pub is_back_activated: bool,
}

impl Page {
    fn heading(self, application: &str) -> String {
        match self {
            Self::Settings => "Settings".to_owned(),
            Self::About => format!("About {application}"),
        }
    }

    const fn content_layout(self) -> ContentLayout {
        match self {
            Self::Settings => ContentLayout::SCROLLABLE_FORM,
            Self::About => ContentLayout::SCROLLABLE_TEXT,
        }
    }

    pub fn show(
        self,
        ui: &mut Ui,
        area: Rect,
        application: &str,
        contents: impl FnOnce(&mut Ui),
    ) -> PageOutput {
        let appearance = style::appearance(ui.ctx());
        let mut free = FreeSpace::new(area, &appearance);

        let header = free.take_row_at_top(Length::SizeRowLarge);
        let back = show_top_bar(ui, "page-header", header, |ui| {
            Button::standard("Back").show(ui)
        });
        probe::widget(ui.ctx(), "back", back.response.rect);

        let below = free.rect();
        paint_and_probe_area(ui, "content", below, Role::Surface, None);
        let heading = self.heading(application);
        let column = Layout::top_down(Align::Min);
        let mut page_ui = area_ui(ui, &heading, UiKind::CentralPanel, below, below, column);
        self.content_layout().show(&mut page_ui, |ui| {
            ui.label(text::job(ui.ctx(), heading, TextStyle::Heading, Role::Text));
            contents(ui);
        });
        PageOutput {
            is_back_activated: back.is_activated,
        }
    }
}

pub(super) fn show_about(ui: &mut Ui, application: &str) {
    paragraph(ui, &format!("{application} is an application of muffin."));
    paragraph(
        ui,
        "muffin contains the typefaces Inter and JetBrains Mono. Their licenses are below.",
    );
    for typeface in &fonts::EMBEDDED_TYPEFACES {
        let title = format!("License of {}", typeface.family);
        ui.label(text::job(ui.ctx(), title, TextStyle::Title, Role::Text));
        paragraph(ui, typeface.license);
    }
}
