use crate::commands_registry::COMMAND_CATALOG;
use crate::config_home::{OrbisHome, write_atomic};
use crate::dts_orbis::render_orbis_api_dts;
use crate::dts_ui::render_orbis_ui_dts;
use crate::error::Result;
use crate::layout_v2::NativeSlot;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Renders the auto-generated `~/.config/orbis-music/AGENTS.md` manual from live metadata.
pub fn render_agents_md() -> String {
    let mut out = String::from(AGENTS_PRELUDE);
    out.push_str("\n## Native Slot Registry (`NativeSlot`)\n\n");
    for slot in NativeSlot::ALL {
        let _ = writeln!(out, "- `{}`", slot.as_str());
    }
    out.push_str("\n## Command Reference (`COMMAND_CATALOG`)\n\n");
    out.push_str("| Command | Group | Description | Args |\n");
    out.push_str("| :--- | :--- | :--- | :--- |\n");
    for cmd in COMMAND_CATALOG {
        let _ = writeln!(out, "| `{}` | `{}` | {} | `{}` |", cmd.name, cmd.group, cmd.description, cmd.args_schema);
    }
    out
}

/// Writes `AGENTS.md`, `orbis.d.ts`, and `orbis-ui.d.ts` atomically when missing or changed.
///
/// Never creates or modifies `AGENTS.local.md`.
///
/// # Errors
/// Returns an error if writing any of the three generated files fails.
pub fn write_agent_docs(home: &OrbisHome) -> Result<()> {
    let p = home.paths();
    let agents_md = render_agents_md();
    let orbis_dts = render_orbis_api_dts();
    let orbis_ui_dts = render_orbis_ui_dts();

    write_if_changed(&p.agents_md, agents_md.as_bytes())?;
    write_if_changed(&p.orbis_dts, orbis_dts.as_bytes())?;
    write_if_changed(&p.orbis_ui_dts, orbis_ui_dts.as_bytes())?;
    Ok(())
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Ok(existing) = fs::read(path)
        && existing == bytes
    {
        return Ok(());
    }
    write_atomic(path, bytes)
}

const AGENTS_PRELUDE: &str = r#"# Orbis Music — Customizer & Agent Manual (`AGENTS.md`)

> Auto-generated on every Orbis launch to match this binary. Put permanent personal notes in
> `AGENTS.local.md` (Orbis never creates, overwrites, or deletes `AGENTS.local.md`).

## Home Layout (`~/.orbis/`)

- **Path precedence (all OSes, macOS included):** `$ORBIS_HOME` > `~/.orbis/`.
- **Directory organization:**
  - `db/`: Core catalog SQLite (`db/orbis.sqlite`) and Tantivy search index (`db/search_idx/`).
  - `cache/`: Ephemeral artwork & audio caches (`thumbs/`, `online-thumbs/`, `covers/`, `artists/`, `previews/`).
  - `state/`: Internal app state (`decks/`, `remote-tls/`).
  - `backups/`: Local `.orbisbackup` archives.
  - `run/`: Runtime Unix sockets (`orbis.sock`, `ui.sock`).
- **Key config paths:**
  - `AGENTS.md`, `orbis.d.ts`, `orbis-ui.d.ts`: Auto-generated agent guide and TypeScript typings.
  - `AGENTS.local.md`: User-owned notes, untouched by Orbis.
  - `settings.json`: UI/shell/appearance config (`zoom`, `appearance`, `theme`, `mods: { enable, disable }`, `ui_font`, `mono_font`, `colors`, `locale`, `show_menubar_marquee`, `capability_grants`).
  - `keys.json`: Live-reloaded scoped keybindings.
  - `shared.json` & `data/<mod>.json`: Cross-mod and per-mod persistent JSON state.
  - `installed.json`: BLAKE3 manifest of shipped assets. User edits to shipped files are auto-rescued to `<name>-edited` before updates restore defaults.
  - `layouts/<name>.json` & `layouts/.state/<name>.json`: Recursive Layout v2 trees + persisted click/divider/floating-snap state.
  - `mods/<name>/`: `mod.json`, `main.js`, helper `.js`, assets, and optional bundled `fonts/*.ttf|.otf`.
  - `themes/<name>.json`: Theme packs (`palette`, `typography`, `chrome`, `layout`, `mods`).
  - `fonts/`: Global user `.ttf`/`.otf` fonts.
  - `run/ui.sock`: `0600` Unix socket for live window commands and `orbis shot`.
  - `<name>.error`: Validation/runtime error banner written on invalid edit (cleared once fixed; last-good state stays active).

## Mods, Themes & Layouts

- **Mod (`mods/<name>/mod.json` + `main.js`):** Persistent QuickJS ES module (`View` subclass) importing `"orbis"` and `"orbis-ui"`. Supports `place` (`left|right|top|bottom|floating|overlay|none`), `size`, `focusable`, `overlay` (`dialog|popover|toast`), `palette` (Cmd+K entries), multi-role `props().role`, and bundled `fonts/`.
- **Layout (`layouts/<name>.json`):** Recursive `row`, `column`, `stack`, `block`, and `floating` nodes. Each `block` hosts `{ "native": "<slot>" }` or `{ "mod": "<name>", "props": {...} }`. Root supports `titlebar` (`"system"|"none"`), `traffic_lights`, `window_blur`, `toast_mod`, and `context_menu_mod`. `window` (`{ "width", "height", "shaped" }`) makes the layout a small player in a window of that size; `shaped: true` takes away the frame, shadow and backdrop, so the window has the outline of what the mod draws. A layout whose root is the native `mini_player`, `boombox_amp`, `pocket_amp` or `head_amp` block opens as that small player's window.
- **Any interface, still fast:** let the app do what happens in every frame, and run JavaScript only when something changes.
  - *Draw:* `canvas(w, h, (g) => ...)` has rectangles, circles, lines, arcs, SVG paths, text, spectra and nested groups that turn and scale. Any number in it may be `live.level(...)` (the music, or the position in the track), `live.loop(...)` or `live.turn(...)`: the app moves it at its full frame rate. `drawing(w, h, "<svg elements>")` is for detailed art that stands still, or turns as a whole.
  - *Move:* `transition({ prop, duration, ease })` for changes between renders, `loop_anim`, `level`, `spin`, and `hover` / `active` for looks under the pointer. Never animate with `cx.timer` or by calling `cx.notify()` from `on_mouse_move`.
  - *Lists:* `virtual_list(count, itemHeight, render)` for more than about 100 rows; it renders only those near the screen. `await library({ of, query, sort, offset, limit })` reads the whole library a page at a time: fetch the pages the rows in view need, keep a few, then `cx.notify()`.
  - *Read little:* a mod renders again only when a part of `"orbis"` that its last render read has changed. Read `playback()` only where the time is shown, and prefer `live.level({ source: "position", ... })` for a progress bar.
  - *Pointer:* `on_drag` follows the pointer from the press until it is let go, wherever it goes, with `localX` / `width` for sliders and `dx` / `dy` for knobs; `on_right_click`, `on_mouse_up`, `on_resize`, `tooltip(...)` and `block_pointer()` cover menus and panels.
- **A player of any shape:** put the case in the mod's folder and show it with `image("case.svg")`; place controls over it with `.position_absolute().left(x).top(y)`; draw anything else with `drawing(w, h, "<svg elements>")` (gradients, rotation, paths); let parts follow the music with `.level("h", { source: "band", band: 0, of: 8, from: 0, to: 40 })`; make the case draggable with `.window_drag()`. Give it a way out: a button for `theme.next` or `theme.back`, and one for `app.settings` (the page opens in a panel under the player). `theme.next`, `theme.back`, `window.close`, `window.minimize` and `app.add_folder` run only within a second of the user pressing a control, once per press. Animate with `level`, `loop_anim` and `spin`, not with fast timers.
- **Theme (`themes/<name>.json`):** Bundles `mode` (`"dark"|"light"|"adaptive"`), `takeover` (bool), `palette` (single or `{ light, dark }` 33-token map), `typography`, `chrome`, `layout` (slug or inline tree), and `mods` (`enable`, `disable`, `slot_overrides`, `config`).
- **Resolution rules:** `settings.mods` wins over `theme.mods`. `takeover: true` suppresses unrelated auto-docked `place` mods and fallback toasts. Core overlays (`Cmd+K`, etc.) remain above the tree, and `app.settings` opens in a native modal if the active layout omits `stage` and `settings`.

## Security, Capabilities (`mod.json`) & Mandatory Disclosure

- Mods run with a `32 MiB` heap cap and `16ms` synchronous `render()` interrupt budget.
- Privileged I/O must be declared in `mod.json` under `capabilities`:
  - `net`: domain allowlist for `fetch(url, opts)`
  - `fs`: `"app_home"` | `"read_only"` | `"read_write"` for `readTextFile`/`writeTextFile`
  - `exec`: binary allowlist for `exec(bin, args, opts)`
- **Mandatory disclosure rule ("What it touches"):** Whenever an AI agent installs, creates, or updates a mod requesting any `net`, `fs`, or `exec` capability, it MUST present a clear **"What it touches"** summary listing the exact domains, filesystem scope, and binaries before or upon installation.
- **Anti-escalation:** `settings.json`, `installed.json`, and other mods' source directories (`mods/<other>/`) are unconditionally write-protected from all mods. Any user-authored or modified mod requires explicit user approval recorded in `settings.json` (`capability_grants`, keyed by capability digest).

## Community Sharing & Install Flow

- **User prompt pattern:** `Read ~/.orbis/AGENTS.md, then add this mod: <github-url>`
- **GitHub discovery topics:** `orbis-mod`, `orbis-theme`
- **Repository layout:** `mods/<name>/` and/or `themes/<name>.json` + `layouts/<name>.json`, `RECIPE.md` (install notes & customization recipe), and `preview.png`.
- Use `theme.clone` / `layout.clone` / `mod.clone` to copy presets before editing, then validate with `orbis check`.

## CLI Workflow

- `orbis do <command> [json-args]` — Execute any catalog command against live `ui.sock` (or core fallback).
- `orbis check <path>` — Validate a mod directory, theme JSON, or layout JSON headlessly (`checking() === true`).
- `orbis status` — Show live theme, layout, mounted mods, `.error` files, and core status.
- `orbis commands` — Print all catalog commands and schemas.
- `orbis shot [file.png]` — Capture a screenshot of the live Orbis window.
- `orbis --skill` — Print this `AGENTS.md` manual.

## Keybindings (`keys.json`) & Escape Hatch

- **Scopes (narrowest wins):** `mod:<name>` > `theme:<name>` > `player` > `global`. Bindings accept `"cmd"` or `{ "command": "...", "args": {...} }`.
- **App shortcuts (`settings.json` → `shortcuts`):** `{ "<command id>": "<chord>" }` overrides a built-in shortcut (`""` unbinds it), e.g. `"playback.next": "alt-cmd-right"`, `"nav.home": "cmd-1"`. Ids: `nav.<page>`, `nav.playlist.1`–`9`, `playback.*`, `app.*`; edited live in Settings ▸ Shortcuts. Holding ⌘ shows the sidebar's shortcuts.
- **Un-rebindable escape hatches:** `cmd-shift-r` and `ctrl-alt-shift-escape` always run `app.reset`, setting broken personal layout/theme/keys aside (`*.reset-*`) and restoring `studio-reference`.
"#;
