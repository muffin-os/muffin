[Design](README.md) › Typography

# Typography

The interface uses two typefaces and a small set of text styles.
The normal text is 14 px. The smallest text is 12 px.

![The mock shows each text style in the light theme and the dark theme.](mocks/typography.svg)

## Typefaces

| Use | Typeface | Reason |
|---|---|---|
| Interface | Inter | This typeface is for small text on displays. It has numbers with equal widths. Its license is free. |
| Code and terminals | JetBrains Mono | Each character has the same width. Similar characters, such as `0` and `O`, look different. Its license is free. |

A theme can change the two typefaces. See [tokens](theme/tokens.md).

## Text styles

| Style | Size / line height | Weight | Used for |
|---|---|---|---|
| `caption` | 12 px / 16 px | 400 | This style is for labels of inputs, table headers, times, and hints. |
| `body` | 14 px / 20 px | 400 | This style is for all normal text: menus, buttons, lists, and content. |
| `body-strong` | 14 px / 20 px | 600 | This style is for the title of the focused window and the title of a notification. |
| `title` | 16 px / 24 px | 600 | This style is for the title of a dialog or a section. |
| `heading` | 20 px / 28 px | 600 | This style is for the heading of a page or a document. |
| `display` | 32 px / 40 px | 600 | This style is for a large number or a greeting. Use it rarely. |
| `clock` | 64 px / 72 px | 600 | This style is for the time on the lock screen. |
| `code` | 13 px / 20 px | 400 | This style is for code and terminal text. It uses the code typeface. |
| `input-large` | 18 px / 24 px | 400 | This style is for the input of the launcher. |

## Rules

- Use two weights only: 400 and 600. Weight 600 shows importance or the focus.
- Do not use italic text or underlined text for importance. An underline shows that the text is a link.
- Align text to the left. Align numbers in a column to the right.
- Use numbers with equal widths in clocks, tables, and counters. Then the text does not move when a number changes.
- In a paragraph, keep each line of text shorter than 80 characters.
- If a text is too long for its space, cut it at the end and add `…`.
- If a file name is too long for its space, cut it in the middle. Then the end of the name stays visible.
- Do not write words in capital letters only.

For the rules about words, see [writing](guidelines/writing.md).

## Colors of text

| Role | Light theme | Dark theme | Used for |
|---|---|---|---|
| `text` | `slate-900` | `slate-100` | This role is for normal text. |
| `text-muted` | `slate-600` | `slate-400` | This role is for less important text. |
| `text-disabled` | `slate-400` | `slate-600` | This role is for disabled controls. |
| `link` | `sky-700` | `sky-300` | This role is for links. A link also has an underline. |

The page [contrast](theme/contrast.md) gives the contrast ratio of each pair.

## Scale

The global scale multiplies all text sizes and all other pixel values.
The steps are 100 %, 125 %, 150 %, 175 %, and 200 %. See [accessibility](guidelines/accessibility.md).
