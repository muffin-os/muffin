[Design](../README.md) › [Components](README.md) › Notification

# Notification

A notification tells the user about an event that the user does not start at that moment.
A notification can also follow a command of the user, for example to offer `Undo`.
Notifications appear at the bottom left of the screen, above the windows.

![This mock shows three notifications in the light theme and the dark theme. One is critical, one has Undo, and one is a message.](../mocks/notification.svg)

## Sizes

| Part | Size |
|---|---|
| Width | 356 px |
| Height | The notification is 80 px high. This height is sufficient for three lines of text. |
| Distance from the left edge and the bottom edge of the screen | 12 px |
| Distance between two notifications | 8 px |
| Padding | 12 px |
| Outline | The outline is 1 px wide. The outline of a critical notification is 2 px wide. |
| Icon | The icon has a size of 16 px. It is at the top left. |
| Title | The text size is 14 px / 20 px. The weight is 600. The title is 36 px from the left edge. |
| Text | The text size is 14 px / 20 px. The text has one line. |
| Source and time | 12 px / 16 px |
| Close button | The close button is a 16 px `close` icon at the top right. The icon is in a target of 28 px × 28 px. |
| Action button | The action button is 28 px high. It is 72 px wide or wider. It is at the bottom right. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Fill | `surface-raised` | `slate-100` | `slate-800` |
| Outline | `border-strong` | `slate-500` | `slate-400` |
| Outline of a critical notification | `danger-border` | `rose-600` | `rose-300` |
| Title and text | `text` | `slate-900` | `slate-100` |
| Source, time, and close icon | `text-muted` | `slate-600` | `slate-400` |
| Icon of a status | The role is `danger-text`, `warning-text`, `success-text`, or `info-text`. | The color is step 700 of the hue. | The color is step 300 of the hue. |

## States

| State | Look |
|---|---|
| default | The notification has the colors that the color table shows. |
| hover | The look does not change. The time limit stops while the cursor is on the notification. |
| focus | The notification has a [focus ring](../behaviors/focus.md) inside the outline. `Super`+`N` gives the focus to the newest notification. |
| pressed | The look does not change. A release on the text opens the application that is the source of the notification. |
| disabled | When `Quiet mode` is on, only a critical notification appears. The `bell` icon in the [menu bar](menu-bar.md) shows the count. |

## Rules

- A notification never takes the keyboard focus automatically.
- A notification after a command of the user appears immediately.
- A notification about a different event fades in. Its opacity increases to the full value in 80 ms (`time.fade`).
- Each notification disappears immediately. See [motion](../behaviors/motion.md).
- A notification keeps its position until it closes. A new notification takes the lowest free position.
- When no position is free, a new notification goes to the list of the `bell` icon, and the count increases.
- A notification stays for 6 seconds. A critical notification stays until the user closes it.
- The screen shows a maximum of 3 notifications. The list of the `bell` icon contains all notifications.
- A notification has a maximum of one action button. `Undo` is the most useful action.
- When a notification has the focus, `Enter` activates the action and `Esc` closes the notification.
- The title tells the user what the event is. The text gives the details. See [writing](../guidelines/writing.md).
- Each status has an icon that has its own shape. Thus color is not the only sign.

## Related pages

- [Dialog](dialog.md): Use this component for a question that the user must answer or cancel.
- [Overlays](../behaviors/overlays.md): This page gives the order of notifications and other elements.
