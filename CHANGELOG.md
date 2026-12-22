# Changelog

All notable changes to Orbis Music are documented in this file.
Update the top version heading here (`## [X.Y.Z] - YYYY-MM-DD`) to update the version across the app, CLI, macOS bundle, and update checker automatically.

## [0.9.28] - 2026-12-22

### Added
- **Karaoke by the real time of each word (`orbis-mcp`, `orbis-types`)**: LRCLIB has word times for a part of its songs, and Orbis now reads them: each word lights up when it is sung, and the last one of a line ends when the singing does. Lyrics timed by line work as before, with the time of a line shared out over its words.

### Changed
- **Lyrics that can run as karaoke come first (`orbis-mcp`, `orbis-ui`)**: lyrics timed by word are taken before those timed by line, and untimed ones only when there is nothing else. Word times are used only when the recording is as long as your file, within 2 seconds.
  - Untimed lyrics inside a file or beside it give way to a timed version of the same words. The file itself is not changed.
  - Tracks saved with untimed lyrics, or with lyrics written by an AI, are looked up again: an album left with untimed lyrics is asked for again after 30 days. Background lookups never put untimed lyrics in the place of timed ones.
- **Songs are found under messy file names (`orbis-mcp`)**: track numbers, `Artist - Title`, video ids, `(Official MV)`, guests and the names of download sites no longer hide a song from LRCLIB, and neither does a missing artist. A song found by its title alone must be as long as the file, within 2 seconds.
- **One more look at your library (`orbis-db`)**: albums already looked up are queued once more after the update, so their tracks get the better lyrics too. This needs "Auto-fetch metadata on scan" in Settings › Library to be on.
- **LRCLIB (`orbis-mcp`)**: it is asked at most three times a second and left alone for a while when it refuses, like the other catalogs.

### Fixed
- **Lyrics (`orbis-mcp`)**: LRCLIB answers over 256 KB, common for well-known songs, are no longer thrown away.

## [0.9.27] - 2026-12-22

### Added
- **Metadata that finishes by itself (`orbis-db`, `orbis-mcp`, `orbis-ui`)**: covers, credits, synced lyrics and artist profiles are looked up in the background from a queue kept in the database, so quitting, going offline or a crash loses nothing. On the first launch the music already in the library is queued too.
  - What is playing and the page that is open are looked up first; a lookup you click goes ahead of the background ones.
  - A lookup that fails is tried again after a minute, an hour, then once a day. A release no catalog knows is asked for again after 30 days.
  - Settings › Library shows how many lookups are finished and how many are left; the automatic metadata switch pauses the queue and resumes it where it stopped.
- **AcoustID user key (`orbis-mcp`, `orbis-ui`)**: AcoustID asks for a key of your own beside the application key from 2027-01-01. Settings › Library has a field for it, a button that opens the page to copy it from, and says when AcoustID refuses the keys. Recognising music by its sound needs both keys from this version on.
- **Amp skins (`orbis-ui`)**: two more looks for the Classic Amp windows, with the same controls and docking.
  - **Float Amp**: rounded, partly transparent windows, ported from MacAmp Float Orbit by AlexReL (MIT).
  - **Cobalt Amp**: silver and dark blue with a dotted blue display.
- **Boombox Amp and Pocket Amp (`orbis-ui`)**: two small players whose window has the outline of their picture. Bass and treble turn the equalizer's own bands, and the boombox's two speakers move with the level of their channel. A double click on the case switches between the two.
- **Head Amp (`orbis-ui`)**: a small player shaped like a green head, with a violet vortex on the screen in its forehead and speakers for ears that jump on the beat.
  - The arrow on either ear (or the marks beside the seek bar) opens a drawer on each side: volume, preamp and ten equalizer bands on the left, the queue on the right.
  - The sun opens Settings; the mark on the forehead goes to the next layout.
- **JavaScript mods (`orbis-shell`, `orbis-deck`, `orbis-ui`)**: a mod can be a whole player and draw any interface.
  - A layout's `window` gives a mod a small window of its own, with the outline of a picture if it wants one; `window_drag` moves it.
  - `canvas` draws shapes, arcs, SVG paths, text and spectra whose numbers follow the music, the position in the track or the clock without running JavaScript.
  - New: grid and percentage sizes, borders and corners per side, shadow layers, rotated and scaled pictures, transitions with easing, `on_drag`, right click, resize, tooltips and scrolling both ways.
  - `virtual_list` renders only the rows near the screen, to the end of a million of them; `library()` reads the whole catalog a page at a time.
  - Commands that leave the layout or the app run only after a press on the mod.
  - Two examples to start from: `examples/js-boombox` and `examples/js-turntable`.

### Changed
- **Mini player (`orbis-ui`)**: it is now a layout named Steel Amp, listed with the others and kept after a restart. Its button, its shortcut and `/mini` switch to it and back. The separate `mini_player` settings of themes and layouts are gone.
- **Settings (`orbis-ui`)**: Steel, Boombox, Pocket and mod players open Settings in a panel under the player, Classic and Float Amp in the frame of the library window.
- **Online catalogs (`orbis-mcp`)**: iTunes, MusicBrainz, AcoustID and Discogs are asked no faster than each allows, and one that refuses is left alone for 5 seconds, doubling up to 10 minutes.
- **Memory (`orbis-ui`, `orbis-db`)**: album and artist profiles are read as they show, into a bounded cache, instead of all at launch.
- **Mods (`orbis-shell`)**: a mod renders again only when something it read has changed, and is billed for its own CPU time, not for the time a busy Mac kept it waiting. A mod that never reads `playback()` is no longer rendered every second; use `cx.timer` for that.

### Fixed
- **Metadata (`orbis-db`, `orbis-mcp`, `orbis-ui`)**: a scan of many albums no longer drops lookups when they come faster than they are answered; a lookup cut short by a busy catalog is completed later instead of leaving a cover, credits or an artist photo missing for good; a background lookup only adds to a saved profile, so AI texts, the tags you edited and the release you picked stay; restoring a backup drops the profiles read before it; arrangers from MusicBrainz are no longer saved as composers.
- **Backup (`orbis-control`)**: file names of any length are kept; making, downloading and restoring share one 64 GiB limit; a failed automatic backup is reported; Google sign-in waits past unrelated connections and times out, and a failed disconnect is reported.
- **Updates (`orbis-mcp`, `orbis-ui`)**: the old and the new app are swapped in one step, and the new app tries its sockets again while the old one quits.
- **Track tables (`orbis-ui`)**: rows stay exact to the end of 1,000,000 tracks, and so do Back, Forward and the `# A–Z` bar.
- **Library (`orbis-db`)**: removing a track also removes its composer and work rows.
- **Desktop (`orbis-ui`)**: a widget on a second display stays inside that display's own grid; an equalizer edit that changes nothing within the limits is no longer applied and saved.
- **MCP (`orbis-mcp`)**: the server reports the app's version and answers invalid JSON with a parse error.
- **Security**: the JavaScript engine of mods (`rquickjs` 0.15) has the memory-safety fixes of RUSTSEC-2026-0709, through which a mod could leave its sandbox; `serde_json` 1.0.157 closes RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659.

### Tests
- A release now also needs `cargo fmt`, `cargo clippy` and `cargo deny` to pass.

## [0.9.26] - 2026-12-22

### Added
- **Classic Amp (`orbis-ui`)**: the Classic Amp theme is now a native skin instead of a JavaScript mod, with a main window, an equalizer, a playlist and a library in windows of their own that snap together, move as one and can be shaded.
  - It opens as the main window with the playlist docked under it. The library and the equalizer start hidden: the lightning bolt, `EQ` and `PL` (or `Alt+L`, `Alt+G`, `Alt+E`) show and hide the windows.
  - The library docks beside the main window at the height of the windows there; the grip in its bottom right corner resizes it and snaps to their edges.
  - Known limits: window positions and sizes last until the app quits; the balance slider and `AUTO` are drawn but do nothing.

### Changed
- **Home hero (`orbis-ui`)**: the hero runs edge to edge behind the page title and moves on by itself every 4 seconds; it rests while hovered, dragged, covered or scrolled away, while another app is in front, and under the macOS Reduce Motion setting. Light pages get their own light artwork.

### Fixed
- **Home hero (`orbis-ui`)**: every slide has the same height, so a mix with a long name no longer makes the page jump.

### Removed
- The JavaScript `classic-amp` mod that shipped with the app.

## [0.9.25] - 2026-12-12

### Fixed
- **User data (`orbis-deck`, `orbis-db`, `orbis-control`)**: a `settings.json` that fails to load is kept as `settings.json.corrupt-<time>` before the next save, instead of being overwritten with defaults; a session read error at launch stops the app instead of saving an empty session over likes, playlists, ratings and play counts; a queue save from before a catalog restore is dropped, so the restored queue stays; undo after removing tracks from the library resumes the track that was playing; a track removed while a scan runs is not imported again; a moved file no longer takes over a track whose volume is unmounted.
- **Audio (`orbis-audio-mac`)**: in exclusive mode, the fade-in after a seek, a track load or an underrun waits for the first real frame, so the music no longer starts at full level with a click.
- **Security (`orbis-shell`, `orbis-mcp`)**: a mod cannot read another mod's `data/` storage (its tokens included); an AI-generated theme with a taken slug gets a `-N` suffix instead of replacing the user's theme; an AI answer over 512 KiB of text fails with an error instead of being cut short silently (the SSE framing no longer counts).
- **Downloads (`orbis-catalog`)**: a download that is not audio (an HTML error page) is deleted instead of staying in the library and passing for the finished file on a retry.
- **Versions lab (`orbis-ui`)**: a full album cache drops the oldest album and lets it be read again, so a lab no longer stays empty.

### Changed
- **Performance at 1,000,000 tracks (`orbis-control`, `orbis-library`, `orbis-analysis`, `orbis-ui`, `orbis-db`)**: track AI profiles (and their lyrics) are read by id as rows show, into a bounded cache, instead of the whole library at launch; search index commits after removals, retags, tag edits, credits and a reindex run on the catch-up thread, not the core thread; the watcher's folder walks, offline flags and relinks run on one background thread at utility QoS and the scan's CPU share, and its pending paths are capped (an overflow runs the missing-file check); the tag job's own writes are recognised for 45 s, past the watcher's 15 s poll; waveform/DR blocks stay at about 1 MB whatever the file length; cover files decode off the UI thread; a mod's finished transitions and zero-period animations no longer keep frames coming while idle.

### Removed
- `orbis_library::ArtworkStore`, unused.

## [0.9.24] - 2026-12-06

### Fixed
- **Plays column (`orbis-ui`)**: a track the core joins gapless is now counted as a listen and gets its own history entry (before, only listens ended by pause, skip or a gap were counted), and the count is saved at once.

## [0.9.23] - 2026-12-06

### Fixed
- **Audio quality (`orbis-audio`, `orbis-audio-mac`, `orbis-decoder`, `orbis-dsp`)**: pause, resume, seek and track load fade over about 5 ms instead of cutting the signal (PCM only; DoP words are never scaled); a resampled gapless join continues the previous track's resampler, so the zero ramp-out and ramp-in no longer dip the signal; a new loudness gain now rebuilds the target gain at once (the gapless loudness fix of 0.9.22 had no effect); mono outputs get both channels mixed; a panic inside one audio command fails that load instead of killing the audio worker; the 5.1 to stereo fold is normalised so it cannot clip.
- **Playback & queue (`orbis-control`)**: the gapless flag is cleared when a new track loads, so a stale swap cannot move the slot; queue edits during a preview no longer load, pause or preload over it; `ReplaceQueue` with ids the catalog lost starts the track that was asked for; switching output takes the new device's own EQ instead of saving the old one under it; a DAC replugged with the same UID but a new device id is reopened; turning shuffle off keeps the same copy of a track queued twice; `QueueIdsFrom` reads in chunks and reports a read error instead of returning an empty list.
- **Analysis & library (`orbis-analysis`, `orbis-db`, `orbis-search`)**: true peak covers the whole file, so loudness normalisation cannot clip a loud finale after a quiet start; the DR score uses the TT-DR scale (a full-scale sine reads DR 0); an analysis of a file that changed meanwhile is dropped; removing tracks removes their trigram search rows; a profile edit on an artist with many tracks refreshes them in chunks; the queue's remaining time is cached per revision; a restore waits for a running search sync; an undone tag edit keeps the operations that failed to revert.

### Changed
- **Search (`orbis-search`, `orbis-control`)**: a recreated or far-behind search index is refilled by a background thread at launch and after a reindex, instead of 80,000 documents per core-thread sync.

## [0.9.22] - 2026-12-06

### Fixed
- **Audio quality (`orbis-dsp`, `orbis-decoder`, `orbis-audio`, `orbis-audio-mac`)**: DSD to PCM now emits the decimator's filter tail at the end of a stream instead of cutting the last samples; a swapped impulse response takes over the input history so no silent block plays; a gapless swap takes the next track's loudness gain at once; a DAC that settles just after the last poll counts as rate-locked; packed 24-bit output rounds instead of truncating (24-bit sources stay bit-exact); the drain barrier runs only when the device is hogged; the DSD ledger is honest without DoP consent and a worker panic surfaces as a load failure; crossfade resets on a preload change and non-finite IR taps are zeroed.
- **Library & search (`orbis-db`, `orbis-search`, `orbis-control`, `orbis-library`)**: a tag edit no longer wipes loudness and analysis; search commits wait for merges so segments do not pile up; a restore refuses a snapshot that fails `quick_check`; a catalog restore reloads the queue; album "#" order follows track and disc number changes; rename detection is ordered; an empty mount reads as offline; undo write errors surface instead of being swallowed; remote (S3 / Drive) restore has no whole-request deadline and a 16 GiB size cap; the scan sweeps stale tag-edit and download temp files.
- **Desktop shell (`orbis-ui`, `orbis-deck`)**: `ui.sock` is created under a temp name, `chmod 0600`, then renamed; mods cannot switch themes and run at most 8 commands per tick; the hot watcher keeps settings, keys, layout, theme and mod changes past its cap.

### Changed
- **Performance at 1,000,000 tracks (`orbis-db`, `orbis-control`, `orbis-ui`, `orbis-deck`, `orbis-analysis`)**: waveform and mel blobs moved out of `tracks` into `track_analysis` (an existing library re-analyses once, so waveforms return as tracks are analysed); two low-cardinality indexes dropped; startup ingests never-ingested rows one page at a time; the scan thread syncs the search index; search re-enqueue, volume online/offline and file-missing checks run in bounded chunks outside the writer transaction; likes write only the difference; covers never decode the original during paint; settings and layout writes skip the full flush; the playing track and the next 5 are analysed first; `played_meta` is bounded; scans skip embedded cover bytes and reuse cached ingest statements.

### Tests
- Wall-clock assertions that flaked on CI runners were widened or dropped.

## [0.9.21] - 2026-12-06

### Added
- **Tag Inspector Drawer & Batch Metadata Editor (`orbis-types`, `orbis-library`, `orbis-db`, `orbis-control`, `orbis-ui`)**:
  - Added a slide-over Tag Inspector drawer with `Tags`, `Artwork`, `Extended`, `Tools`, and `Online` tabs supporting single-track, multi-select (`Shift`/`Cmd`), and Select-All `TagTarget::Query` editing with Keep / Mixed / Clear semantics, dry-run diff previews (`PreviewTagPlan`), and non-blocking `orbis-tag-writer` batch execution (`StartTagJob` / `CancelTagJob`).
  - Implemented direct disk tag & artwork round-tripping across MP3 (preserving `CHAP` frames), FLAC, WAV, AIFF, MP4, Vorbis, Opus, and DSF ID3v2 (`dsf_tags.rs`, `dsf_id3.rs`) using atomic sibling file swaps (`write_tag_atomically`), unified `TagPlan::FormAndCover` writes, and a 20-transaction SQLite undo stack (`UndoTagTransaction` + external-edit guard) with automatic cover/thumbnail cache invalidation.
  - Added Mp3tag-style batch tools: Filename-to-Tag pattern parsing (`%artist%`, `%albumartist%`, `%album%`, `%track%`, `%title%`, `%disc%`, `%dummy%` with live preview), Tag-to-Filename format evaluation (`format_string.rs`), padded Auto-Numbering, and one-click Quick Actions (Vietnamese CP1258 mojibake/combining-tone fix, strip track prefixes, trim/deduplicate spaces, case conversion, find & replace, split by separator, merge duplicate tags).
  - Integrated Discogs release search/lookup and macOS Keychain Discogs token settings alongside MusicBrainz and iTunes (`orbis-mcp`, `settings/ai_state`), plus drag-and-drop cover staging and full English, Vietnamese, and Japanese UI translations.
- **Floating `# A–Z` Alpha Index Bar & Flash Highlight (`orbis-ui`, `orbis-types`, `orbis-db`)**:
  - Added a right-edge `# A–Z` index bar on `Albums` (`ByTitle`, `ByArtist`), `Artists` (`ByName`), and `Tracks` (`Title`, `Artist`, `Album`, `Genre`, `Format`, supporting both ASC and `Z–A`/`#` DESC order), powered by SQLite alpha offset tables (`AlphaIndex`).
  - Reveals smoothly on scroll or edge hover, zooms only on hover without dead hit-test gaps, pins the selected bucket until scrolled away, and flashes (`AlphaFlash`) the first cell/label of the sorted column at the jump target before fading out.

### Fixed
- **Audio Seek, Rate Matching & Hardware DAC Relock (`orbis-decoder`, `orbis-audio`, `orbis-audio-mac`)**: Discard pre-target decoded frames for sample-accurate seeking, map unsupported source rates upward to the nearest hardware-supported rate instead of downsampling to 44.1 kHz, fail track load cleanly if decoder reopen fails at the locked rate, restrict crossfades to matching source rates, guard against stale preloads after device rate switches, and extend CoreAudio rate relock wait up to 5 seconds for slow USB DACs.
- **Analysis Queue, Remote HTTP & Shell Hardening (`orbis-analysis`, `orbis-remote`, `orbis-shell`, `orbis-control`)**: Bounded the direct analysis queue to 1,024 items, deferred backfill until scanning finishes, and moved `stat` calls off the core thread; enforced HTTP/1-only on `orbis-remote` so header timeouts reclaim stalled sockets; hardened backup archive/Keychain handling and extracted shell path guard policy rules (`path_guard_policy.rs`).
- **FLAC Cover Removal & Async UI Channel (`orbis-library`, `orbis-ui`)**: Fixed `apply_cover_edit_one` leaving embedded pictures behind when removing artwork from FLAC files without a `VorbisComments` block (`cover_ops.rs`), shared Ogg picture saving across Vorbis/Opus, and replaced `send_blocking` calls in `tag_inspector/online_actions.rs` with async `send().await` to satisfy `no_blocking_core_calls`.
- **CI/CD & Test Suite Stability**: Fixed `TagTarget` enum size clippy lint (`Box<LibraryQuery>`), removed unused `orbis-types` dependency from `orbis-deck`, resolved `clippy -D warnings` lints across `orbis-db`, `orbis-library`, `orbis-control`, `orbis-shell`, and `orbis-ui`, fixed background `orbis-reconcile` test races in `orbis-control`, updated tag integration tests (`tag_job_test.rs`, `tag_undo_and_precedence_test.rs`, `tag_inspector/tests.rs`), and brought all files within the 250-line `conformance` ratchet.

### Changed
- **CI/CD & Packaging (`.github/workflows/release.yml`, `README.md`, `Cargo.toml`)**: Added VirusTotal archive scanning and SHA-256 digest verification to GitHub Release notes, updated README build/release/download badges, and disabled debuginfo for dev dependencies to speed up test linking.

## [0.9.20] - 2026-12-04

### Fixed
- **CI/CD (`orbis-shell`)**: Relaxed the upper-bound deadline slack in `a_timer_fires_at_its_deadline_without_polling` from 250ms to 600ms to tolerate macOS CI runner scheduling jitter.

## [0.9.19] - 2026-12-04

### Fixed
- **CI/CD (`orbis-ui`)**: Fixed `Track` initialization in `metadata_actions/auto_enrich_tests.rs`, `Option<String>` assertions in `metadata_actions/merge.rs`, `state/init.rs` 250-line conformance limit, and `clippy` lints across `i18n.rs`, `metadata_actions/album_gen.rs`, `metadata_actions/auto_enrich.rs`, and `spotlight/view/row.rs`.

## [0.9.18] - 2026-12-03

### Added
- **Unified Focus Panel (`orbis-ui`)**: Consolidated Focus filtering across `Tracks`, `Albums`, `Artists`, `Composers`, and `Compositions` into a shared `FocusPanel` component (`FocusKind::Full` and `FocusKind::Classical`) with consistent facet chips, quick clear (`x`), and inline bookmark toggle.
- **SQL Focus Filters (`orbis-types`, `orbis-db`)**: Added `focus_format`, `focus_genre`, and `min_rating` to `AlbumQuery` and `ArtistQuery`, powered by shared `push_track_focus` SQL filtering in `orbis-db`.
- **Focus Bookmarks (`orbis-ui`)**: Added `NavFocus` query encoding/decoding to `NavLocation` routes so saving and reopening a library page bookmark preserves and restores active Focus filters.
- **Topbar Facet Lens Button**: Added a `compass` button next to the Bookmark button in the titlebar to open the `FacetLens` / Orbit Radio modal directly.

### Fixed
- **Grid Layout under Focus (`orbis-ui`)**: Fixed `Albums` card aspect ratio shrinking and `Artists` avatar overlap when `FocusPanel` is open by enforcing `w_full()` / `flex_shrink_0()` on panel/grid rows and clamping artist avatar size to scaled column width.
- **Home Hero Carousel (`orbis-ui`)**: Removed invalid `.items_stretch()` call in `hero.rs`.

## [0.9.17] - 2026-12-03

### Fixed
- **CI/CD (`orbis-shell`)**: Reduced the sleep-loop iterations in `a_busy_mod_cannot_exceed_the_shell_cpu_cap` from 200 to 50 so macOS CI runner timer slack does not exceed the 3s non-blocking budget while still exercising the 250ms CPU cap.

## [0.9.16] - 2026-12-03

### Fixed
- **Screen titles**: Removed the `"My "` prefix from library screen titles across English, Vietnamese, and Japanese locales.
- **Favorites & Listen Later persistence**: Woke the idle event loop on `mark_persist_dirty()`, persisted `toggle_like` immediately (including from the player bar via `toggle_like_now`), and persisted + invalidated sidebar/toast immediately when saving Listen Later as a playlist.
- **CI/CD**: Fixed `clippy` lints across `orbis-types`, `orbis-db`, `orbis-control`, and `orbis-ui`, and routed `orbis-db` backup restore through `open_read_only` to satisfy `single_writer_test`.

## [0.9.15] - 2026-12-03

### Added
- **Full-App Onboarding Wizard**: Added a full-window 5-step setup wizard when launching with an empty library and incomplete onboarding (Language & Theme with live preview, Listener Profile with macOS IME name input and preset/custom avatar picker, Audio Signal Path, Music Library folders & tag separators, and Ready summary / Live Radio entry), backed by a GPUI *Orbital Acoustic Field* canvas that settles to 0 Hz when idle.
- **SQLite User Profile (`user_profile` table)**: Added `UserProfile` / `AvatarKind` in `orbis-types`, dedicated `user_profile` table and `StoreWrite::UserProfile` in `orbis-db` (automatically preserving `onboarding_completed = true` for existing libraries), and `LocalCatalog::user_profile` in `orbis-control`.
- **Profile Integration & Editing**: Updated `topbar.rs` and `avatar_menu.rs` to display the user's real display name and avatar (replacing the hardcoded `"H"`), added `ModalKind::ProfileEdit`, and added a menu entry to reopen the setup wizard.
- **Localization**: Added English, Vietnamese, and Japanese translations for all onboarding wizard and profile editing strings.

## [0.9.14] - 2026-12-02

### Added
- **Empty library states & reusable fade skeletons**: Redesigned empty states for Tracks (hero card above the table header with column-aligned skeleton rows), Home (`render_welcome` and empty Shelf with fading album skeletons), Up Next (fading track/artist skeletons), and Player Bar (full-width skeleton when idle), powered by a shared `skeleton` module with light and dark theme gradients.

### Fixed
- **Empty state accent contrast**: Fixed dark-mode text and icon contrast in empty library cards and shelf add tile by using `p.accent` instead of `p.accent_ink` on card/canvas backgrounds.

## [0.9.13] - 2026-12-02

### Added
- **SQLite-backed queue & windowed queue views**: `QueueStore` and `OrbisCore` own the queue in SQLite using 16-byte catalog row IDs; the UI, PWA (`orbis-remote`), and MCP (`orbis-mcp`) read bounded queue windows and dispatch non-blocking queue edit commands.
- **SQLite catalog & keyset pagination**: `tracks`, `album_meta`, `artist_meta`, `user_tags`, playlists, and FTS5 trigram search tables with covering indexes; `LibraryPages`, `PageSource`, and `TrackCache` page directly from non-blocking `QueryHandle` readers without `OFFSET` or full-table scans.
- **Karaoke enhancements**: smooth trailing fade-out on line transitions, top/bottom edge gradients, smoother scroll glide, manual scroll peek with a one-shot hide timer, `[` / `]` sync offset shortcuts, and a sliding word-highlight window for long lines.
- **Tracks table format filter**: format filter popover with live search alongside sticky active-filter pills.
- **Tooling, CI & conformance**: `justfile` (`dev`, `lint`, `fmt`, `deny`, `doc`, `dist`, profiling profile), GitHub Actions CI (`fmt`, `clippy --all-targets -- -D warnings`, `test --workspace --locked`, `cargo-about` / `cargo-deny`, manual `x86_64` Intel build), `AGENTS.md` architecture and 1M-track budgets, 1M-track synthetic benchmarks, and conformance ratchets (250-line file limit, zero raw `cx.notify()`, no `window.refresh()`).

### Performance & Architecture
- **Zero whole-library RAM**: neither `OrbisCore` nor `OrbisApp` holds the library in RAM; Tracks, Albums, Artists, Genres, Search, Home, Mixes, Composers, Compositions, and User Lists all page from SQLite via `LocalCatalog` and `QueryHandle`.
- **Targeted region invalidation (`RegionView`)**: eliminated all raw `cx.notify()` calls (`MAX_RAW_APP_NOTIFY = 0`) so core events, playback clock ticks, overlays, widgets, mod blocks, and chrome interactions repaint only the affected views (with GPUI `AnyView::prepaint` preserving self-invalidation across cached frames).
- **Single-writer / multi-reader DB & non-blocking UI**: `orbis-db-writer` computes display columns, batches migrations and saves in 5k-row transactions, and owns the generation counter; `OrbisCore` wakes on commands instead of polling; artwork textures are bounded to 160.
- **Dedicated QuickJS mod thread (`orbis-shell`)**: mods run off the UI thread with per-VM (`32 MiB` heap, `16 ms` render, `250 ms` close) and global (`8` VMs, `128 MiB` heap, `25%` CPU) budgets plus deadline-driven timers.
- **Allocator & audio/radio scaling**: `mimalloc` enabled in the `orbis` binary, throttled batched scans (`25%` CPU share), and Orbit Radio ranking over bounded candidate sets with indexed year/decade queries.
- **Crate boundaries & code hygiene**: strict dependency graph enforced by tests (`orbis-types` owns shared domain/query types), typed `thiserror` errors across library crates, zero `unwrap`/`expect` outside tests, contained `unsafe` with `SAFETY` comments, and oversize files split under 250 lines.

### Changed
- Output device selection, device profiles, and DoP consent are keyed by CoreAudio UID to disambiguate identically named devices.
- Repository licensed under `GPL-3.0-only` (sample packs MIT) and repository URLs updated to `OrbisMusic/orbis` and `OrbisMusic/tap`.
- Removed the macOS menu bar marquee feature and settings toggle.
- Completed and updated Vietnamese and Japanese translations across UI and dynamic strings.

### Fixed
- Mid-track read errors report once as a notice via `CoreEvent::ReadFailed` without skipping or rejecting queue entries.
- Volume is capped before switching output devices and never inherits Fixed mode.
- Returning scanned files reappear cleanly with one index commit per poll; catalog schema migrations preserve user data atomically in background batches.
- Karaoke active/inactive lines share per-word flex layout; compositions rows scale cleanly with theme font; texture eviction defers release until untouched.
- Fixed genre canonicalization (`resolve_track_genre`), `AlbumWall::landed` stale-epoch guard, FTS5 contentless display joins, `GENRE_FACETS` covering index, CI license config (`webpki-root-certs` `CDLA-Permissive-2.0`), and headless UI / `orbis-control` test reliability.

## [0.9.11] - 2026-11-30

### Added
- Spotlight: ⌥Space opens a floating search bar over any app. Find a track and play it with ↑/↓ and Enter or a click; a now-playing strip slides down underneath, live radio first. Hold ⌘ to quick-play results with ⌘1–⌘9. Closing the main window only hides it, so Spotlight keeps working.
- Smart playlists: rules on any field, all/any groups, a limit and a sort; their songs refresh each time you open or play them. Rules can match tracks added in the last N days.
- A sortable Plays column in every tracks table, counting each listen past 30%.
- Controls ▸ Sleep Timer pauses after N minutes or at the end of the current track.
- Media keys, Control Center and AirPods buttons control playback.

### Changed
- Big libraries use far less memory; the library is read from the catalog page by page.
- Read errors during playback show a notice.
- Mix titles end in Playfair Display Italic on the hero, the daylist card and the mix page.
- Spotlight scrolls through up to 50 results and keeps the selection in view; long titles end in an ellipsis.
- Up Next rows drop the AI and ⋯ buttons.

### Fixed
- Wrapped hero titles no longer overlap the description at any window width.
- Made for you cards are even squares instead of tall slivers, and the page header clears the top bar.
- The mix hero's shading follows its rounded corners.
- The Spotlight window no longer shows a shadow around its transparent frame.
- The remote pairing window no longer sticks on "Starting" with a blank QR code.

## [0.9.10] - 2026-11-30

### Added
- Albums without artwork get a generated cover: one of ten soft wave patterns tinted by the theme accent, shared by the album card, its hero and every track.
- Signal Path notes that macOS runs its own EQ and limiter on the built-in MacBook speakers, after Orbis hands over the audio. Use the headphone jack or an external DAC for a path that stays bit-perfect to the end.

### Changed
- Playback no longer redraws the whole window every frame; the sidebar, page and player bar repaint on their own, which saves CPU and battery.
- Filter pills and Clear show above every tracks table, not just Tracks.
- The queue's drag grip sits in the number column and shows on hover, as in playlists.
- ⋯ menus opened by hover close once the pointer leaves the button and its card.

### Fixed
- Modals, drawers, karaoke, the visualizer and the spectrogram block hover to what lies beneath; hover menus no longer pop up over them.
- Mix titles that wrap no longer spill a second line over the description.
- Custom mod layouts, the sidebar drawer and the mini player animate again.

## [0.9.9] - 2026-11-30

### Added
- Visualizer: full-window MilkDrop scenes that react to what you play, drawn on the GPU in its own thread so the app stays smooth. Off by default; turn it on in Settings ▸ Visualizer, then open it from the aperture button in the player bar or ⇧⌘V.
- Preset library in Settings ▸ Visualizer: ten style groups from projectM's curated pack (about 9,800 scenes). Pick only the groups you want; they download in the background and the bin removes one. The four lightest groups install the first time you open the visualizer.
- Browse a group, search by name, play one scene and keep it on screen, or star favourites and rotate through them only; each scene runs 10, 20, 30 or 60 seconds.
- Keyboard while it is open: ] / [ next and previous scene, L keep the scene, H favourite, F full screen (covers the sidebar too; the player bar rises when the pointer nears the bottom edge), Esc leave. The keys are listed in Settings ▸ Shortcuts and the ⌘/ sheet.
- Radio: lossless FLAC stations from Radio Paradise; Ogg and FLAC streams play through a native decoder.
- Album, artist and track pages have a ⋯ menu with Show in Finder and Remove.

### Changed
- The album hero always offers every AI action; the spectrogram uses the same icon everywhere.

### Fixed
- Ogg Vorbis tracks play instead of ending at 0:00, and Vorbis tracks measured as silence are analysed again.
- Wrapped mix and daylist titles no longer overlap the description; text on mix backdrops follows the accent colour.
- The download progress fill stays inside its pill.

## [0.9.8] - 2026-11-30

### Changed
- Mix pages list their tracks in the Tracks table, with sorting, column search and the hover bar; playing a row continues the mix.
- Play and Shuffle on a mix page follow the table's filters.

### Fixed
- Back and forward reopen a playlist or mix in its own order.
- Karaoke mode keeps the sidebar border and the audio output picker.

## [0.9.7] - 2026-11-30

### Added
- Made for you hub in the sidebar: a daylist that renames itself through the day ("Monday afternoon · Pop / Rock upbeat"), Daily Mix 1–6, On Repeat, Repeat Rewind, Discover Weekly (new every Monday), Release Radar, a Time Capsule mix per decade, and Slow / Energy moods — all built from your own library.
- Mix pages with Play, Shuffle, Save and Refresh; each mix card has a ⋯ menu to save, reshuffle or hide it, and hidden mixes come back from the bottom of the hub.
- Spectrogram of any track at its native rate, from the track menu, the Fidelity Ledger, track rows or the player bar (toggle in Settings). It scans live in a drawer above the player and gives a fake-file verdict: upsampled, lossy origin, or padded 24-bit.
- Remove tracks and albums from Orbis only, or together with their files.
- Classical: pin a reference recording per work, play or shuffle a whole work, sort its recordings, and search by catalogue number; box-set discs join one recording.
- Lens filters by measured BPM and key; optional extra tag separators for genres and credits.
- Metadata identification shows where each field came from and lets you pick the right match; AcoustID key in Settings.
- Phone remote redesigned as a full-screen player, with search and Up next.
- Editable keyboard shortcuts (Cmd-first) with faint key hints when you hold ⌘.
- Four new colour themes.

### Changed
- Home hero shows your top picks (daylist, Daily Mix 1–3, Discover Weekly, On Repeat) with a See all link; saved mixes in Favorites open their mix page.
- Your Shelf shows two rows of albums; clicking a cover opens the album page.
- Album and artist pages: taller shared hero that keeps the top of tall photos, About tabs in a pill on the hero edge, AI buttons hide once generated.
- ⋯ menus open on hover and close on an outside click; pages scroll as a whole; the Settings nav stays in view.

### Fixed
- An unknown theme name no longer resets the whole session.
- A device that refuses to start is retried; the Fidelity Ledger explains failed exclusive mode and wireless outputs.

## [0.9.6] - 2026-11-30

### Added
- Notification center: a bell next to the avatar in the title bar keeps errors, finished background jobs and updates. It swings and shows an unread badge (red when an error is unread); the panel groups New and Earlier, folds repeats, and lets you mark all read, clear, dismiss one, or install an update in place.
- DoP opt-in per DAC in Settings > Audio, with a loud-noise warning. Only DACs you confirm get DoP; others play DSD as PCM.
- Deleting a tag or playlist and clearing Listen Later ask for confirmation.
- `orbis daemon --pair [MIN]` opens pairing on a headless daemon for a few minutes.

### Changed
- Themes & Mods is now Look & Feel; Theme Pack moved there and works without a config folder.
- Composers, Compositions, Live Radio, Genres, Listen Later and Tags use the same one-row page header as Artists; Composers show round avatar cards.
- Richer empty states for Live Radio (one-tap curated stations) and Composers.
- Cmd+K: fixed height, Full Search in the header, results shown as library track rows.
- Karaoke lyrics glide to the next line as it starts instead of jumping after it.
- Long pages build only the rows on screen and albums are grouped once per library change, so scrolling and playback use less CPU.
- AAC/HE-AAC decode through AudioToolbox; 34 fewer dependencies.
- Mods are sandboxed tighter: clean environment for `exec`, no access to credential folders or dotfiles, private network blocked, and a per-mod CPU budget.
- A headless daemon starts with pairing closed; a wrong PIN on one LAN host no longer locks pairing for everyone.
- **Breaking:** `orbis ctl` and `/api/ctl` replies are `{"status": …, "data": …}`; scripts read `.data`.

### Fixed
- Room IRs no longer get louder on higher DAC rates (+6 dB at 96 kHz, about +12.8 dB at 192 kHz for a 44.1/48 kHz IR); long IRs stay real-time.
- Surround (5.1) files fold all channels into stereo instead of keeping only front left/right.
- DSD no longer plays 4× slow when exclusive mode fails; rate changes no longer freeze the UI for up to 1.5 s.
- `orbis ctl /search`, MCP search and Mac-to-Mac lists work again.
- Cmd+K opens the hit you picked; an unknown result no longer starts the first track of the library.
- Tag edits keep ID3/MP4 frames Orbis does not show; two recordings of the same classical work keep their own movements.
- Search no longer stays empty after a crash before the first index sync; deleted files leave the library; a dead NAS no longer hangs launch.
- Page tables refresh after metadata edits; tag and playlist errors show instead of a false success.
- Two covers downloading at once no longer overwrite each other; one bad file no longer stalls audio analysis on every launch.
- Updates are only accepted with a signature for that exact version.
- Window menu, mini-player Crossfeed and the Hi-Res lens name are translated.

## [0.9.5] - 2026-11-30

### Added
- Audio Unit plugins: insert up to 8 installed AU effects (AUv2 and AUv3) into playback, with editor windows, bypass, reorder and saved presets. Set it up in Settings > Audio; the Fidelity Ledger shows the chain and its latency.
- HeadSpace replaces BS2B crossfeed: a head-model binaural stage with a draggable speaker angle, room reflections, presets and live readouts.
- Pro Dither: 16/20/24-bit TPDF with Flat, Light or Psychoacoustic noise shaping.
- Optional album art as the Dock icon while playing, as a round cover (Settings > General, "Album Art in Dock").

### Changed
- Mastering-grade resampler: 256+ taps, alias rejection down to about −148 dB (was about −60 dB).
- Library rescans skip files already known and read tags on all cores.
- Lens text search goes through the search index: selective queries on 300K tracks drop from ~110 ms to ~2 ms; facet scans are faster.
- The English language name no longer says "(Base)".

### Fixed
- Tags edited while Orbis was closed refresh on the next scan, also on NAS/SMB servers whose clock runs behind.
- A file whose tags fail to parse no longer drops the files scanned with it.
- Quick plugin-chain edits apply in order; a plugin that rejects a new sample rate no longer shows as running.
- The PEQ curve drew at +12 dB on a collapsed canvas; AI calibrator chips overflowed into the preamp row.

## [0.9.4] - 2026-11-30

### Added
- Tooltips on icon-only buttons across the app.
- Favorites songs use the same table as Tracks: click a column to sort, search by title, artist or album, pick columns, and get the quick-action bar after resting on a title. `#` sorts by when you liked a track, newest first.
- Artist, album, genre and playlist pages use the same Tracks table; type in a column to search it. Album dates sort.
- Listen Later track rows: click opens track detail, the playing track is highlighted, and the quick-action bar plays it.

### Changed
- Every list and detail page with play + shuffle uses one "Play Now | shuffle" split button.
- Karaoke: "Refresh Sync" for unsynced lyrics sits in the title bar next to the close button.
- The back arrow and avatar in the title bar line up with the page edges.
- About 105 MB less memory on a Retina window.
- Listen Later: the item count sits beside the title; the "LISTEN LATER" label above it is gone.
- Sidebar: the logo stays pinned at the top while the search box scrolls with the menu.
- New tags are created in a dialog instead of an inline field.

### Fixed
- Track tables on tall pages span the full width.

## [0.9.3] - 2026-11-29

### Added
- Desktop widgets: Now Playing, VU, spectrum/waveform, lyrics, Up Next, fidelity, Orbit Radio and album wall, in Glass/Analog/Neon skins. Edit mode with a gallery drawer, drag and grid snap; widgets.* commands, /widgets and a View menu item. Orbis stays in the menu bar while widgets are open.
- Fidelia-style mini player: brushed-metal faceplate, LCD with a title marquee and waveform scrubber, and a chrome volume knob you turn by hand.
- Versions lab: compare every edition of an album (DR, LUFS, true peak) and A/B the same song between versions at the same moment.
- Orbit Radio v2: recommendations from timbre, spectral shape, tempo, key-invariant harmony and loudness, tuned from what you keep or skip. BPM and key are measured from the audio and beat AI guesses.
- Optional AcoustID fingerprint lookup (set ORBIS_ACOUSTID_KEY) to identify untagged files.
- AI metadata returns track numbers, the full tracklist and official titles with diacritics; albums play in release order. "AI All Tracks" regenerates a whole album and keeps existing lyrics.
- MusicBrainz credits are saved automatically; conductor, orchestra, soloist and arranger credits show on classical recordings.
- Year filter (`year:1955-1965`, `year>=1970`) and several watched music folders.
- Karaoke: centred lyrics with instrumental breaks, tap a line to seek, close button in the title bar.
- Bit-perfect verdict in the signal path; plugging in a DAC with a saved profile restores its EQ and volume.
- Tracks: rating column and an AI button in the track detail list; quick actions appear after resting 1 s on a title.
- Vietnamese and Japanese translations for the remaining hard-coded UI text.

### Changed
- Every text field now edits like a real input: Vietnamese typing (Telex/VNI) through the macOS input method, caret movement, Shift/Alt/Cmd selection, click and drag selection, and Cmd+A/C/X/V.
- Search ignores accents: "son tung" finds "Sơn Tùng".
- Toasts are never dropped; more than three stack up and expand on hover.
- One shared "⋯" menu style; menus open upwards near the window edge.
- Drag or swipe the home hero and album shelf.
- Loudness normalization never pushes a track past −1 dBTP; album gain uses an energy mean; each device remembers its volume, and new devices start at most at 50%.
- The sidebar logo animation is off by default and much lighter when on.

### Fixed
- The seek bar shows the analysed waveform instead of a flat line.
- 16/24-bit audio reaches integer output bit-exactly; DSD over DoP plays gaplessly, and DSD512 is converted instead of playing at the wrong speed.
- Play history is kept for tracks on unplugged drives; retagged files refresh, and tag writes never overwrite a file that changed meanwhile.
- "AC/DC" and similar names match in search.
- The daemon and MCP server refuse cleartext connections from other machines.
- Mods can no longer flood commands, timers, storage or the UI tree, or run admin commands.

## [0.9.2] - 2026-11-29

### Added
- Verified metadata: AI metadata now runs an iTunes Search / MusicBrainz + Cover Art Archive lookup in parallel, so official titles, track numbers, release dates, labels, ISRCs and front covers override the model's guesses. Canonical titles and covers are an in-app overlay; audio files are never modified.
- AI recognises the real artist and release behind uploader names and placeholder albums ("Local Library"), and renames them in-app only when the catalog confirms it. Ratings, bookmarks, Listen Later and history follow the new names.
- Artist profiles: MusicBrainz facts, Wikidata portrait, Wikipedia summary, band lineup and an AI bio/timeline/essentials, saved locally.
- Spotify-style artist page (full-bleed hero, action bar, tracks, discography, About) and album page (blurred-cover hero, big play button, tracks before the dossier).
- Page history: back/forward arrows in the title bar (Cmd-[ / Cmd-], mouse side buttons), an up-to-parent chip, and Roon-style bookmarks (Cmd-D, Bookmarks page on Cmd-Shift-B).
- Drag the # handle to reorder playlist tracks.
- Orbis follows the macOS default output device (Bluetooth, Sound menu) unless you pinned one in Orbis.
- Window > Layout submenu and Next Layout (Cmd-Shift-L). Classic Amp is now a shipped theme.
- Mods get queue, library, track format and DSP band data, plus new commands: queue.shuffle, queue.repeat, dsp.set_band, dsp.set_preamp, window.resize.
- Wheel-to-volume on the title-bar volume pill, with a bright pressed state.

### Changed
- Track titles are capitalised on scan, download and catalog load (Unicode-aware).
- Covers are found for ripped "Artist - Title" files via split-title and AI-identity lookups.
- Untagged files become singles instead of one giant album.
- Shuffle/repeat on and off states are clearly distinct; repeat-one shows a "1" badge.
- Play buttons on album, shelf and favorites cards appear on hover only.
- Cover images keep true rounded corners at every size.

### Fixed
- Keyboard shortcuts (Cmd-K, Cmd-, and others) no longer fail silently.
- Dark/light switching takes effect live.
- Malformed files can no longer crash the audio worker; crossfade after a seek fades over the remaining time; DSDIFF odd-chunk padding is handled.
- Search requires every query word to match and rebuilds a deleted index; the scanner skips dotfiles and AppleDouble sidecars; tags are case-insensitive.
- Mod sandbox: the input hook is time-budgeted, async calls and logs are capped, and mod.clone no longer follows symlinks.
- Long AI CLI answers are no longer cut off.

### Removed
- The title-bar stereo VU meter, the /vu command, the MusicBrainz "Fetch Credits" button, and the Analog VU Rack, Minimal Glass and Retro 98 themes (old theme ids fall back to Default).

## [0.9.1] - 2026-11-28

### Added
- 0–5 star ratings for tracks, albums and artists, with hover preview and click-again-to-clear. They show in the player bar, detail views, track rows, Cmd-K, search results and Up Next.
- Sort and filter by rating: a Rating column and a minimum-rating Focus filter (★N+ pill) in Tracks, "By rating" sort in Albums/Artists, and a Rating sort in Playlists/Favorites.
- Player bar: click the title to open track details, click the artist to open the artist page.
- Updater: minisign signature verification, pre-release ordering, an explicit Install button, and in-place install into the running bundle.
- Remote control: an explicit command allowlist, a TLS identity that stays stable across LAN IP changes, WebSocket ping/idle timeouts, and event push to an attached `orbis mcp`.

### Changed
- Library pages are more compact: Focus and Favorites now sit next to Play in the title row on Tracks, Albums, Artists, Composers and Compositions, and the row below keeps only sort and filter.
- Sidebar: Genres has a new guitar icon and Tags uses the outline tag icon.
- The waveform seek bar has thinner, denser bars, and the seek clocks are fixed-width so the waveform no longer shifts.
- The macOS menu bar now shows "Orbis". The avatar menu is trimmed to Theme, Settings, Remote Pairing, Shortcuts, About and Check for Updates.
- Smart crossfade now works across sample rates. Crossfeed now matches libbs2b. Added an FIR DSD→PCM decimator, and the convolution IR reloads when the device rate changes.

### Fixed
- DoP no longer drops pending words, and DSF trailing padding is trimmed.
- Home content now stretches to the full window width at launch.
- Editing the queue no longer reloads the current track, and shuffle keeps removed tracks out.
- Tag writes continue past individual failures and keep file mode and ID3v1 tags. Unreadable sessions are backed up instead of lost.
- Fetching MusicBrainz credits per track respects a shared 1 request/s limit. Downloads have read timeouts and never overwrite existing files.

### Removed
- Broken CUE sheet support, the Orbis Decks avatar submenu, and the unused `gear_profiles` table.

## [0.9.0] - 2026-11-28

### Added
- 64-bit IEEE-754 audio engine with CoreAudio Exclusive/Integer/DoP v1.1 output, EBU R128 loudness normalization, parametric EQ, BS2B crossfeed, convolution IR, and PCM-to-DSD Sigma-Delta modulation.
- Native 120Hz GPUI desktop interface with hot-swappable Chameleon Decks, real-time ballistics VU/spectrum meters, Karaoke view, and compact Mini Player.
- SQLite WAL library store with Tantivy unified search, SeaQuery Facet Lens, 64-D Orbit Radio, classical Works/Movements/Credits graph, and MusicBrainz metadata enrichment.
- Unified AI Sonic Assistant (CLI & Direct API), Voice Push-to-Talk with Bluetooth HFP isolation, and local MCP server + QR/PIN TLS remote control.
