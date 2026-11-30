# DJ analysis features and discovery/stats/social features: what Orbis Music could borrow

Context: Orbis Music is a native single-Mac audiophile player with a local library. It already has EBU R128 LUFS, 256-band waveforms, 64-D log-mel vectors (Orbit Radio similarity), an MCP/AI assistant, and a local-first/offline approach. Its crates mix Apache-2.0 and GPL-3.0. Research date: 2026-11-30.

## (A) Which DJ analysis features matter, which carry over to listeners, and which open-source libraries implement key/BPM detection (with licenses)?

### Takeaway
The core DJ analysis set is the same across Mixxx, Rekordbox and Mixed In Key: BPM plus beatgrid, musical key (in Camelot or similar notation), an energy rating, intro/outro cues, frequency-colored waveforms and phrase detection. Four of these carry over well to a listener player: Camelot-aware "harmonic" ordering for shuffle and radio, energy-curve playlists, a frequency-colored seekbar, and intro/outro-aware crossfades. Most mature key/BPM libraries are GPL-family (libKeyFinder GPL-3.0+, aubio GPL-3.0, qm-dsp GPL, Essentia AGPL-3.0). That fits Orbis's GPL-3.0 crates but not its Apache-2.0 crates. A permissive Rust option exists (stratum-dsp, MIT OR Apache-2.0), but it is young.

### Cited Findings

**Key detection and Camelot / harmonic mixing**
- Mixed In Key labels keys in Camelot notation (number plus letter; A = minor, B = major). Compatible next tracks are the same key, one number up or down, or the matching A/B position (from 8A: 8A, 7A, 9A or 8B) — [Mixed In Key: how to use the Camelot wheel](https://mixedinkey.com/workflows/how-to-use-the-camelot-wheel/)
- "Energy Boost" is a +2 move on the wheel (e.g. 8A to 10A) meant to give a quick lift in a set — [Mixed In Key: change energy with Camelot wheel](https://mixedinkey.com/workflows/change-energy-with-camelot-wheel/)
- The vendor itself says the wheel is a starting point, not a guarantee. BPM, energy, groove, vocals and arrangement also decide whether two tracks blend — [Mixed In Key: build a harmonic DJ set](https://mixedinkey.com/workflows/build-a-harmonic-dj-set/)
- The Camelot system is based on the circle of fifths — [Wikipedia: Harmonic mixing](https://en.wikipedia.org/wiki/Harmonic_mixing)
- Mixed In Key rates every track with an Energy Level from 1 to 10. This is a vendor feature, and the algorithm is proprietary — [Mixed In Key](https://mixedinkey.com/workflows/build-a-harmonic-dj-set/)
- Mixxx detects key automatically, shows it in the library and decks, and lets users choose the key notation in preferences. Key lock keeps the key fixed when tempo changes — [Mixxx manual 2.6: DJing with Mixxx](https://manual.mixxx.org/2.6/en/chapters/djing_with_mixxx)
- Mixxx 2.3 (2021, older info) added KeyFinder as an alternative to the Queen Mary (QM-DSP) key analyzer. Developers called it more accurate but slower, and QM stayed the default at the time — [Mixxx news: New in 2.3: KeyFinder support](https://mixxx.org/news/2021-04-08-new-in-2-3-keyfinder)
- The Mixxx 2.5 manual has a "Fast Analysis" option that detects key from only the first minute of audio. The default analyzes the whole track — [Mixxx manual 2.5: Key Detection](https://manual.mixxx.org/2.5/ru/chapters/preferences/key_detection)

**BPM, beatgrid and sync**
- Mixxx auto-sync needs an accurate BPM and a correct beatgrid on both tracks. Quantize aligns beats as well as tempo. A "Reanalyze (variable BPM)" command builds variable-tempo grids — [Mixxx manual 2.6](https://manual.mixxx.org/2.6/en/chapters/djing_with_mixxx)

**Intro/outro cues and Auto DJ (the closest DJ feature to a listener feature)**
- The Mixxx analyzer sets intro start at the first sound and outro end at the last sound, using a -60 dBFS threshold. Users set intro end and outro start by hand — [Mixxx manual 2.6](https://manual.mixxx.org/2.6/en/chapters/djing_with_mixxx)
- Auto DJ modes include "Full Intro + Outro" (the default; section ends line up), "Fade At Outro Start", "Full Track" and "Skip Silence" (trims audio below -60 dBFS at the start and end). The crossfade length is the shorter of the outro and the next track's intro — [Mixxx manual 2.6](https://manual.mixxx.org/2.6/en/chapters/djing_with_mixxx)
- Mixxx says Auto DJ ignores volume, frequency content and rhythm. It is meant to give a DJ a break, not replace one — [Mixxx manual 2.6](https://manual.mixxx.org/2.6/en/chapters/djing_with_mixxx)

**Waveform coloring and phrase analysis**
- On supported CDJs (CDJ-3000, CDJ-3000X and others), Rekordbox offers three waveform color modes: BLUE, RGB and 3Band — [rekordbox FAQ v6](https://rekordbox.com/en/support/faq/v6/)
- The Rekordbox feature page describes frequency coloring as high frequencies in white and low frequencies in blue (likely the classic BLUE mode). It also detects phrases and shows them under the overall waveform, and users can edit them — [rekordbox DJing features](https://rekordbox.com/en/feature/djing/)
- In Rekordbox the analysis items can be chosen: BPM/Grid, KEY, Phrase and Vocal — [rekordbox 5.5 manual (Scribd copy)](https://www.scribd.com/document/477571145/rekordbox5-5-0-manual-EN-pdf)
- Users say 3-band waveforms help them spot kicks, vocals and breakdowns. A librosa thread asks how to reproduce the Rekordbox/Engine DJ 3-band look, which suggests the exact method is not public — [librosa Google Group](https://groups.google.com/g/librosa/c/JmcEMvMZKK4); [Algoriddim community: 3-Band Waveform Mode](https://community.algoriddim.com/t/3-band-waveform-mode/42714)
- A forum user calls phrase detection "highly error prone" and says it often needs manual edits. This is an opinion — [VirtualDJ forum: Phrase Analysis](https://virtualdj.com/forums/257055/Wishes_and_new_features/Phrase_Analysis.html)

**A listener-player precedent (Plexamp)**
- Plex users say Plexamp's loudness leveling (separate from its "sonic analysis") is something other Plex clients cannot do. Its Soundprint visualizer shows the average loudness of about 50 segments of a track — [Plex forum: Sonic Analysis, do folks bother with it?](https://forums.plex.tv/t/sonic-analysis-do-folks-bother-with-it/937638/4)
- Plex "Super Sonic" uses a neural network to map the library and build playlists of tracks that sound similar. It needs Plex Pass — [Techaeris](https://techaeris.com/?p=195612)
- One user reports that tracks not yet analyzed sound louder than analyzed ones. Inconsistent coverage is a visible UX bug — [Plex forum](https://forums.plex.tv/t/sonic-analysis-do-folks-bother-with-it/937638/4)

**Open-source key/BPM libraries and licenses**
- **libKeyFinder** (C++11, key detection): GPL-3.0-or-later. Written by Ibrahim Sha'ath in 2011. Mixxx has maintained it since 2020 and ships it from Mixxx 2.3 on. The latest packaged version seen is 2.2.8 — [GitHub mixxxdj/libkeyfinder](https://www.github.com/mixxxdj/libkeyfinder); [FreeBSD pkg-descr](https://cgit-dev.freebsd.org/ports/plain/audio/libkeyfinder/pkg-descr); [FreshPorts](https://freshports.org/audio/libkeyfinder/)
- **qm-dsp** (Queen Mary C4DM; key, tempo and beat tracking, including the Bar and Beat Tracker): GPL, with a proprietary license available from QM Innovation. It is also embedded in Ardour and Zrythm — [GitHub c4dm/qm-dsp](https://github.com/c4dm/qm-dsp); [QMUL shop: Bar and Beat Tracker](https://eshop.qmul.ac.uk/product-catalogue/special-offers/special-offers/qm-bar-and-beat-tracker)
- An old Mixxx development thread shows Mixxx loading the `qm-tempotracker` beat plugin. Whether current Mixxx still uses it was not confirmed — [Launchpad merge proposal](https://code.qastaging.launchpad.net/~mixxxcontributors/mixxx/features_vamp/+merge/58803)
- **aubio** (onset, pitch, beat, tempo; has a CLI with `tempo`/`beat`/`onset`): GNU GPL (GPL-3.0-or-later per packages). The site states "aubio is not MIT or BSD licensed" and offers commercial licensing on request — [aubio.org](https://aubio.org/); [Arch man page](https://man.archlinux.org/man/extra/aubio/aubio.1.en)
- **Essentia** (MTG/UPF; key and scale, BPM, rhythm, tonal and high-level descriptors): the library is AGPL-3.0, with a proprietary license on request. Its pretrained models are under CC BY-NC-ND 4.0 (non-commercial), and TempoCNN models derive from AGPL work. One Essentia API page instead says CC BY-NC-SA 4.0, which conflicts — [Essentia licensing](https://essentia.upf.edu/licensing_information.html); [Essentia models LICENSE](https://essentia.upf.edu/models/LICENSE); [Essentia API](https://essentia.upf.edu/api/)
- **stratum-dsp 1.0.0** (Rust; BPM, key and beat tracking; key from chroma plus Krumhansl-Kessler templates): MIT OR Apache-2.0 — [docs.rs stratum-dsp](https://docs.rs/crate/stratum-dsp/latest/source/README.md)
- **libkeyfinder-sys** provides Rust bindings to libKeyFinder, so the GPL-3.0+ of the C++ library applies — [docs.rs libkeyfinder-sys](https://docs.rs/crate/libkeyfinder-sys/latest/source/src/lib.rs)
- Other Rust options I did not verify: ferrous-waves (listed as MIT), bpm-finder-tools (MIT, BPM only), beat-this, oximedia-mir — [ecosyste.ms ferrous-waves](https://awesome.ecosyste.ms/projects/github.com%2Fwillibrandon%2Fferrous-waves); [docs.rs bpm-finder-tools](https://docs.rs/crate/bpm-finder-tools/0.1.0); [docs.rs beat-this](https://docs.rs/crate/beat-this/0.3.0)

### Inferences
- **Harmonic shuffle / harmonic Orbit Radio** (strong fit). Re-rank Orbit Radio's log-mel nearest neighbors so the next track is Camelot-compatible (same, ±1, or relative major/minor) and within about ±6% BPM. This adds a cheap key/BPM filter on top of existing similarity. Treat it as a soft preference, since even Mixed In Key says the wheel is not a guarantee.
- **Energy-curve playlists** (strong fit). Orbis already has the inputs for a proxy energy score: integrated LUFS, loudness range, short-term loudness, spectral centroid/flux from the 256 bands, and onset density. "Warm-up → peak → cool-down" or "wind down for sleep" playlists, built by the AI assistant over MCP, would be distinctive. This is an inference. Mixed In Key's energy algorithm is proprietary and has no open equivalent.
- **Frequency-colored waveform seekbar** (strong fit, cheap). The 256-band waveform data already exists. Grouping it into low/mid/high bands and mapping them to RGB copies Rekordbox's RGB/3Band look with no new analysis.
- **Intro/outro-aware gapless crossfade** (good fit, carefully). Mixxx's approach (detect first/last sound at -60 dBFS, crossfade over the shorter of outro and next intro) fits a "Skip silence / smart crossfade" option. It must stay off by default and never apply within albums. Audiophile users value gapless, bit-perfect album playback.
- **Auto-gain** is already covered by R128. The Plexamp anecdote shows the trap: tracks without analysis sound louder. Orbis should show analysis coverage or hold back gain-normalized playback until a track is analyzed.
- **Poor fit**: beatgrids, sync, quantize, hot cues, phrase editing and stems are performance tools. Phrase detection is error-prone even in Rekordbox. A listener app gets little from them beyond an optional "skip to chorus" experiment.
- **License routing**: put key/BPM in a GPL-3.0 crate if using libKeyFinder, qm-dsp or aubio (all GPL-compatible with GPL-3.0). Avoid Essentia: AGPL is GPL-3.0-compatible, but its non-commercial model licenses are a problem. Use stratum-dsp if the analysis must sit in an Apache-2.0 crate.

### Gaps
- I did not verify the Mixxx codebase license (believed to be GPL-2.0-or-later) or which beat tracker current Mixxx 2.5/2.6 uses. Check the mixxxdj/mixxx COPYING file and the src/analyzer sources.
- I did not verify the exact qm-dsp GPL version (v2-or-later vs v3).
- I found no independent accuracy benchmark comparing libKeyFinder, qm-dsp, Essentia and stratum-dsp. The "more accurate but slower" claim about KeyFinder comes from Mixxx itself (2021).
- I did not research Serato's and Traktor's own analysis features (Serato key detection, Traktor's "Flexible Beatgrid" and stems). No time.
- I found no Reddit evidence (r/DJs, r/Mixxx) measuring how much DJs love these features. The evidence above is vendor docs plus forum anecdotes.

## (B) Which discovery/stats/social features drive engagement, what do users love, and what privacy concerns exist?

### Takeaway
Year-end recaps are the biggest engagement lever in music apps. Spotify Wrapped 2025 reached about 200M engaged users and 500M+ shares in its first day, and Apple, Deezer and SoundCloud all copy the format. Apple Music Replay 2025 added narrative categories (Discovery, Loyalty, Comebacks) on top of plain counts. ListenBrainz deliberately moved its Year in Music toward "longevity and data", meaning a multi-year browsable archive, instead of a one-off copy of Wrapped. Spotify's always-on features (AI DJ with voice requests, daylist, Smart Shuffle) get mixed reactions: Smart Shuffle in particular draws complaints, and Spotify added a way to turn it off plus a "Fewer Repeats" mode. Privacy criticism centers on server-side tracking, location data and AI use. A local-first player can offer the fun without that cost.

### Cited Findings

**Spotify Wrapped (2025)**
- Wrapped 2025 reached about 200M engaged users in roughly the first 24 hours, 19% ahead of 2024's pace. In 2024 it took 62 hours to reach the same mark. It also drew 500M+ shares on day one, up 41% — [Music Week](https://www.musicweek.com/digital/read/spotify-wrapped-2025-was-biggest-ever-with-200-million-engaged-users/093178); [IBTimes](https://www.ibtimes.com/record-breaking-spotify-wrapped-2025-sees-200m-engage-500m-shares-day-3792059)
- New in 2025: Listening Age, Clubs, and Wrapped Party (a multiplayer game). Top Genres and Top Albums came back after complaints about 2024 — [Rolling Stone AU](https://au.rollingstone.com/music/music-news/spotify-wrapped-2025-success-87960/); [Fast Company](https://www.fastcompany.com/91454685/spotify-wrapped-2025-eagerly-checking-your-listening-age-everyone-else-is-too)
- Wrapped 2024 engaged 245M users in total. Daniel Ek called Wrapped a "huge driver behind our MAU and subscriber growth" — [Rolling Stone AU](https://au.rollingstone.com/music/music-news/spotify-wrapped-2025-success-87960/)
- Deezer ("My Deezer Year") and SoundCloud ("Playback") ran their own Wrapped-style recaps in 2025 — [TechCrunch](https://techcrunch.com/2025/12/01/deezer-rolls-out-my-deezer-year-2025-its-spotify-wrapped-clone/); [SoundCloud community](https://community.soundcloud.com/playbook-articles/2025-playback-the-year-you-shaped-the-sound)

**Spotify DJ, daylist, Smart Shuffle and Blend**
- In 2025 the AI DJ began taking requests by voice or text, in English (DJ X) and Spanish (DJ Livi). Spotify says DJ listening rose after voice requests launched — [Spotify Newsroom: 25 ways Spotify leveled up your listening in 2025](https://newsroom.spotify.com/2025/12/29/year-in-features/)
- daylist refreshes several times a day, is available on Free and Premium, and expanded to more languages (Arabic, Catalan, French, German, Japanese, Korean and others) — [Yahoo Tech](https://tech.yahoo.com/general/articles/spotify-expands-daylist-playlist-feature-114030382.html)
- Premium users can turn off Smart Shuffle. Spotify added a "Fewer Repeats" shuffle and kept "Standard Shuffle". Users can also tap a song to play it next without reshuffling — [Spotify Newsroom: smart shuffle](https://newsroom.spotify.com/tag/smart-shuffle)
- A TechRadar reviewer lists Smart Shuffle among their most disliked features and says it sometimes turns on unexpectedly — [TechRadar](https://www.techradar.com/audio/spotify/im-a-spotify-obsessive-these-are-my-5-favorite-new-features-its-launched-in-2025-so-far)
- Blend is presented as a social listening feature that merges friends' tastes into one playlist. I found no 2025 change — [Spotify Newsroom: blend](https://newsroom.spotify.com/tag/blend)

**Apple Music Replay (2025)**
- Replay 2025 (released December 2, 2025) added Discovery (new artists this year), Loyalty (artists you return to year after year) and Comebacks (artists back in rotation). It kept total minutes, artist count, longest artist streak and top genres. It lives in the Home tab — [TechCrunch](https://techcrunch.com/2025/12/02/apple-musics-replay-2025-is-here); [MacRumors](https://www.macrumors.com/2025/12/02/apple-music-replay-2025-fully-available/)
- Apple also runs a Replay playlist that updates through the year (the "Replay 2025" playlist arrived in February 2025) and monthly Replay — [MacRumors Feb 2025](https://www.macrumors.com/2025/02/03/apple-music-replay-2025-now-available/); [BGR](https://bgr.com/tech/apple-music-monthly-replay-2025-is-now-available)

**ListenBrainz**
- Year in Music 2025 (blog post, January 2, 2026) became a single system and page for all years, lets users browse through the years, and offers "a richer selection of data". Older YiM pages moved to an "Archived" section. MetaBrainz says it decided to "stop copying Spotify" because its users care more about "longevity and sweet sweet data over one-off hype". It reposts users' YiM on Bluesky and Mastodon under #yearinmusic. Users can import 2025 Spotify/Last.fm history, and reports were regenerated at the end of January — [MetaBrainz blog](https://blog.metabrainz.org/2026/01/02/year-in-music-2025-new-and-improved/)
- The submit-listens API (`POST /1/submit-listens`) uses a user token (`Authorization: Token <token>`) from listenbrainz.org/settings and supports `playing_now`. Limits: 1000 listens per request, 10,240 bytes per listen. Timestamps are UTC epoch. A listen should be submitted after half the track or 4 minutes, whichever is lower — [ListenBrainz API docs](https://listenbrainz.readthedocs.io/en/latest/users/api/core.html)

**Last.fm**
- Scrobble rule: the track must be longer than 30 seconds and played for at least half its duration or 4 minutes, whichever comes first — [Last.fm Scrobbling 2.0 docs](https://www.last.fm/api/scrobbling); confirmed by [Sonos support](https://support.sonos.com/s/article/803)
- When duration is unknown, Web Scrobbler falls back to scrobbling after 30 seconds. This is client-specific, not a Last.fm rule — [Web Scrobbler discussion](https://www.github.com/web-scrobbler/web-scrobbler/discussions/3447)
- Self-hosted scrobble servers exist. Maloja exposes its own scrobble API — [Maloja API.md](https://github.com/krateng/maloja/blob/master/API.md)

**Stats.fm / Spotistats**
- Stats.fm offers lifetime streaming history for songs, artists and albums, audio attributes and "top listeners". Some features need a one-time import of the user's lifetime history. There is a separate Apple Music version with friend comparison and history sync — [App Store: stats.fm for Spotify](https://apps.apple.com/app/1526912392); [App Store: stats.fm for Apple Music](https://apps.apple.com/us/app/id6746327242)
- The lifetime import depends on Spotify's GDPR export, which includes "extended streaming history for the life of your account" — [Spotify GDPR Article 15](https://www.spotify.com/legal/gdpr-article-15-information)
- The stats.fm Apple Music listing says "Your data stays yours; we never share without your permission". Its App Store privacy label still lists contact info, identifiers, usage data and search history — [App Store: stats.fm for Apple Music](https://apps.apple.com/us/app/id6746327242)

**Privacy concerns**
- TechRadar says Spotify's tracking has become "increasingly more accurate – and invasive" through AI, and that its October 2024 privacy policy does not explain how AI models handle user data — [TechRadar](https://techradar.com/computing/cyber-security/spotify-wrapped-is-a-privacy-pitfall-but-we-continue-loving-it-regardless)
- Spotify records location. Private listening mode hides activity from followers but not from Spotify — [Tom's Guide](https://tomsguide.com/computing/online-security/spotify-wrapped-sees-every-breath-you-take-the-privacy-issues-behind-music-personalization)
- Researchers describe a "privacy paradox": Wrapped normalizes constant tracking, yet people share it widely — [Northeastern D'Amore-McKim](https://damore-mckim.northeastern.edu/news/spotify-wrapped-data-sharing-feels-so-right/); [KPBS/NPR](https://www.kpbs.org/news/2023/12/08/why-your-brain-finds-spotify-wrapped-so-irresistible) (2023, older)
- Proton (which sells privacy alternatives, so it has a bias) argues users never explicitly agreed to Wrapped's data use — [Proton](https://proton.me/business/blog/spotify-wrapped-alternatives)

### Inferences
**What fits a local-first, offline, privacy-respecting Mac player:**
- **Local "Orbis Replay"** (strong fit, highest leverage). Orbis already logs plays locally, so it can generate an on-device year-end and monthly recap: minutes, top tracks/albums/artists, streaks, and Apple-style Discovery/Loyalty/Comebacks. It can add audiophile-only angles nobody else can offer: the share of hi-res/DSD listening, the average LUFS of your year, your "loudest" and most dynamic album, and an energy/key fingerprint of your taste. Like ListenBrainz, it should be a browsable multi-year archive (local data never expires) rather than a one-off. A share card exported as an image keeps sharing in the user's control.
- **Always-on stats page** (strong fit). This is the stats.fm value (lifetime history, charts by period) with no import step, because the data is already local. Optionally import Spotify/Last.fm/ListenBrainz exports so history starts before Orbis.
- **Optional scrobbling to ListenBrainz and/or Last.fm** (strong fit, off by default). Follow the shared rule (track over 30 s; played half or 4 min, whichever is first), send `playing_now`, and queue offline with batched submits (ListenBrainz accepts up to 1000 per request). Allowing a custom endpoint would let Maloja and self-hosted ListenBrainz users point Orbis at their own server. ListenBrainz's open-source ethos suits Orbis better than Last.fm.
- **daylist-style time-of-day mixes** (good fit, local). Group local play history by hour and weekday, intersect with log-mel similarity and energy, and let the MCP assistant name the mix. No server needed.
- **DJ-style AI host** (partial fit). Orbis's MCP assistant can already take "play something mellower" text/voice requests. Spotify's data (DJ use rose after voice requests) suggests natural-language steering is the valued part, not a synthetic voice.
- **Smart Shuffle lesson**. Users dislike unrequested behavior changes. Any Orbis "smart" or harmonic shuffle should be an explicit, easy-to-switch-off mode, never a silent default, and should offer a "fewer repeats" option.
- **Poor fit**: Blend and Clubs need a social graph or server, against single-Mac local-first. The closest substitute is exporting or importing a taste profile file, which is speculative.

### Gaps
- I did not retrieve Last.fm API authentication details for desktop apps (fetch failed). The general shape is session-key auth via api_key/secret, from background knowledge, so verify before implementing.
- I did not confirm ListenBrainz's `additional_info` fields (e.g. `media_player`, `recording_mbid`, `duration_ms`), the `single`/`import` listen types, or the CC0 data license on the fetched page. Check the ListenBrainz JSON docs.
- I found no independent user-satisfaction surveys for DJ, daylist or Blend. The evidence is Spotify's own claims plus reviewer opinions.
- I did not retrieve the stats.fm privacy policy.
- I found no Reddit threads (r/lastfm, r/truespotify, r/ListenBrainz) in this pass. Sentiment comes from press and forums.
- An InfoQ piece (April 2026) on Spotify Wrapped privacy engineering exists, but the fetch was blocked (HTTP 405), so its contents are unknown — [InfoQ](https://infoq.com/news/2026/04/spotify-wrapped-privacy)
