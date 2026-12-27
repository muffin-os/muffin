[Design](README.md) › Color palette

# Color palette

The palette is the full set of colors that the design can use.
It has 12 neutral colors and 6 pastel hues with 7 steps each.
Eleven neutral colors have a cool blue tint, and one color is pure white (`white`).

Components do not use these names directly. Components use [color roles](theme/roles.md).
A theme gives one palette color to each role.

![The mock shows all palette colors with their names and hex values.](mocks/palette.svg)

## Neutral colors

| Name | Hex | Typical use |
|---|---|---|
| `white` | `#FFFFFF` | This color is for input fields in the light theme. |
| `slate-50` | `#F5F7F9` | This color is for window content in the light theme. |
| `slate-100` | `#EBEFF3` | This color is for bars and menus in the light theme. It is also for text in the dark theme. |
| `slate-200` | `#DBE0E6` | This color is for the desktop and the fill of controls in the light theme. |
| `slate-300` | `#C4CBD4` | This color is for soft lines in the light theme. |
| `slate-400` | `#9BA6B1` | This color is for disabled text in the light theme. It is also for soft text in the dark theme. |
| `slate-500` | `#606C78` | This color is for strong lines in the light theme. |
| `slate-600` | `#4D5864` | This color is for soft text in the light theme. It is also for disabled text in the dark theme. |
| `slate-700` | `#3C4651` | This color is for the fill of controls and for soft lines in the dark theme. |
| `slate-800` | `#2B343D` | This color is for bars and menus in the dark theme. |
| `slate-900` | `#1B222A` | This color is for text in the light theme. It is also for window content in the dark theme. |
| `slate-950` | `#11171D` | This color is for the desktop and the input fields in the dark theme. |

## Pastel hues

The name of a color contains the hue and the step, for example `peach-300`.
Peach is the accent of the two default themes. The other hues have a meaning.
See [color roles](theme/roles.md).

| Hue | 100 | 200 | 300 | 400 | 500 | 600 | 700 |
|---|---|---|---|---|---|---|---|
| peach | `#FFECE0` | `#FED9C1` | `#FAC4A0` | `#EDA97C` | `#DB8C54` | `#A95F23` | `#80430C` |
| rose | `#FEEAED` | `#FED5DA` | `#FEBDC6` | `#F3A0AC` | `#E18090` | `#AE5364` | `#853948` |
| butter | `#F6F0DC` | `#ECE2BB` | `#E1D196` | `#CEBA6D` | `#B9A03E` | `#8A7304` | `#665400` |
| sage | `#E4F6E6` | `#CAECCF` | `#ADE0B6` | `#8BCD99` | `#66B679` | `#36884D` | `#1E6534` |
| sky | `#E2F3FF` | `#C5E6FF` | `#A4D8FE` | `#7DC3F4` | `#52ABE5` | `#197CB3` | `#005B88` |
| lavender | `#F1EEFE` | `#E3DCFF` | `#D4C8FE` | `#BFAEF4` | `#A792E4` | `#7A64B3` | `#5A4789` |

## What each step is for

At each step, all hues have the same lightness (L) and almost the same chroma (C).
These values are in the OKLCH color space.
Thus a theme can replace peach with a different hue, and the contrast ratios stay almost the same.
Some colors have a lower chroma, because the display cannot show the full value.

| Step | L | C | Use |
|---|---|---|---|
| 100 | 0.955 | 0.028 | The design reserves this step for tinted backgrounds. |
| 200 | 0.91 | 0.052 | This step is for selected text in the light theme. It is also the accent in the hover state in the dark theme. |
| 300 | 0.86 | 0.078 | This step is the pastel color. It is the fill of an element at rest. It is also for lines and text in the dark theme. |
| 400 | 0.79 | 0.1 | This step is the accent in the hover state in the light theme. It is also the accent in the pressed state in the dark theme. |
| 500 | 0.71 | 0.12 | This step is the accent in the pressed state in the light theme. |
| 600 | 0.56 | 0.12 | This step is for lines in the light theme. |
| 700 | 0.45 | 0.105 | This step is for text in the light theme. It is also for selected text in the dark theme. |

In the hover state and the pressed state, an accent fill uses a different step.
The table in [custom themes](theme/custom-themes.md) gives the step for each state.

Eleven neutral colors use hue 250 in OKLCH. Their chroma is from 0.004 to 0.024. The color `white` has no chroma.

## Related pages

- [Color roles](theme/roles.md): This page gives the names that components use.
- [Light theme](theme/light.md) and [dark theme](theme/dark.md): These pages give the palette color of each role.
- [Contrast](theme/contrast.md): This page gives the contrast ratio of each text and background pair.
- [Custom themes](theme/custom-themes.md): This page tells you how to use a different accent hue.
