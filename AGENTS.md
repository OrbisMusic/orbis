# Agent & Contributor Guide

Orbis Music is a local music player for macOS (Rust + GPUI), being upgraded in place to these rules. These rules are binding.

UI, UX and behaviour stay identical while the code changes: layout, visual and timing constants, i18n keys, `ElementId`s, keys, menus, sort orders, queue semantics and notifications do not change unless the owner decides otherwise. Existing tests are the oracle.

## Migration status

Wave 9 in progress: see `.github/conformance/oversize.txt`; crates without `[lints] workspace = true` are not yet conformant.

## Architecture

Target dependency graph. The 17 crates keep their `orbis-*` names; the binary `orbis` is built by `orbis-cli`.

```text
orbis-cli ──► orbis-ui ──► orbis-control ──► orbis-audio ──► orbis-audio-mac, orbis-decoder, orbis-dsp
    │             │              └────────► orbis-db, orbis-library, orbis-search, orbis-analysis
    │             ├──► orbis-deck, orbis-shell, orbis-remote, orbis-mcp, orbis-catalog
    └──► orbis-control
every crate ──► orbis-types
```

Today `orbis-ui` still depends directly on `orbis-audio`, `orbis-db`, `orbis-dsp`, `orbis-library` and `orbis-analysis`; these edges are being removed and no new ones may be added.

- `orbis-types` holds domain types, commands, events, queries and errors, with no I/O.
- Dependencies point one way. The UI stack is raw GPUI, vendored and patched at `vendor/gpui` (with `vendor/taffy`); only `orbis-ui` imports `gpui`.
- `orbis-ui` may depend only on `orbis-types`, `orbis-control`, `orbis-deck`, `orbis-shell`, `orbis-remote`, `orbis-mcp` and `orbis-catalog`; never on `orbis-audio`, `orbis-audio-mac`, `orbis-decoder`, `orbis-dsp`, `orbis-db`, `orbis-library`, `orbis-search` or `orbis-analysis`. Types the UI needs move into `orbis-types` or travel as core commands and events.

## Performance budgets

Mandatory, measured with a synthetic 1,000,000-track library on Apple Silicon, `dist` build. Work that misses one is not done.

- RAM: < 500 MB peak for the whole app, including artwork.
- CPU: < 50% of one core in every scenario (playing, scrolling, searching, scanning); idle < 1%.
- Smoothness: no frame over 8.3 ms; no audio underrun, even while scanning.
- Latency: visual feedback <= 100 ms; start to first frame <= 1.5 s; first rows on open, sort, filter or search p95 <= 100 ms; next track resolved <= 50 ms.
- No per-track structure for the whole library in RAM unless it is budgeted and justified; every cache is bounded.
- Background work throttles itself and runs at low QoS. Do not redraw when nothing changed, or the whole window when only the player bar did.

Design every data path for 1,000,000 tracks from the start:

- Library queries use an index and keyset pagination, never `OFFSET` over large results or a full scan; test the query plan and benchmark it at 1M.
- No work proportional to the library size on the UI thread, per frame or per user action; write in batches.
- In hot paths (audio, rendering, scrolling, scanning) avoid per-item allocations and clones; choose the data structure and algorithm deliberately and measure.

## Design

- DRY: each rule, type, query and constant has one home. Search for an existing one before writing.
- SOLID: one responsibility per module; depend on `orbis-types` types across crate boundaries; keep interfaces small.
- Add a trait or layer only when there are two implementations or a test needs the seam. The simplest design that meets the budgets wins.

## Threads

- The UI never waits on the core or the disk, and never calls SQLite or CoreAudio. It sends commands, receives events and requests pages of data asynchronously.
- Only `orbis-db` opens SQLite for writing; the writer actor in `orbis-db` is the single writer.
- No allocation, lock or I/O in the audio callback.
- The bit-perfect path never modifies samples.

## Code

- `unsafe` only in modules that call Apple or OS APIs, opened with `#![allow(unsafe_code)]`, with a `SAFETY` comment on every block.
- `unwrap` and `expect` only in tests (`#[allow(clippy::unwrap_used)]` on the test module). Never silence lints broadly; a pedantic exception goes in the crate that needs it, with the reason.
- Libraries return typed errors (`thiserror`, `pub enum Error` in `src/error.rs`); `orbis-ui` and `orbis-cli` are the app layer and use `anyhow::Result`. Surface errors the user needs to the UI as notifications.
- Format with the root `rustfmt.toml`. Files are at most 250 lines after `cargo fmt`. Files listed in `.github/conformance/oversize.txt` are exempt until split; the `conformance` test in `orbis-cli` fails when an unlisted file exceeds 250 lines or a listed one no longer does, so the list only shrinks.
- `ElementId`s are stable and keyed by domain IDs (e.g. `("note-row", uid)`), never by vector index.
- Ported code brings its tests; split long files while porting and leave out-of-scope code behind.

## Verification

All four must pass in CI before every merge (`cargo-deny` is required):

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny --all-features --config .github/deny.toml check
```

Local agents run only fmt and tests (owner rule).

Tests that touch audio hardware or need a real window are `#[ignore]`.
