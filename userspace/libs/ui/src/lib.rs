//! The toolkit of muffin. It makes egui look as `docs/design/` specifies.
//!
//! [`runtime`] runs an application. A program with its own frame loop does this:
//!
//! ```ignore
//! let mut app = egui_muffin::App::open(640, 480)?;
//! style::apply(app.context(), ThemeSource::system().load());
//! runtime::prepare_input(app.context());
//! probe::install(app.context(), "hello");
//! loop {
//!     app.next_frame(|ui| {
//!         let ctx = ui.ctx();
//!         let title = text::job(ctx, "Hello", TextStyle::Title, Role::Text);
//!         let title = ui.label(title);
//!         probe::widget(ui.ctx(), "title", title.rect);
//!     })?;
//!     probe::frame_shown(app.context(), app.window_rect());
//! }
//! ```

mod arc;

pub mod app;
pub mod audit;
pub mod controls;
pub mod dashed;
pub mod focus_ring;
pub mod fonts;
pub mod format;
pub mod icons;
pub mod keys;
pub mod menu_structure;
pub mod overlay;
pub mod pattern;
pub mod probe;
pub mod runtime;
pub mod scale;
pub mod states;
pub mod style;
pub mod text;
pub mod theme_source;
pub mod tooltip;
pub mod writing;
