[Design](../README.md) › [Components](README.md) › Launcher

# Launcher

The launcher is a search field that opens in the center of the screen when the user requests it.
It is the one place where the user can start an application, find a file, change a setting, or run a command.

![This mock shows the launcher with five results in the light theme. The launcher is above three windows.](../mocks/launcher.svg)

The [dark theme](../theme/dark.md) page shows the launcher in the dark theme.

## Sizes

| Part | Size |
|---|---|
| Width | The launcher is 560 px wide. On a screen that is narrower than 592 px, its width is the screen width minus 32 px. |
| Position | The launcher is in the horizontal center. Its top edge is at 20 % of the screen height. |
| Border | 2 px |
| Input | The input is 44 px high. Its text size is 18 px. It has a 16 px `search` icon that is 16 px from the left edge. |
| Result | The result is 36 px high. It has a 16 px icon. There is a gap of 8 px between the icon and the 14 px text. The kind is at the right in 12 px text. |
| Largest number of visible results | 8 |
| Bar at the left of the current result | The bar is 2 px wide. |
| Hint row at the bottom | The hint row is 28 px high. Its text size is 12 px. Its key caps are 20 px high. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Fill | `surface-raised` | `slate-100` | `slate-800` |
| Border and caret | `accent-border` | `peach-600` | `peach-300` |
| Text | `text` | `slate-900` | `slate-100` |
| Kind of a result, and hints | `text-muted` | `slate-600` | `slate-400` |
| Fill of the current result | `accent` | `peach-300` | `peach-300` |
| Text and bar of the current result | `on-accent` | `slate-900` | `slate-900` |
| Lines between the parts | `border` | `slate-300` | `slate-700` |

## States

| State | Look |
|---|---|
| default | A result has no fill. The first result is the current result. |
| hover | The result below the cursor becomes the current result. It has the `accent` fill and the 2 px bar. |
| focus | The input always has the keyboard focus. The arrow keys move the current result. |
| pressed | The fill is `accent-pressed` (`peach-500` / `peach-400`). The result opens on the release. |
| disabled | A result that is not possible at this time has `text-disabled` (`slate-400` / `slate-600`). A dashed 1 px line in `border-strong` (`slate-500` / `slate-400`) is below its text. The reason replaces its kind. |

## Rules

- `Super`+`Space` opens the launcher. The launcher button in the [menu bar](menu-bar.md) also opens the launcher.
- The launcher appears in the frame after the key press. The user can type immediately.
- The results change with each key press, and there is no delay. In each name, the part that matches has weight 600.
- The order of the kinds is: applications, open windows, commands, settings, files, calculations.
- A first character limits the search. The character `>` is for commands, `/` is for files, and `=` is for a calculation.
- When the input is empty, the launcher shows the most recent items that the user opened.
- The hint row shows `Enter`, `Tab`, and `Esc`. When the input is empty, the hint row also shows the three first characters `>`, `/`, and `=`.
- While the launcher is open, no window has the accent. See [focus](../behaviors/focus.md).
- `Enter` opens the current result. `Tab` shows more actions for the current result. `Esc` closes the launcher.
- A press outside the launcher closes it. The focus returns to the window that had the focus before.

## Related pages

- [Keyboard](../behaviors/keyboard.md): This page gives all system shortcuts.
- [Overlays](../behaviors/overlays.md): This page tells you how the launcher relates to windows and menus.
- [Response](../behaviors/response.md): This page gives the time limits for the results.
