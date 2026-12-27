use std::path::Path;
use std::time::{Duration, Instant, SystemTime};
use std::{io, iter, mem};

use compositor_protocol::seat::{self, NotifyConfigChangedRequest, SeatRequest};
use egui::Ui;
use egui_muffin::{
    ActivateEvent, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole, NOTIFICATION_COUNT_KEY,
    NOTIFICATION_LIST_ACTION, Placement, ScreenRect, ShellClient, screen_size_px, wait_for_layers,
};
use muffin_notify::{Cause, NotificationId};
use muffin_settings::SETTINGS_PATH;
use muffin_ui::style::{self, Appearance};
use muffin_ui::theme_source::ThemeSource;
use muffin_ui::{audit, probe, runtime};
use notifications_core::card::{Choice, Clock};
use notifications_core::center::{Center, Entry, Rules};
use notifications_core::list::{List, ListChoice};
use notifications_core::{place, toast};

use crate::NAME;
use crate::launch::focus_or_start_application;
use crate::server::{ConnectionEvent, Server};

const TAKE_KEYBOARD_ACTION: &str = "take-keyboard";

struct Toast {
    id: NotificationId,
    app: LayerApp,
}

impl Toast {
    fn run_frame(
        &mut self,
        center: &mut Center,
        appearance: &Appearance,
    ) -> io::Result<FrameRun<Choice>> {
        let clock = Clock::read(appearance);
        run_frame_if_ready(&mut self.app, |ui| {
            let choice =
                toast::show_and_update_time_on_screen(ui, center, self.id, Instant::now(), clock);
            let position = center.entry(self.id).and_then(Entry::position);
            FrameContent {
                choice,
                new_placement: position
                    .map(|position| place::of_notification(appearance, position)),
            }
        })
    }

    // The activation for the list goes to a visible notification, so the notification has the
    // keyboard for a short time. A key that the user presses in this time must not close it.
    fn discard_input(&mut self, center: &mut Center, appearance: &Appearance) -> io::Result<()> {
        while let FrameRun::Ran { .. } = self.run_frame(center, appearance)? {}
        Ok(())
    }
}

// The first frame of a surface takes long. We open the surface of the next notification in an idle
// moment, so that the notification appears immediately. The fade time belongs to the surface, so
// each cause needs its own one.
#[derive(Default)]
struct PreparedToasts {
    for_user_command: Option<LayerApp>,
    for_event: Option<LayerApp>,
}

impl PreparedToasts {
    const fn for_cause(&mut self, cause: Cause) -> &mut Option<LayerApp> {
        match cause {
            Cause::UserCommand => &mut self.for_user_command,
            Cause::BackgroundEvent => &mut self.for_event,
        }
    }

    fn missing_cause(&self) -> Option<Cause> {
        if self.for_user_command.is_none() {
            Some(Cause::UserCommand)
        } else if self.for_event.is_none() {
            Some(Cause::BackgroundEvent)
        } else {
            None
        }
    }

    fn apps_mut(&mut self) -> impl Iterator<Item = &mut LayerApp> {
        self.for_user_command.iter_mut().chain(&mut self.for_event)
    }

    fn causes_and_apps_mut(&mut self) -> impl Iterator<Item = (Cause, &mut LayerApp)> {
        [
            (Cause::UserCommand, self.for_user_command.as_mut()),
            (Cause::BackgroundEvent, self.for_event.as_mut()),
        ]
        .into_iter()
        .filter_map(|(cause, app)| Some((cause, app?)))
    }
}

struct ListSurface {
    app: LayerApp,
    open_list: Option<OpenList>,
}

struct OpenList {
    list: List,
    anchor: Option<ScreenRect>,
    had_keyboard_in_last_frame: bool,
}

impl ListSurface {
    fn run_frame(
        &mut self,
        center: &Center,
        appearance: &Appearance,
        screen_height_pixels: u32,
    ) -> io::Result<FrameRun<ListChoice>> {
        let Some(OpenList { list, anchor, .. }) = &mut self.open_list else {
            let frame = self.app.next_frame_if_ready(|_| {})?;
            return Ok(frame.map_or(FrameRun::NotReady, |_| FrameRun::Ran { choice: None }));
        };
        let clock = Clock::read(appearance);
        let placement = place::of_list(
            appearance,
            center.entries().len(),
            *anchor,
            screen_height_pixels,
        );
        run_frame_if_ready(&mut self.app, |ui| FrameContent {
            choice: list.show(ui, center, clock),
            new_placement: Some(placement),
        })
    }

    fn close_if_keyboard_lost(&mut self) -> io::Result<bool> {
        let Some(open_list) = &mut self.open_list else {
            return Ok(false);
        };
        let has_keyboard = has_keyboard(&self.app);
        let had_keyboard = mem::replace(&mut open_list.had_keyboard_in_last_frame, has_keyboard);
        let has_lost_keyboard = had_keyboard && !has_keyboard;
        if has_lost_keyboard {
            self.close()?;
        }
        Ok(has_lost_keyboard)
    }

    fn close(&mut self) -> io::Result<()> {
        self.open_list = None;
        self.app.hide()
    }

    fn request_frame_if_open(&mut self) {
        if self.open_list.is_some() {
            self.app.request_frame();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListRun {
    NotReady,
    RanFrame,
    ClosedByKeyboardLoss,
}

enum FrameRun<T> {
    NotReady,
    Ran { choice: Option<T> },
}

struct FrameContent<T> {
    choice: Option<T>,
    new_placement: Option<Placement>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActivatedSurface {
    List,
    Toast {
        id: NotificationId,
        had_keyboard_before: bool,
    },
    PreparedToast(Cause),
}

pub struct Client {
    server: Server,
    center: Center,
    list: ListSurface,
    toasts: Vec<Toast>,
    prepared_toasts: PreparedToasts,
    screen_height_pixels: u32,
    theme_source: ThemeSource,
    appearance: Appearance,
    shell: ShellClient,
    count_in_status: usize,
}

impl Client {
    pub fn open() -> io::Result<Self> {
        let theme_source = ThemeSource::system();
        let appearance = theme_source.load();
        let (width, height) = screen_size_px()?;
        let screen = ScreenSize { width, height };
        let list_height = list::height(&appearance, 0);
        let place = place::of_list(&appearance, None, screen, list_height);
        let mut client = Self {
            server: Server::bind()?,
            center: Center::new(rules(&appearance, screen)),
            list: ListSurface {
                // The list and the notifications can be in the same corner. The user opened the
                // list, so it must cover them.
                app: open_surface(&appearance, Layer::Overlay, list_placement, Duration::ZERO)?,
                open_list: None,
            },
            toasts: Vec::new(),
            prepared_toasts: PreparedToasts::default(),
            screen_height_pixels,
            theme_source,
            appearance,
            shell: ShellClient::open()?,
            count_in_status: 0,
        };
        // The compositor sends the event about changed settings only to a connected client. We
        // read the settings again, because they can change before the first surface connects.
        client.reload_appearance()?;
        while client.prepare_missing_toast()? {}
        Ok(client)
    }

    pub fn wait_for_work(&mut self) -> io::Result<()> {
        let toasts = self.toasts.iter_mut().map(|toast| &mut toast.app);
        let apps = iter::once(&mut self.list.app)
            .chain(toasts)
            .chain(self.prepared_toasts.apps_mut());
        wait_for_layers(apps, &self.server.streams())
    }

    /// Returns `false` when there was no work.
    pub fn do_pending_work(&mut self) -> io::Result<bool> {
        let mut has_worked = self.receive_from_applications()?;
        // A press on the icon `bell` takes the keyboard from an open list, which closes the list.
        // The press also sends an activation. We run the list before we answer the activation. If
        // the answer does not know that the press closed the list, it opens the list again.
        let list_run = self.run_list()?;
        has_worked |= list_run != ListRun::NotReady;

        let mut activations = Vec::new();
        if let Some(activation) = self.list.app.take_activation() {
            activations.push((ActivatedSurface::List, activation));
        }
        let mut choices = Vec::new();
        for toast in &mut self.toasts {
            let had_keyboard_before = has_keyboard(&toast.app);
            if let FrameRun::Ran { choice } = toast.run_frame(&mut self.center, &self.appearance)? {
                has_worked = true;
                choices.extend(choice.map(|choice| (toast.id, choice)));
            }
            if let Some(activation) = toast.app.take_activation() {
                let surface = ActivatedSurface::Toast {
                    id: toast.id,
                    had_keyboard_before,
                };
                activations.push((surface, activation));
            }
        }
        for (id, choice) in choices {
            self.apply_choice(id, choice)?;
        }
        for (cause, app) in self.prepared_toasts.causes_and_apps_mut() {
            has_worked |= app.next_frame_if_ready(|_| {})?.is_some();
            if let Some(activation) = app.take_activation() {
                activations.push((ActivatedSurface::PreparedToast(cause), activation));
            }
        }
        for (surface, activation) in activations {
            self.answer_activation(surface, activation, list_run)?;
        }

        has_worked |= self.follow_settings()?;
        has_worked |= self.hide_removed_toasts()?;
        has_worked |= self.show_new_toasts()?;
        has_worked |= self.update_count_status()?;
        if !has_worked {
            has_worked = self.prepare_missing_toast()?;
        }
        Ok(has_worked)
    }

    fn receive_from_applications(&mut self) -> io::Result<bool> {
        let events = self.server.receive_pending_events()?;
        let has_events = !events.is_empty();
        for event in events {
            match event {
                ConnectionEvent::NotificationArrived(connection, notification) => {
                    let id = self.center.add(connection, notification, SystemTime::now());
                    self.server.respond(connection, id);
                }
                ConnectionEvent::Ended(connection) => {
                    self.center.disconnect(connection);
                    for toast in &mut self.toasts {
                        toast.app.request_frame();
                    }
                }
            }
        }
        if has_received {
            self.list_changed()?;
        }
        Ok(has_events)
    }

    fn run_list(&mut self) -> io::Result<ListRun> {
        let clock = clock(&self.appearance);
        let ListSurface {
            app,
            list,
            had_keyboard,
            anchor: _,
        } = &mut self.list;
        if !app.is_visible() {
            let has_frame = app.next_frame_if_ready(|_| {})?.is_some();
            return Ok(ListRun {
                has_frame,
                has_lost_keyboard: false,
            });
        }
        let is_quiet = self.appearance.settings.is_quiet_mode_on;
        let center = &self.center;
        let mut choice = None;
        let times = app.next_frame_if_ready(|ui| {
            // egui can run the code two times for one frame. Only the first run has the input.
            let shown = list.show(ui, center, is_quiet, clock);
            choice = choice.or(shown);
        })?;
        let FrameRun::Ran { choice } = run else {
            return Ok(ListRun::NotReady);
        };
        let has_lost_keyboard = self.list.close_if_keyboard_lost()?;
        match choice {
            None => {}
            Some(ListChoice::Hide) => self.list.close()?,
            Some(ListChoice::SetQuietMode(is_on)) => self.set_quiet_mode(is_on)?,
            Some(ListChoice::Notification(id, choice)) => self.apply_choice(id, choice)?,
        }
        Ok(if has_lost_keyboard {
            ListRun::ClosedByKeyboardLoss
        } else {
            ListRun::RanFrame
        })
    }

    fn apply_choice(&mut self, id: NotificationId, choice: Choice) -> io::Result<()> {
        match choice {
            Choice::Close => self.center.close(id),
            Choice::StartAction => {
                if let Some(connection) = self.center.take_action(id) {
                    self.server.send_action(connection, id);
                }
            }
            Choice::OpenSource => {
                let Some(Entry { notification, .. }) = self.center.entry(id) else {
                    return Ok(());
                };
                match focus_or_start_application(&notification.source.app_id) {
                    // Only the user closes a critical notification.
                    Ok(()) if notification.is_critical => {}
                    Ok(()) => self.center.close(id),
                    Err(e) => println!("{NAME}: cannot open the source: {e}"),
                }
            }
        }
        self.list_changed()
    }

    fn answer_activation(
        &mut self,
        surface: ActivatedSurface,
        activation: ActivateEvent,
        list_run: ListRun,
    ) -> io::Result<()> {
        let ActivateEvent { action, anchor } = activation;
        match (surface, action.as_deref()) {
            // The surface has the keyboard already.
            (ActivatedSurface::Toast { .. }, None)
            | (ActivatedSurface::List, Some(TAKE_KEYBOARD_ACTION)) => Ok(()),
            (_, Some(NOTIFICATION_LIST_ACTION)) => {
                if self.list.open_list.is_some() {
                    self.list.close()?;
                } else if list_run != ListRun::ClosedByKeyboardLoss {
                    self.open_list(anchor)?;
                }
                if surface == ActivatedSurface::List {
                    return Ok(());
                }
                self.decline_activation(surface)
            }
            (ActivatedSurface::List, None) if self.list.open_list.is_some() => {
                self.go_from_list_to_newest_toast()
            }
            _ => self.decline_activation(surface),
        }
    }

    // The shortcut for the newest notification activates the surface that appeared last, and that
    // surface can be the list.
    fn go_from_list_to_newest_toast(&mut self) -> io::Result<()> {
        if self.toasts.is_empty() {
            return Ok(());
        }
        self.list.close()?;
        let activation = ActivateEvent {
            action: None,
            anchor: None,
        };
        self.list
            .app
            .activate_role(LayerRole::Notification, activation)
    }

    fn decline_activation(&mut self, surface: ActivatedSurface) -> io::Result<()> {
        // Without `release_keyboard`, the keys of the user wait for a hidden surface that does not
        // appear.
        match surface {
            ActivatedSurface::List => self.list.app.release_keyboard(),
            ActivatedSurface::PreparedToast(cause) => match self.prepared_toasts.for_cause(cause) {
                Some(app) => app.release_keyboard(),
                None => Ok(()),
            },
            ActivatedSurface::Toast {
                id,
                had_keyboard_before,
            } => {
                let Some(toast) = self.toasts.iter_mut().find(|toast| toast.id == id) else {
                    return Ok(());
                };
                if !had_keyboard_before {
                    // Without this call, the notification gets the keyboard when the list closes.
                    toast.app.release_keyboard()?;
                }
                toast.discard_input(&mut self.center, &self.appearance)
            }
        }
    }

    fn open_list(&mut self, anchor: Option<ScreenRect>) -> io::Result<()> {
        self.list.open_list = Some(OpenList {
            list: List::new(&self.center),
            anchor,
            had_keyboard_in_last_frame: false,
        });
        self.list.app.show();
        self.run_list()?;
        let activation = ActivateEvent {
            action: Some(TAKE_KEYBOARD_ACTION.to_owned()),
            anchor: None,
        };
        self.list
            .app
            .activate_role(LayerRole::Notification, activation)
    }

    fn hide_removed_toasts(&mut self) -> io::Result<bool> {
        let center = &self.center;
        let ListSurface { app, list, .. } = &mut self.list;
        let times = app.next_frame(|ui| {
            // The user did not see the list before, so there is no choice.
            list.show(ui, center, is_quiet, clock);
        });
        times.map(drop)
    }

    /// Gives the list the place for all notifications.
    fn place_list(&mut self) -> io::Result<()> {
        let height = list::height(&self.appearance, self.center.entries().len());
        let place = place::of_list(&self.appearance, self.list.anchor, self.screen, height);
        set_placement(&mut self.list.app, place)
    }

    /// The visible list shows a change of the notifications in the next frame.
    fn list_changed(&mut self) -> io::Result<()> {
        if self.list.app.is_visible() {
            self.place_list()?;
            self.list.app.request_frame();
        }
        Ok(())
    }

    /// Removes the surfaces of the notifications that left the screen, and shows the new ones
    /// in the sequence of their arrival.
    fn update_toasts(&mut self) -> io::Result<bool> {
        let mut has_changed = false;
        let mut index = 0;
        while let Some(toast) = self.toasts.get(index) {
            let entry = self.center.entry(toast.id);
            if entry.is_some_and(|entry| entry.position().is_some()) {
                index += 1;
            } else {
                self.toasts.remove(index).app.hide()?;
                has_changed = true;
            }
        }
        let new: Vec<_> = self
            .center
            .entries()
            .iter()
            .filter(|entry| entry.is_on_screen())
            .filter(|entry| self.toasts.iter().all(|toast| toast.id != entry.id))
            .map(|entry| (entry.id, entry.notification.cause))
            .collect();
        for (id, position, cause) in new {
            let place = place::of_notification(&self.appearance, position);
            let spare = self.spares.iter().position(|spare| spare.cause == cause);
            let mut app = match spare {
                Some(index) => self.spares.swap_remove(index).app,
                None => open_toast_surface(&self.appearance, place, cause)?,
            };
            set_placement(&mut app, place)?;
            app.show();
            let mut toast = Toast { id, app };
            let run = toast.run_frame(&mut self.center, &self.appearance)?;
            self.toasts.push(toast);
            if let FrameRun::Ran {
                choice: Some(choice),
            } = run
            {
                self.apply_choice(id, choice)?;
            }
        }
        Ok(has_new)
    }

    fn prepare_missing_toast(&mut self) -> io::Result<bool> {
        let Some(cause) = self.prepared_toasts.missing_cause() else {
            return Ok(false);
        };
        let app = open_toast_surface(&self.appearance, cause)?;
        *self.prepared_toasts.for_cause(cause) = Some(app);
        Ok(true)
    }

    fn update_count_status(&mut self) -> io::Result<bool> {
        let count = self.center.entries().len();
        if self.count_in_status == count {
            return Ok(false);
        }
        let value = (count > 0).then(|| count.to_string());
        self.shell
            .set_status(NOTIFICATION_COUNT_KEY, value.as_deref())?;
        self.count_in_status = count;
        Ok(true)
    }

    fn follow_settings(&mut self) -> io::Result<bool> {
        let mut has_changed = false;
        for app in self.apps_mut() {
            has_changed |= app.take_config_changed();
        }
        if has_changed {
            self.reload_appearance()?;
        }
        Ok(has_changed)
    }

    fn reload_appearance(&mut self) -> io::Result<()> {
        let old = mem::replace(&mut self.appearance, self.theme_source.load());
        if self.appearance == old {
            return Ok(());
        }
        self.center
            .set_rules(Rules::new(&self.appearance, self.screen_height_pixels));
        // `style::apply` makes all glyphs again, which is slow.
        if !self.appearance.has_same_style(&old) {
            let appearance = self.appearance.clone();
            for app in self.apps_mut() {
                style::apply(app.context(), appearance.clone());
            }
        }
        if self.appearance.times().fade != old.times().fade {
            // The fade time of an open surface cannot change.
            self.prepared_toasts = PreparedToasts::default();
        }
        for Toast { id, app } in &mut self.toasts {
            let entry = self.center.entry(*id);
            if let Some(position) = entry.and_then(|entry| entry.position()) {
                set_placement(app, place::of_notification(&self.appearance, position))?;
                app.request_frame();
            }
        }
        self.list_changed()
    }

    fn set_quiet_mode(&mut self, is_on: bool) -> io::Result<()> {
        // A different program can change the other settings at the same time.
        let mut settings = self.theme_source.load().settings;
        settings.is_quiet_mode_on = is_on;
        if let Err(e) = settings.store(Path::new(SETTINGS_PATH)) {
            println!("{NAME}: cannot store the settings: {e}");
            // The toggle shows the old value again.
            return self.list_changed();
        }
        let request = SeatRequest::NotifyConfigChanged(NotifyConfigChangedRequest {});
        seat::call(&compositor_protocol::connect()?, request)?;
        self.reload_appearance()
    }

    fn apps_mut(&mut self) -> impl Iterator<Item = &mut LayerApp> {
        let toasts = self.toasts.iter_mut().map(|toast| &mut toast.app);
        iter::once(&mut self.list.app)
            .chain(toasts)
            .chain(self.prepared_toasts.apps_mut())
    }
}

fn run_frame_if_ready<T>(
    app: &mut LayerApp,
    mut show: impl FnMut(&mut Ui) -> FrameContent<T>,
) -> io::Result<FrameRun<T>> {
    let mut first_choice = None;
    let times = app.next_frame_with_placement_if_ready(|ui| {
        let FrameContent {
            choice,
            new_placement,
        } = show(ui);
        // egui can call `show` more than one time for one frame, and only the first call has the
        // input of the user.
        first_choice = first_choice.take().or(choice);
        new_placement
    })?;
    if times.is_none() {
        return Ok(FrameRun::NotReady);
    }
    probe::frame_shown(app.context(), app.surface_rect());
    Ok(FrameRun::Ran {
        choice: first_choice,
    })
}

fn has_keyboard(app: &LayerApp) -> bool {
    app.context().input(|input| input.focused)
}

fn clock(appearance: &Appearance) -> Clock {
    Clock {
        now: SystemTime::now(),
        date_format: appearance.settings.date_format,
    }
}

fn rules(appearance: &Appearance, screen: ScreenSize) -> Rules {
    let settings = &appearance.settings;
    Rules {
        max_on_screen: settings.max_visible_notifications.get() as usize,
        position_count: place::position_count(appearance, screen),
        time: Duration::from_secs(settings.notification_duration.get().into()),
        is_quiet: settings.is_quiet_mode_on,
    }
}

fn open_toast_surface(
    appearance: &Appearance,
    placement: Placement,
    cause: Cause,
) -> io::Result<LayerApp> {
    let fade_time = match cause {
        Cause::UserCommand => Duration::ZERO,
        Cause::BackgroundEvent => appearance.times().fade,
    };
    let placement = place::of_notification(appearance, 0);
    open_surface(appearance, Layer::Notification, placement, fade_time)
}

fn open_surface(
    appearance: &Appearance,
    layer: Layer,
    placement: Placement,
    fade_time: Duration,
) -> io::Result<LayerApp> {
    let mut app = LayerApp::open(LayerOptions {
        role: LayerRole::Notification,
        layer,
        placement,
        keyboard_mode: KeyboardMode::OnActivation,
        fade_time,
    })?;
    style::apply(app.context(), appearance.clone());
    runtime::prepare_input(app.context());
    probe::install(app.context(), NAME);
    audit::install(app.context());
    app.next_frame(|_| {})?;
    Ok(app)
}

/// Moves a surface. When the function returns, the event with the new place and the new size
/// arrived. The next frame that reads the events has them.
fn set_placement(app: &mut LayerApp, placement: Placement) -> io::Result<()> {
    app.set_placement(placement)?;
    // The event comes after the response. The response to the second request comes after the
    // event, so the event is there when this call returns.
    app.set_placement(placement)
}
