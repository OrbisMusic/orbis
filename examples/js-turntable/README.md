# JS Turntable

A record player over the whole library, in about 120 lines: a spinning cover, an arm that follows the position in the track, a ring that
shows the spectrum, a seek bar that can be dragged, and a list of every track.

Copy `mods`, `layouts` and `themes` into `~/.orbis/`, then pick **View ▸ Layout ▸ JS Turntable**.

| To make | Use |
| --- | --- |
| shapes that move by themselves | `canvas(w, h, (g) => ...)` with `live.level`, `live.loop` and `live.turn` for its numbers |
| something that turns | `.spin(ms)` or `.rotate(degrees)` on an `image`, `svg`, `drawing` or `cover_art`; a `group` inside a canvas |
| a slider | `.on_drag((ev) => ...)`: `ev.localX / ev.width`, wherever the pointer goes until it is let go |
| a list of any length | `virtual_list(count, height, render)` with rows from `await library({ offset, limit })` |
| a soft change of colour, size or place | `.transition({ prop, duration })` |

The app draws all movement itself. JavaScript runs when a render needs it, so keep `cx.notify()` out of timers and `on_mouse_move`.
