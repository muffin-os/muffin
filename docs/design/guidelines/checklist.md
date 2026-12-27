[Design](../README.md) › [Style guidelines](README.md) › Checklist

# Checklist

Use this list to examine a new view or a new application. Each line has one answer: yes or no.
A view is ready when each answer is yes.

## Look

| Check | Details |
|---|---|
| Each color is a color role. No hex value is in the application. | [Color roles](../theme/roles.md) |
| Each size and each gap is a value of the spacing scale or a row height. | [Shapes and spacing](../shapes-and-spacing.md) |
| All corners are square, and only the radio button is round. Nothing has a shadow. | [Shapes and spacing](../shapes-and-spacing.md) |
| Text uses only the text styles. It uses only the weights 400 and 600. | [Typography](../typography.md) |
| Each icon is an outline icon in one color on the 16 px grid. | [Iconography](../iconography.md) |
| Two things on the screen show the accent: the place that gets the key presses, and the cell with the number of the active workspace. When the view does not have the focus, it uses the gray roles. | [Focus](../behaviors/focus.md) |
| The view looks correct in the light theme and in the dark theme. | [Theme](../theme/README.md) |

## Behavior

| Check | Details |
|---|---|
| Each control is a component of this report. | [Components](../components/README.md) |
| Each control shows the states hover, focus, pressed, and disabled. The states agree with the component page. | [States](../behaviors/states.md) |
| Each input has a visible answer in the next frame. | [Response](../behaviors/response.md) |
| Nothing moves as an answer to an input. | [Motion](../behaviors/motion.md) |
| Work longer than 150 ms shows a progress bar and does not block the window. | [Response](../behaviors/response.md) |
| A command that the user can undo asks no question. It offers `Undo`. | [Dialog](../components/dialog.md) |

## Keyboard and accessibility

| Check | Details |
|---|---|
| A user can do each action without the mouse. | [Keyboard](../behaviors/keyboard.md) |
| The focus ring is visible on each control that has the focus. | [Focus](../behaviors/focus.md) |
| Each command is in the menu row, and its shortcut is next to it. | [Menu](../components/menu.md) |
| No state has a color as its only sign. | [Accessibility](accessibility.md) |
| The view works at a global scale of 200 %. | [Accessibility](accessibility.md) |

## Structure and words

| Check | Details |
|---|---|
| The window has the standard areas in the standard order. | [Application layout](app-layout.md) |
| The view adapts to the width of the window, and it works in a window that fills the screen. | [Application layout](app-layout.md) |
| The menu titles are nouns, and no title is `File`, `Edit`, `View`, or `Tools`. | [Menu structure](menu-structure.md) |
| Each label follows the forms for labels, and each word has one meaning. | [Writing](writing.md) |
| The label of a command is a verb. Only an item that opens a view, or that is on or off, can have a name as its label. | [Writing](writing.md) |
| A disabled control gives the reason. | [States](../behaviors/states.md) |
| An empty view says why it is empty and what the user can do. | [List](../components/list.md) |
