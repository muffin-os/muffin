[Design](../README.md) › [Behaviors](README.md) › Response

# Response

The interface must feel faster than the user. Each input gets a visible answer in the next frame.

## Time limits

At 60 frames in a second, one frame is 16 ms.

| Event | Limit |
|---|---|
| The interface gives a visible answer to a key press or a mouse press. | The answer shows in the next frame. |
| The border and the title bar of a new window appear. | They appear in the next frame after the command. |
| A different workspace appears. | The workspace appears in the next frame. |
| The launcher appears after `Super`+`Space`. | The launcher appears in the next frame. |
| The launcher shows results for applications, windows, commands, and settings. | The results show in the next frame after each key press. |
| A progress sign appears for work that is not complete. | The sign appears after 150 ms. |

## Press and release

The press of a mouse button is the earliest moment at which the system knows what the user wants.

| On the press | On the release |
|---|---|
| A window gets the focus. | A [button](../components/button.md) starts its command. |
| A menu or a select list opens. | The current item of a menu runs its command. |
| A tab changes the view. A workspace cell changes the workspace. | A press on a notification opens its application. |
| A list row becomes the selected row. | A launcher result opens. |
| A checkbox, a radio button, or a toggle changes its value. | |

A change of the view occurs on the press. A change that the same control can reverse also occurs on the press.
A command occurs on the release. Thus the user can move the cursor away to cancel the command.

## A window appears before its application is ready

The system draws the border, the title bar, and an empty content area in the frame after the command.
The application fills the content when it is ready. There is no start screen and no logo.
Key presses that the user makes in this time go to the new window. The system does not lose a key press.

## Work that takes long

- A command never blocks the window. The user can continue to work, and can cancel the command.
- Work shorter than 150 ms shows no progress sign. A sign that appears and disappears immediately distracts the user.
- After 150 ms, a progress bar shows at the place of the work. The cursor gets the `progress` shape above that window.
- A late result never moves the element below the cursor and never changes the current item.

| Part of the progress bar | Value |
|---|---|
| Height | 4 px |
| Track | `fill-hover` (`slate-300` / `slate-600`) |
| Bar | `accent-border` (`peach-600` / `peach-300`) |
| Known progress | The length of the bar shows the completed part. |
| Unknown progress | A segment has 25 % of the width. It jumps by its own width each 250 ms. It does not slide. If `Reduce motion` is on, the segment does not move. |

## Undo, not confirm

A question before each command makes the interface slow. Do the command immediately.
Offer `Undo` in a [notification](../components/notification.md).
Use a [dialog](../components/dialog.md) only when undo is not possible.

## Related pages

- The page [Motion](motion.md) tells you why no animation runs between the input and the result.
- The page [States](states.md) describes the immediate change of a state.
