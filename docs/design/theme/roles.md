[Design](../README.md) › [Theme](README.md) › Color roles

# Color roles

A color role is the name of a job that a color does. Components use roles only.
The [light theme](light.md) and the [dark theme](dark.md) give a palette color to each role.

## Surfaces

| Role | Job |
|---|---|
| `desktop` | This role is for the area behind the windows and the gaps between windows. It is also for the login screen and the lock screen. |
| `desktop-pattern` | This role is for the dots of the pattern on the desktop. |
| `surface` | This role is for the content area of a window. |
| `surface-raised` | This role is for bars and popups: the menu bar, title bars, menu rows, sidebars, menus, dialogs, notifications, and the launcher. |
| `surface-sunken` | This role is for areas that hold what the user types or reads: text inputs, terminals, key caps, and tooltips. |

## Fills of controls

The three fills show the default state, the hover state, and the pressed state of a control. See [states](../behaviors/states.md).

| Role | Job |
|---|---|
| `fill` | This role is the fill of a control. An element that has no fill also uses this role in the hover state. |
| `fill-hover` | This role is the fill of a control in the hover state. It is also the track of a progress bar. |
| `fill-pressed` | This role is the fill of a control in the pressed state. |

## Lines

| Role | Job |
|---|---|
| `border` | This role is a soft line between two areas. It is also the border of a window without the focus. It has no meaning. |
| `border-strong` | This role is the outline of a control or a popup. It shows where the control is. It is also the dashed sign of a disabled control, the thumb of a scrollbar, and the empty track of a slider. |

## Text

| Role | Job |
|---|---|
| `text` | This role is for normal text and icons. It is also for the prompt of a terminal, in weight 600. |
| `text-muted` | This role is for less important text: captions, placeholders, and shortcuts in menus. |
| `text-disabled` | This role is for the text and the icon of a disabled control. |
| `link` | This role is for a link in text. A link also has an underline. |
| `selection` | This role is the background of selected text. |

## Accent

Two things on the screen show the accent.
One is the place that gets the key presses: the focused window, or a system overlay that has the keyboard.
The other is the cell with the number of the active workspace in the menu bar.
In a window without the focus, each accent role changes to a gray role. See [focus](../behaviors/focus.md).

| Role | Job |
|---|---|
| `accent` | This role is the fill of the focused title bar, the current item, and the selected row. It is also the fill of the primary button and of a control that is on. |
| `accent-hover` | This role is the accent fill in the hover state. |
| `accent-pressed` | This role is the accent fill in the pressed state. |
| `on-accent` | This role is for text and icons on an accent fill or on a status fill. It is also for each mark on an accent fill: a bar, a line, or a focus ring. |
| `accent-border` | This role is for marks on a surface: the focus ring, the border of the focused window, and the caret. It is also for the top line of the selected tab. It is also the outline of a control with an accent fill, and the value of a slider or a progress bar. |

## Status

Each status has three roles: a fill, a line, and a text color. Replace `*` with the status name.
A status always has an icon with its own shape. See [iconography](../iconography.md).

| Status | Roles | Hue | Meaning |
|---|---|---|---|
| danger | `danger-fill`, `danger-border`, `danger-text` | rose | This status shows an error, or an action that destroys data. |
| warning | `warning-fill`, `warning-border`, `warning-text` | butter | This status shows a risk that needs attention. |
| success | `success-fill`, `success-border`, `success-text` | sage | This status shows that a task is complete. |
| info | `info-fill`, `info-border`, `info-text` | sky | This status shows a neutral message. |

## Cursor

| Role | Job |
|---|---|
| `cursor-fill` | This role is for the body of the [cursor](../components/cursor.md). |
| `cursor-outline` | This role is for the 1 px outline of the cursor. The outline keeps the cursor visible on all backgrounds. |

Lavender has no role in the default themes. It is available as an accent for a [custom theme](custom-themes.md).
