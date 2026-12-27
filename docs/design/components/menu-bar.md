[Design](../README.md) › [Components](README.md) › Menu bar

# Menu bar

The menu bar is the one bar of the system. It is at the top of the screen and has the full width of the screen.
It shows where the user is, which window has the focus, and the state of the system.

![This mock shows the menu bar in the light theme and the dark theme, with the name of each zone.](../mocks/menu-bar.svg)

## Zones

| Zone | Content |
|---|---|
| Start | The launcher button is first. One cell for each workspace follows it. |
| Center | The title of the window that has the focus is first. The name of its application follows the title. When the window fills the workspace, the position of the window is after the title, for example `1 of 3`. |
| End | This zone contains the status items: keyboard layout, network, sound, battery, and notifications. The clock is last. |

## Sizes

| Part | Size |
|---|---|
| Height of the bar | The bar is 28 px high. This height includes the line at the bottom. |
| Line at the bottom | 1 px |
| Launcher button | The button is 28 px × 28 px. Its icon is 16 px. |
| Workspace cell | The cell is 28 px high. The padding is 8 px at the left and at the right. |
| Workspace number | The text is 12 px. A gap of 8 px follows the number. |
| Application icon in a cell | The icon is 16 px. The gap between two icons is 4 px. |
| Line below the active workspace | 2 px |
| Status item | The item is 28 px high. The padding is 8 px at the left and at the right. The icon is 16 px, and the text is 14 px. |
| Menu of a status item | The menu opens below the item, without a gap. See [menu](menu.md). |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Fill of the bar | `surface-raised` | `slate-100` | `slate-800` |
| Line at the bottom | `border` | `slate-300` | `slate-700` |
| Text and icons | `text` | `slate-900` | `slate-100` |
| Number of a workspace | `text` | `slate-900` | `slate-100` |
| The `dot` icon of a workspace that needs attention and is not active | `info-text` | `sky-700` | `sky-300` |
| The `dot` icon of the active workspace when it needs attention | `on-accent` | `slate-900` | `slate-900` |
| Fill of the active workspace | `accent` | `peach-300` | `peach-300` |
| Text and icons of the active workspace | `on-accent` | `slate-900` | `slate-900` |
| Line below the active workspace | `on-accent` | `slate-900` | `slate-900` |

## States

![This mock shows the states of a workspace cell and of a status item.](../mocks/menu-bar-states.svg)

| State | Look |
|---|---|
| default | A cell or a status item has no fill. The active workspace has the `accent` fill, a number in weight 600, and the 2 px line. |
| hover | The fill is `fill` (`slate-200` / `slate-700`), and the number is in `text`. On the active workspace, the fill is `accent-hover` (`peach-400` / `peach-200`). |
| focus | A [focus ring](../behaviors/focus.md) is inside the cell. On the active workspace, the ring is `on-accent` (`slate-900` / `slate-900`). |
| pressed | The fill is `fill-hover` (`slate-300` / `slate-600`), and the number is in `text`. On the active workspace, the fill is `accent-pressed` (`peach-500` / `peach-400`). |
| disabled | A status item of a device that is off has the color `text-disabled` (`slate-400` / `slate-600`). A dashed 1 px line in `border-strong` (`slate-500` / `slate-400`) is below its label or icon. A workspace cell never has this state. |

## Rules

- When the user presses a workspace cell, the system goes to that workspace on the press. See [workspaces](../behaviors/workspaces.md).
- `Super`+`B` moves the focus to the menu bar. There, the arrow keys move the focus between the cells.
- `Space` activates the cell. The cell goes to the workspace, or it opens the menu of a status item. `Esc` returns the focus to the window.
- A cell shows a maximum of 4 application icons. If the workspace has more icons, the cell also shows a count, for example `+2`.
- A workspace that needs attention shows the `dot` icon after its number. The icon is in `on-accent` on the active workspace and in `info-text` on each other workspace.
- A press on a status item opens its menu. The menu has the full controls, for example the volume [slider](slider.md).
- When the center title is too long for its space, the menu bar cuts the end of the title and shows `…`.
- The user can move, add, and remove the items of each zone. See [customization](../guidelines/customization.md).
- The menu bar stays visible when a window fills the workspace. The menu bar hides only for a full-screen video or game.

## Related pages

- [Login screen](login-screen.md) and [lock screen](lock-screen.md) show the reduced menu bar.
- [Launcher](launcher.md) tells what the launcher button opens.
