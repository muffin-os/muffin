[Design](../README.md) › [Behaviors](README.md) › Focus

# Focus

The focus is the place that gets the next key press. The screen always shows the focus, and it uses the accent to show it.

![The picture shows the focus ring outside a control and inside a row. It also shows a window with the focus and a window without the focus.](../mocks/focus.svg)

## Three levels

| Level | What has the focus | Sign |
|---|---|---|
| Window | One window on the screen has the focus. | The window has a 2 px border in `accent-border` and a title bar in `accent`. The title has weight 600. |
| Control | One control in that window has the focus. | The control has a focus ring. |
| Item | The current item of an open menu, a select list, or the launcher has the focus. | The item has the `accent` fill. It has a 2 px bar at the left in `on-accent`. |

## The focus ring

| Part | Value |
|---|---|
| Width | 2 px |
| Color | The ring uses `accent-border`. This role is `peach-600` in the light theme and `peach-300` in the dark theme. |
| Color on an accent fill | The ring uses `on-accent`. This role is `slate-900` in the two themes. |
| Position | The ring is outside the control. There is a gap of 2 px between the ring and the control. |
| Position for a row, a tab, a cell of the menu bar, and a scroll view | The ring is inside the edge. There is no gap. |
| Shape | The ring has the shape of the control. The shape is a rectangle, or a circle for a [radio button](../components/radio-button.md). |
| Contrast | The contrast against the surface is 3:1 or more. See [contrast](../theme/contrast.md). |

The ring is always visible on the control that has the focus. It does not depend on the most recent input device of the user.

## The accent is where the input goes

1. Two things on the screen show the accent.
   - One is the place that gets the key presses. That place is the focused window, or a system overlay that has the keyboard.
   - The other is the cell with the number of the active workspace in the [menu bar](../components/menu-bar.md).
   - The system overlays are the [launcher](../components/launcher.md), the [shortcut sheet](keyboard.md), and a menu of the menu bar.
2. In the place that gets the key presses, these elements have the accent:
   - The border and the title bar of the window have the accent.
   - The current item and the selected row have the accent.
   - The primary [button](../components/button.md) has the accent.
   - A checkbox, a radio button, or a toggle that is on has the accent.
   - The value of a slider or a progress bar has the accent.
3. In a window without the focus, each accent role changes to a gray role.
   While a system overlay has the keyboard, all windows have the appearance of a window without the focus.

| Accent role | Gray role | Light theme | Dark theme |
|---|---|---|---|
| `accent` | `fill` | `slate-200` | `slate-700` |
| `accent-hover` | `fill-hover` | `slate-300` | `slate-600` |
| `accent-pressed` | `fill-pressed` | `slate-400` | `slate-500` |
| `accent-border` | `border-strong` | `slate-500` | `slate-400` |
| `on-accent` | `text` | `slate-900` | `slate-100` |

The bar of a selected row changes to `border-strong`. See [list](../components/list.md).
The border and the title bar of a window without the focus have their own gray roles. See [window](../components/window.md).

## How the focus moves

| Action | Effect |
|---|---|
| The user presses in a window. | The window gets the focus on the press. The press also goes to the content. |
| The user presses on a text input, a list, or a view that takes text. | The control gets the focus. |
| The user presses on a button, a checkbox, a toggle, or a tab. | The control does its action. The focus does not move. |
| `Tab` and `Shift`+`Tab` | The focus moves to the next or the previous control. The order is from the top left to the bottom right. |
| Arrow keys | The focus moves inside a group. A group is a list, a menu, a tab strip, or a group of radio buttons. |
| `Super`+arrow key | The focus moves to the window in that direction. See [keyboard](keyboard.md). |
| `Super`+`B` | The focus moves to the [menu bar](../components/menu-bar.md). `Esc` gives the focus to the window again. |

## The focus is never lost

- When a window closes, the window that takes its space gets the focus.
- When a dialog or a menu closes, the control that opened it gets the focus again.
- A window that the user opens gets the focus.
- A window that an application opens by itself does not get the focus. The workspace of that window shows the attention mark.
- The system records the focused window of each workspace.

## Setting

By default, a window gets the focus on a press. A setting gives the focus to the window below the cursor.
See [customization](../guidelines/customization.md).

## Related pages

- The page [States](states.md) describes the focus state together with the other states.
- The page [Accessibility](../guidelines/accessibility.md) describes full keyboard access.
