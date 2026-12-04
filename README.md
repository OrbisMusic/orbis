<div align="center">

<img src=".github/assets/icon.svg" width="112" alt="Orbis Music icon">

# Orbis Music

**A bit-perfect music player for macOS, written natively in Rust.**<br>
No Electron, no WebView: Metal-rendered UI, 64-bit DSP, and a library that understands classical music.

[![Release](https://flat.badgen.net/github/tag/OrbisMusic/orbis?label=release&color=7c5ce6)](https://github.com/OrbisMusic/orbis/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/OrbisMusic/orbis/total?style=flat-square&color=555555)](https://github.com/OrbisMusic/orbis/releases)
[![Build](https://github.com/OrbisMusic/orbis/actions/workflows/release.yml/badge.svg)](https://github.com/OrbisMusic/orbis/actions/workflows/release.yml)
[![macOS 11+](https://img.shields.io/badge/macOS-11%2B%20%C2%B7%20Apple%20Silicon-black?style=flat-square&logo=apple)](#install)
[![VirusTotal](https://img.shields.io/badge/VirusTotal-every%20release%20scanned-555555?style=flat-square)](https://github.com/OrbisMusic/orbis/releases/latest)
[![Minisign](https://img.shields.io/badge/minisign-every%20release%20signed-555555?style=flat-square)](#install)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue?style=flat-square)](#license)

[![Install via Homebrew](https://img.shields.io/badge/INSTALL%20VIA%20HOMEBREW-7c5ce6?style=for-the-badge&logo=homebrew&logoColor=white)](#install)
[![Download for macOS](https://img.shields.io/badge/DOWNLOAD%20FOR%20MACOS-18181b?style=for-the-badge&logo=apple&logoColor=white)](https://github.com/OrbisMusic/orbis/releases/latest)

[**Install**](#install) · [Features](#features) · [Build from source](#build-from-source) · [Architecture](ARCHITECTURE.md) · [Changelog](CHANGELOG.md)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/dark-home.webp">
  <img src=".github/assets/light-home.webp" alt="Orbis Music home screen" width="900">
</picture>

</div>

## Why Orbis

- **You can see that it's bit-perfect.** The Fidelity Ledger shows every stage your audio passes through, so you know when it's bit-perfect and when it isn't.
- **Native and light.** Pure Rust on [GPUI](https://gpui.rs/), drawn with Metal at up to 120 Hz. Nothing runs in a browser engine.
- **It understands your library.** Classical works, movements and credits; CD, Hi-Res and DSD editions of the same album grouped together; filtering by format, sample rate, BPM, key and dynamic range.
- **Yours to reshape.** Swap layouts, themes and shaders at runtime, or write sandboxed mods.
- **Scriptable.** A CLI, a local socket, and an MCP server let Shortcuts, Raycast or an AI agent drive the player.

## Install

On an Apple Silicon Mac, install with [Homebrew](https://brew.sh):

```sh
brew tap OrbisMusic/tap
brew trust OrbisMusic/tap
brew install --cask orbis-music
```

Updates after that come through the in-app updater, which only accepts releases signed for that exact version.

**Requirements:** macOS 11 Big Sur or later, Apple Silicon.

## Features

### Sound
- **Bit-perfect output:** hog mode, integer streams, and automatic sample-rate switching per track without clicks.
- **DSD:** native DSF/DFF playback, with DoP v1.1 turned on per DAC only after you confirm it.
- **64-bit DSP:** parametric EQ with AutoEQ headphone profiles, room-correction convolution, **HeadSpace** binaural crossfeed, EBU R128 loudness normalization, a high-quality resampler, and noise-shaped dither.
- **Audio Unit plugins:** host your own AU effects in the chain.
- **Formats:** FLAC, ALAC, WAV, AIFF, CAF, MP3, AAC/HE-AAC, Ogg Vorbis, DSF, DFF and CUE sheets.

### Library
- **Classical music done properly:** works, movements, performers, conductors and labels; recordings of the same work grouped and sorted.
- **Editions:** CD, Hi-Res and DSD pressings of one album grouped as one.
- **Facet Lens:** filter instantly by format, sample rate, year, BPM, key, dynamic range, credits and tags.
- **Fast, typo-tolerant search** across tracks, albums, artists and works.
- **Orbit Radio:** endless radio built from how your tracks actually sound, analysed on your Mac.
- **Lyrics and karaoke:** synced lyrics from local `.lrc` files or [LRCLIB](https://lrclib.net), highlighted word by word.

<table>
  <tr>
    <td width="50%"><img src=".github/assets/dark-karaoke.webp" alt="Karaoke lyrics, highlighted word by word"></td>
    <td width="50%"><img src=".github/assets/light-home.webp" alt="Light appearance"></td>
  </tr>
  <tr>
    <td align="center"><sub>Karaoke: lyrics highlighted word by word</sub></td>
    <td align="center"><sub>Light and dark appearance</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src=".github/assets/vi-dark.webp" alt="Orbis Music in Vietnamese"></td>
    <td width="50%"><img src=".github/assets/ja-dark.webp" alt="Orbis Music in Japanese"></td>
  </tr>
  <tr>
    <td align="center"><sub>Tiếng Việt</sub></td>
    <td align="center"><sub>日本語</sub></td>
  </tr>
</table>

### Interface
- **Light and dark** appearance, one click in the title bar.
- **English, Tiếng Việt and 日本語**, switched live without restarting.
- **Decks:** swap the whole layout, theme, fonts and Metal VU/spectrum meters at runtime, from Studio Reference to Classic Amp.
- **Mods:** write widgets in JavaScript that run in a sandbox and render as native UI.
- **Cmd+K** command palette with voice push-to-talk.

### Remote and automation
- **Remote control:** pair an iPhone or iPad by QR code or PIN for a touch remote, or control a headless Mac mini from another Mac with `orbis --connect`.
- **CLI:** `orbis ctl --json` for Apple Shortcuts, Raycast and scripts.
- **MCP server:** `orbis mcp` lets AI agents search, queue and control playback. Use your own API key or a local model.

## Build from source

Orbis needs a recent stable Rust toolchain (edition 2024) and Xcode command line tools.

```sh
git clone https://github.com/OrbisMusic/orbis.git
cd orbis
just run        # build, dev-sign and launch a debug build
just check      # type-check all workspace crates and targets
just test       # run the workspace tests
just lint       # check rustfmt.toml formatting and clippy -D warnings
just deny       # check licenses and advisories with cargo-deny
just mac        # build a release Orbis Music.app
just dist       # build the smallest CI distribution binary
just --list     # list every recipe (profile, release, fmt, doc, sign, clean, ...)
```

Read [ARCHITECTURE.md](ARCHITECTURE.md) to see how the crates fit together.

## How Orbis is built

Orbis is developed by one maintainer working with AI coding agents (Claude). Most commits are co-authored by an agent, and the `Co-Authored-By` trailers in the history say which.

The architecture and checks that hold that work to a standard are in the repository:

- [AGENTS.md](AGENTS.md) holds the binding rules: the 17-crate dependency graph (with `orbis-ui` decoupled from audio/DB/library crates), single-writer SQLite (`OrbisDb`) with keyset-paged `Listing`s (`PageSource` / `TrackCache`), on-demand utility-QoS scanning, targeted rendering (`Dirty` regions, cached leaf views, `RenderCounters`), the dedicated `orbis-shell` QuickJS mod thread with per-VM and global budgets, and 1,000,000-track performance budgets (`< 500 MB` peak RAM, `< 50%` of one core, `<= 8.3 ms` frame time).
- CI runs `cargo fmt` (configured by [rustfmt.toml](rustfmt.toml)), `cargo clippy -D warnings`, the workspace tests (including the conformance ratchets in `crates/orbis-cli/tests/conformance.rs` and `.github/conformance/oversize.txt`), and `cargo deny` on every push and pull request; a release is tagged only after they pass.
- The workspace has more than 800 tests, and the audio, DSP and library crates do not depend on the UI, so they are tested without a window.
- The Fidelity Ledger reports what the audio path did for each track, so you can check a bit-perfect claim on your own DAC.

If the app does something this README says it does not, or the other way round, please [open an issue](https://github.com/OrbisMusic/orbis/issues/new/choose).

## Contributing

Bug reports and pull requests are welcome. For a larger change, open an issue first so we can agree on the approach. Please run `just test` before sending a pull request. Security problems go through [SECURITY.md](.github/SECURITY.md), not a public issue.

## License

Copyright (C) 2026 Vu Nam Hung and contributors.

[GPL-3.0-only](LICENSE). Sample themes, layouts, and mods under [`defaults/`](defaults) are [MIT](defaults/LICENSE-MIT). Names and logos are covered by [TRADEMARKS.md](.github/TRADEMARKS.md), not by the license; see [NOTICE](NOTICE) for vendored third-party components.
