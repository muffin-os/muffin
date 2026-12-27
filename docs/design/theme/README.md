[Design](../README.md) › Theme

# Theme

A theme is a set of named values: colors, typefaces, sizes, and times.
The design specifies two themes in full. The light theme is the default.

![The mock shows a screen in the light theme with three windows.](../mocks/overview-light.svg)

![The mock shows the same screen in the dark theme.](../mocks/overview-dark.svg)

## How the colors work

The colors have three levels.

1. The [color palette](../palette.md) names each color, for example `peach-300`.
2. A [color role](roles.md) names a job, for example `accent`. A theme gives one palette color to each role.
3. A [component](../components/README.md) uses roles only. It never uses a palette color directly.

Thus one component specification is correct for all themes.

## Pages

| Page | What the page tells you |
|---|---|
| [Color roles](roles.md) | This page gives the job of each role. |
| [Light theme](light.md) | This page gives the palette color and the hex value of each role in the light theme. |
| [Dark theme](dark.md) | This page gives the palette color and the hex value of each role in the dark theme. |
| [Contrast](contrast.md) | This page gives the contrast ratio of each text and background pair. |
| [Tokens](tokens.md) | This page gives all other named values: typefaces, sizes, spacing, lines, and times. |
| [Custom themes](custom-themes.md) | This page tells you what a theme can change. It also gives the rules that a theme must obey. |
