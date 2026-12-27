[Design](../README.md) › [Components](README.md) › Cursor

# Cursor

The cursor shows the position of the mouse. Its shape shows what a press does at that position.
The caret is a different thing. It shows the position where the text goes when the user types.

![This mock shows the eight shapes of the cursor at two sizes, on a light surface and on a dark surface.](../mocks/cursor.svg)

## Shapes

| Shape | Shown above |
|---|---|
| `arrow` | This shape appears above all elements that have no other shape. These elements include buttons and menus. |
| `link` | This shape appears above a link in text. |
| `text` | This shape appears above text that the user can edit or select. |
| `resize-horizontal` | This shape appears above the gap between two windows that are side by side. |
| `resize-vertical` | This shape appears above the gap between two windows when one window is above the other window. |
| `move` | This shape appears above a window while the user drags the window by its title bar. |
| `not-allowed` | This shape appears above a place where the user cannot put the thing that the user drags. |
| `progress` | This shape appears above a window that does a command of the user. The user can continue to work. |

## Sizes

| Part | Size |
|---|---|
| Cursor | The cursor is in a box of 20 px × 20 px. |
| Outline | 1 px |
| Active point of `arrow` and `progress` | The active point is the tip at the top left. |
| Active point of all other shapes | The active point is the center. For `link`, the active point is the tip of the finger. |
| Square of `progress` | The square is 7 px × 7 px. It is at the bottom right of the arrow. |
| Caret | The caret is 2 px wide and 18 px high for 14 px text. |

## Colors

The cursor has the same colors in the two themes. The dark body with a light outline is visible on all backgrounds.

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Body | `cursor-fill` | `slate-900` | `slate-900` |
| Outline | `cursor-outline` | `white` | `white` |
| Square of `progress` | `accent` | `peach-300` | `peach-300` |
| Caret | `accent-border` | `peach-600` | `peach-300` |

## States

| State | Look |
|---|---|
| default | The cursor has the `arrow` shape. |
| hover | The shape changes with the element below the cursor. The table of shapes shows the shape for each element. |
| focus | The cursor does not show the keyboard focus. The caret and the [focus ring](../behaviors/focus.md) show the keyboard focus. |
| pressed | The shape does not change on a press. While the user drags a window, the shape is `move`. |
| disabled | Above a disabled control, the shape stays `arrow`. The shape `not-allowed` is only for a drag. |

## Rules

- The cursor never blocks input. There is no shape that means "wait and do nothing".
- The caret does not blink by default. A caret that does not move keeps the screen calm. A theme can set a blink time.
- The cursor disappears when the user types text. It appears again when the mouse moves.
- The cursor obeys the global scale. All other elements also obey the global scale.

## Related pages

- [Response](../behaviors/response.md): This page tells you when the `progress` shape appears.
- [Tiling](../behaviors/tiling.md): This page tells you how the user drags a window and a gap.
