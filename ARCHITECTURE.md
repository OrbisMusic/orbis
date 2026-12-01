# Orbis Music Architecture

Orbis is a Cargo workspace of focused crates. The desktop app is pure Rust on [GPUI](https://gpui.rs/) (Metal), with no WebView. Audio, DSP, library and protocol crates know nothing about the UI and can be reused on their own.

## Workspace

```text
crates/
├── orbis-types/       Domain IDs, Fidelity Ledger, DoP/f64 typestates, Deck & RPC schemas
├── orbis-decoder/     AudioToolbox + Symphonia + native DSF/DFF + CUE track slicer
├── orbis-dsp/         f64 PEQ, partitioned vDSP convolution, HeadSpace crossfeed, resampler, dither
├── orbis-audio/       Engine, ring buffer, crossfade, AU plugin rack
├── orbis-audio-mac/   CoreAudio HAL: hog mode, integer streams, rate lock, drain barrier, IOKit
├── orbis-analysis/    QoS background worker: waveform, EBU R128, Orbit Radio vectors
├── orbis-library/     FSEvents + DiskArbitration watcher, vImage artwork, tags, local lyrics
├── orbis-db/          rusqlite single-writer actor, outbox, classical graph, Facet Lens
├── orbis-search/      tantivy typo-tolerant multi-entity index
├── orbis-catalog/     Open-licensed online catalog search, preview cache, downloader
├── orbis-control/     OrbisCore bus, /slash parser, gear profiles, Unix socket
├── orbis-deck/        Chameleon UI engine: layouts, themes, shaders, mods
├── orbis-shell/       Sandboxed QuickJS runtime and capability enforcer for mods
├── orbis-remote/      Bonjour, QR/PIN pairing, WebSocket, touch PWA, Mac-to-Mac remote
├── orbis-mcp/         rmcp MCP server, Keychain BYOK, local Ollama/MLX agent
├── orbis-ui/          GPUI views, Deck host, Cmd+K, karaoke, voice push-to-talk
└── orbis-cli/         The `orbis` binary: app, daemon, ctl, mcp, --connect
```

## Dependency rules

The binding crate dependency graph, thread rules, performance budgets and code rules live in [AGENTS.md](AGENTS.md).

## Subsystems

### Bit-perfect output (`orbis-audio-mac`)
- CoreAudio hog mode, integer stream negotiation and nominal sample-rate locking, with a per-DAC PLL `resync_delay_ms` so rate changes do not click.
- The **Fidelity Ledger** reports every stage the signal passes through: `BitPerfect`, `StudioDsp64`, `SystemResampled` or `LossyDecoded`, plus live compute headroom.
- DSD over PCM (DoP v1.1) is opt-in per DAC and hardware-interlocked.

### 64-bit DSP (`orbis-dsp`)
- ITU-R BS.1770-4 / EBU R128 loudness normalization, preamp headroom and clip telemetry.
- Polyphase sinc resampling, cascaded biquad parametric EQ with 10 ms zipper-free slewing and AutoEQ/OPRA headphone profiles.
- Uniform partitioned FFT true-stereo convolution for room IRs.
- **HeadSpace** binaural crossfeed: Woodworth ITD, Brown-Duda head shadow, room reflections, per-band LR4 trims.
- TPDF dither at 16/20/24-bit with psychoacoustic noise shaping.

### Library and search (`orbis-db`, `orbis-search`, `orbis-library`)
- Classical model: works, movements, performances, credits (conductor, soloist, mastering, producer) and labels.
- Album edition clustering across CD, Hi-Res and DSD pressings.
- Single-writer SQLite with an outbox that feeds a disposable tantivy index, so a crash never leaves search out of sync for long.
- **Facet Lens** histograms over format, rate, BPM, key and more.

### Analysis (`orbis-analysis`)
- Background worker at a low QoS class: 256-band waveforms, LUFS / true peak / LRA, and log-mel vectors that power **Orbit Radio** similarity.

### Decks and mods (`orbis-deck`, `orbis-shell`)
- Layouts, themes, fonts and Metal VU/spectrum shaders swap at runtime.
- Mods run in a sandboxed QuickJS runtime and render into native GPUI elements, with a capability model, a clean `exec` environment, no access to credentials or dotfiles, private network blocked and a per-mod CPU budget.

### Remote control (`orbis-remote`)
- Bonjour discovery, QR / 6-digit PIN pairing, a touch web remote for iPhone and iPad, and a native Mac-to-Mac remote (`orbis --connect`).

### Automation and AI (`orbis-control`, `orbis-mcp`)
- A `0600` Unix socket and `orbis ctl --json` for Shortcuts, Raycast and scripts. Replies are `{"status": …, "data": …}`.
- An MCP server (`orbis mcp`) with live `resources/updated` push.
- Cmd+K assistant with on-device voice push-to-talk; bring your own key (stored in Keychain) or run a local model through Ollama/MLX.

## Standards

- **Loudness and DSD:** ITU-R BS.1770-4, EBU Tech 3341 (R128), DoP Open Specification v1.1.
- **DSP:** RBJ Audio-EQ-Cookbook biquads, overlap-save partitioned FFT convolution (Accelerate vDSP), Woodworth ITD + Brown-Duda head shadow, TPDF dither with Wannamaker F-weighted noise shaping.
- **Platform and protocols:** CoreAudio, AudioToolbox, vImage, GPUI, rquickjs, tantivy, mDNS (RFC 6762), Model Context Protocol.
