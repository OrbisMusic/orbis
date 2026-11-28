# Changelog

All notable changes to Orbis Music are documented in this file.
Update the top version heading here (`## [X.Y.Z] - YYYY-MM-DD`) to update the version across the app, CLI, macOS bundle, and update checker automatically.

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
