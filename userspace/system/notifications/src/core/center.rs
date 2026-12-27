use std::time::{Duration, Instant, SystemTime};

use muffin_notify::{Notification, NotificationId};
use muffin_ui::style::Appearance;

use crate::place;

// An application can send a text that is much longer than the line that shows it. No line of a
// notification has space for this number of characters.
const MAX_LINE_CHARS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    pub max_visible_notifications: usize,
    pub position_count: usize,
    pub max_time_on_screen: Duration,
    pub is_quiet_mode_on: bool,
}

impl Rules {
    #[must_use]
    pub fn new(appearance: &Appearance, screen_height_pixels: u32) -> Self {
        let settings = &appearance.settings;
        Self {
            max_visible_notifications: settings.max_visible_notifications.get() as usize,
            position_count: place::position_count(appearance, screen_height_pixels),
            max_time_on_screen: Duration::from_secs(settings.notification_duration.get().into()),
            is_quiet_mode_on: settings.is_quiet_mode_on,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: NotificationId,
    pub notification: Notification,
    pub arrived_at: SystemTime,
    open_connection: Option<ConnectionId>,
    on_screen: Option<OnScreen>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action<'a> {
    pub label: &'a str,
    /// This is `false` after the application ended its connection.
    pub is_available: bool,
}

impl Entry {
    /// Position 0 is the nearest to the corner of the screen. A notification that is only in the
    /// list has no position.
    #[must_use]
    pub fn position(&self) -> Option<usize> {
        self.on_screen.as_ref().map(|on_screen| on_screen.position)
    }

    #[must_use]
    pub const fn is_on_screen(&self) -> bool {
        self.on_screen.is_some()
    }

    #[must_use]
    pub fn action(&self) -> Option<Action<'_>> {
        let label = self.notification.action_label.as_deref()?;
        Some(Action {
            label,
            is_available: self.open_connection.is_some(),
        })
    }
}

#[derive(Debug, Clone)]
struct OnScreen {
    position: usize,
    used_time: Stopwatch,
}

#[derive(Debug, Clone, Default)]
struct Stopwatch {
    elapsed: Duration,
    running_since: Option<Instant>,
}

impl Stopwatch {
    fn start(&mut self, now: Instant) {
        self.running_since = Some(now);
    }

    fn stop(&mut self, now: Instant) {
        if let Some(since) = self.running_since.take() {
            self.elapsed += now.saturating_duration_since(since);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeOnScreen {
    Remaining(Duration),
    /// The notification is critical, or it has the cursor or the focus.
    Unlimited,
    Over,
}

#[derive(Debug)]
pub struct Center {
    rules: Rules,
    entries: Vec<Entry>,
    last_id: u64,
}

impl Center {
    #[must_use]
    pub fn new(rules: Rules) -> Self {
        Self {
            rules,
            entries: Vec::new(),
            last_id: 0,
        }
    }

    #[must_use]
    pub const fn rules(&self) -> &Rules {
        &self.rules
    }

    /// The newest notification is at the end. A notification that leaves the screen stays here
    /// until [`Self::close`] or [`Self::take_action`] removes it.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    #[must_use]
    pub fn entry(&self, id: NotificationId) -> Option<&Entry> {
        self.index_of(id).map(|index| &self.entries[index])
    }

    fn index_of(&self, id: NotificationId) -> Option<usize> {
        // `add` gives each notification a higher id than the one before it.
        self.entries
            .binary_search_by_key(&id, |entry| entry.id)
            .ok()
    }

    #[must_use]
    pub fn is_on_screen(&self, id: NotificationId) -> bool {
        self.entry(id).is_some_and(Entry::is_on_screen)
    }

    pub fn add(
        &mut self,
        connection: ConnectionId,
        notification: Notification,
        arrived_at: SystemTime,
    ) -> NotificationId {
        self.last_id += 1;
        let id = NotificationId(self.last_id);
        let is_permitted = notification.is_critical || !self.rules.is_quiet_mode_on;
        let has_capacity = self.on_screen_count() < self.rules.max_visible_notifications;
        let position = self
            .lowest_free_position()
            .filter(|_| is_permitted && has_capacity);
        self.entries.push(Entry {
            id,
            notification: with_single_line_texts(notification),
            arrived_at,
            open_connection: Some(connection),
            on_screen: position.map(|position| OnScreen {
                position,
                used_time: Stopwatch::default(),
            }),
        });
        id
    }

    pub fn close(&mut self, id: NotificationId) {
        if let Some(index) = self.index_of(id) {
            self.entries.remove(index);
        }
    }

    /// Closes the notification and returns the connection that gets the action. If the
    /// notification has no available action, it stays, and the result is `None`.
    pub fn take_action(&mut self, id: NotificationId) -> Option<ConnectionId> {
        let entry = self.entry(id)?;
        entry.action()?;
        let connection = entry.open_connection?;
        self.close(id);
        Some(connection)
    }

    pub fn disconnect(&mut self, connection: ConnectionId) {
        for entry in &mut self.entries {
            if entry.open_connection == Some(connection) {
                entry.open_connection = None;
            }
        }
    }

    /// Call this function in each frame of the notification. The time between two calls counts
    /// when the notification had neither the cursor nor the focus at the first of them. The
    /// notification leaves the screen when its time is over.
    pub fn update_time_on_screen(
        &mut self,
        id: NotificationId,
        has_cursor_or_focus: bool,
        now: Instant,
    ) -> TimeOnScreen {
        let Some(index) = self.index_of(id) else {
            return TimeOnScreen::Over;
        };
        let entry = &mut self.entries[index];
        let Some(OnScreen { used_time, .. }) = &mut entry.on_screen else {
            return TimeOnScreen::Over;
        };
        used_time.stop(now);
        if has_cursor_or_focus || entry.notification.is_critical {
            return TimeOnScreen::Unlimited;
        }
        used_time.start(now);
        let remaining = self
            .rules
            .max_time_on_screen
            .saturating_sub(used_time.elapsed);
        if remaining.is_zero() {
            entry.on_screen = None;
            return TimeOnScreen::Over;
        }
        TimeOnScreen::Remaining(remaining)
    }

    /// A critical notification leaves the screen only when other critical notifications have all
    /// positions.
    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
        for entry in &mut self.entries {
            let has_space = entry
                .position()
                .is_some_and(|position| position < rules.position_count);
            if !entry.notification.is_critical && (rules.is_quiet_mode_on || !has_space) {
                entry.on_screen = None;
            }
        }
        let excess_count = self
            .on_screen_count()
            .saturating_sub(rules.max_visible_notifications);
        for _ in 0..excess_count {
            self.take_highest_normal_position();
        }
        self.move_critical_into_screen();
    }

    fn take_highest_normal_position(&mut self) -> Option<usize> {
        self.entries
            .iter_mut()
            .filter(|entry| !entry.notification.is_critical)
            .max_by_key(|entry| entry.position())?
            .on_screen
            .take()
            .map(|on_screen| on_screen.position)
    }

    fn move_critical_into_screen(&mut self) {
        for index in 0..self.entries.len() {
            let is_outside = self.entries[index]
                .position()
                .is_some_and(|position| position >= self.rules.position_count);
            if !is_outside {
                continue;
            }
            let new_position = self
                .lowest_free_position()
                .or_else(|| self.take_highest_normal_position());
            let on_screen = &mut self.entries[index].on_screen;
            *on_screen = on_screen
                .take()
                .zip(new_position)
                .map(|(on_screen, position)| OnScreen {
                    position,
                    ..on_screen
                });
        }
    }

    fn on_screen_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.is_on_screen())
            .count()
    }

    fn lowest_free_position(&self) -> Option<usize> {
        (0..self.rules.position_count).find(|&position| {
            self.entries
                .iter()
                .all(|entry| entry.position() != Some(position))
        })
    }
}

fn with_single_line_texts(mut notification: Notification) -> Notification {
    let texts = [
        Some(&mut notification.title),
        Some(&mut notification.text),
        Some(&mut notification.source.name),
        notification.action_label.as_mut(),
    ];
    for text in texts.into_iter().flatten() {
        *text = single_line(text);
    }
    notification
}

fn single_line(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    words.join(" ").chars().take(MAX_LINE_CHARS).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use muffin_notify::{Cause, NotificationKind, Source};

    use super::*;

    pub(crate) const RULES: Rules = Rules {
        max_visible_notifications: 3,
        position_count: 8,
        max_time_on_screen: Duration::from_secs(6),
        is_quiet_mode_on: false,
    };

    pub(crate) const CONNECTION: ConnectionId = ConnectionId(1);

    pub(crate) fn notification(title: &str) -> Notification {
        Notification {
            title: title.to_owned(),
            text: "Shopping list".to_owned(),
            source: Source {
                app_id: "notes".to_owned(),
                name: "Notes".to_owned(),
            },
            kind: NotificationKind::Success,
            is_critical: false,
            action_label: Some("Undo".to_owned()),
            cause: Cause::UserCommand,
        }
    }

    pub(crate) fn critical(title: &str) -> Notification {
        Notification {
            is_critical: true,
            ..notification(title)
        }
    }

    pub(crate) fn add(center: &mut Center, notification: Notification) -> NotificationId {
        center.add(CONNECTION, notification, SystemTime::UNIX_EPOCH)
    }

    fn center_with(rules: Rules, notifications: &[Notification]) -> (Center, Vec<NotificationId>) {
        let mut center = Center::new(rules);
        let ids = notifications
            .iter()
            .map(|notification| add(&mut center, notification.clone()))
            .collect();
        (center, ids)
    }

    fn remaining(seconds: u64) -> TimeOnScreen {
        TimeOnScreen::Remaining(Duration::from_secs(seconds))
    }

    fn positions(center: &Center) -> Vec<Option<usize>> {
        center.entries().iter().map(Entry::position).collect()
    }

    #[test]
    fn given_closed_notification_when_new_one_arrives_then_lowest_free_position() {
        let normal = notification("x");
        let (mut center, ids) = center_with(RULES, &[normal.clone(), normal.clone(), normal]);
        assert_eq!(positions(&center), [Some(0), Some(1), Some(2)]);

        center.close(ids[1]);
        assert_eq!(positions(&center), [Some(0), Some(2)]);
        add(&mut center, notification("x"));

        assert_eq!(positions(&center), [Some(0), Some(2), Some(1)]);
    }

    #[test]
    fn given_visible_limit_reached_when_critical_one_arrives_then_only_in_the_list() {
        let (mut center, _) = center_with(RULES, &["a", "b", "c"].map(notification));

        add(&mut center, critical("d"));

        assert_eq!(positions(&center), [Some(0), Some(1), Some(2), None]);
    }

    #[test]
    fn given_small_screen_when_notifications_arrive_then_only_positions_with_space() {
        let rules = Rules {
            position_count: 1,
            ..RULES
        };

        let (center, _) = center_with(rules, &["a", "b"].map(notification));

        assert_eq!(positions(&center), [Some(0), None]);
    }

    #[test]
    fn given_quiet_mode_when_notifications_arrive_then_only_critical_on_the_screen() {
        let rules = Rules {
            is_quiet_mode_on: true,
            ..RULES
        };

        let (center, _) = center_with(rules, &[notification("a"), critical("b")]);

        assert_eq!(positions(&center), [None, Some(0)]);
    }

    #[test]
    fn given_cursor_or_focus_when_time_passes_then_it_does_not_count() {
        let (mut center, ids) = center_with(RULES, &[notification("a")]);
        let start = Instant::now();
        let mut time_at = |second, has_cursor_or_focus| {
            let now = start + Duration::from_secs(second);
            center.update_time_on_screen(ids[0], has_cursor_or_focus, now)
        };

        assert_eq!(time_at(10, false), remaining(6), "the first frame");
        assert_eq!(time_at(12, true), TimeOnScreen::Unlimited);
        assert_eq!(time_at(100, false), remaining(4));
        assert_eq!(time_at(103, false), remaining(1));
        assert_eq!(time_at(104, false), TimeOnScreen::Over);

        assert_eq!(positions(&center), [None]);
    }

    #[test]
    fn given_new_time_when_counted_then_it_applies_to_the_visible_notification() {
        let (mut center, ids) = center_with(RULES, &[notification("a")]);
        let start = Instant::now();
        center.update_time_on_screen(ids[0], false, start);

        center.set_rules(Rules {
            max_time_on_screen: Duration::from_secs(10),
            ..RULES
        });

        let time = center.update_time_on_screen(ids[0], false, start + Duration::from_secs(7));
        assert_eq!(time, remaining(3));
    }

    #[test]
    fn given_critical_notification_when_time_passes_then_it_stays() {
        let (mut center, ids) = center_with(RULES, &[critical("a")]);
        let start = Instant::now();
        center.update_time_on_screen(ids[0], false, start);

        let time = center.update_time_on_screen(ids[0], false, start + Duration::from_secs(1000));

        assert_eq!(time, TimeOnScreen::Unlimited);
        assert_eq!(positions(&center), [Some(0)]);
    }

    #[test]
    fn given_new_rules_when_set_then_screen_obeys_them_and_critical_stays() {
        let arrivals = [critical("a"), notification("b"), notification("c")];
        for (rules, expected) in [
            (
                Rules {
                    max_visible_notifications: 2,
                    ..RULES
                },
                [Some(0), Some(1), None],
            ),
            (
                Rules {
                    max_visible_notifications: 1,
                    ..RULES
                },
                [Some(0), None, None],
            ),
            (
                Rules {
                    is_quiet_mode_on: true,
                    ..RULES
                },
                [Some(0), None, None],
            ),
            (
                Rules {
                    position_count: 2,
                    ..RULES
                },
                [Some(0), Some(1), None],
            ),
        ] {
            let (mut center, _) = center_with(RULES, &arrivals);

            center.set_rules(rules);

            assert_eq!(positions(&center), expected, "{rules:?}");
        }
    }

    #[test]
    fn given_more_critical_ones_than_the_limit_when_rules_set_then_all_stay() {
        let (mut center, _) = center_with(RULES, &[critical("a"), critical("b")]);

        center.set_rules(Rules {
            max_visible_notifications: 1,
            ..RULES
        });

        assert_eq!(positions(&center), [Some(0), Some(1)]);
    }

    #[test]
    fn given_critical_one_outside_a_smaller_screen_when_position_is_free_then_it_moves_there() {
        let arrivals = [notification("a"), notification("b"), critical("c")];
        let (mut center, ids) = center_with(RULES, &arrivals);
        center.close(ids[0]);

        center.set_rules(Rules {
            position_count: 2,
            ..RULES
        });

        assert_eq!(positions(&center), [Some(1), Some(0)]);
    }

    #[test]
    fn given_critical_ones_outside_a_smaller_screen_when_rules_set_then_they_replace_only_normal_ones()
     {
        let [normal, critical] = [notification("a"), critical("b")];
        for (arrivals, expected) in [
            (
                [normal.clone(), normal, critical.clone()],
                [Some(0), None, Some(1)],
            ),
            (
                [critical.clone(), critical.clone(), critical],
                [Some(0), Some(1), None],
            ),
        ] {
            let (mut center, _) = center_with(RULES, &arrivals);

            center.set_rules(Rules {
                position_count: 2,
                ..RULES
            });

            assert_eq!(positions(&center), expected);
        }
    }

    #[test]
    fn given_action_when_taken_then_closed_only_while_its_connection_is_open() {
        let without_action = Notification {
            action_label: None,
            ..notification("b")
        };
        let arrivals = [notification("a"), without_action, notification("c")];
        let (mut center, ids) = center_with(RULES, &arrivals);

        assert_eq!(center.take_action(ids[0]), Some(CONNECTION));
        assert_eq!(center.take_action(ids[0]), None);
        assert_eq!(center.take_action(ids[1]), None);
        center.disconnect(CONNECTION);
        assert_eq!(center.take_action(ids[2]), None);

        let kept: Vec<_> = center.entries().iter().map(|entry| entry.id).collect();
        assert_eq!(kept, ids[1..]);
    }

    #[test]
    fn given_two_connections_when_one_ends_then_only_its_actions_are_not_available() {
        let mut center = Center::new(RULES);
        for connection in [CONNECTION, ConnectionId(2)] {
            center.add(connection, notification("a"), SystemTime::UNIX_EPOCH);
        }

        center.disconnect(CONNECTION);

        let are_available: Vec<_> = center
            .entries()
            .iter()
            .map(|entry| entry.action().unwrap().is_available)
            .collect();
        assert_eq!(are_available, [false, true]);
    }

    #[test]
    fn given_text_with_lines_when_added_then_one_line_of_limited_length() {
        let mut long = notification("The  note\nis\tin the bin ");
        long.text = "x".repeat(MAX_LINE_CHARS + 1);
        let (center, _) = center_with(RULES, &[long]);

        let Notification { title, text, .. } = &center.entries()[0].notification;
        assert_eq!(title, "The note is in the bin");
        assert_eq!(text.chars().count(), MAX_LINE_CHARS);
    }
}
