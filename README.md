# Orbis Music

**Native GPU-Accelerated, Reference-Grade Audiophile, Chameleon-UI & AI-First Music Ecosystem — Engineered for macOS First.**

Orbis Music unites transparent audiophile signal engineering (auditable **Fidelity Ledger**, **64-bit Parametric Matrix DSP** with hardware-safe **DoP v1.1 Interlock**, **Classical Works & Credits Graph**, **Edition Clustering**, **Facet Lens Histograms**, and **Orbit Radio**) with a **100% Native Rust + [GPUI](https://gpui.rs/) Metal (120Hz ProMotion)** runtime, hot-swappable **Chameleon `Orbis Decks`**, **Multi-Device Remote Control**, and first-class **Model Context Protocol (MCP)** AI orchestration.

Zero WebView in the desktop client, zero managed GC pause, `< 60ms` cold boot, and `~35 MB` idle RAM.

---

## Install

Apple Silicon Mac, via [Homebrew](https://brew.sh):

```sh
brew update
brew tap vunamhung/tap
brew trust vunamhung/tap
brew install --cask orbis-music
```

Later versions arrive through the in-app updater.

## Core Pillars

1. **Auditable Fidelity Ledger & Bit-Perfect Mac HAL (`orbis-audio-mac`):**
   - Listener-synchronized CoreAudio **Hog Mode**, **Integer Stream Negotiation**, and **Nominal Sample Rate Locking** with per-DAC PLL `resync_delay_ms` — zero sample-rate transition clicks.
   - Stage-by-stage **Fidelity Ledger** (`BitPerfect` / `StudioDsp64` / `SystemResampled` / `LossyDecoded`) reporting live compute headroom (`e.g. 72.4x`), hardware-interlocked DoP v1.1, and macOS IOKit/DiskArbitration hooks.
2. **64-Bit (`f64`) Parametric Matrix DSP (`orbis-dsp`):**
   - ITU-R BS.1770-4 / EBU R128 Normalization, Preamp Headroom & Clip Telemetry, Mastering-grade Polyphase Sinc Resampling (~140 dB stopband, ratio-scaled anti-alias), Cascaded Biquad Parametric EQ (`10ms` zipper-free slewing + AutoEQ/OPRA profiles), Uniform Partitioned FFT True-Stereo Convolution, **HeadSpace** spherical-head binaural crossfeed (Woodworth ITD, Brown-Duda head shadow, room reflections, per-band LR4 trims), and **Pro Dither** (16/20/24-bit TPDF with psychoacoustic noise shaping).
3. **Rich Musical Graph, Edition Clustering & `Facet Lens` (`orbis-db` + `orbis-search`):**
   - Models Classical `Works` & `Movements`, `Performances`, `Credits` (Conductor, Soloist, Mastering, Producer), `Labels`, `Favorite / Hidden` states, and automatic **Album Edition Clustering** across CD, Hi-Res, and DSD pressings.
   - Single-writer `rusqlite` (`64MB` `mmap`) + `SeaQuery` `< 5ms` **Facet Lens** histograms paired via a crash-proof outbox with an ephemeral **`tantivy`** fuzzy search index.
4. **QoS-Throttled Acoustic Intelligence (`orbis-analysis`):**
   - Extracts 256-band waveforms, EBU R128 LUFS / True Peak / LRA, and 64-D Log-Mel `[Mean + StdDev]` vectors powering `< 0.5ms` `vDSP` **Orbit Radio**.
5. **120Hz GPUI Metal Shell & Chameleon `Orbis Decks` (`orbis-ui` + `orbis-deck`):**
   - Complete runtime UI morphing without WebViews: hot-swap **Declarative Split/Dock Layouts**, **Semantic Themes & Custom Fonts**, **Metal 120fps VU/Spectrum Shaders**, and **Sandboxed QuickJS (`rquickjs`) Widgets** materialized directly into native GPUI elements (Studio Reference, Analog VU Rack, Minimal Bar, Retro Rack — or live AI-generated Decks).
6. **Zero-Config Multi-Device Remote Control (`orbis-remote`):**
   - Control a headless Hi-Fi Mac mini from the sofa or over Tailscale/VPN: **Bonjour/mDNS auto-discovery**, **QR / 6-Digit PIN pairing**, an embedded **iPhone/iPad Touch Web Remote (PWA)** with 60fps WebSocket metering, and **Mac-to-Mac Native GPUI Remote Mode** (`orbis --connect`).
7. **AI-Native, Voice & macOS Automation (`orbis-control` + `orbis-mcp`):**
   - `0600` Unix socket (`orbis.sock`), `orbis ctl --json` (**Apple Shortcuts** & **Raycast**), official **`rmcp` MCP Server** (`orbis mcp` with live `resources/updated` push, Gear Prompts, and `generate_ui_deck`), plus **3-Tier `Cmd+K` Assistant + On-Device Voice PTT**.

---

## Workspace Crates

```text
orbis-music/
└── crates/
    ├── orbis-types/       # Domain IDs, FidelityLedger, DoP/f64 typestates, Deck & RPC schemas
    ├── orbis-db/          # rusqlite (64MB mmap), Single-Writer Actor, outbox, SeaQuery Facet Lens
    ├── orbis-search/      # Ephemeral-writer `tantivy` typo-tolerant multi-entity search index
    ├── orbis-decoder/     # macOS AudioToolbox + Symphonia + native DSF/DFF + CUE track slicer
    ├── orbis-dsp/         # 64-bit f64 slewed PEQ, Partitioned vDSP Convolution, HeadSpace, Pro Dither
    ├── orbis-audio-mac/   # CoreAudio Exclusive/Integer HAL, Drain Barrier + Resync Delay, IOKit
    ├── orbis-analysis/    # QoS background worker: Waveform, EBU R128, vDSP Orbit Radio vectors
    ├── orbis-library/     # FSEvents + DiskArbitration watcher, vImage thumbnails, lofty tags
    ├── orbis-control/     # OrbisCore bus (async-channel), /slash parser, Gear Profiles, UDS
    ├── orbis-deck/        # Chameleon UI engine: JSON Layouts, Themes, Shaders & QuickJS->GPUI
    ├── orbis-remote/      # Bonjour mDNS, QR/PIN Auth, 60fps WebSocket & Touch PWA / Mac Remote
    ├── orbis-mcp/         # Official `rmcp` MCP Server + Keychain BYOK / Local Ollama/MLX Agent
    ├── orbis-ui/          # GPUI 120Hz Metal views, Deck host, Facet Lens, Cmd+K & Voice PTT
    └── orbis-cli/         # Unified binary: `orbis`, `orbis --connect`, `orbis daemon/ctl/mcp`
```

---

## Standards & Open Foundations

- **Loudness & DSD:** ITU-R BS.1770-4 / EBU Tech 3341 (`R128`) & DSD over PCM (`DoP`) Open Specification v1.1
- **DSP Mathematics:** RBJ Audio-EQ-Cookbook (`f64` Biquads), Overlap-Save Partitioned FFT Convolution (`Accelerate vDSP`), spherical-head HeadSpace crossfeed (Woodworth ITD + Brown-Duda head shadow), and `TPDF` dither with Wannamaker F-weighted noise shaping
- **Platform, UI & Protocols:** Apple `CoreAudio` / `AudioToolbox` / `vImage`, `GPUI` (Apache-2.0), `rquickjs` (MIT), `Tantivy` (MIT), `mDNS`/RFC 6762, and `MCP`

## License

Orbis Music uses a **split licensing model** (following the Zed / GPUI ecosystem convention):

| Scope | Crates | License |
| :--- | :--- | :--- |
| **Desktop Application** | `orbis-ui`, `orbis-cli` | **[GPL-3.0-only](LICENSE-GPL)** |
| **Core Engine, DSP, Decks SDK & Protocols** | `orbis-types`, `orbis-dsp`, `orbis-decoder`, `orbis-audio-mac`, `orbis-audio`, `orbis-db`, `orbis-search`, `orbis-library`, `orbis-analysis`, `orbis-deck`, `orbis-control`, `orbis-remote`, `orbis-mcp` | **[Apache-2.0](LICENSE-APACHE)** |

- **Why split?** The foundational audiophile DSP, CoreAudio HAL, Chameleon `Orbis Decks` SDK, Remote protocol, and MCP crates are permissively licensed under **Apache-2.0** so plugins, Decks, and Rust ecosystem libraries can build freely. The flagship desktop application (`orbis-ui`, `orbis-cli`) is licensed under **GPL-3.0-only** to keep derivatives and redistributions open.
- Each crate declares its SPDX license identifier in its own `Cargo.toml`. See [LICENSE-GPL](LICENSE-GPL), [LICENSE-APACHE](LICENSE-APACHE), and [NOTICE](NOTICE) for full terms.
