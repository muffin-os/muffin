//! The dialog of `docs/design/components/dialog.md`. It asks a question or shows
//! a short form inside the window that owns it.
//!
//! The program calls [`Dialog::show`] in each frame in which the dialog is open.
//! After [`Answer::Cancel`], it stops the calls. After [`Answer::Confirm`], it does
//! the command. When the command ends, it calls [`close`] and stops the calls.
//!
//! ```ignore
//! if let Some(name) = &mut self.export {
//!     let reason = name.is_empty().then_some("Give the note a name.");
//!     let answer = Dialog::primary("Export the note", "Export")
//!         .action_disabled_reason(reason)
//!         .show(ui, content_area, |ui| {
//!             TextInput::new("Name", name).show(ui);
//!         })
//!         .answer();
//!     if answer == Some(Answer::Confirm) {
//!         export(name);
//!         dialog::close(ui.ctx());
//!     }
//!     if answer.is_some() {
//!         self.export = None;
//!     }
//! }
//! ```

use std::sync::Arc;

use egui::layers::ShapeIdx;
use egui::{
    Align, Context, CornerRadius, Event, Galley, Id, IdSalt, InnerResponse, Layout, Painter, Pos2,
    Rangef, Rect, Shape, StrokeKind, Ui, UiBuilder, Vec2, WidgetRect, pos2, vec2,
};
use muffin_theme::{Length, Role, TextStyle};

use crate::audit::{self, Record};
use crate::controls::button::{Button, DisabledReason};
use crate::controls::progress_bar::{Progress, ProgressBar, Work};
use crate::controls::scrollbar::{self, ScrollView, ScrollbarOutput};
use crate::icons::{self, Icon};
use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use crate::states::Interaction;
use crate::style::Appearance;
use crate::writing::TextKind;
use crate::{focus_ring, keys, probe, style, text};

const PROBE_NAME: &str = "dialog";

const CANCEL: &str = "Cancel";

const MAX_REASON_LINES_BESIDE_BUTTONS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The user activated the button that names the action. The dialog stays open
    /// until the program calls [`close`] or stops the calls of [`Dialog::show`].
    Confirm,
    /// The user activated `Cancel` or pressed `Esc`, and the dialog is closed. If the
    /// command of the dialog runs, the program stops it.
    Cancel,
}

#[derive(Debug, Clone, Copy)]
pub struct RunningCommand<'a> {
    /// The value of [`Work::start`] from the frame of [`Answer::Confirm`].
    pub work: Work,
    pub progress: Progress,
    /// One sentence that says what the command does, for example `muffin exports
    /// the note.` It is also the reason why the user cannot start the command again.
    pub message: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Primary,
    Danger,
}

#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the dialog to the window"]
pub struct Dialog<'a> {
    kind: Kind,
    title: &'a str,
    action_label: &'a str,
    text: Option<&'a str>,
    action_disabled_reason: Option<&'a str>,
    running: Option<RunningCommand<'a>>,
}

#[derive(Debug, Clone)]
#[must_use = "the program does the command of the dialog and stops the calls of `show`"]
#[expect(
    clippy::large_enum_variant,
    reason = "one value exists for one frame, on the stack"
)]
pub enum DialogOutput<R> {
    Shown(ShownDialog<R>),
    ClosedByEsc,
    /// A window shows only one dialog, and it already shows one in this frame or a
    /// different one is open.
    BlockedByOpenDialog,
}

impl<R> DialogOutput<R> {
    pub fn answer(&self) -> Option<Answer> {
        match self {
            Self::Shown(shown) => shown.buttons.answer(),
            Self::ClosedByEsc => Some(Answer::Cancel),
            Self::BlockedByOpenDialog => None,
        }
    }

    pub fn shown(&self) -> Option<&ShownDialog<R>> {
        match self {
            Self::Shown(shown) => Some(shown),
            Self::ClosedByEsc | Self::BlockedByOpenDialog => None,
        }
    }

    pub fn into_shown(self) -> Option<ShownDialog<R>> {
        match self {
            Self::Shown(shown) => Some(shown),
            Self::ClosedByEsc | Self::BlockedByOpenDialog => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShownDialog<R> {
    pub rect: Rect,
    pub body: ShownBody<R>,
    pub status: ShownStatus,
    pub buttons: DialogButtons,
}

/// The part of a dialog that tells why the action button is disabled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShownStatus {
    /// The button is enabled, or its command runs for less than the time
    /// `time.progress-delay`.
    Nothing,
    DisabledReason(Rect),
    RunningCommand {
        progress_bar: Rect,
        message: Rect,
    },
}

impl ShownStatus {
    pub const fn progress_bar(self) -> Option<Rect> {
        match self {
            Self::RunningCommand { progress_bar, .. } => Some(progress_bar),
            Self::Nothing | Self::DisabledReason(_) => None,
        }
    }

    /// The place of the reason or of [`RunningCommand::message`].
    pub const fn text(self) -> Option<Rect> {
        match self {
            Self::DisabledReason(text) | Self::RunningCommand { message: text, .. } => Some(text),
            Self::Nothing => None,
        }
    }
}

/// The part of a dialog above its buttons. Its contents can scroll, so the places in it
/// can be partly or fully hidden.
#[derive(Debug, Clone)]
pub struct ShownBody<R> {
    pub inner: R,
    pub title: ShownTitle,
    pub text: Option<Rect>,
    /// `None` when the user sees all of the text and the contents.
    pub scrollbar: Option<ScrollbarOutput>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShownTitle {
    pub text: Rect,
    /// `None` in a dialog without a danger button.
    pub warning_icon: Option<Rect>,
}

#[derive(Debug, Clone)]
pub struct DialogButtons {
    pub action: Interaction,
    pub cancel: Interaction,
}

impl DialogButtons {
    const fn answer(&self) -> Option<Answer> {
        if self.cancel.is_activated {
            Some(Answer::Cancel)
        } else if self.action.is_activated {
            Some(Answer::Confirm)
        } else {
            None
        }
    }
}

impl<'a> Dialog<'a> {
    /// A dialog for a command that the user can start with `Enter`.
    ///
    /// `title` is a statement or a question that says what occurs. It is also the
    /// identity of the dialog, so do not change it while the dialog is open.
    ///
    /// When the dialog opens, the first control of the contents that is visible and
    /// enabled has the focus. If the dialog cuts off a part of that control, the
    /// contents scroll to it. If the contents have no such control, the view with the
    /// text has it if it is visible and scrolls, or else the primary button. If that
    /// button is disabled, `Cancel` has the focus. If the contents request the focus for
    /// a control, that control has it. Request it when the contents start with a list
    /// or with a scroll view of their own. If the window has no space for the contents but
    /// shows the buttons, a button has the focus.
    ///
    /// The contents also scroll when a new size of the window hides a part of the
    /// control with the focus. They do not scroll below a mouse button that is down, or
    /// after the user moved all of the control out of the view with the wheel. The next
    /// press of a key that is not a modifier key then shows the control that has the
    /// focus. If the user presses a control that is partly hidden and that gets the focus,
    /// the contents scroll to it after the release. This paragraph does not apply to a
    /// list, which scrolls to its current row itself after a key that it uses.
    pub const fn primary(title: &'a str, action: &'a str) -> Self {
        Self::new(Kind::Primary, title, action)
    }

    /// A dialog for a command that the user cannot undo. It has a warning icon and a
    /// danger button. The focus starts on `Cancel`, and `Enter` has no effect.
    ///
    /// `title` is the identity of the dialog, as for [`Self::primary`].
    pub const fn danger(title: &'a str, action_label: &'a str) -> Self {
        Self::new(Kind::Danger, title, action_label)
    }

    const fn new(kind: Kind, title: &'a str, action_label: &'a str) -> Self {
        Self {
            kind,
            title,
            action_label,
            text: None,
            action_disabled_reason: None,
            running: None,
        }
    }

    /// Adds full sentences between the title and the contents.
    pub const fn text(mut self, text: &'a str) -> Self {
        self.text = Some(text);
        self
    }

    /// Disables the button that starts the command when there is a reason, for
    /// example because a text of the form is not valid. The reason is one short
    /// sentence, which the dialog shows near the buttons.
    pub const fn action_disabled_reason(mut self, reason: Option<&'a str>) -> Self {
        self.action_disabled_reason = reason;
        self
    }

    /// Disables the button that starts the command while `command` runs. If the command
    /// takes longer than the time `time.progress-delay`, the dialog also shows a
    /// progress bar and [`RunningCommand::message`].
    pub const fn running(mut self, command: Option<RunningCommand<'a>>) -> Self {
        self.running = command;
        self
    }

    /// Shows the dialog at the top of `content_area`, which is the part of the
    /// window below the menu row. `contents` adds the controls of the form. For a
    /// control without a label of its own, use [`form_row`].
    ///
    /// Call the function after the program adds the controls of the window. They
    /// get no input while the dialog is open. When the dialog closes, the control
    /// that had the focus before gets it again.
    ///
    /// When a dialog of [`Self::primary`] opens, the first control of `contents` that
    /// is visible and enabled gets the focus. If `contents` starts with a list or with
    /// a scroll view of its own, request the focus for the control that must have it.
    ///
    /// egui can call `contents` two times for one frame, as
    /// [`ScrollView::show`] describes.
    pub fn show<R>(
        self,
        ui: &Ui,
        content_area: Rect,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> DialogOutput<R> {
        let ctx = ui.ctx();
        let id = Id::unique("dialog").with(self.title);
        let Some(open) = OpenDialog::enter(ctx, id) else {
            return DialogOutput::BlockedByOpenDialog;
        };
        let largest = largest_rect(&style::appearance(ctx), content_area);
        let overlay = Overlay {
            id,
            name: PROBE_NAME,
            kind: OverlayKind::Dialog,
            place: OverlayPlace::TopLeftAt(largest.min),
            // The host needs the size before the height of the contents is known. We give
            // it the largest size, and only the used part gets a fill and a border.
            size: largest.size(),
        };
        let shown = OverlayHost::show(ui, overlay, |ui| self.draw(ui, open.focus, contents));
        let output = shown.map_or(DialogOutput::ClosedByEsc, DialogOutput::Shown);
        if output.answer() == Some(Answer::Cancel) {
            close(ctx);
        }
        output
    }

    fn draw<R>(
        &self,
        ui: &mut Ui,
        focus: DialogFocus,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> ShownDialog<R> {
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        ui.shrink_clip_rect(area);
        let fill = ui.painter().add(Shape::Noop);

        let places = FixedPlaces::new(&style::appearance(&ctx), area);
        let footer = self.lay_out_footer(&ctx, places.column_x.span());
        let body = self.show_body(ui, &places, &footer, focus, contents);
        let status = self.show_status(ui, &places, &footer, body.bottom);
        let footer_top = places.footer_top(body.bottom, &footer);
        let row = footer.buttons_row(places.column_x, footer_top);
        let buttons = self.show_buttons(ui, row, &footer);

        let bottom = row.bottom() + places.padding;
        let rect = area.with_max_y(bottom.min(area.bottom()));
        paint_fill_and_border(ui.painter(), rect, fill, places.border_width);
        // `OverlayHost` gave the largest rectangle to the probe, but a UI test needs the
        // part that the user sees.
        probe::widget(&ctx, PROBE_NAME, rect);

        self.record_texts(&ctx);
        self.place_focus(ui, focus, &body.focus, &buttons);
        ShownDialog {
            rect,
            body: body.shown,
            status,
            buttons,
        }
    }

    fn show_body<R>(
        &self,
        ui: &mut Ui,
        places: &FixedPlaces,
        footer: &Footer,
        focus: DialogFocus,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> AddedBody<R> {
        let ctx = ui.ctx().clone();
        let appearance = style::appearance(&ctx);
        let ring = focus_ring::outset(&ctx);
        let gap = appearance.length(Length::Space8);
        let max_bottom = places.max_body_bottom(footer);

        let title = self.lay_out_title(&ctx, places.column_x.span());
        let below_title = places.title_top + title.height() + gap;
        // In a very low window, a title that stays at its place leaves less space than one
        // row for the text. There the title scrolls together with the text.
        let has_fixed_title = below_title + appearance.length(Length::SizeRow) <= max_bottom;
        let (body_top, fixed_title) = if has_fixed_title {
            (
                below_title,
                Some(title.paint(ui.painter(), places.title_min())),
            )
        } else {
            (places.title_top, None)
        };

        // A view that is only as large as its contents cuts off the focus ring of a control
        // at its edge. Thus the view is larger than the contents by the width of the ring.
        let view_top = body_top - ring;
        let space =
            Rect::from_x_y_ranges(places.view_x, view_top..=(max_bottom + ring).max(view_top));
        let mut view_ui = ui.new_child(UiBuilder::new().id_salt("body").max_rect(space));
        let view = ScrollView::vertical("view")
            .shrink_to_contents()
            .show(&mut view_ui, |ui| {
                let view = ui.max_rect();
                let column_x = places.column_x_until(view.right() - ring);
                let mut top = view.top() + ring;
                let title = fixed_title.unwrap_or_else(|| {
                    let title = self.lay_out_title(ui.ctx(), column_x.span());
                    let shown = title.paint(ui.painter(), pos2(column_x.min, top));
                    top += title.height() + gap;
                    shown
                });
                let place = Rect::from_x_y_ranges(column_x, top..=view.bottom().max(top));
                let added = self.add_text_and_contents(ui, place, contents);
                ui.expand_to_include_rect(added.response.rect.expand(ring));

                let last_focused = match focus {
                    DialogFocus::NotGiven => {
                        // The view keeps its offset after the dialog closes, but a dialog
                        // that opens again must start at its top.
                        let top = Rect::from_min_size(view.min, Vec2::ZERO);
                        ui.scroll_to_rect(top, Some(Align::Min));
                        None
                    }
                    DialogFocus::Given { last_control } => last_control,
                };
                let focused_control = measure_and_show_focused_control(ui, last_focused);
                (title, added.inner, focused_control, first_focusable(ui))
            });
        let (title, (text, inner), focused_control, first_focusable) = view.inner;
        let is_view_focusable =
            view.vertical.is_some() && view.response.interact_rect.is_positive();
        AddedBody {
            shown: ShownBody {
                inner,
                title,
                text,
                scrollbar: view.vertical,
            },
            // egui rounds the size of the contents only to a part of a point, so we
            // round the bottom to display pixels.
            bottom: appearance.scale().round(view.response.rect.bottom() - ring),
            focus: BodyFocus {
                first_focusable: first_focusable
                    .or_else(|| is_view_focusable.then_some(view.response.id)),
                focused_control,
            },
        }
    }

    fn add_text_and_contents<R>(
        &self,
        ui: &mut Ui,
        place: Rect,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<(Option<Rect>, R)> {
        let builder = UiBuilder::new().id_salt("contents").max_rect(place);
        ui.scope_builder(builder, |ui| {
            let appearance = style::appearance(ui.ctx());
            ui.spacing_mut().item_spacing = vec2(
                appearance.length(Length::Space8),
                appearance.length(Length::Space16),
            );
            let text = self.text.map(|content| {
                let job = text::job(ui.ctx(), content, TextStyle::Body, Role::Text);
                ui.label(job).rect
            });
            (text, contents(ui))
        })
    }

    fn show_status(
        &self,
        ui: &mut Ui,
        places: &FixedPlaces,
        footer: &Footer,
        body_bottom: f32,
    ) -> ShownStatus {
        let Some(reason) = &footer.reason else {
            return ShownStatus::Nothing;
        };
        let footer_min = pos2(places.column_x.min, places.footer_top(body_bottom, footer));
        let paint_reason = |painter: &Painter| reason.paint(painter, footer_min);
        let Some(command) = self.running else {
            return ShownStatus::DisabledReason(paint_reason(ui.painter()));
        };
        let place = places.progress_bar_place(&style::appearance(ui.ctx()), body_bottom);
        match command.show_progress_bar(ui, place, self.action_label) {
            Some(progress_bar) => ShownStatus::RunningCommand {
                progress_bar,
                message: paint_reason(ui.painter()),
            },
            None => ShownStatus::Nothing,
        }
    }

    fn show_buttons(&self, ui: &mut Ui, row: Rect, footer: &Footer) -> DialogButtons {
        let ctx = ui.ctx().clone();
        let button_ui = |ui: &mut Ui, place| {
            ui.new_child(
                UiBuilder::new()
                    .id_salt("buttons")
                    .max_rect(place)
                    .layout(Layout::right_to_left(Align::Min)),
            )
        };

        let mut action_ui = button_ui(ui, footer.action_button_place(row));
        let reason = self.current_disabled_reason();
        let action_salt = "action";
        let action_id = action_ui.make_persistent_id(IdSalt::new(action_salt));
        let action_loses_focus = reason.is_some() && keys::has_focus(&ctx, action_id);
        let action = self
            .action_button()
            .id_salt(action_salt)
            .disabled_reason(reason.map(DisabledReason::NextToButton))
            .show(&mut action_ui);

        let place = footer.cancel_button_place(row, action.response.rect);
        let cancel = Button::standard(CANCEL)
            .id_salt("cancel")
            .show(&mut button_ui(ui, place));
        if action_loses_focus {
            give_focus(&ctx, cancel.response.id);
        }
        DialogButtons { action, cancel }
    }

    const fn action_button(&self) -> Button<'a> {
        match self.kind {
            Kind::Primary => Button::primary(self.action_label),
            Kind::Danger => Button::danger(self.action_label),
        }
    }

    fn current_disabled_reason(&self) -> Option<&'a str> {
        self.running
            .map(|command| command.message)
            .or(self.action_disabled_reason)
    }

    fn first_focus_button(&self, buttons: &DialogButtons) -> Id {
        let button = match self.kind {
            Kind::Primary if self.current_disabled_reason().is_none() => &buttons.action,
            Kind::Primary | Kind::Danger => &buttons.cancel,
        };
        button.response.id
    }

    fn place_focus(&self, ui: &Ui, focus: DialogFocus, body: &BodyFocus, buttons: &DialogButtons) {
        let ctx = ui.ctx();
        match focus {
            DialogFocus::NotGiven if ctx.will_discard() => {}
            DialogFocus::NotGiven => {
                self.give_first_focus(ui, body.first_focusable, buttons);
                OpenDialog::note_focus_given(ctx, body.focused_control);
            }
            DialogFocus::Given { .. } => {
                OpenDialog::note_focus_given(ctx, body.focused_control);
                // A window can become so low that the dialog has no space for its contents.
                let first_focus_button = self.first_focus_button(buttons);
                if is_focus_cut_off(ui) && !keys::is_cut_off(ctx, first_focus_button) {
                    give_focus(ctx, first_focus_button);
                }
            }
        }
        if self.running.is_some()
            && ctx.memory(|memory| memory.focused().is_none())
            && OverlayHost::is_top(ctx, ui.layer_id())
        {
            // The program can disable the control with the focus while the command runs. The
            // user must still be able to stop the command with `Space`.
            give_focus(ctx, buttons.cancel.response.id);
        }
    }

    fn give_first_focus(&self, ui: &Ui, first_focusable: Option<Id>, buttons: &DialogButtons) {
        let ctx = ui.ctx();
        // The contents can request the focus for a control that they add later, so egui can
        // know no control for the focus. The command search can still have the focus in the
        // frame in which its command opens the dialog.
        let contents_requested_focus = ctx
            .memory(|memory| memory.focused())
            .map(|focus| ctx.read_response(focus))
            .is_some_and(|control| control.is_none_or(|control| control.layer_id == ui.layer_id()));
        let first_focus_button = self.first_focus_button(buttons);
        match self.kind {
            Kind::Danger => give_focus(ctx, first_focus_button),
            Kind::Primary if contents_requested_focus => {}
            Kind::Primary => give_focus(ctx, first_focusable.unwrap_or(first_focus_button)),
        }
    }

    fn record_texts(&self, ctx: &Context) {
        audit::record(ctx, || Record::Label {
            kind: TextKind::DialogTitle,
            text: self.title.to_owned(),
        });
        for message in [self.text, self.current_disabled_reason()]
            .into_iter()
            .flatten()
        {
            audit::record(ctx, || Record::Label {
                kind: TextKind::Message,
                text: message.to_owned(),
            });
        }
    }

    fn lay_out_title(&self, ctx: &Context, width: f32) -> Title {
        let warning_icon =
            (self.kind == Kind::Danger).then(|| WarningIcon::new(&style::appearance(ctx)));
        let text_width = width - width_before_title_text(warning_icon.as_ref());
        let mut job = text::job(ctx, self.title, TextStyle::Title, Role::Text);
        job.wrap.max_width = text_width.max(0.0);
        Title {
            galley: ctx.fonts_mut(|fonts| fonts.layout_job(job)),
            warning_icon,
        }
    }

    fn lay_out_footer(&self, ctx: &Context, width: f32) -> Footer {
        let appearance = style::appearance(ctx);
        let gap = appearance.length(Length::Space8);
        let buttons_height = appearance.length(Length::SizeRow);
        let cancel_width = Button::standard(CANCEL).width_with_full_label(ctx);
        let reason = self.current_disabled_reason().map(|reason| {
            let lay_out = |width: f32| {
                let mut job = text::job(ctx, reason, TextStyle::Caption, Role::TextMuted);
                job.wrap.max_width = width.max(0.0);
                ctx.fonts_mut(|fonts| fonts.layout_job(job))
            };
            let action_width = self.action_button().width_with_full_label(ctx);
            let beside = lay_out(width - cancel_width - action_width - 2.0 * gap);
            if beside.rows.len() <= MAX_REASON_LINES_BESIDE_BUTTONS {
                let space = buttons_height - beside.size().y;
                FooterReason::BesideButtons {
                    top_in_footer: appearance.scale().round(space / 2.0),
                    text: beside,
                }
            } else {
                FooterReason::AboveButtons(lay_out(width))
            }
        });
        Footer {
            reason,
            gap,
            buttons_height,
            cancel_width,
        }
    }
}

/// Closes the open dialog of the window at the end of this frame. Call this
/// function in the frame in which the command of the dialog ends, and do not show
/// the dialog in the next frame. Without this call, a key that the user presses
/// immediately after the command can go to no control.
///
/// The function does nothing if no dialog is open. [`Answer::Cancel`] does not
/// need this call.
pub fn close(ctx: &Context) {
    let key = OpenDialog::key();
    if let Some(open) = ctx.data(|data| data.get_temp::<OpenDialog>(key)) {
        ctx.data_mut(|data| data.remove::<OpenDialog>(key));
        OverlayHost::close(ctx, open.id);
    }
}

/// Adds a label, and below it the control that `contents` adds. Use the function for a
/// control without a label of its own, for example a group of radio buttons.
pub fn form_row<R>(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        let ctx = ui.ctx().clone();
        let appearance = style::appearance(&ctx);
        ui.spacing_mut().item_spacing.y = appearance.length(Length::Space4);
        let width = ui.available_width();
        ui.label(text::cut_end(
            &ctx,
            label,
            TextStyle::Caption,
            Role::TextMuted,
            width,
        ));
        ui.spacing_mut().item_spacing.y = appearance.length(Length::Space8);
        contents(ui)
    })
    .inner
}

impl RunningCommand<'_> {
    fn show_progress_bar(self, ui: &mut Ui, place: Rect, label: &str) -> Option<Rect> {
        let mut ui = ui.new_child(UiBuilder::new().id_salt("progress").max_rect(place));
        let shown = self
            .work
            .show(&mut ui, ProgressBar::new(label, self.progress))?;
        Some(shown.response.rect)
    }
}

#[derive(Debug, Clone, Copy)]
struct OpenDialog {
    id: Id,
    last_shown_pass_nr: u64,
    focus: DialogFocus,
}

#[derive(Debug, Clone, Copy)]
enum DialogFocus {
    NotGiven,
    Given {
        last_control: Option<FocusedControl>,
    },
}

impl OpenDialog {
    fn key() -> Id {
        Id::unique("open dialog")
    }

    fn enter(ctx: &Context, id: Id) -> Option<Self> {
        let pass_nr = ctx.cumulative_pass_nr();
        ctx.data_mut(|data| {
            let last = data
                .get_temp::<Self>(Self::key())
                // The program can stop its calls of `show` without a call of `close`.
                .filter(|last| last.last_shown_pass_nr + 1 >= pass_nr);
            if last.is_some_and(|last| last.id != id || last.last_shown_pass_nr == pass_nr) {
                return None;
            }
            let open = Self {
                id,
                last_shown_pass_nr: pass_nr,
                focus: last.map_or(DialogFocus::NotGiven, |last| last.focus),
            };
            data.insert_temp(Self::key(), open);
            Some(open)
        })
    }

    fn note_focus_given(ctx: &Context, last_control: Option<FocusedControl>) {
        ctx.data_mut(|data| {
            // The contents can call `close`, and the dialog must then stay closed.
            if let Some(open) = data.get_temp::<Self>(Self::key()) {
                let focus = DialogFocus::Given { last_control };
                data.insert_temp(Self::key(), Self { focus, ..open });
            }
        });
    }
}

#[derive(Debug, Clone, Copy)]
struct FocusedControl {
    id: Id,
    y_in_contents: Rangef,
    view_height: f32,
    view: ViewPosition,
}

#[derive(Debug, Clone, Copy)]
enum ViewPosition {
    ScrollsToControl,
    At {
        top_in_contents: f32,
        has_shown_control: bool,
    },
}

impl ViewPosition {
    const fn has_shown_control(self) -> bool {
        match self {
            Self::ScrollsToControl => true,
            Self::At {
                has_shown_control, ..
            } => has_shown_control,
        }
    }

    const fn with_shown_control(self) -> Self {
        match self {
            Self::ScrollsToControl => Self::ScrollsToControl,
            Self::At {
                top_in_contents, ..
            } => Self::At {
                top_in_contents,
                has_shown_control: true,
            },
        }
    }

    fn has_shown_control_at(self, view_top_in_contents: f32, tolerance: f32) -> bool {
        match self {
            Self::ScrollsToControl => true,
            Self::At {
                top_in_contents,
                has_shown_control,
            } => has_shown_control && (view_top_in_contents - top_in_contents).abs() <= tolerance,
        }
    }
}

impl FocusedControl {
    fn measure(contents: &Ui, control: &WidgetRect, last: Option<&Self>, tolerance: f32) -> Self {
        let view = contents.clip_rect();
        let rect = control.rect;
        let contents_top = contents.max_rect().top();
        let view_top_in_contents = view.top() - contents_top;
        // In a very low view, only the space around the control can be visible after a scroll
        // to it. Thus a control that was shown stays shown until the contents move.
        let was_shown = last.is_some_and(|last| {
            last.view
                .has_shown_control_at(view_top_in_contents, tolerance)
        });
        Self {
            id: control.id,
            y_in_contents: Rangef::new(rect.top() - contents_top, rect.bottom() - contents_top),
            view_height: view.height(),
            view: ViewPosition::At {
                top_in_contents: view_top_in_contents,
                has_shown_control: was_shown || view.intersect(rect).is_positive(),
            },
        }
    }

    fn has_moved_from_shown_place(&self, last: &Self, tolerance: f32) -> bool {
        last.view.has_shown_control()
            && [
                self.y_in_contents.min - last.y_in_contents.min,
                self.y_in_contents.max - last.y_in_contents.max,
                self.view_height - last.view_height,
            ]
            .iter()
            .any(|distance| distance.abs() > tolerance)
    }

    const fn after_scroll(self) -> Self {
        Self {
            view: ViewPosition::ScrollsToControl,
            ..self
        }
    }

    const fn with_shown_control(self) -> Self {
        Self {
            view: self.view.with_shown_control(),
            ..self
        }
    }
}

struct FixedPlaces {
    border_width: f32,
    padding: f32,
    column_x: Rangef,
    view_x: Rangef,
    title_top: f32,
    max_buttons_bottom: f32,
}

impl FixedPlaces {
    fn new(appearance: &Appearance, area: Rect) -> Self {
        let padding = appearance.length(Length::Space16);
        let border_width = appearance.length(Length::LineWindow);
        // Without this space, the focus ring of the view touches the border.
        let beside_view = border_width + appearance.length(Length::Space2);
        let inside = |distance: f32| {
            let left = area.left() + distance;
            Rangef::new(left, (area.right() - distance).max(left))
        };
        Self {
            border_width,
            padding,
            column_x: inside(padding),
            view_x: inside(beside_view),
            title_top: area.top() + padding,
            max_buttons_bottom: area.bottom() - padding,
        }
    }

    const fn title_min(&self) -> Pos2 {
        pos2(self.column_x.min, self.title_top)
    }

    fn column_x_until(&self, max_right: f32) -> Rangef {
        let right = self.column_x.max.min(max_right);
        Rangef::new(self.column_x.min, right.max(self.column_x.min))
    }

    fn max_footer_top(&self, footer: &Footer) -> f32 {
        self.max_buttons_bottom - footer.height()
    }

    fn max_body_bottom(&self, footer: &Footer) -> f32 {
        self.max_footer_top(footer) - self.padding
    }

    fn footer_top(&self, body_bottom: f32, footer: &Footer) -> f32 {
        (body_bottom + self.padding).min(self.max_footer_top(footer))
    }

    fn progress_bar_place(&self, appearance: &Appearance, body_bottom: f32) -> Rect {
        // The bar is in the middle of the space that is always above the buttons. Thus the
        // buttons do not move when the bar appears, and the bar does not touch the focus
        // ring of a control above or below it.
        let space = self.padding - appearance.length(Length::SizeProgress);
        let top = body_bottom + appearance.scale().round(space / 2.0);
        Rect::from_x_y_ranges(self.column_x, top..=top + self.padding)
    }
}

struct AddedBody<R> {
    shown: ShownBody<R>,
    bottom: f32,
    first_control: Option<Id>,
    focused_control: Option<FocusedControl>,
}

struct WarningIcon {
    side: f32,
    gap_to_text: f32,
}

impl WarningIcon {
    fn new(appearance: &Appearance) -> Self {
        Self {
            side: appearance.length(Length::SizeIcon),
            gap_to_text: appearance.length(Length::Space8),
        }
    }

    const fn width_with_gap(&self) -> f32 {
        self.side + self.gap_to_text
    }

    fn paint(&self, painter: &Painter, min: Pos2, line_height: f32) -> Rect {
        let ctx = painter.ctx();
        let scale = style::appearance(ctx).scale();
        let top = min.y + scale.round((line_height - self.side) / 2.0);
        let square = Rect::from_min_size(pos2(min.x, top), Vec2::splat(self.side));
        let color = style::color(ctx, Role::WarningText);
        icons::paint(painter, square, Icon::Warning, color);
        square
    }
}

fn width_before_title_text(warning_icon: Option<&WarningIcon>) -> f32 {
    warning_icon.map_or(0.0, WarningIcon::width_with_gap)
}

struct Title {
    galley: Arc<Galley>,
    warning_icon: Option<WarningIcon>,
}

impl Title {
    fn height(&self) -> f32 {
        self.galley.size().y
    }

    fn paint(&self, painter: &Painter, min: Pos2) -> ShownTitle {
        let warning_icon = self.warning_icon.as_ref().map(|icon| {
            let line_height = self.height() / self.galley.rows.len() as f32;
            icon.paint(painter, min, line_height)
        });
        let text_min = min + vec2(width_before_title_text(self.warning_icon.as_ref()), 0.0);
        let text = Rect::from_min_size(text_min, self.galley.size());
        let color = style::color(painter.ctx(), Role::Text);
        painter.galley(text.min, self.galley.clone(), color);
        ShownTitle { text, warning_icon }
    }
}

struct Footer {
    reason: Option<FooterReason>,
    gap: f32,
    buttons_height: f32,
    cancel_width: f32,
}

enum FooterReason {
    BesideButtons {
        text: Arc<Galley>,
        top_in_footer: f32,
    },
    AboveButtons(Arc<Galley>),
}

impl FooterReason {
    fn paint(&self, painter: &Painter, footer_min: Pos2) -> Rect {
        let (text, top_in_footer) = match self {
            Self::BesideButtons {
                text,
                top_in_footer,
            } => (text, *top_in_footer),
            Self::AboveButtons(text) => (text, 0.0),
        };
        let place = Rect::from_min_size(footer_min + vec2(0.0, top_in_footer), text.size());
        let color = style::color(painter.ctx(), Role::TextMuted);
        painter.galley(place.min, text.clone(), color);
        place
    }
}

impl Footer {
    fn buttons_top(&self) -> f32 {
        match &self.reason {
            Some(FooterReason::AboveButtons(text)) => text.size().y + self.gap,
            Some(FooterReason::BesideButtons { .. }) | None => 0.0,
        }
    }

    fn height(&self) -> f32 {
        self.buttons_top() + self.buttons_height
    }

    fn buttons_row(&self, column_x: Rangef, footer_top: f32) -> Rect {
        let top = footer_top + self.buttons_top();
        Rect::from_x_y_ranges(column_x, top..=top + self.buttons_height)
    }

    fn action_button_place(&self, row: Rect) -> Rect {
        // In a narrow dialog, the user must always be able to read `Cancel`. Thus the
        // action button gets only the space that `Cancel` leaves.
        let left = row.left() + self.cancel_width + self.gap;
        row.with_min_x(left.min(row.right()))
    }

    fn cancel_button_place(&self, row: Rect, action_button: Rect) -> Rect {
        let right = action_button.left() - self.gap;
        row.with_max_x(right.max(row.left()))
    }
}

fn largest_rect(appearance: &Appearance, content_area: Rect) -> Rect {
    let scale = appearance.scale();
    let area = scale.round_rect(content_area);
    let margins = 2.0 * appearance.length(Length::Space16);
    let normal_width = appearance.length(Length::SizeDialogWidth);
    let width = if area.width() < normal_width + margins {
        area.width()
    } else {
        normal_width
    };
    let left = scale.round(area.center().x - width / 2.0);
    Rect::from_min_size(pos2(left, area.top()), vec2(width, area.height()))
}

fn paint_fill_and_border(painter: &Painter, rect: Rect, fill: ShapeIdx, border_width: f32) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    // The top edge is at the menu row, so its corners are square in each theme.
    let radius = CornerRadius {
        nw: 0,
        ne: 0,
        ..appearance.corner_radius()
    };
    let color = style::color(ctx, Role::SurfaceRaised);
    painter.set(fill, Shape::rect_filled(rect, radius, color));

    // The dialog has no border at the top. We move the top line of the stroke out of the clip
    // rectangle.
    painter.with_clip_rect(rect).rect_stroke(
        rect.with_min_y(rect.top() - border_width),
        radius,
        (border_width, style::color(ctx, Role::AccentBorder)),
        StrokeKind::Inside,
    );
}

fn is_focus_cut_off(dialog: &Ui) -> bool {
    let ctx = dialog.ctx();
    let focus = ctx.memory(|memory| memory.focused());
    let control = focus.and_then(|focus| ctx.read_response(focus));
    control.is_some_and(|control| {
        control.layer_id == dialog.layer_id() && keys::is_cut_off(ctx, control.id)
    })
}

fn give_focus(ctx: &Context, control: Id) {
    ctx.memory_mut(|memory| memory.request_focus(control));
    // The control is already painted without its focus ring in this frame.
    ctx.request_repaint();
}

fn measure_and_show_focused_control(
    contents: &Ui,
    last: Option<FocusedControl>,
) -> Option<FocusedControl> {
    let ctx = contents.ctx();
    let focus = ctx.memory(|memory| memory.focused())?;
    // The dialog adds its buttons later in the pass, so this finds only a control of the
    // contents.
    let control = ctx
        .viewport(|viewport| viewport.this_pass.widgets.get(focus).copied())
        .filter(|control| control.layer_id == contents.layer_id())?;
    let tolerance = style::appearance(ctx).scale().half_pixel();
    let last = last.filter(|last| last.id == focus);
    let now = FocusedControl::measure(contents, &control, last.as_ref(), tolerance);

    let has_rows = keys::has_rows(ctx, focus);
    let (is_button_down, is_button_pressed) =
        ctx.input(|input| (input.pointer.any_down(), input.pointer.any_pressed()));
    if is_button_down {
        // The contents must not move below the mouse. We keep the place from before the press,
        // so the contents scroll after the release if the place is new or if the press gave the
        // focus. A list keeps its place also after the release, because the second press of a
        // double press must hit the same row.
        return last.or((is_button_pressed && has_rows).then_some(now));
    }

    let has_arrived = keys::arrival(ctx, focus).is_some();
    let was_moved = last.is_some_and(|last| now.has_moved_from_shown_place(&last, tolerance));
    // A list with the focus scrolls to its current row itself.
    let must_show = last.is_none() || has_arrived || !has_rows && (was_moved || has_key_press(ctx));
    if !must_show {
        return Some(now);
    }

    let view = contents.clip_rect();
    let ring = if has_rows {
        // A list paints the focus ring inside its edge.
        control.rect
    } else {
        control.rect.expand(focus_ring::outset(ctx))
    };
    let row_height = style::appearance(ctx).length(Length::SizeRow);
    let is_one_row = !has_rows && control.rect.height() <= row_height + tolerance;
    let place = if is_one_row && ring.height() > view.height() {
        // The ring of a checkbox is smaller than its row and is in the center of the row.
        // Thus the center of each control of one row goes to the center of the view.
        Rect::from_center_size(ring.center(), vec2(ring.width(), view.height()))
    } else if has_arrived {
        // The scroll views around the control scroll to it themselves.
        return Some(now.after_scroll());
    } else {
        ring
    };
    if place.top() < view.top() - tolerance || place.bottom() > view.bottom() + tolerance {
        scrollbar::scroll_to(contents, place);
        return Some(now.after_scroll());
    }
    Some(now.with_shown_control())
}

fn has_key_press(ctx: &Context) -> bool {
    ctx.input(|input| {
        // The controls take the keys that they use from `InputState::events`, but the raw
        // events still have them.
        let mut events = input.raw.events.iter();
        events.any(|event| matches!(event, Event::Key { pressed: true, .. }))
    })
}

fn first_focusable(contents: &Ui) -> Option<Id> {
    contents.ctx().viewport(|viewport| {
        viewport
            .this_pass
            .widgets
            .get_layer(contents.layer_id())
            .find(|widget| {
                widget.enabled && widget.sense.is_focusable() && widget.interact_rect.is_positive()
            })
            .map(|widget| widget.id)
    })
}

#[cfg(test)]
mod tests {
    use std::mem;

    use egui::epaint::{ClippedShape, RectShape, TextShape};
    use egui::{Color32, Event, Key, Modifiers, PointerButton, RawInput};
    use muffin_settings::{Choice, Scale};
    use muffin_theme::{Base, Focus, Theme, Typeface, Weight};

    use super::*;
    use crate::controls::list::{List, ListOutput, ListState, Row};
    use crate::controls::text_input::TextInput;
    use crate::fonts;
    use crate::states::{Control, State};
    use crate::style::tests::{WINDOW, appearance_with, context, frame, window_input};

    const TITLE: &str = "Export the note";
    const QUESTION: &str = "Delete 3 notes permanently?";
    const TEXT: &str = "You cannot undo this action.";
    const REASON: &str = "Give the note a name.";
    const MESSAGE: &str = "The export runs.";

    fn area_below_menu_row(size: Vec2) -> Rect {
        Rect::from_min_size(pos2(0.0, 56.0), size)
    }

    fn content_area() -> Rect {
        area_below_menu_row(WINDOW - vec2(0.0, 56.0))
    }

    fn prepared_context(appearance: Appearance) -> Context {
        let ctx = context(appearance);
        crate::runtime::prepare_input(&ctx);
        ctx
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Form {
        Absent,
        Enabled,
        Disabled,
        WithOpenMenu,
    }

    struct Program {
        ctx: Context,
        input: RawInput,
        time_secs: f64,
        area: Rect,
        dialog: Dialog<'static>,
        is_dialog_open: bool,
        form: Form,
        name: String,
        has_long_command: bool,
        opener_activation_count: u32,
        page_activation_count: u32,
        answers: Vec<Answer>,
    }

    struct Frame {
        opener: Interaction,
        dialog: Option<ShownDialog<Option<Rect>>>,
        focus_in_body: Option<&'static str>,
        shapes: Vec<ClippedShape>,
    }

    impl Frame {
        fn dialog(&self) -> &ShownDialog<Option<Rect>> {
            self.dialog.as_ref().expect("the dialog is open")
        }

        fn input(&self) -> Rect {
            self.dialog().body.inner.expect("the dialog has a form")
        }

        fn focus(&self) -> &'static str {
            let buttons = self.dialog.as_ref().map(|dialog| &dialog.buttons);
            let name_if_focused = |control: Option<&Interaction>, name| {
                control.filter(|control| control.has_focus).map(|_| name)
            };
            name_if_focused(Some(&self.opener), "opener")
                .or_else(|| name_if_focused(buttons.map(|buttons| &buttons.cancel), "cancel"))
                .or_else(|| name_if_focused(buttons.map(|buttons| &buttons.action), "action"))
                .or(self.focus_in_body)
                .unwrap_or("nothing")
        }

        fn texts(&self) -> impl Iterator<Item = &TextShape> {
            self.shapes.iter().filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text),
                _ => None,
            })
        }

        fn has_text(&self, content: &str) -> bool {
            self.texts().any(|text| text.galley.job.text == content)
        }

        fn text(&self, content: &str) -> &TextShape {
            self.texts()
                .find(|text| text.galley.job.text == content)
                .unwrap_or_else(|| panic!("no text {content:?}"))
        }

        fn fill_and_border_with_clip_rects(&self) -> Vec<(Rect, &RectShape)> {
            let rect = self.dialog().rect;
            self.shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    Shape::Rect(shape_rect)
                        if shape_rect.rect.x_range() == rect.x_range()
                            && shape_rect.rect.bottom() == rect.bottom() =>
                    {
                        Some((shape.clip_rect, shape_rect))
                    }
                    _ => None,
                })
                .collect()
        }
    }

    impl Program {
        fn new(dialog: Dialog<'static>) -> Self {
            Self::with_appearance(appearance_with(""), dialog)
        }

        fn at_scale(scale: Scale, dialog: Dialog<'static>) -> Self {
            let mut appearance = appearance_with("");
            appearance.settings.scale = scale;
            Self::with_appearance(appearance, dialog)
        }

        fn with_appearance(appearance: Appearance, dialog: Dialog<'static>) -> Self {
            Self {
                ctx: prepared_context(appearance),
                input: window_input(),
                time_secs: 10.0,
                area: content_area(),
                dialog,
                is_dialog_open: true,
                form: Form::Absent,
                name: String::new(),
                has_long_command: false,
                opener_activation_count: 0,
                page_activation_count: 0,
                answers: vec![],
            }
        }

        fn with_form(self) -> Self {
            Self {
                form: Form::Enabled,
                ..self
            }
        }

        fn frame(&mut self, events: Vec<Event>) -> Frame {
            let input = RawInput {
                time: Some(self.time_secs),
                events,
                ..self.input.clone()
            };
            self.time_secs += 0.01;
            let ctx = self.ctx.clone();
            let mut frame = None;
            let mut output = ctx.run_ui(input, |ui| frame = Some(self.show(ui)));
            let shapes = mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            Frame {
                shapes,
                ..frame.unwrap()
            }
        }

        fn settle(&mut self) -> Frame {
            // A new focus ring and a new scrollbar are visible only in the second frame.
            self.frame(vec![]);
            self.frame(vec![])
        }

        fn show(&mut self, ui: &mut Ui) -> Frame {
            let button = |ui: &mut Ui, name: &str, x| {
                let rect = Rect::from_min_size(pos2(x, 60.0), vec2(80.0, 28.0));
                Control::new(ui.scope_id().with(name), rect)
            };
            let opener = button(ui, "opener", 300.0).act_on_release(ui);
            if opener.is_activated {
                self.opener_activation_count += 1;
                self.is_dialog_open = true;
            }
            let page = button(ui, "page", 20.0).primary().act_on_release(ui);
            self.page_activation_count += u32::from(page.is_activated);

            let mut focus_in_body = None;
            let mut input_id = None;
            let mut dialog = None;
            if self.is_dialog_open {
                let output = self.dialog.show(ui, self.area, |ui| {
                    (self.form != Form::Absent).then(|| {
                        let reason = (self.form == Form::Disabled).then_some(MESSAGE);
                        let input = TextInput::new("Name", &mut self.name)
                            .disabled_reason(reason)
                            .show(ui);
                        if self.form == Form::WithOpenMenu {
                            show_menu(
                                ui,
                                OverlayPlace::Below {
                                    control: input.rect,
                                    gap: 0.0,
                                },
                            );
                        }
                        focus_in_body = input.has_focus().then_some("name");
                        input_id = Some(input.response.id);
                        input.rect
                    })
                });
                let answer = output.answer();
                match answer {
                    Some(Answer::Confirm) if self.has_long_command => {
                        self.dialog = self.dialog.running(Some(started_command(ui.ctx())));
                    }
                    Some(Answer::Confirm) => {
                        close(ui.ctx());
                        self.is_dialog_open = false;
                    }
                    Some(Answer::Cancel) => self.is_dialog_open = false,
                    None => {}
                }
                self.answers.extend(answer);
                dialog = output.into_shown();
                let is_view_focused = dialog.as_ref().is_some_and(|dialog| {
                    let buttons = &dialog.buttons;
                    let other_stops = [
                        input_id,
                        Some(buttons.cancel.response.id),
                        Some(buttons.action.response.id),
                    ];
                    let focus = ui.ctx().memory(|memory| memory.focused());
                    focus
                        .and_then(|focus| ui.ctx().read_response(focus))
                        .is_some_and(|control| {
                            control.layer_id == buttons.cancel.response.layer_id
                                && !other_stops.contains(&Some(control.id))
                        })
                });
                if is_view_focused {
                    focus_in_body = Some("view");
                }
            }
            Frame {
                opener,
                dialog,
                focus_in_body,
                shapes: vec![],
            }
        }

        fn press_key(&mut self, name: Key) -> Frame {
            self.frame(vec![key(name, true)]);
            self.frame(vec![key(name, false)])
        }

        fn press_tab_until(&mut self, focus: &str) {
            while self.settle().focus() != focus {
                self.press_key(Key::Tab);
            }
        }

        fn click(&mut self, pos: Pos2) -> Frame {
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![mouse(pos, true)]);
            self.frame(vec![mouse(pos, false)])
        }
    }

    fn started_command(ctx: &Context) -> RunningCommand<'static> {
        RunningCommand {
            work: Work::start(ctx),
            progress: Progress::Known(0.5),
            message: MESSAGE,
        }
    }

    fn show_menu(ui: &Ui, place: OverlayPlace) {
        let menu = Overlay {
            id: Id::unique("menu"),
            name: "menu",
            kind: OverlayKind::Menu,
            place,
            size: vec2(80.0, 40.0),
        };
        OverlayHost::show(ui, menu, |_| {});
    }

    fn key(key: Key, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    fn mouse(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn folders_id() -> Id {
        Id::unique("folders")
    }

    fn show_folders(
        ui: &mut Ui,
        rows: &[Row<usize>],
        state: &mut ListState<usize>,
    ) -> ListOutput<usize> {
        List::new(folders_id(), rows, "There are no folders.")
            .single_selection()
            .show(ui, state)
    }

    fn repeated_text(sentence_count: usize) -> &'static str {
        "The note goes to a file in the folder of the user. "
            .repeat(sentence_count)
            .leak()
    }

    fn text_longer_than_window() -> &'static str {
        repeated_text(40)
    }

    fn assert_near(value: f32, expected: f32, message: &str) {
        assert!(
            (value - expected).abs() < 0.02,
            "{message}: {value} and not {expected}"
        );
    }

    #[test]
    fn given_each_scale_when_shown_then_places_of_the_design() {
        for &scale in Scale::ALL {
            let factor = scale.factor();
            let pixels = |design: f32| (design * factor).round();
            let mut program =
                Program::at_scale(scale, Dialog::danger(QUESTION, "Delete 3 notes").text(TEXT));
            let window = vec2(500.0, 400.0) * factor;
            program.input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, window));
            program.area = Rect::from_min_max(pos2(20.0, 56.0), pos2(500.0, 400.0));
            let frame = program.settle();
            let dialog = frame.dialog();
            let to_pixels = |points: f32| points * factor;
            let near = |value: f32, expected: f32, name: &str| {
                assert_near(to_pixels(value), expected, &format!("{name} at {scale:?}"));
            };

            let area = program.area;
            near(dialog.rect.width(), pixels(360.0), "width");
            near(dialog.rect.top(), pixels(area.top()), "top");
            let left = to_pixels(dialog.rect.left() - area.left());
            let right = to_pixels(area.right() - dialog.rect.right());
            assert!((left - right).abs() <= 1.5, "{left} and {right}");

            let icon = dialog.body.title.warning_icon.unwrap();
            let text = dialog.body.text.unwrap();
            let line = pixels(24.0);
            near(
                icon.left() - dialog.rect.left(),
                pixels(16.0),
                "left padding",
            );
            near(icon.width(), pixels(16.0), "icon");
            near(
                dialog.body.title.text.left() - icon.right(),
                pixels(8.0),
                "gap of the icon",
            );
            near(
                dialog.body.title.text.top() - dialog.rect.top(),
                pixels(16.0),
                "top padding",
            );
            near(
                icon.top() - dialog.body.title.text.top(),
                ((line - pixels(16.0)) / 2.0).round(),
                "icon in the line",
            );
            near(dialog.body.title.text.height(), line, "line of the title");
            near(
                text.top() - dialog.body.title.text.bottom(),
                pixels(8.0),
                "gap below the title",
            );
            near(
                text.left() - dialog.rect.left(),
                pixels(16.0),
                "left padding of the text",
            );
            near(text.height(), pixels(20.0), "line of the text");

            let action = dialog.buttons.action.response.rect;
            let cancel = dialog.buttons.cancel.response.rect;
            near(
                action.top() - text.bottom(),
                pixels(16.0),
                "gap above the buttons",
            );
            near(
                dialog.rect.right() - action.right(),
                pixels(16.0),
                "right padding",
            );
            near(
                dialog.rect.bottom() - action.bottom(),
                pixels(16.0),
                "bottom padding",
            );
            near(action.left() - cancel.right(), pixels(8.0), "button gap");
            for button in [action, cancel] {
                near(button.height(), pixels(28.0), "button height");
                assert_eq!(button.y_range(), action.y_range());
            }
            assert!(dialog.body.scrollbar.is_none());
            for (_, rect) in frame.fill_and_border_with_clip_rects() {
                let width = rect.stroke.width;
                assert!(width == 0.0 || to_pixels(width) == pixels(2.0), "{width}");
            }
        }
    }

    #[test]
    fn given_each_scale_when_command_runs_then_places_of_bar_and_message() {
        for &scale in Scale::ALL {
            let factor = scale.factor();
            let pixels = |design: f32| (design * factor).round();
            let mut program = Program::at_scale(scale, Dialog::primary(TITLE, "Export").text(TEXT));
            program.input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, WINDOW * factor));
            program.has_long_command = true;
            program.settle();
            program.press_key(Key::Enter);
            program.time_secs += 0.151;

            let frame = program.settle();

            let dialog = frame.dialog();
            let near = |value: f32, expected: f32, name: &str| {
                assert_near(value * factor, expected, &format!("{name} at {scale:?}"));
            };
            let bar = dialog.status.progress_bar().unwrap();
            let reason = dialog.status.text().unwrap();
            let cancel = dialog.buttons.cancel.response.rect;
            near(bar.height(), pixels(4.0), "height of the bar");
            near(
                bar.top() - dialog.body.text.unwrap().bottom(),
                pixels(6.0),
                "gap above the bar",
            );
            let ring = focus_ring::outset(&program.ctx);
            assert!(bar.top() - ring > dialog.body.text.unwrap().bottom());
            assert!(bar.bottom() + ring < cancel.top());
            near(
                bar.left() - dialog.rect.left(),
                pixels(16.0),
                "left of the bar",
            );
            near(
                dialog.rect.right() - bar.right(),
                pixels(16.0),
                "right of the bar",
            );
            near(
                reason.left() - dialog.rect.left(),
                pixels(16.0),
                "left of the message",
            );
            near(reason.height(), pixels(16.0), "line of the message");
            let distance = (reason.center().y - cancel.center().y).abs() * factor;
            assert!(distance <= 1.0, "{distance} at {scale:?}");
        }
    }

    #[test]
    fn given_content_area_when_narrow_then_full_width() {
        for (area_width, width) in [
            (640.0, 360.0),
            (392.0, 360.0),
            (391.0, 391.0),
            (240.0, 240.0),
        ] {
            let mut program = Program::new(Dialog::primary(TITLE, "Export"));
            program.area.max.x = area_width;

            let dialog = program.settle().dialog.unwrap();

            assert_eq!(dialog.rect.width(), width, "{area_width}");
            assert_eq!(
                dialog.rect.left(),
                ((area_width - width) / 2.0_f32).round(),
                "{area_width}"
            );
        }
    }

    #[test]
    fn given_theme_when_shown_then_width_and_corners_of_its_tokens() {
        let appearance = appearance_with("size.dialog-width: 300, radius: 6");
        let mut program = Program::with_appearance(appearance, Dialog::primary(TITLE, "Export"));

        let frame = program.settle();

        let radius = CornerRadius {
            nw: 0,
            ne: 0,
            sw: 6,
            se: 6,
        };
        assert_eq!(frame.dialog().rect.width(), 300.0);
        let rects = frame.fill_and_border_with_clip_rects();
        assert_eq!(rects.len(), 2);
        for (_, rect) in rects {
            assert_eq!(rect.corner_radius, radius);
        }
    }

    #[test]
    fn given_theme_and_focus_when_shown_then_colors_of_the_design() {
        for base in [Base::Light, Base::Dark] {
            for (focused, border) in [(true, Role::AccentBorder), (false, Role::BorderStrong)] {
                let mut appearance = appearance_with("");
                appearance.theme = Theme::built_in(base);
                let color = |role| appearance.color(role, Focus::Focused);
                let mut program = Program::with_appearance(
                    appearance.clone(),
                    Dialog::danger(QUESTION, "Delete 3 notes")
                        .text(TEXT)
                        .action_disabled_reason(Some(REASON)),
                );
                program.input.focused = focused;

                let frame = program.settle();

                let rects = frame.fill_and_border_with_clip_rects();
                let [(_, fill), (clip, line)] = rects[..] else {
                    panic!("{} rectangles", rects.len());
                };
                let dialog = frame.dialog();
                assert_eq!(
                    (fill.rect, fill.fill),
                    (dialog.rect, color(Role::SurfaceRaised))
                );
                assert_eq!((line.stroke.width, line.stroke.color), (2.0, color(border)));
                assert_eq!(line.stroke_kind, StrokeKind::Inside);
                assert_eq!(line.fill, Color32::TRANSPARENT);
                assert_eq!(clip, dialog.rect);
                let bottom_of_top_line = line.rect.top() + 2.0;
                assert!(bottom_of_top_line <= dialog.rect.top());
                for (text, role) in [
                    (QUESTION, Role::Text),
                    (TEXT, Role::Text),
                    (REASON, Role::TextMuted),
                ] {
                    let format = &frame.text(text).galley.job.sections[0].format;
                    assert_eq!(format.color, color(role), "{text}");
                }
                let icon = dialog.body.title.warning_icon.unwrap();
                let has_icon = frame.shapes.iter().any(|shape| match &shape.shape {
                    Shape::Path(path) => {
                        icon.contains_rect(path.visual_bounding_rect())
                            && path.stroke.color
                                == egui::epaint::ColorMode::Solid(color(Role::WarningText))
                    }
                    _ => false,
                });
                assert!(has_icon, "{base:?}");
            }
        }
    }

    #[test]
    fn given_dialog_and_form_row_when_shown_then_text_styles_of_the_design() {
        let mut program = Program::new(
            Dialog::primary(TITLE, "Export")
                .text(TEXT)
                .action_disabled_reason(Some(REASON)),
        );
        let frame = program.settle();
        let ctx = context(appearance_with(""));
        let mut output = ctx.run_ui(window_input(), |ui| form_row(ui, "Format", |_| {}));
        let shapes = mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        let label = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.job.text == "Format" => Some(text),
                _ => None,
            })
            .unwrap();

        for (text, size, line_height, weight) in [
            (frame.text(TITLE), 16.0, 24.0, Weight::SemiBold),
            (frame.text(TEXT), 14.0, 20.0, Weight::Regular),
            (frame.text(REASON), 12.0, 16.0, Weight::Regular),
            (label, 12.0, 16.0, Weight::Regular),
        ] {
            let format = &text.galley.job.sections[0].format;
            assert_eq!(format.font_id, fonts::font_id(Typeface::Ui, weight, size));
            assert_eq!(format.line_height, Some(line_height));
        }
        let muted = appearance_with("").color(Role::TextMuted, Focus::Focused);
        assert_eq!(label.galley.job.sections[0].format.color, muted);
    }

    #[test]
    fn given_long_title_when_shown_then_two_lines_inside_the_padding() {
        let title = "Delete all notes of the last two years permanently?";
        for dialog in [
            Dialog::danger(title, "Delete"),
            Dialog::primary(title, "Delete"),
        ] {
            let mut program = Program::new(dialog.text(TEXT));

            let frame = program.settle();

            let galley = &frame.text(title).galley;
            assert_eq!((galley.rows.len(), galley.elided), (2, false));
            let dialog = frame.dialog();
            assert_eq!(dialog.body.title.text.height(), 2.0 * 24.0);
            assert_eq!(dialog.body.title.text.top(), dialog.rect.top() + 16.0);
            assert!(dialog.body.title.text.right() <= dialog.rect.right() - 16.0);
            assert_eq!(
                dialog.body.text.unwrap().top(),
                dialog.body.title.text.bottom() + 8.0
            );
            if let Some(icon) = dialog.body.title.warning_icon {
                let center_of_first_line = dialog.body.title.text.top() + 24.0 / 2.0;
                assert_eq!(icon.center().y, center_of_first_line);
            }
        }
    }

    #[test]
    fn given_form_when_shown_then_rows_are_16_pixels_apart() {
        for &scale in Scale::ALL {
            let mut appearance = appearance_with("");
            appearance.settings.scale = scale;
            let ctx = context(appearance);
            let mut input = window_input();
            input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, WINDOW * scale.factor()));
            let body = frame(&ctx, input, |ui| {
                let dialog = Dialog::primary(TITLE, "Export").text(TEXT);
                let output = dialog.show(ui, content_area(), |ui| {
                    ["Format", "Paper"].map(|label| {
                        let top = ui.next_widget_position().y;
                        let place = vec2(80.0, 28.0);
                        (top, form_row(ui, label, |ui| ui.allocate_space(place).1))
                    })
                });
                output.into_shown().unwrap().body
            });

            let text = body.text.unwrap();
            let [first, second] = body.inner;
            let near = |value: f32, design: f32| {
                let expected = (design * scale.factor()).round();
                assert_near(value * scale.factor(), expected, &format!("{scale:?}"));
            };
            near(first.0 - text.bottom(), 16.0);
            near(second.0 - first.1.bottom(), 16.0);
            let label_height = (16.0 * scale.factor()).round() / scale.factor();
            near(first.1.top() - first.0 - label_height, 4.0);
        }
    }

    #[test]
    fn given_control_that_fills_the_body_when_focused_then_full_ring_is_visible() {
        let ctx = prepared_context(appearance_with(""));
        let mut control = Rect::NOTHING;
        let mut shapes = vec![];
        for _ in 0..2 {
            let mut output = ctx.run_ui(window_input(), |ui| {
                let dialog = Dialog::primary(TITLE, "Export");
                let output = dialog.show(ui, content_area(), |ui| {
                    Button::standard("Select a folder").show(ui).response.rect
                });
                control = output.into_shown().unwrap().body.inner;
            });
            shapes = mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
        }

        let ring = shapes
            .iter()
            .find(|shape| match &shape.shape {
                Shape::Rect(ring) => ring.rect == control.expand(4.0),
                _ => false,
            })
            .expect("the control has the focus");
        assert!(ring.clip_rect.contains_rect(control.expand(4.0)));
    }

    #[test]
    fn given_long_text_when_shown_then_text_scrolls_and_buttons_stay_visible() {
        let dialog = Dialog::primary(TITLE, "Export").text(text_longer_than_window());
        let mut program = Program::new(dialog);

        let frame = program.settle();
        let shown = frame.dialog();
        assert_eq!(shown.rect.y_range(), program.area.y_range());
        assert_eq!(
            shown.buttons.action.response.rect.bottom(),
            program.area.bottom() - 16.0
        );
        assert!(shown.body.scrollbar.is_some());
        let title = shown.body.title;
        let text = shown.body.text.unwrap();
        let track = shown.body.scrollbar.unwrap().track;
        assert!(track.left() >= text.right() && track.right() <= shown.rect.right() - 2.0);

        assert_eq!(frame.focus(), "view");
        let frame = program.press_key(Key::PageDown);
        let moved = frame.dialog();
        assert!(moved.body.text.unwrap().top() < text.top() - 100.0);
        assert_eq!(moved.body.title, title);
        assert_eq!(moved.rect, shown.rect);
        assert_eq!(
            moved.buttons.action.response.rect,
            shown.buttons.action.response.rect
        );

        program.press_key(Key::Escape);
        program.is_dialog_open = true;
        assert_eq!(program.frame(vec![]).dialog().body.text, Some(text));
        assert_eq!(program.frame(vec![]).dialog().body.text, Some(text));
    }

    #[test]
    fn given_low_window_when_shown_then_title_scrolls_and_buttons_stay_visible() {
        for height in [100.0, 60.0, 50.0] {
            let mut program = Program::new(Dialog::danger(QUESTION, "Delete 3 notes").text(TEXT));
            program.area = area_below_menu_row(vec2(240.0, height));

            let frame = program.settle();

            let dialog = frame.dialog();
            assert_eq!(dialog.rect, program.area);
            for button in [&dialog.buttons.action, &dialog.buttons.cancel] {
                assert_eq!(button.response.rect.bottom(), program.area.bottom() - 16.0);
                assert!(program.area.contains_rect(button.response.rect.shrink(8.0)));
            }
            if height == 100.0 {
                let title = dialog.body.title.text;
                program.frame(vec![key(Key::Tab, true)]);
                program.frame(vec![key(Key::Tab, true)]);
                assert_eq!(program.frame(vec![]).focus(), "view");
                let frame = program.press_key(Key::End);
                let dialog = frame.dialog();
                assert!(dialog.body.title.text.top() < title.top());
                assert!(
                    dialog.body.text.unwrap().bottom() <= dialog.buttons.action.response.rect.top()
                );
            }
        }
    }

    #[test]
    fn given_narrow_dialog_when_label_is_long_then_only_the_action_is_cut() {
        let label = "Delete all notes of the last year";
        let mut program = Program::new(Dialog::danger(QUESTION, label));
        program.area.max.x = 240.0;

        let frame = program.settle();

        let row = |text: &TextShape| text.galley.rows[0].text();
        let drawn: Vec<_> = frame.texts().map(row).collect();
        assert!(drawn.iter().any(|text| text == CANCEL), "{drawn:?}");
        assert!(
            drawn
                .iter()
                .any(|text| text.starts_with("Delete all") && text.ends_with('…')),
            "{drawn:?}"
        );
        let dialog = frame.dialog();
        assert!(dialog.buttons.cancel.response.rect.left() >= dialog.rect.left() + 16.0);
        assert_eq!(
            dialog.buttons.action.response.rect.right(),
            dialog.rect.right() - 16.0
        );
    }

    #[test]
    fn given_tab_when_pressed_then_focus_goes_only_through_the_dialog() {
        let mut program = Program::new(Dialog::primary(TITLE, "Export")).with_form();

        assert_eq!(program.settle().focus(), "name");
        for expected in ["cancel", "action", "name", "cancel"] {
            program.press_key(Key::Tab);
            assert_eq!(program.frame(vec![]).focus(), expected);
        }
    }

    #[test]
    fn given_primary_dialog_when_keys_pressed_then_answer_of_the_design() {
        for (focus, name, answer) in [
            ("name", Key::Enter, Answer::Confirm),
            ("cancel", Key::Enter, Answer::Confirm),
            ("action", Key::Enter, Answer::Confirm),
            ("cancel", Key::Space, Answer::Cancel),
            ("action", Key::Space, Answer::Confirm),
            ("name", Key::Escape, Answer::Cancel),
            ("action", Key::Escape, Answer::Cancel),
        ] {
            let mut program = Program::new(Dialog::primary(TITLE, "Export")).with_form();
            program.press_tab_until(focus);

            program.press_key(name);

            assert_eq!(program.answers, [answer], "{focus} {name:?}");
            assert_eq!(program.page_activation_count, 0);
            assert!(!program.is_dialog_open);
            assert!(program.frame(vec![]).dialog.is_none());
        }
    }

    #[test]
    fn given_danger_dialog_when_keys_pressed_then_enter_has_no_effect() {
        for form in [Form::Absent, Form::Enabled] {
            let mut program = Program::new(Dialog::danger(QUESTION, "Delete 3 notes"));
            program.form = form;

            assert_eq!(program.settle().focus(), "cancel");
            program.press_key(Key::Enter);
            program.press_key(Key::Tab);
            assert_eq!(program.frame(vec![]).focus(), "action");
            program.press_key(Key::Enter);
            assert_eq!(
                (&program.answers[..], program.page_activation_count),
                (&[][..], 0)
            );

            program.press_key(Key::Space);
            assert_eq!(program.answers, [Answer::Confirm]);
        }
        for name in [Key::Space, Key::Escape] {
            let mut program = Program::new(Dialog::danger(QUESTION, "Delete 3 notes"));
            program.settle();
            program.press_key(name);
            assert_eq!(program.answers, [Answer::Cancel], "{name:?}");
        }
    }

    #[test]
    fn given_mouse_when_used_then_only_the_dialog_reacts() {
        let mut program = Program::new(Dialog::primary(TITLE, "Export")).with_form();
        program.area.min.y = 100.0;
        let frame = program.settle();
        let opener = frame.opener.response.rect.center();
        let title = frame.dialog().body.title.text.center();
        let action = frame.dialog().buttons.action.response.rect.center();
        let cancel = frame.dialog().buttons.cancel.response.rect.center();

        program.frame(vec![Event::PointerMoved(opener)]);
        assert_eq!(program.frame(vec![]).opener.state, State::Default);
        for place in [opener, title, pos2(600.0, 390.0)] {
            program.click(place);
            let frame = program.frame(vec![]);
            assert_eq!(frame.focus(), "name", "{place}");
            assert_eq!(program.opener_activation_count, 0);
        }
        program.frame(vec![Event::PointerMoved(cancel)]);
        let frame = program.frame(vec![]);
        assert_eq!(frame.dialog().buttons.cancel.state, State::Hover);

        program.frame(vec![mouse(cancel, true)]);
        program.frame(vec![Event::PointerMoved(title)]);
        program.frame(vec![mouse(title, false)]);
        assert_eq!(program.answers, []);
        program.click(action);
        assert_eq!(program.answers, [Answer::Confirm]);

        program.is_dialog_open = true;
        program.settle();
        program.click(cancel);
        assert_eq!(program.answers, [Answer::Confirm, Answer::Cancel]);
        program.click(opener);
        assert_eq!(program.opener_activation_count, 1);
    }

    #[test]
    fn given_dialog_when_closed_then_opener_gets_the_focus_and_the_next_key() {
        for (focus, name) in [
            ("name", Key::Escape),
            ("cancel", Key::Space),
            ("name", Key::Enter),
        ] {
            let mut program = Program::new(Dialog::primary(TITLE, "Export")).with_form();
            program.is_dialog_open = false;
            program.press_tab_until("opener");
            program.press_key(Key::Space);
            assert_eq!(program.settle().focus(), "name");
            program.press_tab_until(focus);

            program.press_key(name);
            assert!(!program.is_dialog_open);
            program.press_key(Key::Space);

            assert_eq!(program.opener_activation_count, 2, "{name:?}");
            assert_eq!(program.answers.len(), 1);
        }
    }

    #[test]
    fn given_running_command_when_time_passes_then_progress_bar_and_cancel_stays_active() {
        for (focus, confirm_key, focus_while_running) in [
            ("name", Key::Enter, "name"),
            ("action", Key::Space, "cancel"),
        ] {
            let mut program = Program::new(Dialog::primary(TITLE, "Export")).with_form();
            program.has_long_command = true;
            let before = program.settle().dialog.unwrap();
            program.press_tab_until(focus);
            program.frame(vec![key(confirm_key, true)]);
            let command_start_secs = program.time_secs;
            program.frame(vec![key(confirm_key, false)]);
            assert_eq!(program.answers, [Answer::Confirm]);

            let places = |dialog: &ShownDialog<_>| {
                [
                    dialog.rect,
                    dialog.buttons.action.response.rect,
                    dialog.buttons.cancel.response.rect,
                ]
            };
            let frame = program.frame(vec![]);
            let dialog = frame.dialog();
            assert_eq!(dialog.buttons.action.state, State::Disabled);
            assert_eq!(
                (dialog.status.progress_bar(), dialog.status.text()),
                (None, None)
            );
            assert_eq!(places(dialog), places(&before));

            program.time_secs = command_start_secs + 0.151;
            let frame = program.frame(vec![]);
            let dialog = frame.dialog();
            let bar = dialog.status.progress_bar().unwrap();
            assert_eq!(places(dialog), places(&before));
            assert_eq!((bar.width(), bar.height()), (328.0, 4.0));
            assert_eq!(bar.top(), dialog.body.inner.unwrap().bottom() + 6.0);
            assert_eq!(
                bar.bottom() + 6.0,
                dialog.buttons.action.response.rect.top()
            );
            assert_eq!(
                dialog.status.text().unwrap().left(),
                dialog.rect.left() + 16.0
            );
            assert_eq!(frame.text(MESSAGE).pos, dialog.status.text().unwrap().min);
            assert_eq!(frame.focus(), focus_while_running);

            program.press_key(Key::Enter);
            program.click(dialog.buttons.action.response.rect.center());
            assert_eq!(program.answers, [Answer::Confirm]);
            assert_eq!(program.page_activation_count, 0);
            if focus == "name" {
                program.click(dialog.buttons.cancel.response.rect.center());
            } else {
                program.press_key(Key::Escape);
            }
            assert_eq!(program.answers, [Answer::Confirm, Answer::Cancel]);
            assert!(program.frame(vec![]).dialog.is_none());
        }
    }

    #[test]
    fn given_command_when_program_disables_the_input_with_the_focus_then_focus_on_cancel() {
        let mut program = Program::new(Dialog::primary(TITLE, "Export")).with_form();
        program.has_long_command = true;
        assert_eq!(program.settle().focus(), "name");
        program.press_key(Key::Enter);
        assert_eq!(program.settle().focus(), "name");

        program.form = Form::Disabled;
        assert_eq!(program.settle().focus(), "cancel");
        program.press_key(Key::Space);
        assert_eq!(program.answers, [Answer::Confirm, Answer::Cancel]);
    }

    #[test]
    fn given_no_command_when_program_removes_the_input_with_the_focus_then_not_on_cancel() {
        let mut program = Program::new(Dialog::primary(TITLE, "Export")).with_form();
        assert_eq!(program.settle().focus(), "name");

        program.form = Form::Absent;
        program.settle();

        // The user can press `Space` two times on a button of the form that the program removes
        // after the first press. The second press must not cancel the dialog.
        assert_eq!(program.settle().focus(), "nothing");
        program.press_key(Key::Space);
        assert_eq!(program.answers, []);
    }

    #[test]
    fn given_command_when_menu_opens_and_closes_then_focus_stays_on_its_control() {
        let mut program = Program::new(Dialog::primary(TITLE, "Export")).with_form();
        program.has_long_command = true;
        program.settle();
        program.press_key(Key::Enter);
        for _ in 0..2 {
            program.form = Form::WithOpenMenu;
            assert_eq!(program.settle().focus(), "nothing");
            program.form = Form::Enabled;
            assert_eq!(program.settle().focus(), "name");
        }
    }

    #[test]
    fn given_command_and_reason_when_command_runs_then_only_its_message() {
        let mut program = Program::new(Dialog::primary(TITLE, "Export"));
        program.has_long_command = true;
        program.settle();
        program.press_key(Key::Enter);
        assert_eq!(program.answers, [Answer::Confirm]);
        program.dialog = program.dialog.action_disabled_reason(Some(REASON));

        let frame = program.frame(vec![]);
        assert_eq!(frame.dialog().status.text(), None);
        assert!(!frame.has_text(REASON));

        program.time_secs += 0.2;
        let frame = program.frame(vec![]);
        assert_eq!(
            frame.text(MESSAGE).pos,
            frame.dialog().status.text().unwrap().min
        );
        assert!(!frame.has_text(REASON));

        program.dialog = program.dialog.running(None);
        assert!(program.frame(vec![]).has_text(REASON));
    }

    #[test]
    fn given_command_with_error_when_it_ends_then_tab_reaches_the_action_again() {
        let mut program = Program::new(Dialog::primary(TITLE, "Export"));
        program.has_long_command = true;
        assert_eq!(program.settle().focus(), "action");
        program.press_key(Key::Space);
        assert_eq!(program.settle().focus(), "cancel");
        program.press_key(Key::Tab);
        assert_eq!(program.settle().focus(), "cancel");

        program.dialog = program.dialog.running(None);
        program.frame(vec![]);
        program.press_key(Key::Tab);

        let frame = program.frame(vec![]);
        assert_eq!(frame.focus(), "action");
        assert_eq!(frame.dialog().status.text(), None);
        program.press_key(Key::Enter);
        assert_eq!(program.answers, [Answer::Confirm, Answer::Confirm]);
    }

    #[test]
    fn given_opened_dialog_when_contents_differ_then_first_focus_of_the_rule() {
        let export = Dialog::primary(TITLE, "Export");
        for (dialog, form, expected) in [
            (export, Form::Enabled, "name"),
            (export.text(TEXT), Form::Absent, "action"),
            (
                export.action_disabled_reason(Some(REASON)),
                Form::Absent,
                "cancel",
            ),
            (
                export.text(text_longer_than_window()),
                Form::Enabled,
                "view",
            ),
            (export.text(text_longer_than_window()), Form::Absent, "view"),
        ] {
            let mut program = Program::new(dialog);
            program.form = form;
            let frame = program.settle();
            assert_eq!(frame.focus(), expected, "{dialog:?}");
            if expected == "view" {
                let text = frame.dialog().body.text.unwrap();
                let frame = program.press_key(Key::ArrowDown);
                assert_eq!(frame.dialog().body.text.unwrap().top(), text.top() - 28.0);
            }
        }
    }

    fn set_area_height(program: &mut Program, scale: Scale, height: f32) {
        program.area = area_below_menu_row(vec2(WINDOW.x, height));
        let window = WINDOW.max(program.area.max.to_vec2()) * scale.factor();
        program.input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, window));
    }

    #[test]
    fn given_no_space_for_the_contents_when_shown_then_visible_button_has_the_focus() {
        let export = Dialog::primary(TITLE, "Export").text(TEXT);
        for &scale in Scale::ALL {
            for (dialog, button, other) in [
                (export, "action", "cancel"),
                (
                    export.action_disabled_reason(Some(REASON)),
                    "cancel",
                    "cancel",
                ),
                (Dialog::danger(QUESTION, "Delete"), "cancel", "action"),
            ] {
                let mut program = Program::at_scale(scale, dialog).with_form();
                set_area_height(&mut program, scale, 60.0);
                assert_eq!(program.settle().focus(), button, "{scale:?}");
                for expected in [other, button, other, button] {
                    program.press_key(Key::Tab);
                    assert_eq!(program.settle().focus(), expected, "{scale:?}");
                }

                set_area_height(&mut program, scale, 340.0);
                program.press_tab_until("name");
                set_area_height(&mut program, scale, 60.0);
                assert_eq!(program.settle().focus(), button, "{scale:?}");
            }
        }
    }

    fn is_full_ring_visible(program: &Program, frame: &Frame, control: Rect) -> bool {
        let max_rounding_error = 0.01;
        let contains = |outer: Rect, inner| outer.expand(max_rounding_error).contains_rect(inner);
        let ring = control.expand(focus_ring::outset(&program.ctx));
        // The control can be between two display pixels, and the ring is on full pixels.
        let pixel = style::appearance(&program.ctx).scale().points_per_pixel();
        let color = style::color(&program.ctx, Role::AccentBorder);
        frame.shapes.iter().any(|shape| match &shape.shape {
            Shape::Rect(rect) => {
                rect.stroke.color == color
                    && contains(rect.rect.expand(pixel), ring)
                    && contains(ring.expand(pixel), rect.rect)
                    && contains(shape.clip_rect, rect.rect)
            }
            _ => false,
        })
    }

    fn dialog_with_text_and_form(scale: Scale, height: f32) -> Program {
        let text = repeated_text(4);
        let dialog = Dialog::primary(TITLE, "Export").text(text);
        let mut program = Program::at_scale(scale, dialog).with_form();
        set_area_height(&mut program, scale, height);
        program
    }

    #[test]
    fn given_low_window_when_dialog_opens_then_full_ring_of_the_first_control_visible() {
        for &scale in Scale::ALL {
            let mut scrolled_count = 0;
            for height in (110..300).step_by(9) {
                let mut program = dialog_with_text_and_form(scale, height as f32);
                program.settle();
                let frame = program.settle();
                if frame.focus() == "view" {
                    continue;
                }
                assert_eq!(frame.focus(), "name", "{scale:?}, {height}");
                let input = frame.input();
                assert!(
                    is_full_ring_visible(&program, &frame, input),
                    "{scale:?}, {height}"
                );
                let text = frame.dialog().body.text.unwrap();
                scrolled_count += u32::from(text.top() < frame.dialog().body.title.text.bottom());
            }
            assert!(scrolled_count > 0, "{scale:?}");
        }
    }

    #[test]
    fn given_control_with_the_focus_when_window_gets_lower_then_its_full_ring_is_visible() {
        for &scale in Scale::ALL {
            let mut program = dialog_with_text_and_form(scale, 340.0);
            assert_eq!(program.settle().focus(), "name");
            for height in [110.0, 340.0, 200.0, 150.0, 125.0] {
                set_area_height(&mut program, scale, height);
                let frame = program.frame(vec![]);
                let input = frame.input();
                assert!(
                    is_full_ring_visible(&program, &frame, input),
                    "{scale:?}, {height}"
                );
            }
        }
    }

    #[test]
    fn given_wheel_that_hides_the_focus_when_key_pressed_then_full_ring_visible_again() {
        let scale = Scale::Percent100;
        let mut program = dialog_with_text_and_form(scale, 150.0);
        program.settle();
        let scroll_input_out_of_view = |program: &mut Program| {
            let over_view = program.area.center_top() + vec2(0.0, 60.0);
            program.frame(vec![Event::PointerMoved(over_view)]);
            program.frame(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0.0, 20.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            }]);
            program.settle()
        };
        program.press_tab_until("name");

        let frame = scroll_input_out_of_view(&mut program);
        let input = frame.input();
        assert!(!is_full_ring_visible(&program, &frame, input));
        set_area_height(&mut program, scale, 140.0);
        let frame = program.settle();
        let input = frame.input();
        assert!(!is_full_ring_visible(&program, &frame, input));

        let key_without_effect_on_empty_input = Key::End;
        let frame = program.press_key(key_without_effect_on_empty_input);
        let input = frame.input();
        assert!(is_full_ring_visible(&program, &frame, input));
    }

    #[test]
    fn given_list_higher_than_the_dialog_when_arrow_keys_pressed_then_selected_row_visible() {
        let ctx = prepared_context(appearance_with(""));
        let labels: Vec<String> = (0..20).map(|index| format!("Folder {index}")).collect();
        let rows: Vec<Row<usize>> = labels
            .iter()
            .enumerate()
            .map(|(index, label)| Row::new(index, label))
            .collect();
        let mut state = ListState::new();
        let area = area_below_menu_row(vec2(WINDOW.x, 200.0));
        let mut run = |events| {
            let input = RawInput {
                events,
                ..window_input()
            };
            ctx.run_ui(input, |ui| {
                let dialog = Dialog::primary(TITLE, "Export");
                let _ = dialog.show(ui, area, |ui| show_folders(ui, &rows, &mut state));
            })
            .drop_without_applying_deltas();
            let selected = state.selected(&rows).next().copied();
            let mut visible = state.visible_rows().iter();
            let place = visible.find(|(row, _)| Some(*row) == selected);
            (selected, place.map(|(_, place)| *place))
        };
        run(vec![]);
        run(vec![]);

        for name in [Key::ArrowDown, Key::ArrowUp] {
            for _ in 0..19 {
                run(vec![key(name, true)]);
                let (selected, place) = run(vec![key(name, false)]);
                let height = place.map(|place| place.height().round());
                assert_eq!(height, Some(28.0), "{selected:?}");
            }
        }
    }

    #[test]
    fn given_low_window_when_dialog_with_a_list_opens_then_its_first_row_visible() {
        let rows = [Row::new(0, "Documents"), Row::new(1, "Pictures")];
        let text = repeated_text(4);
        let mut scrolled_count = 0;
        for height in (110..300).step_by(9) {
            let ctx = prepared_context(appearance_with(""));
            let mut state = ListState::new();
            let area = area_below_menu_row(vec2(WINDOW.x, height as f32));
            let mut text_top_below_title = 0.0;
            for _ in 0..4 {
                ctx.run_ui(window_input(), |ui| {
                    let dialog = Dialog::primary(TITLE, "Export").text(text);
                    let output = dialog.show(ui, area, |ui| show_folders(ui, &rows, &mut state));
                    let shown = output.into_shown().unwrap();
                    text_top_below_title =
                        shown.body.text.unwrap().top() - shown.body.title.text.bottom();
                })
                .drop_without_applying_deltas();
            }
            if !keys::has_focus(&ctx, folders_id()) {
                continue;
            }
            let (row, place) = state.visible_rows()[0];
            assert_eq!((row, place.height().round()), (0, 28.0), "{height}");
            scrolled_count += u32::from(text_top_below_title < 0.0);
        }
        assert!(scrolled_count > 0);
    }

    #[test]
    fn given_partly_hidden_control_when_pressed_then_full_ring_after_the_release() {
        let scale = Scale::Percent100;
        let mut program = dialog_with_text_and_form(scale, 340.0);
        program.settle();
        let opened = program.settle().dialog().body.inner.unwrap();
        program.press_key(Key::Tab);
        assert_eq!(program.settle().focus(), "cancel");
        let footer = program.settle().dialog().rect.bottom() - opened.bottom();
        let height_with_half_input = opened.center().y + footer - program.area.top();
        set_area_height(&mut program, scale, height_with_half_input);
        let before = program.settle().dialog().body.inner.unwrap();

        let position = before.center_top() + vec2(0.0, 6.0);
        program.frame(vec![Event::PointerMoved(position)]);
        program.frame(vec![mouse(position, true)]);
        let frame = program.settle();
        assert_eq!(frame.focus(), "name");
        assert!(!is_full_ring_visible(&program, &frame, before));
        assert_eq!(frame.input(), before);

        let frame = program.frame(vec![mouse(position, false)]);
        let input = frame.input();
        assert!(is_full_ring_visible(&program, &frame, input));
    }

    #[test]
    fn given_view_that_shows_only_a_ring_when_window_gets_higher_then_full_control_visible() {
        let ctx = prepared_context(appearance_with(""));
        let text = repeated_text(4);
        let [high, last] = ["high", "last"].map(Id::unique);
        let run = |events, height| {
            let input = RawInput {
                events,
                ..window_input()
            };
            let area = area_below_menu_row(vec2(WINDOW.x, height));
            frame(&ctx, input, |ui| {
                let dialog = Dialog::primary(TITLE, "Export").text(text);
                let output = dialog.show(ui, area, |ui| {
                    let add = |ui: &mut Ui, id, height| {
                        let (_, rect) = ui.allocate_space(vec2(80.0, height));
                        Control::new(id, rect).act_on_release(ui).response
                    };
                    let control = add(ui, high, 100.0);
                    add(ui, last, 28.0);
                    (control.rect, ui.clip_rect())
                });
                output.into_shown().unwrap().body.inner
            })
        };
        let height_without_view = 68.0;
        let low = height_without_view + 3.0;
        run(vec![], 340.0);
        while !keys::has_focus(&ctx, last) {
            run(vec![key(Key::Tab, true)], 340.0);
            run(vec![key(Key::Tab, false)], 340.0);
        }
        run(vec![], low);
        let mut shift_tab = key(Key::Tab, true);
        if let Event::Key { modifiers, .. } = &mut shift_tab {
            *modifiers = Modifiers::SHIFT;
        }
        run(vec![shift_tab], low);
        let (control, view) = run(vec![], low);
        assert!(keys::has_focus(&ctx, high));
        assert!(!control.intersects(view), "{control:?}, {view:?}");

        let (control, view) = run(vec![], 220.0);
        assert!(
            view.contains_rect(control.expand(4.0)),
            "{control:?}, {view:?}"
        );
    }

    #[test]
    fn given_partly_visible_row_when_pressed_two_times_then_list_stays_below_the_mouse() {
        let rows = [Row::new(0, "Documents"), Row::new(1, "Pictures")];
        let ctx = prepared_context(appearance_with(""));
        let mut state = ListState::new();
        let mut time_secs = 1.0;
        let mut run = |events, height| {
            time_secs += 0.05;
            let input = RawInput {
                time: Some(time_secs),
                events,
                ..window_input()
            };
            let area = area_below_menu_row(vec2(WINDOW.x, height));
            frame(&ctx, input, |ui| {
                let dialog = Dialog::primary(TITLE, "Export").text(TEXT);
                let output = dialog.show(ui, area, |ui| show_folders(ui, &rows, &mut state));
                let list = output.into_shown().unwrap().body.inner;
                (list.response.rect, list.opened)
            })
        };
        run(vec![], 300.0);
        run(vec![], 300.0);
        let tab = |pressed| vec![key(Key::Tab, pressed)];
        run(tab(true), 300.0);
        let (list, _) = run(tab(false), 300.0);
        assert!(!keys::has_focus(&ctx, folders_id()));

        let full_height = run(vec![], 300.0).0.bottom() + 16.0 + 28.0 + 16.0 - 56.0;
        let hidden_part_of_second_row = 14.0;
        let height = full_height - hidden_part_of_second_row;
        run(vec![], height);
        assert_eq!(run(vec![], height).0.top(), list.top());
        let position = list.center_top() + vec2(0.0, 28.0 + 7.0);
        run(vec![Event::PointerMoved(position)], height);
        let mut opened = None;
        for _ in 0..2 {
            for pressed in [true, false] {
                let (place, row) = run(vec![mouse(position, pressed)], height);
                assert_eq!(place.top(), list.top());
                opened = opened.or(row);
            }
        }
        assert_eq!(opened, Some(1));
    }

    #[test]
    fn given_running_command_when_dialog_opens_then_first_control_has_the_focus() {
        let mut program =
            Program::new(Dialog::primary(TITLE, "Export").text(text_longer_than_window()));
        program.dialog = program.dialog.running(Some(started_command(&program.ctx)));

        // The scrollbar appears, so egui discards the first pass. The dialog must not give the
        // focus to a button in that pass.
        assert_eq!(program.settle().focus(), "view");
        let before = program.frame(vec![]).dialog().body.text.unwrap();
        let after = program
            .press_key(Key::ArrowDown)
            .dialog()
            .body
            .text
            .unwrap();
        assert_eq!(after.top(), before.top() - 28.0);
    }

    #[test]
    fn given_disabled_first_control_when_opened_then_next_control_has_the_focus() {
        let disabled_input = |ui: &mut Ui| {
            TextInput::new("Folder", &mut String::new())
                .disabled_reason(Some("The program has only one folder."))
                .show(ui);
        };
        // This control tests a different condition than the text input: in the widget list of
        // egui, a link in a disabled `Ui` still senses clicks.
        let disabled_link = |ui: &mut Ui| {
            ui.add_enabled_ui(false, |ui| text::link(ui, "Folder", TextStyle::Body));
        };
        let first_controls: [fn(&mut Ui); 2] = [disabled_input, disabled_link];
        for (index, add_first) in first_controls.into_iter().enumerate() {
            let ctx = prepared_context(appearance_with(""));
            let mut name = String::new();
            let mut has_focus = false;
            for _ in 0..3 {
                has_focus = frame(&ctx, window_input(), |ui| {
                    let dialog = Dialog::primary(TITLE, "Export");
                    let output = dialog.show(ui, content_area(), |ui| {
                        add_first(ui);
                        TextInput::new("Name", &mut name).show(ui).has_focus()
                    });
                    output.into_shown().unwrap().body.inner
                });
            }

            assert!(has_focus, "first control {index}");
        }
    }

    #[test]
    fn given_dialog_closed_at_the_end_of_its_text_when_opened_again_then_same_first_focus() {
        let mut program =
            Program::new(Dialog::primary(TITLE, "Export").text(text_longer_than_window()));
        program.form = Form::Enabled;
        let first = program.settle();
        assert_eq!(first.focus(), "view");
        let frame = program.press_key(Key::End);
        let input = frame.input();
        assert!(input.bottom() < frame.dialog().buttons.cancel.response.rect.top());
        program.press_key(Key::Escape);

        program.is_dialog_open = true;
        let frame = program.settle();

        assert_eq!(frame.focus(), "view");
        assert_eq!(frame.dialog().body.text, first.dialog().body.text);
    }

    #[test]
    fn given_contents_that_request_the_focus_when_opened_then_they_keep_it() {
        let ctx = prepared_context(appearance_with(""));
        let mut texts = [String::new(), String::new()];
        let mut is_new = true;
        let mut focus = [false; 2];
        for _ in 0..3 {
            focus = frame(&ctx, window_input(), |ui| {
                let dialog = Dialog::primary(TITLE, "Export");
                let output = dialog.show(ui, content_area(), |ui| {
                    let [first, second] = &mut texts;
                    let first = TextInput::new("Name", first).show(ui);
                    let second = TextInput::new("Folder", second).show(ui);
                    if mem::take(&mut is_new) {
                        second.response.request_focus();
                    }
                    [first.has_focus(), second.has_focus()]
                });
                output.into_shown().unwrap().body.inner
            });
        }

        assert_eq!(focus, [false, true]);
    }

    #[test]
    fn given_disabled_action_when_shown_then_reason_next_to_the_buttons() {
        let export = Dialog::primary(TITLE, "Export");
        let mut program = Program::new(export.action_disabled_reason(Some(REASON))).with_form();
        let frame = program.settle();
        let dialog = frame.dialog();
        let with_reason = dialog.rect;
        let reason = dialog.status.text().unwrap();
        let cancel = dialog.buttons.cancel.response.rect;
        assert_eq!(dialog.buttons.action.state, State::Disabled);
        assert_eq!(reason.left(), dialog.rect.left() + 16.0);
        assert!(reason.right() <= cancel.left() - 8.0);
        assert!((reason.center().y - cancel.center().y).abs() <= 0.5);
        assert!(!frame.text(REASON).galley.elided);

        program.press_key(Key::Enter);
        assert_eq!(
            (&program.answers[..], program.page_activation_count),
            (&[][..], 0)
        );

        program.dialog = export;
        let frame = program.frame(vec![]);
        assert_eq!(frame.dialog().status.text(), None);
        assert_eq!(frame.dialog().rect, with_reason);
        assert_eq!(frame.focus(), "name");
        program.press_key(Key::Enter);
        assert_eq!(program.answers, [Answer::Confirm]);
    }

    #[test]
    fn given_narrow_dialog_when_action_is_disabled_then_reason_above_the_buttons() {
        let export = Dialog::primary(TITLE, "Export");
        let mut program = Program::new(export.action_disabled_reason(Some(REASON))).with_form();
        program.area.max.x = 240.0;

        let frame = program.settle();

        let dialog = frame.dialog();
        let reason = dialog.status.text().unwrap();
        assert_eq!(reason.top(), dialog.body.inner.unwrap().bottom() + 16.0);
        assert_eq!(
            reason.bottom() + 8.0,
            dialog.buttons.cancel.response.rect.top()
        );
        assert_eq!(
            dialog.buttons.cancel.response.rect.bottom() + 16.0,
            dialog.rect.bottom()
        );
    }

    #[test]
    fn given_two_dialogs_when_shown_then_only_the_first_until_it_closes() {
        let ctx = prepared_context(appearance_with(""));
        let run = |titles: &[&str]| {
            frame(&ctx, window_input(), |ui| {
                let mut is_shown = vec![];
                for title in titles {
                    let dialog = Dialog::primary(title, "Export");
                    let output = dialog.show(ui, content_area(), |_| {});
                    assert_eq!(output.answer(), None);
                    is_shown.push(output.shown().is_some());
                }
                is_shown
            })
        };

        assert_eq!(run(&["First"]), [true]);
        assert_eq!(run(&["Second", "First"]), [false, true]);
        assert_eq!(run(&["First", "Second"]), [true, false]);
        assert_eq!(run(&["First", "First"]), [true, false]);
        run(&["Second"]);
        assert_eq!(run(&["Second"]), [true]);
    }

    #[test]
    fn given_command_that_closes_the_dialog_when_other_dialog_shown_then_new_first_focus() {
        let mut program = Program::new(Dialog::primary(TITLE, "Export"));
        assert_eq!(program.settle().focus(), "action");
        program.press_key(Key::Enter);
        assert!(!program.is_dialog_open);

        program.dialog = Dialog::danger(QUESTION, "Delete 3 notes");
        program.is_dialog_open = true;

        assert_eq!(program.settle().focus(), "cancel");
        program.press_key(Key::Enter);
        assert_eq!(program.answers, [Answer::Confirm]);
    }

    #[test]
    fn given_menu_item_when_it_opens_a_dialog_then_dialog_has_the_focus() {
        let mut program = Program::new(Dialog::danger(QUESTION, "Delete 3 notes"));
        program.is_dialog_open = false;
        program.settle();
        let ctx = program.ctx.clone();
        let run = |program: &mut Program, has_menu: bool| {
            frame(&ctx, window_input(), |ui| {
                if has_menu {
                    show_menu(ui, OverlayPlace::TopLeftAt(pos2(10.0, 10.0)));
                }
                program.show(ui)
            })
        };

        run(&mut program, true);
        program.is_dialog_open = true;
        run(&mut program, true);
        run(&mut program, false);

        assert_eq!(run(&mut program, false).focus(), "cancel");
    }
}
