[Design](../README.md) › [Components](README.md) › Lock screen

# Lock screen

The lock screen protects a session while the user is away. It shows the time and asks for the password.

![This mock shows the lock screen in the light theme. The screen has the time, the date, and a panel with the password input.](../mocks/lock-screen.svg)

## Sizes

| Part | Size |
|---|---|
| Time | The text size is 64 px / 72 px. The weight is 600. The time is in the horizontal center. |
| Date | The text size is 16 px / 24 px. The date is below the time. |
| Distance between the date and the panel | 36 px |
| Panel | The panel is 320 px wide. It has a 1 px outline and 24 px padding. |
| Name of the user | The text size is 14 px. The weight is 600. The name has a 16 px `user` icon. |
| Password input | The input is 36 px high. It has a 16 px `lock` icon. |
| `Unlock` button | The button is 36 px high. It has the full width of the panel content. |
| `Switch user` button | The button is 28 px high. It has no outline. |
| Menu bar | The menu bar is 28 px high. It shows the `lock` icon and `Locked` at the left. It shows the status items and the clock at the right. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Background | The background has the role `desktop` and shows the pattern. | `slate-200` | `slate-950` |
| Time and name | `text` | `slate-900` | `slate-100` |
| Date | `text-muted` | `slate-600` | `slate-400` |
| Fill of the panel | `surface` | `slate-50` | `slate-900` |
| Outline of the panel | `border-strong` | `slate-500` | `slate-400` |
| Message for a wrong password | `danger-text` | `rose-700` | `rose-300` |

The controls are the normal [text input](text-input.md) and [button](button.md).

## States

| State | Look |
|---|---|
| default | The screen shows the time, the date, and the panel. |
| hover | Only the buttons change. See [button](button.md). |
| focus | The password input always has the focus when the screen appears. |
| pressed | Only the buttons change. See [button](button.md). |
| disabled | While the system examines the password, the input and the buttons are disabled. |

## Rules

- `Super`+`Esc` locks the screen. The lock screen appears in the next frame.
- Each key press goes to the password input. `Enter` unlocks the screen.
- The session is not visible. The background shows only the desktop pattern. It does not show the windows.
- The lock screen shows no notification and no text from an application.
- A wrong password has the same effect as on the [login screen](login-screen.md).
- `Switch user` opens the login screen. The session stays locked.
- The time uses numbers that have equal widths. Thus the time does not move when a minute changes.
- The display becomes dark after 30 seconds without input. When the user presses a key or moves the mouse, the lock screen appears again.

## Related pages

- [Login screen](login-screen.md): This component is the screen before a session.
- [Typography](../typography.md): This page gives the `clock` text style.
