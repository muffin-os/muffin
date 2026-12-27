[Design](../README.md) › [Style guidelines](README.md) › Accessibility

# Accessibility

The design has three accessibility functions from the start: a global scale, full keyboard access, and a second sign for each state.

## Global scale

One setting makes all things larger: text, icons, controls, lines, and gaps.

| Property | Value |
|---|---|
| Steps | 100 %, 125 %, 150 %, 175 %, and 200 % |
| Effect | The system multiplies each pixel value in this report by the factor. |
| Rounding | The system rounds each size and each position to a full pixel of the display. A line is 1 px or more. The system does not round text sizes. |
| Layout | The layout does not change. A window shows less content. |
| Applications | An application must work at each step. It gets no promise about the size of its window. |

## Full keyboard access

- The user can get to each control that is available with `Tab` or the arrow keys. See [focus](../behaviors/focus.md).
- `Tab` does not stop on a disabled control. In a form, the reason is a visible text next to the control. See [states](../behaviors/states.md).
- The control with the focus always has a visible focus ring. The ring has a contrast of 3:1 or more.
- Each command is in the menu row. Thus the command search finds each command.
- The user can always move the focus out of an element. `Esc` always leaves a menu, a dialog, or the launcher.
- A target for the mouse is as high as a row or higher (`size.row`). A row is 28 px high in the two default themes.
  A [custom theme](../theme/custom-themes.md) can make a row smaller, down to 24 px.
- The gap between two windows is an exception. Its target is 8 px. `Super`+`R` changes the size with the keyboard. See [tiling](../behaviors/tiling.md).

## Never color only

Each state has a second sign that a user sees without color.

| State | Color sign | Second sign |
|---|---|---|
| Focused window | The border and the title bar have the accent. | The title has weight 600. |
| Current item, selected row | Accent fill | There is a 2 px bar at the left. |
| Active workspace | Accent fill | The number has weight 600, and there is a 2 px line. |
| Open menu | The title has the accent fill. | There is a 2 px line, and the menu itself is visible. |
| The checkbox is on. | Accent fill | The check mark |
| The radio button is on. | Accent fill | The dot |
| The toggle is on. | Accent fill | The position of the thumb is the sign. |
| Disabled control | Gray text | There is a dashed outline, or a dashed line below the label. The reason is in a tooltip. In a form, it is a visible text next to the control. |
| The text is not valid. | Rose outline | There is the `danger` icon and a message. |
| Status | The color is rose, butter, sage, or sky. | There are words and an icon with its own shape. |
| Link | Blue text | An underline |
| The document has changes that the application did not save. | None | There is a `•` before the title. |

## Contrast

| Thing | Minimum |
|---|---|
| This minimum applies to text on its background. | 4.5:1 |
| This minimum applies to a line that shows a state or the edge of a control. | The contrast is 3:1. For the outline of a control, it is against the background outside the control. |
| This minimum applies to the second sign of a state. | The contrast is 3:1 against the surface next to the sign. In a window without the focus, the bar of a selected row has this minimum on `fill`. That bar has no minimum while the cursor is on the row. |

The page [contrast](../theme/contrast.md) gives the ratio of each pair. A [custom theme](../theme/custom-themes.md) must pass the same minimums.

## Time and motion

- Nothing important disappears with time. A [notification](../components/notification.md) stays in the list behind the `bell` icon.
- The time limit of a notification stops while the cursor or the focus is on the notification.
- Almost nothing moves. See [motion](../behaviors/motion.md).
- The setting `Reduce motion` stops each fade. It also stops the segment of a progress bar.

## Not in this version

The project owner did not select some functions for the first version of the design.
These functions are a high-contrast theme, a zoom of the screen, rules for a screen reader, and color filters.
The [color roles](../theme/roles.md) permit a high-contrast theme later without a change to a component.

## Related pages

- The page [States](../behaviors/states.md) gives the appearance of each state.
- The page [Keyboard](../behaviors/keyboard.md) gives the shortcuts.
