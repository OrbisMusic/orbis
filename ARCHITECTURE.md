# Orbis Music Architecture

Orbis is a Cargo workspace of 17 focused crates. The desktop app is pure Rust on vendored [GPUI](https://gpui.rs/) (`vendor/gpui`, Metal), with no WebView. Audio, DSP, library and protocol crates know nothing about the UI and can be reused on their own.

## Workspace & Crate Graph

```text
crates/
├── orbis-types/       Domain IDs, Fidelity Ledger, DoP/f64 typestates, QueryHandle, Listing, StoreWrite, Deck & RPC schemas
├── orbis-decoder/     AudioToolbox + Symphonia + native DSF/DFF + CUE slicer + mid-stream read_error tracking
├── orbis-dsp/         f64 PEQ, partitioned vDSP convolution, HeadSpace crossfeed, resampler, dither
├── orbis-audio/       Engine, ring buffer, crossfade, AU plugin rack, read-failure telemetry
├── orbis-audio-mac/   CoreAudio HAL: UID-keyed targets, hog mode, integer streams, rate lock, drain barrier, IOKit
├── orbis-analysis/    Utility-QoS worker: waveform, EBU R128, Orbit Radio log-mel vectors
├── orbis-library/     FSEvents + DiskArbitration watcher, vImage artwork, tags, local lyrics
├── orbis-db/          OrbisDb single-writer actor, read-only readers (QueryHandle), keyset Listing, scanner, reconcile
├── orbis-search/      tantivy typo-tolerant multi-entity index fed from the SQLite outbox
├── orbis-catalog/     Open-licensed online catalog search, preview cache, downloader
├── orbis-control/     OrbisCore bus, CoreHandle, background scan/reconcile jobs, UID device profiles, /slash parser, UDS
├── orbis-deck/        Chameleon UI engine: layouts, themes, shaders, mod manifests
├── orbis-shell/       Dedicated ShellThread hosting sandboxed QuickJS VMs with per-VM and global budgets
├── orbis-remote/      Bonjour, QR/PIN pairing, WebSocket, touch PWA, Mac-to-Mac remote
├── orbis-mcp/         rmcp MCP server, Keychain BYOK, local Ollama/MLX agent
├── orbis-ui/          GPUI views, targeted RegionViews, LibraryPages (PageSource/TrackCache), Cmd+K, karaoke, voice PTT
└── orbis-cli/         The `orbis` binary: app, daemon, ctl, mcp, --connect, workspace conformance ratchet
```

Real `[dependencies]` across the workspace (every crate inherits `[lints] workspace = true`):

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

`orbis-ui` has no Cargo dependency on `orbis-audio`, `orbis-audio-mac`, `orbis-decoder`, `orbis-dsp`, `orbis-db`, `orbis-library`, `orbis-search` or `orbis-analysis` (enforced by `crates/orbis-ui/tests/ui_dependencies_test.rs`). The binding rules, thread boundaries and 1M-track performance budgets live in [AGENTS.md](AGENTS.md).

## Subsystems

### Bit-perfect output (`orbis-audio-mac`, `orbis-audio`, `orbis-decoder`)
- CoreAudio hog mode, integer stream negotiation and nominal sample-rate locking, with a per-DAC PLL `resync_delay_ms` so rate changes do not click. Output targets, saved profiles and DoP v1.1 consent are keyed by CoreAudio device UID (`AudioTargetInfo.uid`, `dop_device_uids.txt`), and `prepare_device_switch` caps unfamiliar devices at 50% in `VolumeMode::Dsp64Bit` before switching.
- The **Fidelity Ledger** reports every stage the signal passes through: `BitPerfect`, `StudioDsp64`, `SystemResampled` or `LossyDecoded`, plus live compute headroom.
- Decoders record the first non-EOF I/O failure (`AudioSource::take_read_error`), which worker telemetry surfaces once via `CoreEvent::ReadFailed` as a localized UI notice.

### 64-bit DSP (`orbis-dsp`)
- ITU-R BS.1770-4 / EBU R128 loudness normalization, preamp headroom and clip telemetry.
- Polyphase sinc resampling, cascaded biquad parametric EQ with 10 ms zipper-free slewing and AutoEQ/OPRA headphone profiles.
- Uniform partitioned FFT true-stereo convolution for room IRs.
- **HeadSpace** binaural crossfeed: Woodworth ITD, Brown-Duda head shadow, room reflections, per-band LR4 trims.
- TPDF dither at 16/20/24-bit with psychoacoustic noise shaping.

### Single-writer SQLite, keyset listings & bounded caches (`orbis-db`, `orbis-search`, `orbis-ui`)
- **Single writer actor (`OrbisDb`):** `orbis-db-writer` owns the sole read-write SQLite connection (`WRITER_PRAGMAS`: WAL, `cache_size = -16000`, `journal_size_limit = 64 MiB`, no mmap), executing `WriteOp`s (including chunked `QueueSave` steps and `StoreWrite` callbacks) and incrementing an atomic catalog `generation` on catalog-visible writes.
- **Reader pool (`QueryHandle`):** `orbis_db::start_readers` runs read-only `OrbisStore` threads at user-initiated QoS (`READER_PRAGMAS`: `cache_size = -8000`, no mmap). Reader 0 serves listing requests (`Open`, `TrackPage`, `GroupPage`, `WorkPage`, `SlotPage`) via an LRU of `4` open `Listings` and keyset `Anchors` (`PAGE_ROWS = 256`, `ANCHOR_PAGES = 64` index-only scans, never `OFFSET`), rejecting stale `ListingId`s after a `generation` change; a side lane handles non-listing reads.
- **Bounded UI & core state:** Neither `OrbisCore` (bounded `TRACK_CACHE = 64`) nor `OrbisApp` holds the library in RAM. The UI reads asynchronously through `LibraryPages`: lazy `PageSource<T>` (`PageCache` capped at `MAX_PAGES = 64` pages per listing), `TrackCache` (`MAX_TRACKS = 5_000`), and per-window cover `Thumbs` (`THUMB_TEXTURES = 160`, `64 MiB`).
- **Search & graph:** Classical model (works, movements, credits, album edition clustering), `Facet Lens` histograms, and an ephemeral `tantivy` index synced via the `search_outbox` table.

### On-demand scanner & reconciliation (`orbis-db`, `orbis-control`)
- `scan_music_folder` streams files on the `orbis-scan` thread (utility QoS) in batches of `SCAN_BATCH = 512` (up to `MAX_SCAN_FILES = 1_000_000`), sleeping `3x` busy time (`SCAN_CPU_SHARE = 0.25`) so scanning stays within 25% of one core.
- `reconcile_missing` (`orbis-reconcile`, utility QoS) walks `tracks` in 2,000-row batches without per-file startup stats: missing local files on online volumes are hidden (`missing = 1`, `visible = 0`) instead of deleted, offline `/Volumes/<name>` roots are left intact, and returning files flip back to `visible = 1` and emit `CoreEvent::LibraryUpdated`.

### Targeted rendering (`orbis-ui`, `vendor/gpui`)
- `RegionViews` hosts cached leaf `RegionView` entities keyed by `ViewKey` (`Root`, `Slot(NativeSlot)`, `PlayerMeta`, `PlayerTransport`, `PlayerClock`, `PlayerRight`, `Mod(SharedString)`, `Layer(LayerKind)`), with `FrameTick` driving inline root work.
- State changes call `OrbisApp::invalidate(Dirty)`, mapping through `dirty_regions` to a `u64` `Region` bitmask and `Region::with_mirrors()`, notifying only affected views; `vendor/gpui` patches restrict click, `.active()` and tooltip invalidations to the owner view. `RenderCounters` records per-`ViewKey` renders for headless tests.

### Decks, mod VM thread & budgets (`orbis-deck`, `orbis-shell`)
- Layouts, themes, fonts and Metal VU/spectrum shaders swap at runtime.
- `ShellThread` runs all QuickJS VMs on the dedicated `orbis-shell` thread (user-initiated QoS) with deadline-driven `recv_timeout` (0% CPU when idle; `ASYNC_POLL_INTERVAL = 33 ms` only while async calls are in flight).
- Enforced budgets: per-VM `32 MiB` heap (`SHELL_HEAP_LIMIT_BYTES`), `16 ms` synchronous render/event budget (`SHELL_RENDER_BUDGET_MS`), `250 ms` close budget (`SHELL_CLOSE_BUDGET_MS`), `250 ms` 50%-rate leaky bucket (`SHELL_CPU_BURST_MS`), `4_096` UI nodes; global `MAX_LIVE_VMS = 8`, `TOTAL_HEAP_LIMIT_BYTES = 128 MiB`, and `CPU_CAP = 250 ms` per `1 s` window (`25%` of one core).

### Remote control, automation & AI (`orbis-remote`, `orbis-control`, `orbis-mcp`)
- Bonjour discovery, QR / 6-digit PIN pairing, touch web PWA and Mac-to-Mac remote (`orbis --connect`).
- `0600` Unix socket (`orbis ctl --json`), `rmcp` MCP server (`orbis mcp`), and Cmd+K assistant with Keychain BYOK or Ollama/MLX plus on-device voice push-to-talk.

## Performance Budgets & Tooling

- **1M-track budgets (Apple Silicon `dist`):** `< 500 MB` peak RAM (including artwork), `< 50%` of one core (`< 1%` idle), `<= 8.3 ms` frame time, `<= 100 ms` p95 open/sort/filter/search latency, `<= 50 ms` next-track resolution.
- **Tooling:** `justfile` drives builds and checks (`just run`, `just check`, `just test`, `just lint`, `just fmt`, `just deny`, `just mac`, `just dist`); formatting uses `rustfmt.toml` (`edition = "2024"`, `max_width = 160`); `crates/orbis-cli/tests/conformance.rs` ratchets `.github/conformance/oversize.txt` (`<= 250` lines/file), `MAX_RAW_APP_NOTIFY` (`317`), and bans `window.refresh()` in `orbis-ui`.
