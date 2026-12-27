[Design](../README.md) › [Components](README.md) › Radio button

# Radio button

A radio button selects one option from a small group. Only one radio button of a group is on.

![This mock shows a radio button that is off and on, in each state.](../mocks/radio-button.svg)

## Sizes

| Part | Size |
|---|---|
| Circle | The circle has a diameter of 16 px and a 1 px outline. |
| Dot of the selected option | The dot has a diameter of 6 px. It is in the center. |
| Gap between the circle and the label | 8 px |
| Label | 14 px / 20 px |
| Target for the mouse | The target is 28 px high. It includes the circle and the label. |
| Distance between two options | The distance is 0 px. Each option is one 28 px row. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Off: fill | `surface-sunken` | `white` | `slate-950` |
| Off: outline | `border-strong` | `slate-500` | `slate-400` |
| On: fill | `accent` | `peach-300` | `peach-300` |
| On: outline | `accent-border` | `peach-600` | `peach-300` |
| Dot | `on-accent` | `slate-900` | `slate-900` |
| Label | `text` | `slate-900` | `slate-100` |

## States

| State | Look |
|---|---|
| default | The radio button has the colors in the color table. |
| hover | When the radio button is off, the fill is `fill` (`slate-200` / `slate-700`). When it is on, the fill is `accent-hover` (`peach-400` / `peach-200`). |
| focus | A round 2 px [focus ring](../behaviors/focus.md) is around the circle, with a 2 px gap. |
| pressed | When the radio button is off, the fill is `fill-hover` (`slate-300` / `slate-600`). When it is on, the fill is `accent-pressed` (`peach-500` / `peach-400`). |
| disabled | The circle has no fill. It has a dashed 1 px outline in `border-strong` (`slate-500` / `slate-400`). The dot and the label are in `text-disabled` (`slate-400` / `slate-600`). |

## Rules

- The radio button is the one round control of the design. The round shape shows the difference from a [checkbox](checkbox.md) without color.
- The selection changes on the press.
- In a window without the focus, the accent parts use the gray roles. See [focus](../behaviors/focus.md).
- A group always has one option that is on. Give the group a default option.
- The group is one stop for the `Tab` key. The arrow keys move the selection inside the group.
- Put the options in one column. Put the most common option first.
- Use radio buttons for 2 to 5 options. For more options, use a [select](select.md).

## Related pages

- [Shapes and spacing](../shapes-and-spacing.md) tells why all other corners are square.
- [States](../behaviors/states.md) gives the common rules for the five states.
