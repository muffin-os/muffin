[Design](../README.md) › [Theme](README.md) › Contrast

# Contrast

This page gives the contrast ratio of each text and background pair in the two default themes.
The ratio comes from the WCAG 2 formula. A larger number shows a larger difference in lightness.

## Text on backgrounds

Each pair must have a ratio of 4.5:1 or more. All pairs pass in the two themes.
Text on `fill`, `fill-hover`, or `fill-pressed` always uses the role `text`.

| Text role | Background role | Light theme | Dark theme | Minimum |
|---|---|---|---|---|
| `text` | `surface` | 14.94:1 | 13.88:1 | 4.5:1 |
| `text` | `surface-raised` | 13.88:1 | 10.94:1 | 4.5:1 |
| `text` | `surface-sunken` | 16.04:1 | 15.61:1 | 4.5:1 |
| `text` | `desktop` | 12.08:1 | 15.61:1 | 4.5:1 |
| `text` | `fill` | 12.08:1 | 8.31:1 | 4.5:1 |
| `text` | `fill-hover` | 9.81:1 | 6.28:1 | 4.5:1 |
| `text` | `fill-pressed` | 6.48:1 | 4.64:1 | 4.5:1 |
| `text-muted` | `surface` | 6.75:1 | 6.48:1 | 4.5:1 |
| `text-muted` | `surface-raised` | 6.28:1 | 5.11:1 | 4.5:1 |
| `text-muted` | `surface-sunken` | 7.25:1 | 7.29:1 | 4.5:1 |
| `text-muted` | `desktop` | 5.46:1 | 7.29:1 | 4.5:1 |
| `on-accent` | `accent` | 10.29:1 | 10.29:1 | 4.5:1 |
| `on-accent` | `accent-hover` | 8.07:1 | 12.16:1 | 4.5:1 |
| `on-accent` | `accent-pressed` | 6.03:1 | 8.07:1 | 4.5:1 |
| `text` | `selection` | 12.16:1 | 6.67:1 | 4.5:1 |
| `link` | `surface` | 6.86:1 | 10.57:1 | 4.5:1 |
| `link` | `surface-raised` | 6.37:1 | 8.33:1 | 4.5:1 |
| `danger-text` | `surface` | 7.31:1 | 10.17:1 | 4.5:1 |
| `danger-text` | `surface-raised` | 6.79:1 | 8.01:1 | 4.5:1 |
| `warning-text` | `surface` | 6.90:1 | 10.51:1 | 4.5:1 |
| `warning-text` | `surface-raised` | 6.41:1 | 8.28:1 | 4.5:1 |
| `success-text` | `surface` | 6.59:1 | 10.78:1 | 4.5:1 |
| `success-text` | `surface-raised` | 6.13:1 | 8.50:1 | 4.5:1 |
| `info-text` | `surface` | 6.86:1 | 10.57:1 | 4.5:1 |
| `info-text` | `surface-raised` | 6.37:1 | 8.33:1 | 4.5:1 |
| `on-accent` | `danger-fill` | 10.17:1 | 10.17:1 | 4.5:1 |
| `on-accent` | `warning-fill` | 10.51:1 | 10.51:1 | 4.5:1 |
| `on-accent` | `success-fill` | 10.78:1 | 10.78:1 | 4.5:1 |
| `on-accent` | `info-fill` | 10.57:1 | 10.57:1 | 4.5:1 |

## Disabled text

The low contrast of disabled text is intentional, and it has no minimum.
A disabled control also has a dashed line in `border-strong`. Thus color is not the only sign. See [states](../behaviors/states.md).

| Text role | Background role | Light theme | Dark theme | Minimum |
|---|---|---|---|---|
| `text-disabled` | `surface` | 2.31:1 | 2.21:1 | none |
| `text-disabled` | `surface-raised` | 2.14:1 | 1.74:1 | none |

## Lines, marks, and icons that carry a meaning

Some lines show a state or the edge of a control. These lines must have a ratio of 3:1 or more against the fill adjacent to them.
For the outline of a control, this is the background outside the control. It is not the fill inside the control.
The same minimum applies to a mark on an accent fill and to a status icon. For these, the ratio is against the fill below them.
The text after the table gives the reason for each pair that has no minimum.

| Role of the line or mark | Background role | Light theme | Dark theme | Minimum |
|---|---|---|---|---|
| `border-strong` | `surface` | 5.00:1 | 6.48:1 | 3:1 |
| `border-strong` | `surface-raised` | 4.64:1 | 5.11:1 | 3:1 |
| `border-strong` | `surface-sunken` | 5.37:1 | 7.29:1 | 3:1 |
| `border-strong` | `fill` | 4.04:1 | 3.88:1 | 3:1 |
| `border-strong` | `fill-hover` | 3.28:1 | 2.93:1 | none |
| `border-strong` | `fill-pressed` | 2.17:1 | 2.17:1 | none |
| `accent-border` | `surface` | 4.50:1 | 10.29:1 | 3:1 |
| `accent-border` | `surface-raised` | 4.18:1 | 8.11:1 | 3:1 |
| `accent-border` | `desktop` | 3.64:1 | 11.57:1 | 3:1 |
| `on-accent` | `accent` | 10.29:1 | 10.29:1 | 3:1 |
| `on-accent` | `accent-pressed` | 6.03:1 | 8.07:1 | 3:1 |
| `danger-border` | `surface` | 4.63:1 | 10.17:1 | 3:1 |
| `danger-border` | `surface-raised` | 4.31:1 | 8.01:1 | 3:1 |
| `danger-text` | `fill` | 5.91:1 | 6.09:1 | 3:1 |
| `danger-text` | `fill-pressed` | 3.17:1 | 3.40:1 | 3:1 |
| `warning-border` | `surface-raised` | 4.01:1 | 8.28:1 | 3:1 |
| `success-border` | `surface-raised` | 3.80:1 | 8.50:1 | 3:1 |
| `info-border` | `surface-raised` | 3.97:1 | 8.33:1 | 3:1 |

The pair `border-strong` on `fill-pressed` occurs while a button is pressed. The outline is then against the fill inside the control, so the pair has no minimum.

In a window without the focus, the selected row of a [list](../components/list.md) has a 2 px bar in `border-strong`.
The minimum of 3:1 applies to this bar on `fill`.
The bar is on `fill-hover` or `fill-pressed` only while the cursor is on the row. Thus these two pairs have no minimum.

The role `border` is a soft line between two areas. It has no meaning, and it has no minimum.

## Related pages

- [Light theme](light.md) and [dark theme](dark.md): These pages give the palette color and the hex value of each role.
- [Accessibility](../guidelines/accessibility.md): This page gives the rules that are the reason for these minimums.
- [Custom themes](custom-themes.md): A custom theme must pass the same minimums.
