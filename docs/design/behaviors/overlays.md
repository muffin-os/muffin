[Design](../README.md) › [Behaviors](README.md) › Overlays

# Overlays

An overlay is an element that can cover a part of a window. Windows never cover windows.
Only the overlays on this page cover other elements.

## The overlays and their order

The table starts with the element that is above all others.

| Order | Overlay | Border | Takes the keyboard |
|---|---|---|---|
| 1 | [Lock screen](../components/lock-screen.md) | The lock screen has no border. It covers the full screen. | Yes |
| 2 | This overlay is the tooltip. See [states](states.md). | 1 px `border-strong` | No |
| 3 | [Menu](../components/menu.md) and [select](../components/select.md) list | 1 px `border-strong` | Yes. The overlay takes the keyboard while it is open. |
| 4 | These overlays are the [launcher](../components/launcher.md) and the shortcut sheet. See [keyboard](keyboard.md). | 2 px `accent-border` | Yes |
| 5 | [Notification](../components/notification.md) | 1 px `border-strong`, or 2 px `danger-border` | The notification takes the keyboard only after `Super`+`N`. |
| 6 | This overlay is the [dialog](../components/dialog.md). It is inside its window. | The border is 2 px `accent-border`. In a window without the focus, it is `border-strong`. | Yes |
| 7 | [Window](../components/window.md) | 2 px | Only the focused window takes the keyboard. |

| Role | Light theme | Dark theme |
|---|---|---|
| `border-strong` | `slate-500` | `slate-400` |
| `accent-border` | `peach-600` | `peach-300` |
| `danger-border` | `rose-600` | `rose-300` |

## How an overlay looks

- An overlay is flat. It has a border or an outline, and it has no shadow.
- An overlay is opaque. No overlay is transparent, and the system does not blur the elements behind an overlay.
- The screen behind an overlay does not become darker. The border or the outline is sufficient.
- The launcher, the shortcut sheet, and a dialog have a 2 px border in `accent-border`. The focused [window](../components/window.md) has the same sign.
- A menu and a select list have a 1 px outline in `border-strong`. Their current item has the `accent` fill.

## How an overlay opens and closes

- An overlay appears and disappears in one step. The one exception is a notification about an event that the user does not cause. It appears with a fade. See [motion](motion.md).
- `Esc` closes the overlay that is above the others. Each press of `Esc` closes one level.
- In a text input of a dialog, the launcher, or the shortcut sheet, `Esc` closes the overlay. It does not restore the old text.
- A press outside a menu, a select list, or the launcher closes that overlay. That press has no other effect.
- When an overlay closes, the place that had the focus before gets the focus again. See [focus](focus.md).
- An overlay never moves a window and never changes the layout.

## Limits

- The screen shows one launcher or one shortcut sheet. It does not show the two together.
- A window shows a maximum of one dialog.
- A menu has a maximum of one level of submenus.
- The screen shows a maximum of 3 notifications.

## Where an overlay goes

| Overlay | Position |
|---|---|
| Menu | The menu is directly below its title. The left edges of the menu and the title align. A context menu is at the cursor. |
| Select list | The list is directly below the select. If there is no space below the select, the list is above it. |
| Tooltip | The tooltip is 4 px below its control. If there is no space below the control, the tooltip is above it. |
| Launcher | The launcher is in the horizontal center of the screen. Its top edge is at 20 % of the screen height. |
| Shortcut sheet | The shortcut sheet covers the area below the menu bar. |
| Notification | The notification is at the bottom left. It is 12 px from the edges. |
| Dialog | The dialog is below the menu row of its window. It is in the horizontal center. |

An overlay always stays fully on the screen. If an overlay does not fit at its position, it moves the smallest possible distance.

## Related pages

- The page [Shapes and spacing](../shapes-and-spacing.md) describes the lines that divide the areas.
- The page [Tiling](tiling.md) tells you why windows do not overlap.
