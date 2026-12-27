[Design](../README.md) › [Style guidelines](README.md) › Menu structure

# Menu structure

The menu row of muffin does not use File, Edit, and View.
A menu title is a noun. It is the name of the object on which the commands in the menu act.

![The picture shows the four standard menus of a notes application. Each menu shows its scope.](../mocks/menu-structure.svg)

## What is wrong with File, Edit, and View

- The titles come from early desktop software. A user knows them only from habit.
- `File` has commands that do not apply to a file: the settings, the print command, and the quit command.
- A user thinks of a note or a photo. A user does not think of a file.
- `Edit` and `Tools` say nothing about their content. Thus they collect all commands that have no other place.

## The rule

A menu title is the object. A command in the menu is the action, and its label is a verb. The user reads the two together as one phrase: `Note` › `Rename`.
An item that opens a view can be the name of the view: `Settings`. An item that is on or off is the name of the function: `Sidebar`.

The first three menus go from the largest object to the smallest object.
`Window` is the last standard menu, because its commands do not change the document. The optional menus come after the standard menus.

| Position | Title | Its commands act on | Typical items |
|---|---|---|---|
| 1 | The title is the name of the application. It has weight 600. | The application | Settings, Keyboard shortcuts, About, Quit |
| 2 | The title is the noun for the document: `Note`, `Image`, `Folder`, `Session`, or `Message`. | The commands act on the open document or place. | New, Open…, Rename, Duplicate, Export…, Print…, Undo, Redo, Delete |
| 3 | `Selection` | The commands act on the part that the user selects. | The items are Cut, Copy, Paste, Select all, Find…, and the commands for the selected part. |
| 4 | `Window` | The commands act on this window and on how it shows the document. These commands never change the document. | Zoom in, Zoom out, Sidebar, Sort by |
| 5 to 7 | The titles are optional nouns of the application: `Go`, `Layer`, `Table`, or `Account`. | The commands act on that object. | The items are the commands for that object. |

The `Window` menu is not a list of windows.

## Where the old commands go

| Old place | New place | Reason |
|---|---|---|
| File › New, Open, Print, Export | The document menu | They act on the document. |
| File › Save | There is no command. | An application saves each change by itself. An application that cannot do this has `Save` in the document menu. |
| File › Quit | The application menu | It acts on the application. |
| Edit › Undo, Redo | The document menu | They change the document. The item names the change: `Undo typing`. |
| Edit › Cut, Copy, Paste, Find | `Selection` | They act on the selection, or they make a selection. |
| Edit › Preferences, Tools › Options | The application menu has the item `Settings`. | They act on the application. |
| View › Zoom, Sidebar, Sort | `Window` | They change how this window shows the document. |
| The old menu Window is a list of windows. | There is no menu. | The system manages windows. The [launcher](../components/launcher.md) finds a window. |
| Help | The command search and the application menu replace it. | The search finds each command. `Keyboard shortcuts` is in the application menu. |

## Rules

- A menu row has a maximum of 7 titles. A menu has a maximum of 12 items and a maximum of one level of submenus.
- Do not use a title that names no object: `Tools`, `Options`, `More`, `Other`, `Advanced`.
- Each command is in one menu only.
- An item that needs more input before it does its command ends with `…`. `Settings` needs no more input, so it has no `…`.
- An item does not appear and disappear. A command that is not possible now is disabled and gives the reason.
- The command search at the right end of the menu row finds each command by its name.
- The search also finds a command by an old name. For example, the word `preferences` finds `Settings`.
- A context menu shows the items of `Selection` that apply to the element under the cursor.
- Use the same title for the same object in all applications. See [writing](writing.md).

## Related pages

- The page [Menu](../components/menu.md) gives the sizes, colors, and states of the menu row and the menu.
- The page [Application layout](app-layout.md) shows the place of the menu row in a window.
