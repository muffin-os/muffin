[Design](../README.md) › [Components](README.md) › Menu

# Menu

A menu is a list of commands. It opens when the user requests it.
Each window has a menu row with menu titles. The same menu also opens as a context menu at the cursor.

![This mock shows an open menu below the menu row of a window, in the light theme and the dark theme.](../mocks/menu.svg)

## Sizes

| Part | Size |
|---|---|
| Menu row | The menu row is 28 px high. This height includes the 1 px line at the bottom. The padding is 4 px at the left. |
| Menu title | The menu title is 28 px high. The padding is 8 px at the left and at the right. The text is 14 px. |
| Command search at the right end of the menu row | A 16 px icon is first. The text `Search commands` follows it. |
| Menu | The menu is 200 px to 360 px wide and has a 1 px outline. The padding is 4 px at the top and at the bottom. |
| Menu item | The menu item is 28 px high. The padding is 12 px at the left and at the right. |
| Column for check marks | The column is 24 px wide. The menu has this column only when it has a menu item that can be on or off. |
| Shortcut | The text is 14 px. It is at the right end of the menu item. |
| Separator | The separator is a 1 px line. The space is 4 px above the line and 4 px below the line. |
| Bar at the left of the current item | The bar is 2 px wide. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Menu row and menu | `surface-raised` | `slate-100` | `slate-800` |
| Outline of the menu | `border-strong` | `slate-500` | `slate-400` |
| Line at the bottom of the menu row, separator | `border` | `slate-300` | `slate-700` |
| Text of a menu title or a menu item | `text` | `slate-900` | `slate-100` |
| Shortcut | `text-muted` | `slate-600` | `slate-400` |
| Fill of the current item and of the open menu title | `accent` | `peach-300` | `peach-300` |
| Text of the current item | `on-accent` | `slate-900` | `slate-900` |
| Bar of the current item, line below the open menu title | `on-accent` | `slate-900` | `slate-900` |

## States

![This mock shows the states of a menu title and of a menu item.](../mocks/menu-states.svg)

| State | Look |
|---|---|
| default | The text is on the fill of the menu. |
| hover | A menu title has the fill `fill` (`slate-200` / `slate-700`). A menu item becomes the current item. It has the `accent` fill and the 2 px bar. |
| focus | A menu title has a [focus ring](../behaviors/focus.md) inside its edge. A menu item with the focus is the current item. It has the same look as in the hover state. |
| pressed | While its menu is open, a menu title has the `accent` fill and a 2 px line below it. A menu item has the fill `accent-pressed` (`peach-500` / `peach-400`). |
| disabled | The text is in `text-disabled` (`slate-400` / `slate-600`). A dashed 1 px line in `border-strong` (`slate-500` / `slate-400`) is below the text. The menu item does not get the accent. A tooltip gives the reason. When the menu item is the current item, it has the fill `fill` (`slate-200` / `slate-700`) and a 2 px bar in `border-strong`. It also shows its tooltip. |

## Rules

- A menu opens on the press, directly below its menu title. While one menu is open, a move to a different menu title opens the menu of that title.
- A menu has one current item. The cursor and the arrow keys change the current item. `Enter` or a release on the current item starts the command.
- A submenu opens when its menu item becomes the current item. A menu has a maximum of one level of submenus.
- A menu item always stays in the menu. A command that is not possible now is disabled, and its tooltip tells the reason.
- A menu item that needs more input before it does its command ends with `…`. A menu item that is on has a check mark.
- `Alt` moves the focus to the menu row. `Esc` closes one level.
- A context menu opens at the cursor on a press of the secondary mouse button. It contains only commands for the element below the cursor.
- The command search finds each command of the application by its name. The shortcut is `Ctrl`+`/`.

## Related pages

- [Menu structure](../guidelines/menu-structure.md) tells which menu titles an application has, and which commands each menu contains.
- [Select](select.md) is a control that uses the same list.
- [Overlays](../behaviors/overlays.md) tells how a menu closes.
