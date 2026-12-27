[Design](../README.md) › [Components](README.md) › Login screen

# Login screen

The login screen is the first screen after the system starts. A user selects a name and types the password.

![This mock shows the login screen in the light theme. The screen has a reduced menu bar and one panel in the center.](../mocks/login-screen.svg)

## Sizes

| Part | Size |
|---|---|
| Panel | The panel is 320 px wide. It is in the center of the screen. It has a 1 px outline. |
| Padding of the panel | 24 px |
| Heading | The text size is 20 px / 28 px. The weight is 600. |
| Row of a user | The row is 36 px high. It has a 16 px icon and 14 px text. |
| Password input | The input is 36 px high. It has a 16 px `lock` icon. |
| Button | The button is 36 px high. It has the full width of the panel content. |
| Distance between the blocks in the panel | 16 px |
| Menu bar | The menu bar is 28 px high. It shows the power menu at the left. It shows the status items and the clock at the right. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Background | The background has the role `desktop` and shows the pattern. | `slate-200` | `slate-950` |
| Fill of the panel | `surface` | `slate-50` | `slate-900` |
| Outline of the panel | `border-strong` | `slate-500` | `slate-400` |
| Heading and names | `text` | `slate-900` | `slate-100` |
| Row of the selected user | The fill is `accent`. The row has a 2 px bar in `on-accent`. | `peach-300`, `slate-900` | `peach-300`, `slate-900` |
| Message for a wrong password | `danger-text` | `rose-700` | `rose-300` |

The password input is the normal [text input](text-input.md). The button is the primary [button](button.md).

## States

| State | Look |
|---|---|
| default | The selected user is the user of the most recent login. |
| hover | The row of a user has the fill `fill` (`slate-200` / `slate-700`). |
| focus | The password input has the focus when the screen appears. A [focus ring](../behaviors/focus.md) shows the focus. |
| pressed | A press on a user selects that user and moves the focus to the password input. |
| disabled | While the system examines the password, the input and the button are disabled. |

## Rules

- The user can type the password immediately. A press is not necessary before that.
- The arrow keys change the selected user. `Enter` does the login.
- After a wrong password, the input has the danger outline and the `danger` icon. The message is `The password is not correct.` The input keeps the focus. The system selects all text in the input.
- After 5 wrong passwords, the input is disabled for 30 seconds. A text shows the time until the input is active again.
- When Caps Lock is on, a message below the input tells the user about it. The message has the `warning` icon.
- The power menu has `Sleep`, `Restart`, and `Shut down`.
- The status items show the keyboard layout, the network, the sound, and the battery. The user can change the keyboard layout before login.
- The screen has no launcher button and no workspaces.

## Related pages

- [Lock screen](lock-screen.md): This component is the screen for a session that is in use.
- [Menu bar](menu-bar.md): This page shows the full menu bar.
