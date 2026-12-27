[Design](../README.md) › [Components](README.md) › Slider

# Slider

A slider sets a value in a range, for example the volume.

![This mock shows a slider in each state, in the light theme and the dark theme.](../mocks/slider.svg)

## Sizes

| Part | Size |
|---|---|
| Track, empty part | This part is 2 px high. It is in the vertical center. |
| Track, filled part | This part is 4 px high. It is in the vertical center. |
| Thumb | The thumb is 12 px wide and 20 px high. It has a 1 px outline. |
| Smallest width | 96 px |
| Height of the control | The control is 20 px high. It is in a row that is 28 px high. |
| Value text | When the slider shows this text, the text is 14 px and is at the right. The gap between the right end of the slider and the text is 8 px. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Track, empty part | `border-strong` | `slate-500` | `slate-400` |
| Track, filled part | `accent-border` | `peach-600` | `peach-300` |
| Thumb: fill | `accent` | `peach-300` | `peach-300` |
| Thumb: outline | `accent-border` | `peach-600` | `peach-300` |
| Value text | `text` | `slate-900` | `slate-100` |

## States

| State | Look |
|---|---|
| default | The slider has the colors in the color table. |
| hover | The fill of the thumb is `accent-hover` (`peach-400` / `peach-200`). |
| focus | A 2 px [focus ring](../behaviors/focus.md) is around the thumb, with a 2 px gap. |
| pressed | The fill of the thumb is `accent-pressed` (`peach-500` / `peach-400`). The thumb follows the cursor. |
| disabled | The full track is a dashed 2 px line in `border-strong` (`slate-500` / `slate-400`). The thumb has no fill. It has a dashed 1 px outline in `border-strong`. The value text is in `text-disabled` (`slate-400` / `slate-600`). |

## Rules

- The value applies while the user moves the thumb. The user does not confirm the value in a separate step.
- A press on the track moves the thumb to that position immediately.
- The arrow keys change the value by one step. `Shift` and an arrow key change it by 10 steps. `Home` and `End` move the thumb to the two ends.
- The length of the filled part shows the value. The difference in height between the two parts is the second sign.
- In a window without the focus, the accent parts use the gray roles. See [focus](../behaviors/focus.md).
- Show the value as text when the exact number is important, for example `80 %`. Use numbers with equal widths.
- For a value that the user knows as a number, for example a font size, use a [text input](text-input.md).

## Related pages

- [Menu bar](menu-bar.md) shows the volume slider in the menu of a status item.
- [States](../behaviors/states.md) gives the common rules for the five states.
