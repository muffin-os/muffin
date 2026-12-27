[Design](../README.md) › [Theme](README.md) › Tokens

# Tokens

A token is a named value of a theme. Each value that a theme can change is a token.
The color tokens are the [color roles](roles.md). The name of a color token is `color.` and the role, for example `color.accent`.
This page lists all other tokens.

## Typefaces and text styles

A text style is a size, a line height, and a weight. See [typography](../typography.md).

| Token | Default |
|---|---|
| `font.ui` | Inter |
| `font.code` | JetBrains Mono |
| `text.caption` | 12 px / 16 px, weight 400 |
| `text.body` | 14 px / 20 px, weight 400 |
| `text.body-strong` | 14 px / 20 px, weight 600 |
| `text.title` | 16 px / 24 px, weight 600 |
| `text.heading` | 20 px / 28 px, weight 600 |
| `text.display` | 32 px / 40 px, weight 600 |
| `text.clock` | 64 px / 72 px, weight 600 |
| `text.code` | 13 px / 20 px, weight 400 |
| `text.input-large` | 18 px / 24 px, weight 400 |

## Sizes

See [shapes and spacing](../shapes-and-spacing.md).

| Token | Default | Used for |
|---|---|---|
| `size.row` | 28 px | This value is the height of a normal row, a control, a title bar, and the menu bar. |
| `size.row-large` | 36 px | This value is the height of a launcher result, a toolbar, and the controls of the login screen and the lock screen. |
| `size.row-input` | 44 px | This value is the height of the input of the launcher. |
| `size.status-line` | 24 px | This value is the height of the status line of a window. |
| `size.icon` | 16 px | This value is the size of an icon. |
| `size.check` | 16 px | This value is the height of a checkbox, a radio button, and a toggle. |
| `size.scrollbar` | 12 px | This value is the width of a scrollbar. |
| `size.cursor` | 20 px | This value is the size of the cursor. |
| `size.launcher-width` | 560 px | This value is the width of the launcher. |
| `size.dialog-width` | 360 px | This value is the width of a dialog. |
| `size.notification-width` | 356 px | This value is the width of a notification. |
| `size.notification-height` | 80 px | This value is the height of a notification. |
| `size.panel-width` | 320 px | This value is the width of the panel on the login screen and the lock screen. |
| `size.tooltip` | 24 px | This value is the height of a tooltip. |
| `size.key-cap` | 20 px | This value is the height of a key cap. |
| `size.progress` | 4 px | This value is the height of a progress bar. |
| `size.sidebar-min` | 168 px | This value is the smallest width of a sidebar. |
| `size.sidebar-max` | 240 px | This value is the largest width of a sidebar. |
| `size.window-min` | 240 px × 160 px | This value is the smallest size of a window. |
| `scale` | 1 | This value is a factor for all pixel values. The steps are 1, 1.25, 1.5, 1.75, and 2. |

## Spacing

| Token | Default |
|---|---|
| `space.2`, `space.4`, `space.8`, `space.12` | 2 px, 4 px, 8 px, 12 px |
| `space.16`, `space.24`, `space.32`, `space.48` | 16 px, 24 px, 32 px, 48 px |
| `gap.window` | 4 px |

## Lines and corners

| Token | Default | Used for |
|---|---|---|
| `line.width` | 1 px | This value is the width of an outline and of a separator. |
| `line.window` | 2 px | This value is the width of the border of a window. It is also the width of the border of an overlay that takes the keyboard. |
| `line.focus` | 2 px | This value is the width of the focus ring. |
| `line.focus-gap` | 2 px | This value is the gap between a control and its focus ring. |
| `line.dash` | Each dash is 2 px, and each space is 2 px. | This value is for the dashed outline or the dashed line of a disabled control. |
| `radius` | 0 px | This value is the radius of all corners. The radio button does not use this value, because it is always a circle. |

## Times

See [motion](../behaviors/motion.md) and [response](../behaviors/response.md).

| Token | Default | Used for |
|---|---|---|
| `time.fade` | 80 ms | This value is the time of a fade. An element has a fade if it appears without an action of the user. |
| `time.tooltip-delay` | 300 ms | This value is the time that the cursor must stay still before a tooltip appears. |
| `time.progress-delay` | 150 ms | This value is the time before a progress bar appears. |
| `time.caret-blink` | 0 ms | This value is the blink period of the caret. If the value is 0, the caret does not blink. |

## Related pages

- [Custom themes](custom-themes.md): This page gives the rules for a change of these values.
- [Customization](../guidelines/customization.md): This page gives the difference between a theme value and a setting.
