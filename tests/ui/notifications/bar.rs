use std::io;

use egui::{Event, Key, PointerButton, Rect, Ui, pos2, vec2};
use egui_muffin::{ActivateEvent, LayerApp, LayerRole, ScreenRect, ShellView};
use muffin_theme::{Focus, Length, Role};
use muffin_ui::probe;
use test_guest::{FocusReport, exit_on_error, fill_surface, light_color, light_length, top_bar};

const NAME: &str = "notify-bar";

fn bell() -> ScreenRect {
    let height = light_length(Length::SizeRow);
    ScreenRect {
        // We put the bell near the right edge of the screen, so the list does not fit at the right
        // of the bell.
        x: 1100,
        y: 0,
        width: 2 * height,
        height,
    }
}

enum Request {
    CallList,
    ReleaseKeyboard,
}

impl Request {
    fn from_event(event: &Event, bell: Rect) -> Option<Self> {
        match event {
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                ..
            } if bell.contains(*pos) => Some(Self::CallList),
            Event::Key {
                key: Key::Enter,
                pressed: true,
                ..
            } => Some(Self::CallList),
            Event::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } => Some(Self::ReleaseKeyboard),
            _ => None,
        }
    }

    fn send(self, app: &mut LayerApp) -> io::Result<()> {
        match self {
            Self::CallList => {
                let activation = ActivateEvent {
                    action: Some("list".to_owned()),
                    anchor: Some(bell()),
                };
                app.activate_role(LayerRole::Notification, activation)
            }
            Self::ReleaseKeyboard => app.release_keyboard(),
        }
    }
}

struct Bar {
    focus: FocusReport,
    count: Option<String>,
}

impl Bar {
    fn show(&mut self, ui: &mut Ui, view: &ShellView) -> Vec<Request> {
        fill_surface(ui, light_color(Role::SurfaceRaised, Focus::Focused));
        let ScreenRect {
            x,
            y,
            width,
            height,
        } = bell();
        let bell = Rect::from_min_size(pos2(x as f32, y as f32), vec2(width as f32, height as f32));
        let fill = light_color(Role::Fill, Focus::Focused);
        ui.painter().rect_filled(bell, 0.0, fill);
        probe::widget(ui.ctx(), "bell", bell);

        self.focus.update(ui);
        self.print_new_count(view);
        ui.input(|input| {
            let requests = input
                .events
                .iter()
                .filter_map(|event| Request::from_event(event, bell));
            requests.collect()
        })
    }

    fn print_new_count(&mut self, view: &ShellView) {
        let count = view.state().statuses.get("notifications.count").cloned();
        if self.count != count {
            println!("{NAME}: count={count:?}");
            self.count = count;
        }
    }
}

fn run() -> io::Result<()> {
    let mut app = LayerApp::open(top_bar(light_length(Length::SizeRow)))?;
    probe::install(app.context(), NAME);
    let view = app.subscribe_to_shell()?;
    let mut bar = Bar {
        focus: FocusReport::new(NAME),
        count: None,
    };
    app.show();
    loop {
        let mut requests = Vec::new();
        app.next_frame(|ui| requests = bar.show(ui, &view))?;
        probe::frame_shown(app.context(), app.surface_rect());
        for request in requests {
            request.send(&mut app)?;
        }
    }
}

fn main() {
    exit_on_error(NAME, run());
}
