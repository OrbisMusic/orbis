# JS Boombox

Boombox Amp written as a plain JavaScript mod: a window with the outline of its picture, knobs, a seek bar, and speakers
that move with the music. It uses nothing a downloaded mod could not, so it is a starting point for your own player.

Copy `mods`, `layouts` and `themes` into `~/.config/orbis-music/`, then pick **View ▸ Layout ▸ JS Boombox**. Files are read again when they
change. `orbis check ~/.config/orbis-music/mods/js-boombox` reports mistakes, pictures that are missing included.

| To make | Use |
| --- | --- |
| a small window | `"window": { "width", "height" }` in the layout; `"shaped": true` drops its frame, shadow and backdrop |
| any shape in any colour | `image("case.svg")` for a file, `drawing(w, h, "<svg elements>")` for one made in code |
| a control at an exact place | `.position_absolute().left(x).top(y)`; `ev.x` and `ev.y` are in the same points |
| something that moves with the music | `.level(prop, { source, from, to })`; it runs without JavaScript |
| a case the user can drag | `.window_drag()` |

`theme.next`, `theme.back`, `window.close`, `window.minimize` and `app.add_folder` run only within a second of the user
pressing a control, once per press. `app.settings` opens Settings in a panel under the player. Turning the volume up goes in steps of at most 10.
