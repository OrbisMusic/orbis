# Changelog

All notable changes to Orbis Music are documented in this file.
Update the top version heading here (`## [X.Y.Z] - YYYY-MM-DD`) to update the version across the app, CLI, macOS bundle, and update checker automatically.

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
