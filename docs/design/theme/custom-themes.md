[Design](../README.md) › [Theme](README.md) › Custom themes

# Custom themes

A custom theme has a name, a base theme, and new values for some tokens.
The base theme is the [light theme](light.md) or the [dark theme](dark.md).
A custom theme can change each [color role](roles.md) and each [token](tokens.md).

## How a theme stays compatible

- If a token has no value in the custom theme, it gets the value of the base theme.
- The system ignores a token name that it does not know.

Thus an old theme works on a new version of the system, and a new theme works on an old version of the system.

## A different accent

All hues of the [color palette](../palette.md) have the same steps.
To change the accent, replace peach with a different hue in the five roles of this table.

![The mock shows six small windows in the light theme and the dark theme. The windows show the six hues as the accent.](../mocks/accents.svg)

| Role | Step with a light base | Step with a dark base |
|---|---|---|
| `accent` | 300 | 300 |
| `accent-hover` | 400 | 200 |
| `accent-pressed` | 500 | 400 |
| `accent-border` | 600 | 300 |
| `selection` | 200 | 700 |

Do not use the hue of a status role as the accent together with that status.
For example, a rose accent makes a `danger` line look like a focus ring.

## Rules for a valid theme

A theme must obey these rules. The system refuses a theme that does not obey them.

| Rule | Limit |
|---|---|
| Each text and background pair in [contrast](contrast.md) must have this minimum ratio. | 4.5:1 |
| `on-accent` must have this minimum ratio on `accent`, `accent-hover`, and `accent-pressed`. | 4.5:1 |
| `accent-border` and `border-strong` must have this minimum ratio against `surface`, `surface-raised`, and `surface-sunken`. | 3:1 |
| `border-strong` must have this minimum ratio against `fill`. | 3:1 |
| `accent-border` must have this minimum ratio against `desktop`. | 3:1 |
| `size.row` | The value is 24 px or more. |
| `text.caption` | The size is 11 px or more. |
| `time.fade` | The value is 100 ms or less. |
| `time.tooltip-delay` and `time.progress-delay` | The value is from 0 ms to 1000 ms. |
| `time.caret-blink` | The value is 0 ms, or it is 500 ms or more. |

## What a theme must not remove

A theme changes values. It does not remove a sign that [accessibility](../guidelines/accessibility.md) needs.

- The focus ring stays visible. `line.focus` is 2 px or more.
- A disabled control keeps its dashed outline or its dashed line.
- A link keeps its underline.
- If the `radius` is larger than 0 px, the focus ring follows the round corner.

## Related pages

- [Customization](../guidelines/customization.md): This page gives the difference between a theme value and a setting.
- [Motion](../behaviors/motion.md): This page tells you which elements have a fade. A theme can change the time of a fade, but it cannot add a fade.
