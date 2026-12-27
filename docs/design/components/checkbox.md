[Design](../README.md) › [Components](README.md) › Checkbox

# Checkbox

A checkbox selects or clears one option. Each checkbox is independent of the other checkboxes.

![This mock shows a checkbox that is off, on, and mixed, in each state.](../mocks/checkbox.svg)

## Sizes

| Part | Size |
|---|---|
| Box | The box is 16 px × 16 px and has a 1 px outline. |
| Mark | The mark is the `check` icon, and its size is 16 px. For the mixed value, the mark is the `minus` icon. |
| Gap between the box and the label | 8 px |
| Label | 14 px / 20 px |
| Target for the mouse | The target is 28 px high. It includes the box and the label. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Off: fill | `surface-sunken` | `white` | `slate-950` |
| Off: outline | `border-strong` | `slate-500` | `slate-400` |
| On or mixed: fill | `accent` | `peach-300` | `peach-300` |
| On or mixed: outline | `accent-border` | `peach-600` | `peach-300` |
| Mark | `on-accent` | `slate-900` | `slate-900` |
| Label | `text` | `slate-900` | `slate-100` |

## States

| State | Look |
|---|---|
| default | The checkbox has the colors in the color table. |
| hover | When the checkbox is off, the fill is `fill` (`slate-200` / `slate-700`). When it is on, the fill is `accent-hover` (`peach-400` / `peach-200`). |
| focus | A 2 px [focus ring](../behaviors/focus.md) is around the box, with a 2 px gap. |
| pressed | When the checkbox is off, the fill is `fill-hover` (`slate-300` / `slate-600`). When it is on, the fill is `accent-pressed` (`peach-500` / `peach-400`). |
| disabled | The box has no fill. It has a dashed 1 px outline in `border-strong` (`slate-500` / `slate-400`). The mark and the label are in `text-disabled` (`slate-400` / `slate-600`). |

## Rules

- The value changes on the press. A press on the label has the same effect as a press on the box.
- `Space` changes the value of the checkbox that has the focus.
- The mark shows the value. The color is the second sign. It is not the only sign.
- In a window without the focus, the accent parts use the gray roles. See [focus](../behaviors/focus.md).
- Use the mixed value only for a checkbox that controls a group. In this group, some items are on and some items are off.
- Write the label as a positive statement: `Include the completed items`. Do not write `Do not include…`.
- Use a [toggle](toggle.md) for a function of the system that starts or stops immediately. Use a checkbox for an option in a form or a list.

## Related pages

- [Radio button](radio-button.md) is the control to use when only one option of a group can be on.
- [States](../behaviors/states.md) gives the common rules for the five states.
