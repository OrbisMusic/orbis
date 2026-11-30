# Orbis codebase audit: status of the 20 ranked "unmet feature" opportunities

Scope: the 20 rows in "Hai mươi cơ hội "unmet feature" xếp hạng cho Orbis" of `reports/Nỗi đau của audiophile và Orbis.md`, checked against `crates/*` at HEAD `59aa06f` (branch `main`). The working tree was clean apart from this untracked `research_notes/` folder, so every piece of evidence below is in committed code. This is a code audit only: "Done" means engine and UI code paths exist; nothing was run or tested by hand. All paths are relative to `/Users/hungvn6.sc/github/mine/orbis-music/`.

## Q1. Done / Partial / Missing for each of the 20 opportunities

### Takeaway
The old report understated Orbis. Things it called "Cần làm mới" now exist: R128 scanning and normalization, the Versions lab with DR/LUFS/true peak, a phone remote, IR convolution, and a waveform seekbar. Counting conservatively: 3 Done, 15 Partial, 2 Missing (booklet PDF, fake hi-res/MD5 check). CUE sheet support was deliberately removed in 0.9.x, although README still advertises it.

### Cited Findings

Summary table (details follow):

| # | Opportunity | Verdict | Still missing (for Partial) |
|---|---|---|---|
| 1 | Bit-perfect "không cần nghĩ" + signal path | Partial (strong) | No auto-retry or reopen when `AudioDeviceStart`/init fails (Tahoe case); the ledger has no Bluetooth/AAC explanation stage |
| 2 | "Your tags are canon" contract | Partial | No per-field priority policy (file vs online), no undo after apply, no public read-only pledge; the app can write tags (user-confirmed) |
| 3 | Classical done right | Partial | Recordings per work are listed but cannot be sorted by conductor/year/duration; no box-set handling |
| 4 | Multi-value tags + combined filters | Partial | No BPM/Key filter in lens, no configurable artist/genre separators (only credit splitting) |
| 5 | EQ auto-switch per DAC/headphone | Done (core) | Keyed by device *name* (not UID); AutoEq is file import only (no in-app search); PEQ capped at 32 bands |
| 6 | Automatic headroom after DSP | Partial | Clip detection is sample-peak only; no true-peak/inter-sample detection or limiter during playback |
| 7 | One-time purchase, offline, no forced updates | Partial (non-code) | Updates are optional (toast), there is no rollback/keep-old-version, and the licensing model is not in code |
| 8 | Versions lab | Done (core) | No mastering-engineer column from credits; "prefer best DR" is manual (a preferred edition), not an automatic rule |
| 9 | Correct loudness (R128) | Done (core) | No "Auto" mode (album when in order, track when shuffled); existing ReplayGain tags are ignored (Orbis computes its own) |
| 10 | In-player ABX / blind A-B | Partial (weak) | Only sighted, position-synced A/B between editions; no blinding, level matching, randomization or p-value |
| 11 | Transparent upsampling/DSD | Partial | One fixed filter (no choice), no impulse or frequency plot, no CPU metric, no NOS/delta-sigma presets |
| 12 | Booklet PDF / liner notes | Missing | Nothing |
| 13 | Volume protection | Partial | No user-set per-device max volume, no ramp-up on device or rate change, no volume-jump warning |
| 14 | Collection rediscovery | Partial | No album shuffle, no cross-edition dedupe, no "forgotten shelf"/"album of the day", no listened/unlisted state, no personal notes |
| 15 | NAS / self-hosted sources | Partial (weak) | No SMB pre-buffer, no Subsonic/OpenSubsonic/Jellyfin/Plex client |
| 16 | File authenticity check (fake hi-res, MD5) | Missing | Nothing (no bandwidth/bit-depth analysis, spectrogram view or FLAC MD5 verify) |
| 17 | iPhone remote/companion | Partial | The PWA has transport, volume and gear presets but no library search or browse |
| 18 | Guided room/speaker correction | Partial | IR WAV load + speaker setup + EqualizerAPO-format import exist; no sweep or mic measurement, no auto PEQ generation |
| 19 | Moddable like foobar, native | Partial (strong) | No global (system-wide) hotkeys/media-key handling, no column browser, no folder tree |
| 20 | Synced lyrics, CUE, smart crossfade | Partial | CUE support was **removed**; the crossfade rule only skips same-album transitions (no live/classical rule) |

Per-item evidence:

1. **Bit-perfect + signal path: Partial (strong).**
   - `crates/orbis-audio-mac/src/hog_and_rate.rs`: RAII HogMode guard. The nominal-rate lock waits up to 1500 ms, then falls back to `SystemResampled`. Physical format switches to the highest-bit-depth non-mixable integer PCM.
   - `crates/orbis-audio/src/rate_plan.rs`: target hardware rate and gapless swap decisions. `crates/orbis-audio-mac/src/drain_barrier.rs`: sample-accurate drain barrier with a per-DAC `resync_delay_ms`, so the DAC PLL locks before track 2 starts.
   - `crates/orbis-types/src/signal.rs`: `FidelityLedger` and `bit_perfect_breaker()`, the first stage that alters bits. `crates/orbis-audio/src/ledger.rs` builds the stages (source, DSP, Pro Dither, digital volume, SRC, crossfade, SDM, device). The UI opens it through `ModalKind::FidelityLedger` / `ShowSignalPath` (`crates/orbis-ui/src/app_menus.rs:211`, `crates/orbis-ui/src/modals/system.rs`).
   - Device loss: `crates/orbis-control/src/device_profiles.rs::handle_audio_device_hotplug` falls back to the first live device, pauses safely and shows a toast. `follow_system_default_output` follows a Bluetooth/Sound-menu change.
   - Gap: `crates/orbis-audio-mac/src/hal_stream.rs:96` only returns `Err("AudioDeviceStart failed")` and has no retry/reopen loop.
   - Commit 060680c added "DoP only on DACs the user confirmed; no slow DSD when hog fails".
2. **Tag contract: Partial.**
   - `crates/orbis-library/src/tag_editor.rs`: lofty editor with `dry_run: true` staging by default, "so AI/bulk edits never mutate audio files without explicit confirmation". `crates/orbis-ui/src/tag_editor_modal.rs` has a Preview button that shows `TagDiff`s before apply.
   - AI/online metadata lives in the DB (`crates/orbis-db/src/metadata_store.rs`). Commit a3849bb: "lossless tag edits".
   - No undo or per-field source policy found (grep for undo/revert found nothing in the tag or metadata code).
3. **Classical: Partial.**
   - `crates/orbis-ui/src/compositions/logic.rs::group_recordings` splits a work's tracks into recordings keyed by (album, artist), with the performer taken from the tagged conductor/orchestra/soloist. The UI header per performance in `compositions/mod.rs` reads "so recordings of the same work can be compared and played whole". Sorting is only `ByTitle | ByPerformances` (at work level).
   - `crates/orbis-db/src/tag_credits.rs` extracts Mastering, Soloist, Orchestra, etc. `crates/orbis-ui/src/composers/` is a composer page.
   - Works and Movements come from `crates/orbis-db/src/graph_queries.rs::query_album_graph`. Commit a3849bb: "per-recording movements".
   - AND search: `crates/orbis-search/src/lib.rs:186-198` builds tantivy `Occur::Must` clauses per word ("miles kin" = Miles Davis AND Kind of Blue), accent-folded (commit cee4bf4).
   - Box set: nothing found.
4. **Multi-value / combined filters: Partial.**
   - `crates/orbis-types/src/graph.rs::LensCriteria` has include/exclude genres, formats and tags, credit_person, min_lra, min_dr, min_sample_rate, min/max year, label, curation and text query. SQL is in `crates/orbis-db/src/lens.rs`, the UI in `crates/orbis-ui/src/lens_drawer.rs`.
   - BPM and key are measured (commit 61ddb2e; `crates/orbis-analysis/src/tempo_key.rs`) and shown in `crates/orbis-ui/src/tracks/detail.rs:39-44`, but they are **not** lens fields.
   - `split_people` (`tag_credits.rs:115`) splits credits on `;` and `/`. There is no configurable separator for artist/genre.
5. **EQ per DAC: Done (core).**
   - `crates/orbis-control/src/device_profiles.rs`: `save_active_device_profile` stores exclusive_hog, resync delay, volume mode, full `DspConfig` and volume per device. `restore_device_profile` runs on switch.
   - Plugging in a known DAC switches to it automatically: "Switched to X — its EQ and volume profile restored" (`pick_known_plugged`, with a unit test).
   - `crates/orbis-dsp/src/biquad.rs::parse_autoeq_parametric` reads AutoEQ/EqualizerAPO text; the import button is in `crates/orbis-ui/src/peq_controls.rs`.
   - 17 built-in presets in `crates/orbis-dsp/src/headphone_catalog.rs`. `MAX_PEQ_BANDS = 32` (`signal.rs:149`).
   - Automatic preamp: `crates/orbis-control/src/gear_profiles.rs::enforce_safe_headroom` computes it from the PEQ magnitude peak.
   - Bit-perfect bypass when `DspConfig::is_identity()` (`signal.rs:219,251`).
6. **Headroom: Partial.**
   - `enforce_safe_headroom` (computed preamp, scales boosts beyond a 24 dB cut).
   - The `clipped_samples` counter in `crates/orbis-dsp/src/lib.rs:182,199` hard-clamps at |s|>1. It is shown in the Fidelity Ledger modal (`modals/system.rs:160`) together with `compute_headroom_x`.
   - No playback-time true-peak or limiter. True peak exists only in offline analysis (item 9).
7. **One-time / offline: Partial (mostly business).**
   - `crates/orbis-ui/src/update_actions.rs`: GitHub Releases check with a persistent toast; install only on click. No rollback.
   - Offline volumes keep their rows (`crates/orbis-db/src/writer_ops.rs:156,170`).
8. **Versions lab: Done (core).**
   - `crates/orbis-ui/src/versions_lab/mod.rs` shows every edition side by side: avg DR, avg LUFS, peak, total duration, loudness gap, "most dynamic" highlight, vinyl/LP/needle flag, song-aligned rows (`versions_lab/logic.rs::align_versions`).
   - Clicking a cell plays that edition "jumping to the same moment" for A/B. Set preferred edition: `crates/orbis-db/src/editions.rs::set_preferred_edition`.
   - Analysis: `crates/orbis-analysis/src/r128_waveform.rs` (ebur128 I + TRUE_PEAK + LRA, and `compute_dr_score` crest-factor DR with a test).
9. **Loudness: Done (core).**
   - `crates/orbis-analysis/src/coordinator.rs` streams each file in the background (real EBU R128, true peak, LRA, DR, waveform).
   - `crates/orbis-db/src/graph_queries.rs::normalization_gain_db` targets -18 LUFS. The album mode is a duration-weighted *energy* mean, capped so the true peak stays ≤ -1 dBTP, clamp -12..+6 dB, with unit tests.
   - The gain is applied through `orbis-audio/src/worker_cmd.rs:99` → `orbis-dsp set_loudness_gain_db`.
   - UI: Off/Track/Album segment in `crates/orbis-ui/src/settings/audio.rs:78-83`.
   - `LoudnessNormMode` has only `{Off, Track, Album}` (`signal.rs:143`). No ReplayGain tag reading (grep "replaygain" = 0 hits).
10. **ABX: Partial (weak).** Only the Versions lab's synced-position A/B (item 8). grep "abx" = 0 hits.
11. **Upsampling/DSD: Partial.**
    - `crates/orbis-dsp/src/resampler.rs`: 256-tap Kaiser β14.5 polyphase sinc with 2048 phases, ~140 dB stopband, shared kernel cache ("built once per process"). Commit 686ad41 measured THD+N ~-151 dB.
    - `UpsampleMode {Off, MaxPcmPow2}`. `DsdModulatorMode {Off, Dsd64DoP, Dsd128DoP}` (`crates/orbis-types/src/speaker.rs`), modulator in `crates/orbis-dsp/src/sdm.rs`.
    - The ledger shows the SRC stopband. No filter choice, no plots, no CPU readout.
12. **Booklet PDF: Missing.** grep "booklet|.pdf|PDFKit" = 0 relevant hits ("pdf" only matches "TPDF" dither).
13. **Volume protection: Partial.**
    - `device_profiles.rs:7` `NEW_DEVICE_VOLUME_CAP = 50`: an unknown device starts at ≤50%, and a known device restores its own volume.
    - Switches and disconnects pause playback. `crates/orbis-control/src/core_ops.rs:10` caps AI volume increases at +10 per command (commit 2c2ef17).
    - DSP gain is slewed over 10 ms (`orbis-dsp/src/lib.rs:55`), which is click-avoidance, not a ramp.
14. **Rediscovery: Partial.**
    - `crates/orbis-ui/src/library_logic.rs` has a Fisher–Yates/SplitMix64 shuffle with no repeats and the anchor first. "Shuffle keeps removed tracks out" (CHANGELOG).
    - Play history: `crates/orbis-db/src/session.rs::play_history`. Home modules Recent / Top artists / Top rated / Library stats (`crates/orbis-ui/src/home_modules.rs`). Ratings in `rating.rs`, `listen_later/`.
    - Album shuffle, forgotten shelf, notes and unplayed state: not found.
15. **NAS: Partial (weak).**
    - Offline/unmounted volume reconciliation: `crates/orbis-library/src/mac_watcher.rs`, `writer_ops.rs`. DiskArbitration events: `crates/orbis-audio-mac/src/disk_arb.rs`. Mtime slack for SMB clocks: `crates/orbis-ui/src/device_actions.rs:206`.
    - No pre-buffer. grep "subsonic|jellyfin" = 0. `crates/orbis-catalog/src/providers/` covers only archive.org/Openverse/Wikimedia downloads.
16. **Authenticity: Missing.** grep "md5" = 0 and "bandwidth" = 0. The "spectrogram" hit is internal to `tempo_key.rs` (BPM/key), not a user feature. Live spectrum exists (`vu_spectrum_canvas.rs`, `orbis-dsp/src/meter_tap.rs`) as a building block only.
17. **Remote: Partial.**
    - `crates/orbis-remote/`: HTTPS server with TLS pinning, pairing (`pairing_auth.rs`, `pairing_crypto.rs`), mDNS advertise, WebSocket hub, and a PWA in `web/app.js` (121 lines). The PWA's commands are toggle/next/prev/seek/set volume/apply gear profile, plus cover.
    - The allowlist in `crates/orbis-remote/src/ws_hub.rs::is_remote_command_allowed` also permits Search/QueryLens/ListEditions/PlayTrack/SetQueue, "used by the Mac-to-Mac GPUI client". The phone PWA does not expose search or browse.
    - Commit 2c2ef17 made pairing opt-in and per-IP.
18. **Room correction: Partial.**
    - `crates/orbis-dsp/src/convolution.rs`: uniform partitioned overlap-save true-stereo convolver with a 20 ms IR crossfade. IR load via `OrbisCommand::LoadIr` (`crates/orbis-control/src/core_dispatch.rs:104,250`) and a picker in `settings/audio.rs:99-115`. The IR reloads on device rate change (CHANGELOG).
    - `crates/orbis-dsp/src/speaker.rs`: per-channel trim, fractional delay, polarity, L/R swap.
    - EqualizerAPO-format PEQ import (item 5) covers REW's EQ-APO export.
    - New since the old report: the Audio Unit host (ef4378b/99c8b39, `crates/orbis-audio-mac/src/au_host.rs`, `crates/orbis-audio/src/au_chain.rs`, `au_rack.rs`) takes up to 8 AU effects, so third-party room-correction AUs can be inserted.
    - No sweep or mic measurement (grep "umik|microphone|sweep" finds nothing relevant).
19. **Moddable: Partial (strong).**
    - `crates/orbis-deck/` (layouts, themes, keymap config, TS typings, presets) and `crates/orbis-shell/` (persistent QuickJS mods; commit 68dc09f added capability limits and a per-mod CPU budget). Look & Feel page (7993502), desktop widgets (`crates/orbis-ui/src/desktop_widgets/`).
    - Waveform seekbar: `crates/orbis-ui/src/wave_canvas.rs::render_waveform_seekbar`, used in `player_bar.rs:151` and fed by the R128 256-band waveform.
    - In-app keybindings: `keymap.rs`, `KeymapConfig` in orbis-deck. Now Playing publish: `crates/orbis-audio-mac/src/system_hooks.rs:103`.
    - MCP and slash commands: `crates/orbis-mcp/`, `crates/orbis-control/src/slash_parser.rs`.
    - grep "RegisterEventHotKey|MPRemoteCommand|column_browser|folder_tree" = 0.
20. **Lyrics/CUE/crossfade: Partial.**
    - `crates/orbis-library/src/lyrics_local.rs` reads a sibling `.lrc`, embedded USLT/LYRICS/SYNCEDLYRICS/©lyr, or a `.txt`. Word-level parsing: `crates/orbis-types/src/lyrics.rs` (`LyricWord`). Karaoke view: `crates/orbis-ui/src/karaoke_view.rs`.
    - Crossfade: `crates/orbis-audio/src/crossfade.rs:35` skips when `same_album` (and for DSD), so album playback stays gapless.
    - CUE: CHANGELOG.md:136 "Removed — Broken CUE sheet support" (cue_scan removed in commit 7a976ed). Only a guard remains in `tag_editor.rs:40`. **README.md:40 still says "CUE track slicer", which is stale.**

### Inferences
- The old report's "Đã có nền tảng" column was too pessimistic for items 5, 8 and 9: they are wired end to end, engine plus UI.
- The two remaining Missing items (12, 16) and the weak Partials (10 ABX, 15 Subsonic) are now the clearest greenfield differentiators. ABX can reuse the Versions lab's position-synced switching plus `normalization_gain_db` for level matching.
- Several gaps are small, mostly UI or rule additions over existing data:
  - BPM/Key lens fields (data already stored)
  - an Auto loudness mode (shuffle flag already in session)
  - true-peak in the ledger
  - sorting recordings
  - a per-device volume cap (device profile already stores volume)

## Q2. Which recent commits change the picture

### Takeaway
Seven of the last ~40 commits change verdicts: 686ad41 (SRC/dither/HeadSpace), ef4378b/99c8b39 (AU host), 61ddb2e (measured BPM/key, AcoustID), cee4bf4 (accent-insensitive AND search), a3849bb (lossless tag edits, per-recording movements) and 2c2ef17 (remote pairing hardening, AI volume cap).

### Cited Findings
- 686ad41: HeadSpace spherical-head crossfeed replaces BS2B (`crates/orbis-dsp/src/headspace.rs`, 312 lines). The SRC moves from 32 taps (~-60 dB) to 256 taps (~-140 dB). Pro Dither (`crates/orbis-dsp/src/dither.rs`) adds TPDF with Flat/Light/Psychoacoustic shaping (`NoiseShaping` in `crates/orbis-types/src/headspace.rs:99`). The ledger shows HeadSpace, dither and SRC stopband. This strengthens item 11 but does not close it.
- ef4378b + 99c8b39: Audio Unit host (`au_host.rs`, `au_editor.rs`, `au_chain.rs`, `au_rack.rs`), up to 8 effects between HeadSpace and dither, with presets saved and latency shown in the ledger. It is not on the remote allowlist and is refused under DoP. This helps items 18 and 5: users can insert a commercial EQ or room-correction AU. The chain is persisted in the session; no per-device AU chain was found.
- 61ddb2e: measured BPM/key and AcoustID lookup (item 4 data exists; the filter UI does not).
- aabfec1 / 8abb87e / fad870a: incremental parallel scan and tantivy-backed lens (performance only, no verdict change).
- 35b613c / 15b7cd9 (Dock art) and 7993502 (Look & Feel): cosmetic, slight support for item 19.

### Inferences
- The AU host is the biggest new lever for items 5 and 18 if the AU chain were saved per device profile. Today `DeviceAudioProfile` stores only `DspConfig`, not the AU chain.

### Gaps
- I did not trace whether the AU chain is per device; evidence suggests session-global only.

## Q3. Items marked "Cần làm mới" that now exist

### Takeaway
Of the old report's "Cần làm mới" items: R128 scan/apply, Versions lab DR/LUFS analysis, the phone remote and true peak (offline) now exist. Booklet PDF, ABX (blind), Subsonic/Jellyfin and fake hi-res detection still do not. CUE regressed: it existed, then was removed.

### Cited Findings
- R128: Done (`orbis-analysis/src/coordinator.rs`, `orbis-db/src/graph_queries.rs`, `settings/audio.rs:78`).
- Versions/DR analysis + diff UI: Done (`orbis-ui/src/versions_lab/`).
- True peak: offline only (`r128_waveform.rs` TRUE_PEAK mode, used for the normalization cap and the Versions lab column). Not at playback time.
- Per-device EQ auto-switch: Done (`orbis-control/src/device_profiles.rs`).
- Volume limit/ramp: Partial (new-device 50% cap only).
- Remote: Partial (`crates/orbis-remote/`, PWA without browse). The old report said "Cần làm mới".
- CUE: removed (CHANGELOG.md:136). Booklet, ABX, Subsonic, MD5/fake hi-res: 0 grep hits.

### Inferences
- README.md:40 should be corrected (it still lists a CUE slicer), or the feature restored, because it overstates the product.

### Gaps
- Nothing was built or run. Verdicts rest on code reading and grep, so runtime quality (e.g. whether the rate switch really lands before the first sample on every DAC) is unverified.
- Grep-based "Missing" verdicts could miss features under unusual names. I tried the obvious synonyms for each.
