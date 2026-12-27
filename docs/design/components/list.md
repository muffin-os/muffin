[Design](../README.md) › [Components](README.md) › List

# List

A list shows items in rows. The user can select a row and open it.
A table is a list that has columns.

![This mock shows a list row and a selected list row in each state, in the light theme and the dark theme.](../mocks/list.svg)

## Sizes

| Part | Size |
|---|---|
| Row | The row is 28 px high. It has 12 px padding at the left and at the right. |
| Icon | The icon has a size of 16 px. The distance between the icon and the text is 8 px. |
| Text | 14 px / 20 px |
| Header row of a table | The header row is 28 px high. Its text size is 12 px. A 1 px line is below the header row. |
| Bar at the left of the selected row | The bar is 2 px wide. |
| Distance between two columns | The distance is 16 px or more. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Text and icon | `text` | `slate-900` | `slate-100` |
| Second column, header row | `text-muted` | `slate-600` | `slate-400` |
| Selected row: fill | `accent` | `peach-300` | `peach-300` |
| Selected row: text | `on-accent` | `slate-900` | `slate-900` |
| Selected row: bar | `on-accent` | `slate-900` | `slate-900` |
| Selected row in a window without the focus: fill | `fill` | `slate-200` | `slate-700` |
| Selected row in a window without the focus: all text | `text` | `slate-900` | `slate-100` |
| Selected row in a window without the focus: bar | `border-strong` | `slate-500` | `slate-400` |

## States

| State | Look |
|---|---|
| default | The row shows text and has no fill. A selected row has the `accent` fill and the 2 px bar. |
| hover | The fill is `fill` (`slate-200` / `slate-700`). All text is in `text`. The fill of a selected row is `accent-hover` (`peach-400` / `peach-200`). In a window without the focus, the fill of a selected row is `fill-hover` (`slate-300` / `slate-600`). |
| focus | The row has a [focus ring](../behaviors/focus.md) inside its edge. On a row that has an accent fill, the focus ring is `on-accent` (`slate-900` / `slate-900`). |
| pressed | The fill is `fill-hover` (`slate-300` / `slate-600`). All text is in `text`. The fill of a selected row is `accent-pressed` (`peach-500` / `peach-400`). In a window without the focus, the fill of a selected row is `fill-pressed` (`slate-400` / `slate-500`). |
| disabled | The text is in `text-disabled` (`slate-400` / `slate-600`). A dashed 1 px line in `border-strong` (`slate-500` / `slate-400`) is below the text. The user cannot select the row. |

## Rules

- A press selects the row. The selection does not wait for the release. A double press or `Enter` opens the row.
- The arrow keys move the selection. When the user types a letter, the selection moves to the first row that starts with that letter.
- `Ctrl` with a press adds a row to the selection. `Shift` with a press selects all rows between two rows.
- The selection has the accent only in the window that has the focus. In all other windows, the selection is gray, and its bar is `border-strong`. See [focus](../behaviors/focus.md).
- The bar at the left is the second sign of the selection. The color is not the only sign.
- In a window without the focus, a selected row keeps its `border-strong` bar in the hover state and the pressed state. See [contrast](../theme/contrast.md) for the ratio of the bar to each fill.
- Rows have no lines between them and no alternate fills. The row height gives sufficient separation.
- Align text to the left. Align numbers to the right. A press on a column header sorts the list by that column.
- An empty list shows one sentence in `text-muted`. The sentence tells the user why the list is empty and what the user can do.

## Related pages

- [Scrollbar](scrollbar.md): Use this component for a list that is longer than its view.
- [Application layout](../guidelines/app-layout.md): This page shows the sidebar. The sidebar is a list.
