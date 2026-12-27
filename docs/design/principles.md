[Design](README.md) › Principles

# Principles

Seven rules decide all other pages of this report.
If a page does not answer a question, use these rules to find the answer.

## 1. Calm

The screen shows the work of the user. It does not show the interface.
Surfaces are flat grays. Lines are thin. Corners are square.
There are no shadows, no gradients on controls, no transparency, and no decoration.

For more detail, see [shapes and spacing](shapes-and-spacing.md) and [color palette](palette.md).

## 2. Instant

The computer is faster than the eye, and the interface shows this speed.
Each input gets a visible answer in the next frame.
Nothing moves in answer to an input.

The answer to a key press or a mouse press never waits.
A tooltip and a progress bar are not answers to a key press or a mouse press. Thus they can wait (`time.tooltip-delay`, `time.progress-delay`).

For more detail, see [response](behaviors/response.md) and [motion](behaviors/motion.md).

## 3. The accent shows where the input goes

The accent has one meaning: it shows where your next key press goes.
Two things on the screen show the accent:

- One is the place that gets your key presses: the focused window, or a system overlay that has the keyboard.
- The other is the cell with the number of the active workspace in the menu bar.

In the place that gets your key presses, the accent marks the current item, the primary button, a control that is on, and a value.
A window without the focus uses gray as an alternative to the accent. No element uses the accent as decoration.

For more detail, see [focus](behaviors/focus.md) and [color roles](theme/roles.md).

## 4. One look for one thing

Things that do the same job look the same in all places.
A normal row is 28 px high in a menu, in a list, in the menu bar, and in a title bar.
A state looks the same on each control. See [states](behaviors/states.md).
An application does not make its own controls. It uses the [components](components/README.md).

## 5. Never color only

Color is never the only sign of a state or a meaning.
There is always a second sign: a line, a shape, a weight, a position, or a word.
For example, a disabled control has a dashed outline or a dashed line. A status icon has its own outline shape.

For more detail, see [accessibility](guidelines/accessibility.md).

## 6. Keyboard first, mouse complete

A user can do each action with the keyboard, and the interface shows the shortcut.
A user can also do each action with the mouse. A shortcut is never the only access to a function.

For more detail, see [keyboard](behaviors/keyboard.md).

## 7. Each value is a setting

Each value that a theme can change is a token with a default.
Other values are settings, for example the time that a notification stays on the screen.
The defaults give a full, consistent design.

For more detail, see [tokens](theme/tokens.md) and [customization](guidelines/customization.md).
