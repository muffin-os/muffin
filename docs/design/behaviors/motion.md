[Design](../README.md) › [Behaviors](README.md) › Motion

# Motion

The default themes have almost no animation. An answer to an input is always immediate.

## The rule

When an input of the user changes an element, the element changes in the next frame, in one step.
An animation between the input and the result is a delay, and the answer to an input never waits.

## What does not move

| Event | Behavior |
|---|---|
| The user opens, closes, or moves a window, or changes its size. | The new layout shows in the next frame. |
| The user goes to a different workspace. | The new workspace shows in the next frame. |
| A menu, a select list, a dialog, or the launcher opens or closes. | The element appears or disappears in one step. |
| A [notification](../components/notification.md) appears after a command of the user, for example with `Undo`. | The notification appears in one step. |
| A control changes its state. | The new fill shows in one step. See [states](states.md). |
| A toggle changes its value. | The thumb jumps to the other side. |
| The mouse wheel or a key scrolls the content. | The content jumps to the new position. |
| A tab changes. | The new view shows in one step. |

## What moves

Only three things move. The user causes none of these movements at that moment.

| Element | Motion | Time |
|---|---|---|
| A notification about an event that the user does not cause appears. | The notification fades from invisible to visible. | 80 ms |
| An application opens a window by itself. | The window fades from invisible to visible. | 80 ms |
| A progress bar shows work. | The bar grows in steps, or a segment jumps along the track. | The motion continues while the work continues. |

Only an element that appears without an action of the user has a fade.
A fade decreases the shock of a sudden change at the edge of the field of view. This is the only purpose of a fade.
A notification disappears in one step, because the user or its time limit removes it.

## What a theme can change

A theme can change only the times that exist, for example `time.fade`. See [tokens](../theme/tokens.md). A theme cannot add a fade.
These limits apply to all themes.

- No fade is longer than 100 ms. The motion of the progress bar is not a fade and has no time limit.
- An element takes input from its first frame. An animation never makes the user wait.
- A fade changes the opacity only. No element slides or bounces, and only the progress bar grows.
- If the setting `Reduce motion` is on, all time tokens for animation are 0 ms. The segment of a progress bar does not move.

## The caret

The caret does not blink by default. The token `time.caret-blink` sets a blink period. See [cursor](../components/cursor.md).

## Related pages

- The page [Response](response.md) gives the time limits for an answer.
- The page [Design brief](../brief.md) gives the decision of the project owner about motion.
