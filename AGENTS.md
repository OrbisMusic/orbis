# Agent & Contributor Guide

Orbis Music is a local music player for macOS (Rust + GPUI). These rules are binding.

UI, UX and behaviour stay identical while the code changes: layout, visual and timing constants, i18n keys, `ElementId`s, keys, menus, sort orders, queue semantics and notifications do not change unless the owner decides otherwise. Existing tests are the oracle.

## Architecture

Dependency graph across the 17 workspace crates (the binary `orbis` is built by `orbis-cli`). All crates inherit `[lints] workspace = true`.

```text
orbis-cli ──► orbis-ui ──► orbis-control ──► orbis-audio ──► orbis-audio-mac, orbis-decoder, orbis-dsp
    │             │              ├────────► orbis-db, orbis-library, orbis-search, orbis-analysis, orbis-deck
    │             │              └────────► orbis-types
    │             ├──► orbis-shell ──► orbis-control, orbis-deck
    │             ├──► orbis-remote ──► orbis-control, orbis-db, orbis-types
    │             ├──► orbis-mcp ──► orbis-control, orbis-analysis, orbis-catalog, orbis-deck, orbis-types
    │             ├──► orbis-catalog ──► orbis-db, orbis-types
    │             └──► orbis-deck
    └──► orbis-control, orbis-db, orbis-mcp, orbis-remote, orbis-deck, orbis-shell
every crate except orbis-deck, orbis-decoder, orbis-shell ──► orbis-types (orbis-decoder ──► orbis-dsp ──► orbis-types)
```

- `orbis-types` holds domain types, commands, events, queries and errors, with no I/O.
- Dependencies point one way. The UI stack is raw GPUI, vendored and patched at `vendor/gpui` (with `vendor/taffy`); only `orbis-ui` imports `gpui`.
- `orbis-ui` depends only on `orbis-types`, `orbis-control`, `orbis-deck`, `orbis-shell`, `orbis-remote`, `orbis-mcp` and `orbis-catalog`; never on `orbis-audio`, `orbis-audio-mac`, `orbis-decoder`, `orbis-dsp`, `orbis-db`, `orbis-library`, `orbis-search` or `orbis-analysis` (enforced by `crates/orbis-ui/tests/ui_dependencies_test.rs`, which also bars reaching them through `orbis-control` paths; test fixtures may use `orbis-db` as a dev-dependency). Catalog reads and local work (spectrograms, local lyrics, live radio output) go through `QueryHandle`, launch reads through `orbis_control::LocalCatalog`.
- Neither `OrbisCore` nor `OrbisApp` holds the library in RAM (`core_struct_has_no_library_vec` in `orbis-control`, `no_whole_library_structures` in `orbis-ui`). Pages read bounded keyset pages (`LibraryPages` / `PageSource` / `TrackCache`).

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

- The UI never waits on the core or the disk (`CoreHandle::post`, `OrbisApp::store_write`, `QueryHandle`; guarded by `crates/orbis-ui/tests/no_blocking_core_calls.rs`), and never calls SQLite or CoreAudio directly.
- Only `orbis-db` opens SQLite for writing; `OrbisDb` (`orbis-db-writer` thread) is the single writer actor, while `start_readers` runs read-only connections behind `QueryHandle`.
- QuickJS mod VMs run on the dedicated `orbis-shell` thread (`ShellThread`) with per-VM (`32 MiB` heap, `16 ms` render, `250 ms` close) and global (`8` VMs, `128 MiB` heap, `25%` CPU) budgets.
- Folder scanning (`orbis-scan`) and missing-file reconciliation (`orbis-reconcile`) run on background threads at utility QoS, paced to `SCAN_CPU_SHARE` (`25%` of one core).
- No allocation, lock or I/O in the audio callback.
- The bit-perfect path never modifies samples.

## Code

- `unsafe` only in modules that call Apple or OS APIs, opened with `#![allow(unsafe_code)]`, with a `SAFETY` comment on every block.
- `unwrap` and `expect` only in tests (`#[allow(clippy::unwrap_used)]` on the test module). Never silence lints broadly; a pedantic exception goes in the crate that needs it, with the reason.
- Libraries return typed errors (`thiserror`, `pub enum Error` in `src/error.rs`); `orbis-ui` and `orbis-cli` are the app layer and use `anyhow::Result`. Surface errors the user needs to the UI as notifications (including mid-track read errors via `CoreEvent::ReadFailed`).
- Format with the root `rustfmt.toml` (`edition = "2024"`, `max_width = 160`, `use_small_heuristics = "Max"`).
- Ratchets in `crates/orbis-cli/tests/conformance.rs` enforce that `MAX_RAW_APP_NOTIFY` only shrinks, and ban `window.refresh()` in `orbis-ui`.
- `ElementId`s are stable and keyed by domain IDs (e.g. `("note-row", uid)`), never by vector index.
- Ported code brings its tests; split long files while porting and leave out-of-scope code behind.

## Verification

All four run on every release tag (`.github/workflows/release.yml`), and a release is published only when they pass (see `justfile` recipes `just lint`, `just test`, `just deny`). No workflow runs them on a push or pull request:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny --all-features --config .github/deny.toml check
```

Local agents run only fmt and tests (owner rule).

Tests that touch audio hardware or need a real window are `#[ignore]`.
