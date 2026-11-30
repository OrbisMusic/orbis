# Signature software/UX features of audiophile network-streamer ecosystems (Euphony, Innuos Sense, Lumin, BluOS, Sonos, Linn, mconnect) and what Orbis Music could borrow

Research date: 2026-11-30. Note: source depth is uneven. Innuos has rich 2025 release notes. Lumin, BluOS and Linn coverage relies mostly on manufacturer pages, support forums and hardware reviews. I did not find recent (2024–2026) in-depth software reviews from Darko.Audio, ASR or Stereophile for these apps.

## Q1. What are each ecosystem's signature software features, and why do users love them?

### Takeaway
Innuos Sense is the most feature-rich and "Roon-like" free app. Its strengths are a unified local plus streaming library, deep classical metadata, SmartQ autoplay, presets and in-memory playback caching. Euphony's signature is server-side processing: Mozzaik PCM-to-DSD upsampling, RAM playback and system telemetry. Lumin's signature is fast, cached, art-first browsing with flexible sorting and a "Now, Next or Later" playlist model. BluOS is known for presets, tone controls and Dirac filter presets. Sonos is known for Trueplay room tuning. Linn is known for Space Optimisation room correction, which uses a model rather than a microphone.

### Cited Findings

**Innuos Sense (Innuos servers/streamers; Sense 3.x, 2025)**
- One searchable, browsable library merges music on the Innuos server or a NAS with streaming services (Qobuz, TIDAL, Deezer, HighResAudio, IDAGIO). It also supports Qobuz/TIDAL/Spotify Connect and AirPlay 2 — [Innuos Sense page](https://innuos.com/sense/)
- Classical music is organised by composer, work, movement, conductor, orchestra and soloist. The app also has artist bios, discographies, related artists and album details, plus "advanced filters" — [Innuos Sense page](https://innuos.com/sense/)
- The page lists "caching for in-memory playback", AudioCore and a real-time kernel — [Innuos Sense page](https://innuos.com/sense/)
- Library management lives inside the player app: CD ripping, Qobuz downloads, metadata editing, file management and backups — [Innuos Sense page](https://innuos.com/sense/)
- The Now Playing screen can be cast to Chromecast or Android TV, effectively a "now playing on the TV" display — [Innuos Sense page](https://innuos.com/sense/)
- Radio: easy preset creation, FLAC streams such as Radio Paradise, and podcast following — [Innuos Sense page](https://innuos.com/sense/)
- **SmartQ (Sense 3.3, May 2025):** when the queue ends, the app adds 5 relevant tracks at a time. It keeps going until the user picks music, pauses or clears the queue. A slider weights picks toward "your library ↔ new discoveries ↔ balance". Sources are local files plus TIDAL/Qobuz, and a Now Playing icon shows when SmartQ is adding tracks — [InnSights Sense 3.3 Part 1](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-3-part-1.474)
- Forum users describe SmartQ as autoplay rather than Tidal-style artist radio. One beta tester said the added tracks were only 30-second samples — [Innuos community SmartQ thread](https://community.innuos.com/threads/smartq.296) (as summarized by search; not verified line by line)
- Sense 3.3 also added Spotify Connect, Qobuz Connect and a Presets feature/widget — [InnSights Sense 3.3 Part 1](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-3-part-1.474); [Sense 3.3 beta thread](https://community.innuos.com/threads/sense-3-3-beta-testing.445)
- **Sense 3.4 (Dec 2025) playlist power features:**
  - Sort by added date, title, album, artist (ignoring a leading "The"), year, or "Index", which restores the custom order
  - Search within a playlist
  - Multi-select, then: start a Mix, play next, add to queue, move to top or bottom, delete, or move/copy to another playlist
  - A positional "MOVE" editor
  - These features do not work on synced TIDAL/Qobuz playlists

  — [InnSights Sense 3.4](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-4.674)
- Sense 3.0 added TIDAL Connect, hidden playlists, extra playlist sorting and playlist filters — [Sense 3.0 release thread](https://community.innuos.com/threads/sense-release-3-0-0.104) (via search summary)
- [OLDER, 2021] The Ear wrote that Sense is "closer to Roon than any other control app" they had seen, and free. Search filters can combine terms such as genre and year. Search results put your own library above matches from streaming services. From a radio track, you can search Qobuz for the song playing. You can build a playlist from recently played tracks — [The Ear, Innuos 2.0, Jul 2021](https://the-ear.net/feature/innuos-20/)
- App Store rating is 3.1/5 from 34 ratings. Reviewers praise the layout but call the app "not perfect" — [App Store](https://apps.apple.com/us/app/-/id1561035542). One AudiogoN user preferred Sense's sound over Roon — [AudiogoN](https://forum.audiogon.com/posts/2258641)

**Euphony Stylus OS (Summus server / Endpoint)**
- Stylus 4.0 (RC24, reviewed Dec 2024):
  - Redesigned GUI. The reviewer called it "a modern work of digital art" and "an absolute dream to use"
  - An Audio Output panel handles DAC selection and Mozzaik upsampling
  - Two modes: "Bit Perfect" and "Upsample to DSD"
  - A checkbox skips native DSD files during upsampling, which the reviewer called "miraculous" for workflow
  - CPU temperature and CPU/memory use are visible
  - An "Expert Settings" area for fine tuning
  - On-screen display of the DSD rate of the playing file

  — [Positive Feedback, Stylus OS, Dec 2024](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-stylus-os/)
- The Mozzaik upsampler converts PCM to DSD64 — [Positive Feedback](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-stylus-os/). Hi-Fi+ reports DSD up to 256 and PCM up to 768 kHz — [Hi-Fi+ Summus 2C/4C](https://hifiplus.com/articles/euphony-summus-2c-and-4c/). The two sources conflict on supported rates, which probably differ by version and hardware. A planned "Streamverter" would go to DSD128 — [Positive Feedback](https://positive-feedback.com/?p=112809) (search snippet)
- RAM playback: in Stylus, "the entire album is loaded into and played from RAM". There is also a "ramroot" mode in which the OS itself runs from memory — [Positive Feedback Summus review](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-summus/) (search snippet; page not fetched)
- The Summus can act as a Roon Core with Stylus as the endpoint, so Roon and native modes coexist — [Positive Feedback](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-stylus-os/)

**Lumin app (Lumin streamers; also runs on Apple Silicon Macs)**
- Three view modes: Artwork, Song Grouping and Heading. Artwork scales with pinch-to-zoom. Sort by track title, album, artist, composer (optional), genre, date recorded, or date added. "Traditional UPnP browsing" is optional — [Lumin app page](https://www.luminmusic.com/lumin-app.html)
- Library search has two modes, "Filter" and "Find", plus TIDAL/Qobuz/KKBox catalogue search — [Lumin app page](https://www.luminmusic.com/lumin-app.html)
- Playlist and queue:
  - One playlist works as the queue, up to 2,000 tracks, with optional album grouping
  - Add items "Now, Next or Later"
  - Drag to reorder, swipe to delete, edit by track or whole album
  - A "jump to playing track" button
  - Saved playlists sync through iCloud, and TIDAL/Qobuz items can be saved back to those accounts

  — [Lumin app page](https://www.luminmusic.com/lumin-app.html)
- A setting removes duplicate entries from the playlist. Opening a saved playlist overwrites the current one — [Lumin manual: playlist](https://luminmusic.com/manual/app-playlist.html) (search snippet)
- Now Playing: full-screen artwork, a "minimal artwork" option and a volume ring. It shows codec, sample rate, bit rate and data rate. Five themes: Light, Dark, Black, White and Amber — [Lumin app page](https://www.luminmusic.com/lumin-app.html)
- Cache: art and metadata are cached on the device after the first library read, and later only new albums are scanned. The reviewer called this "a crucial technology" for smooth performance. The app also offers per-format resampling with "exceptionally granular control" (44.1–384 kHz) — [HiFi Report](https://www.hifireport.com/lumin-app-music-streaming-interface-review/). The article's date is unclear: the fetch showed screenshots of a 2016 app version, while the search snippet dated it April 2025. Treat it as possibly old.
- Volume: by default, Leedh Processing digital volume is used when volume is below 100. A "Max Volume %" cap exists — [Lumin manual](https://www.luminmusic.com/manual/app-general-settings.html) (search snippet)
- HiFi News called the Lumin App "impressively in-depth and well-designed" — [HiFi News, Lumin D3](https://hifinews.com/content/lumin-d3-network-attached-dac-lumin-app)

**BluOS (Bluesound / NAD)**
- Players have bass and treble tone controls with "Reset All" to 0 dB. These are disabled when an external MQA DAC is enabled — [BluOS support](https://support.bluos.net/hc/en-us/articles/360000303168)
- NAD amps can store multiple Dirac filters for different listening positions or room conditions and switch between them in the BluOS Controller. Dirac Live Bass Control arrived on the M10/M33/C 658 in May 2026 (BluOS 4.16.6+, paid licence) — [Dirac press](https://www.dirac.com/press/NAD-BassControl); [NAD news](https://nadelectronics.com/blogs/news/nad-electronics-brings-dirac-live-bass-control-to-select-bluos-streaming-amplifiers)
- BluOS 4.0 (2023) was billed as a cleaner layout with easier navigation and customization — [HomeTheaterHifi](https://hometheaterhifi.com/press-releases/bluos-announces-4-0-mobile-application-update/). Release notes show the Home screen showing presets (fixed in 4.6.1). The option to switch back to the 3.20 UI was discontinued — [BluOS Android release notes](https://support.bluos.net/hc/en-us/articles/18663655952279-Android-BluOS-Controller-App-4-16-1-and-previous-versions)

**Sonos**
- Trueplay: the speaker plays tones and sweeps while the user waves an iPhone around the room. The result is stored on the speaker, so a borrowed iPhone is enough. Sonos measures every iOS device model to build a mic calibration curve. Android is unsupported because mic variance is too high — [How-To Geek](https://www.howtogeek.com/885245/what-is-sonos-trueplay/); [What Hi-Fi](https://www.whathifi.com/advice/sonos-trueplay-what-it-how-can-you-use-it); [Sonos FAQ](https://faq.sonos.com/tunetrueplay)
- Era 100/300 support "quick" and "advanced" tuning — [Sonos FAQ](https://faq.sonos.com/tunetrueplay)
- Reviewers say Trueplay "tightens up any boomy bass, adds clarity to the midrange" — [Digital Trends](https://www.digitaltrends.com/home-theater/sonos-trueplay-first-impressions/). A caveat: it calibrates "for what your iPhone… can hear", and phone mics are limited in bass — [Sound & Vision](https://www.soundandvision.com/content/sonos-trueplay-bear-facts) (search snippet)
- Sonos's engineering blog on Trueplay spectral correction — [Sonos tech blog](https://tech-blog.sonos.com/posts/trueplay-spectral-correction/) (not fetched)

**Linn (Linn app / Kazoo)**
- Space Optimisation is room correction based on acoustic modelling of room dimensions and speaker placement, not microphone measurements. It is set up in Konfig or Linn Account — [Linn docs](https://docs.linn.co.uk/wiki/index.php/Old_Room_Version). Sound & Vision lists "effective Space Optimisation room correction" as a pro — [S&V Majik DSM review](https://www.soundandvision.com/node/120934)
- Kazoo is being replaced by the Linn app. Tidal dropped Kazoo support in April 2023 — [Linn docs (Kiko)](https://docs.linn.co.uk/wiki/index.php/Kiko) (search snippet)

**mconnect**
- A generic UPnP and Chromecast control point. It wraps Tidal/Qobuz/Bugs and advertises gapless playback to UPnP renderers and in-app DSD/FLAC playback. Track sorting, folder bookmarking and "remember renderer" are paid features — [App Store](https://apps.apple.com/us/app/id503760460)
- Stereophile found it "inelegant", with separate favourites lists for mconnect and for each service — [Stereophile, Mytek Brooklyn Bridge p2](https://stereophile.com/content/mytek-brooklyn-bridge-streaming-dacnetwork-server-page-2)

### Inferences
- The ecosystems' real software moat is curation and management, not playback: unified search, classical schema, smart autoplay, power playlist editing, and in-app tagging and ripping. Playback itself is largely bit-perfect plumbing.
- Euphony is the only one that turns the DSP chain into a marketed feature with visible telemetry (temps, CPU, output rate). An audiophile Mac player could do the same with an "engine status" panel.

### Gaps
- I found no authoritative 2024–2026 independent review of Sense's home/"Discover" screen. The term "Discover" is not used in official Innuos material I fetched; discovery is spread across related artists, album suggestions and SmartQ.
- I could not confirm a BluOS Radio Paradise integration or details of the BluOS presets model (number of presets, hardware buttons) from fetched sources.
- I did not fetch Euphony's official site, so the RAM-playback details come from search snippets only. I found nothing on Euphony convolution or PGGB support.
- I did not fetch Sense 3.3 Part 2 (presets details).

## Q2. Which features make sense on a single Mac driving a USB DAC?

### Takeaway
Nearly everything except multiroom sync, Connect receivers and mobile-remote architecture transfers to a Mac player. The highest-value borrowings are listed below.

### Cited Findings
- **Whole-track or whole-album RAM preload.** Euphony loads "the entire album" into RAM — [Positive Feedback](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-summus/) (snippet). Innuos lists "caching for in-memory playback" — [Innuos](https://innuos.com/sense/). On a Mac this is a straightforward preload/decode-ahead buffer, and it also guarantees gapless playback.
- **Upsampling with a per-format rule table and a "skip native DSD" exception.**
  - Lumin has per-format resample targets — [HiFi Report](https://www.hifireport.com/lumin-app-music-streaming-interface-review/)
  - Euphony has Bit-Perfect vs Upsample-to-DSD modes plus a skip-DSD checkbox — [Positive Feedback](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-stylus-os/)
  - Euphony's thermal warning (cores near 100 °C) argues for showing CPU cost and temperature — [Positive Feedback](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-stylus-os/)
- **SmartQ-style autoplay at queue end, with a library ↔ discovery slider and a visible "auto-added" indicator** — [InnSights 3.3](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-3-part-1.474). On a local-only Mac, the "library" end of the slider works offline. The "discovery" end needs a streaming API.
- **Classical metadata model** (composer → work → movement, conductor, orchestra, soloist) — [Innuos](https://innuos.com/sense/)
- **Power playlist editing.** Sense 3.4 offers sort-with-restore ("Index"), in-playlist search, multi-select move/copy/play-next, and positional move — [InnSights 3.4](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-4.674). Lumin adds Now/Next/Later, album-grouped queue items, jump to playing track and de-duplication — [Lumin](https://www.luminmusic.com/lumin-app.html)
- **Digital volume with a quality algorithm and a max-volume cap** (Lumin's Leedh default under 100, plus Max Volume %) — [Lumin manual](https://www.luminmusic.com/manual/app-general-settings.html). This is useful for DACs without a hardware volume control. A max cap is a safety feature.
- **Room/EQ correction.**
  - Sonos Trueplay uses a phone mic with per-device calibration — [How-To Geek](https://www.howtogeek.com/885245/what-is-sonos-trueplay/)
  - Linn models the room without a mic — [Linn docs](https://docs.linn.co.uk/wiki/index.php/Old_Room_Version)
  - NAD/BluOS stores switchable Dirac filter presets per listening position — [Dirac](https://www.dirac.com/press/NAD-BassControl)

  On a Mac, the realistic options are: import of convolution/PEQ filters (REW/Dirac exports), several named filter presets to switch between, and optionally a Linn-style parametric room-mode estimator from room dimensions. A Trueplay clone would need a calibrated measurement mic, because Mac built-in mics are uncalibrated. That last point is an inference by analogy to Sonos's per-device calibration requirement.
- **Tone controls with one-click reset** (BluOS) — [BluOS support](https://support.bluos.net/hc/en-us/articles/360000303168)
- **Signal-path info on Now Playing** (codec, sample rate, bit rate, data rate) — [Lumin](https://www.luminmusic.com/lumin-app.html); DSD rate display — [Positive Feedback](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-stylus-os/)
- **"Now Playing" on a second screen.** Sense casts Now Playing to Chromecast or Android TV — [Innuos](https://innuos.com/sense/). The Mac equivalent is a full-screen or AirPlay-display Now Playing view.
- **Radio presets plus "find this radio track in my library or streaming service"** — [Innuos](https://innuos.com/sense/); [The Ear 2021](https://the-ear.net/feature/innuos-20/)
- **Library-first search ranking** (own files above streaming results) and combinable filters (genre + year) — [The Ear 2021](https://the-ear.net/feature/innuos-20/)

### Inferences
- Incremental library cache (scan only new albums after the first read, as Lumin does) is directly relevant to fast startup on large Mac libraries.
- Out of scope for Orbis: multiroom grouping, Spotify/Qobuz/TIDAL Connect receivers (these lock Sense's own transport — [InnSights 3.3](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-3-part-1.474)), CD ripping hardware, and UPnP renderer control. A UPnP *server* or "SenseUPnP"-style output to other renderers is optional.

### Gaps
- I found no evidence-based measurement showing that RAM playback changes sound on these devices. User belief is strong, but I found no objective (ASR-style) source in this pass.

## Q3. Which UX patterns are unique?

### Takeaway
The distinctive patterns are:
- SmartQ's tunable endless queue (Innuos)
- Lumin's single-playlist queue with Now/Next/Later and album grouping, plus three browse views with pinch-to-zoom art
- Euphony's "engine room" telemetry and one-checkbox processing exceptions
- Room correction as named switchable presets (NAD Dirac), and room tuning as a guided physical ritual (Sonos)
- Room correction without measurement (Linn)

### Cited Findings
- SmartQ adds 5 tracks at a time, has a slider, an on-screen indicator, and stops when the user takes control — [InnSights 3.3](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-3-part-1.474)
- Sense's "Start a Mix" from multi-selected playlist tracks, and "Index" sort that restores the user's order — [InnSights 3.4](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-4.674)
- Lumin's Artwork / Song Grouping / Heading views, pinch-to-zoom art, Filter vs Find search, and Black/Amber themes — [Lumin](https://www.luminmusic.com/lumin-app.html)
- Euphony's on-screen CPU temps and memory use, plus "Expert Settings" kept separate from the main UI — [Positive Feedback](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-stylus-os/)
- Sonos's guided "wave the phone around the room" tuning flow, with quick vs advanced modes — [Sonos FAQ](https://faq.sonos.com/tunetrueplay); [How-To Geek](https://www.howtogeek.com/885245/what-is-sonos-trueplay/)
- NAD/BluOS filter presets per listening position — [Dirac](https://www.dirac.com/press/NAD-BassControl)
- BluOS users want presets as one-tap, scrollable tiles, ideally in the player bar — [Bluesound community: presets tile design](https://support1.bluesound.com/hc/de/community/posts/18475744376727-BluOS-4-x-Tile-Design-optional-for-Presets); [Bluesound community: reduce clicks](https://support1.bluesound.com/hc/en-us/community/posts/21108147943063-Improvement-proposals-BluOS-v4-reduce-amount-of-clicks-to-browse-to-the-music-you-want-to-hear)

### Inferences
- A good Orbis synthesis would be a home screen with these parts:
  - A one-tap preset strip (radio stations, playlists, DSP profiles)
  - A "recently played" area
  - SmartQ-like "keep playing" toggles
  - Library-first search

### Gaps
- I found no screenshots or analysis of an Innuos "Discover" home specifically. That label may be the assignment's paraphrase rather than an official screen name.

## Q4. What do users complain about? (weaknesses to avoid)

### Takeaway
The biggest complaints:
- Feature-removing redesigns (Sonos 2024, BluOS 4's forced UI switch)
- Too many taps to reach music and inconsistent layouts
- Flaky updates that break streaming or volume
- Metadata that can't be fixed globally
- Renderer discovery and disconnect problems (UPnP apps)
- Subscription pricing (Euphony)
- Autoplay padding the queue with previews

### Cited Findings
- **Sonos (May 2024):** the redesign removed or crippled the queue, playlist management, library shuffle, local library search, sleep timer and alarms, and hurt accessibility. The CPO said it took "courage", and the CEO apologized in July 2024 — [MacRumors May 2024](https://www.macrumors.com/2024/05/10/sonos-said-rolling-out-widely-criticized-app-redesign-took-courage/); [MacRumors Jul 2024](https://macrumors.com/2024/07/25/sonos-app-update-apology); [Tom's Guide](https://www.tomsguide.com/audio/speakers/sonos-is-returning-the-features-its-courageous-app-redesign-left-behind)
- **BluOS 4:** users called the UI "messy", with presets in "one big gray square". They asked for fewer clicks to reach music and reported inconsistent layout and bugs after the 4.0 fixes. The option to revert to the 3.20 UI was removed — [Bluesound community: inconsistent layout](https://support1.bluesound.com/hc/de/community/posts/21066688645271-Inconsistent-layout-of-Bluos-app-version-4); [reduce clicks](https://support1.bluesound.com/hc/en-us/community/posts/21108147943063-Improvement-proposals-BluOS-v4-reduce-amount-of-clicks-to-browse-to-the-music-you-want-to-hear); [bugs after 4.0](https://support1.bluesound.com/hc/de/community/posts/18878343246871-Bugs-and-inconsistencies-in-4-0-after-release-of-first-fix); [release notes](https://support.bluos.net/hc/en-us/articles/18663655952279-Android-BluOS-Controller-App-4-16-1-and-previous-versions). Another bug: no indication of which album track is playing — [Bluesound community](https://support1.bluesound.com/hc/de/community/posts/29779977191575-Bug-no-indication-of-playing-album-track)
- **Lumin:** App Store users say "Ver 8.8.0 changed everything for worse", Tidal broke after 7.1, and volume lagged after a January 2025 update. One user called it "a little bit more flakey" than alternatives — [App Store](https://apps.apple.com/us/app/lum%C3%AFn/id524332800) (via search summaries). Opening a saved playlist overwrites the current queue — [Lumin manual](https://luminmusic.com/manual/app-playlist.html)
- **Innuos Sense:** [2021] artist names can't be edited globally (only album by album), artist images are wrong when two bands share a name, and radio URLs are hard to find — [The Ear](https://the-ear.net/feature/innuos-20/). [2025] SmartQ added 30-second samples, and Sense 3.4's playlist tools don't work on synced streaming playlists — [SmartQ thread](https://community.innuos.com/threads/smartq.296); [InnSights 3.4](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-4.674). Connect modes lock Sense's own transport controls — [InnSights 3.3](https://community.innuos.com/threads/innsights-whats-new-with-sense-3-3-part-1.474)
- **Euphony:** Stylus 4.0 moved to a subscription ($119/yr Summus, $77/yr Endpoint, about $40/yr Mozzaik). Early Mozzaik builds ran cores near 100 °C. Before the skip-DSD checkbox, users had to toggle modes constantly — [Positive Feedback](https://positive-feedback.com/reviews/hardware-reviews/euphony-audio-stylus-os/)
- **mconnect:** renderer discovery is hit-and-miss, Qobuz disconnects, a gapless bug with Qobuz, and separate favourites lists per service — [App Store](https://apps.apple.com/us/app/id503760460); [Stereophile](https://stereophile.com/content/mytek-brooklyn-bridge-streaming-dacnetwork-server-page-2)
- **Linn:** App Store reviews are mixed ("software leaves more than a little to be desired"). Kazoo was called the "inferior, but functional" app — [What Hi-Fi, 2020, older](https://www.whathifi.com/reviews/linn-majik-dsm-2020)
- **Trueplay:** iOS-only, and its accuracy is limited by the phone mic's bass response — [How-To Geek](https://www.howtogeek.com/885245/what-is-sonos-trueplay/); [Sound & Vision](https://www.soundandvision.com/content/sonos-trueplay-bear-facts)

### Inferences
- Rules for Orbis:
  - Never remove queue, playlist or library features in a redesign
  - Keep "what is playing" highlighted everywhere
  - Allow global (bulk) metadata edits
  - Don't overwrite the queue silently when loading a playlist; ask, or offer append
  - Make autoplay sources skip previews and samples
  - Keep a single favourites model across sources
  - Make DSP exceptions rule-based (per-format or per-source) instead of global toggles

### Gaps
- I did not do a systematic Reddit (r/sonos, r/BluOS, r/audiophile) sentiment pass. Complaint evidence is mainly from vendor forums, the App Store and press.
