# Audiophile pain points with dedicated desktop players other than Roon (as of late 2026)

Method note: Reddit (r/audiophile, r/macapps, etc.) refused automated access, and Head-Fi and Audiophile Style pages returned bot-check or 403 pages. The evidence below therefore leans on the Audirvana community forum, Roon community, MacRumors, Naim community, vendor/press pages, GitHub, and personal blogs. Coverage of JRiver, HQPlayer, MusicBee, Colibri, Vox, Decibel, Neutron and UAPP is thin. Gaps are marked.

## Audirvana (Studio / Origin): subscription backlash, bugs, library/metadata, remote, streaming

### Takeaway
The complaints are less about sound (most users rate it highly) than about the business model (subscription, plus older lifetime licenses that stopped getting updates) and recurring polish bugs in the remote app and library grouping. A 2026 price rise and the Studio 3.0 "Allegro" UI redesign keep the price argument going.

### Cited Findings
- Price facts: Studio went from €6.99 to €7.99/month and €69.99 to €79.99/year from 6 Jan 2026, the first change since the June 2021 launch, attributed to operating costs. Origin (the one-time-purchase version) kept its price — [hifi.blog](https://www.hifi.blog/audirvana-studio-3-0-announced/); [Audirvana help](https://help.audirvana.com/en/support/solutions/articles/202000051017-how-much-does-audirv%C4%81na-studio-subscription-cost-)
- Studio 3.0 (announced 22 Dec 2025) adds the "Allegro" UI, a convolution engine (room correction), crossfeed and L/R balance. Origin gets an Allegro-style redesign in 2026, with the extended DSP offered as an optional add-on. This shows DSP (convolution, crossfeed) is now expected by the player's own users — [hifi.blog](https://www.hifi.blog/audirvana-studio-3-0-announced/)
- Sept 2026 pricing thread: "Subscriptions have become fashionable in the software world, but most people detest them" and "at these prices Audirvana are a niche company, serving only a few thousand users" (LETRA). A 3-year Studio subscriber was hesitant about "supporting it despite its flaws." Defenders call it "the most polished and arguably the best sounding player" and point out that Roon costs about twice as much. Another user suggests a one-time-purchase alternative — [Audirvana forum "Prices"](https://community.audirvana.com/t/prices/47296)
- Lifetime-license betrayal: a Steve Hoffman poster says they paid $199 for a "lifetime" license, then the company switched to a subscription and left lifetime owners on an older, glitchy version with no updates (from a search snippet; the page itself returned 403) — [Steve Hoffman forum](https://forums.stevehoffman.tv/threads/audirvana-pros-and-cons.1198554/). Older (2021) posts also object to being forced to pay for major upgrades — [Audirvana forum, Studio vs 3.5](https://community.audirvana.com/t/audirvana-studio-and-what-it-means-for-audirvana-3-5-users/24814?page=6)
- Bugs in a July 2026 Origin v3 trial: turning on "Group albums under Album Artist" makes the iOS remote stop showing the library ("request error"), and the alphabet index jumps to the wrong letter. The user: "It renders the app pretty much useless", "who know what else is broken below the surface". Staff reproduced both issues and said "We are hard at work on the Remote." Gapless playback had been broken in an earlier trial and was fixed in v3 — [Audirvana forum](https://community.audirvana.com/t/audirvana-apparently-doesnt-want-my-money/47196)
- Metadata philosophy: a long-time forum member explains that Audirvana "doesn't substitute its own judgment for yours" (it relies entirely on the user's tags), meaning there is no curated metadata layer like Roon's — [same thread](https://community.audirvana.com/t/audirvana-apparently-doesnt-want-my-money/47196). Users name Roon's managed metadata and multiroom as its advantages over Audirvana — [Prices thread](https://community.audirvana.com/t/prices/47296)
- Older reports (HiFiVision, undated/older) describe slow startup and dropouts — [HiFiVision](https://www.hifivision.com/threads/is-audirvana-good-but-buggy.98225/)

### Inferences
- There is room for a one-time-purchase, bit-perfect Mac player with a reliable remote and fair upgrade pricing. "No subscription" is a selling point that Fidelia 2 is already using (see below).
- "Tag-faithful" and "curated metadata" are both wanted. A player that respects file tags but adds an optional enrichment layer (credits, grouping) would bridge Audirvana and Roon.

### Gaps
- Qobuz/Tidal integration complaints in 2025-26 were not retrieved (Audiophile Style returned 403).
- No subscriber or churn data exists. Claims of an "exodus" are speculation.

## JRiver Media Center: UI and learning curve, the power features people love, what's missing

### Takeaway
JRiver is consistently described as very powerful but old-fashioned and clunky, especially on Mac, with a steep learning curve and settings scattered across many dialogs. Long-time users accept it as "not polished but super usable."

### Cited Findings
- "Powerful, but with a steep learning curve"; settings are "spread out in different menus and dialogs" — [HitPaw review](https://www.hitpaw.com/reviews/jriver-media-center.html) (SEO-style review, weaker evidence)
- On the Mac thread, a user says it "still appears very clunky to me" (older thread) — [Audiophile Style JRiver on Mac](https://audiophilestyle.com/forums/topic/12308-jriver-media-center-on-mac/page/20/)
- A forum user: "the JRiver UI isn't as polished but I find it super usable"; newcomers need to "make extensive use of their wiki pages and forum" — [Canuck Audio Mart](https://www.canuckaudiomart.com/forum/viewtopic.php?t=50024)
- "Design is very old-fashioned"; "less modern or sleek" — [appmus](https://appmus.com/software/j-river-media-center), [Phoenix3Dart](https://phoenix3dart.com/jriver-media-center-review/)

### Inferences
- The opportunity is JRiver-level depth (custom views and fields, DSP Studio, tag expressions) behind a modern native Mac UI with progressive disclosure.

### Gaps
- No 2024-26 JRiver Interact forum posts were retrieved. Specific beloved features (DSP Studio, Media Network, custom fields/views) are known only from background knowledge, so they are unverified here.

## HQPlayer (Desktop / Embedded): cost, complexity, CPU/GPU load, filter choice, NAA

### Takeaway
People love its sound, but it is intimidating. Newcomers can't decide among filters, modulators and dither. The best-regarded filters are the most CPU-hungry, so a strong PC or GPU offload is needed. Desktop and Embedded are licensed separately, Embedded is tied to a hardware fingerprint, and splitting the load over NAA adds network setup.

### Cited Findings
- A newcomer bought HQPlayer but could not work out which filter, dither, etc. to choose. Another poster says the interactions between filter, dither, upsampling and DAC make a single manual hard to write — [Audiophile Style HQ Player p.80](https://audiophilestyle.com/forums/topic/19715-hq-player/page/80/) (via search snippet)
- The best-sounding filters (e.g. PSG-XLA, ASDM7EC-Super-512) are also the most CPU-intensive. One user finds heavy DSD filters fatiguing compared with "-2s" variants — [Audiophile Style p.1358](https://audiophilestyle.com/forums/topic/19715-hq-player/page/1358/) (snippet)
- An i5-8400 struggled with single-stage filters. "You do need a good computer with newer cpu's and … 8-16gb" RAM. The ideal is a "beefy PC" streaming to a quality network endpoint — [Head-Fi rolling thread](https://www.head-fi.org/threads/hqplayer-impressions-and-settings-rolling-thread.968141/page-6) (snippet; page bot-blocked)
- NAA on a Raspberry Pi 4: playback on a MacBook was choppy without CUDA offload. DSD1024 to NAA 5.1.1–5.1.3 errored because of a period-size change and had to be fixed through the Buffer Time setting — [Audiophile Style p.677](https://audiophilestyle.com/forums/topic/19715-hq-player/page/677/) (snippet)
- Licensing: a Desktop license does not work for Embedded; Embedded is tied to a hardware fingerprint; little or no discount for existing owners; some report hangs with HQP5 on macOS while others say it runs fine on an M1 Mac mini — [Roon community: What HQP products do I need](https://community.roonlabs.com/t/what-hqp-products-do-i-need-to-buy/179337), [HQPlayer 5 discussion](https://community.roonlabs.com/t/hqplayer-new-version-5-discussion/241958?page=2)
- A beginners' thread on the Roon forum shows the same confusion — [HQPlayer silly questions for a beginner](https://community.roonlabs.com/t/hqplayer-maybe-silly-questions-for-a-beginner/282629)

### Inferences
- Unmet wishes: guided filter selection (presets by DAC type and CPU budget), a live CPU/GPU headroom meter that warns before dropouts, A/B blind comparison of filters, and HQPlayer-class upsampling built into the library player instead of bolted onto Roon. Apple Silicon (Metal/AMX) acceleration would be a differentiator, since CUDA is NVIDIA-only.

### Gaps
- Current official HQPlayer prices were not found (Signalyst shop not fetched).

## foobar2000 / MusicBee: why Mac users miss them

### Takeaway
foobar2000 for Mac exists but feels non-native and has long lacked the Windows component ecosystem. Component support on Mac only arrived in 2025 and remains small. MusicBee has no Mac port and the developer considers one "unlikely." No Mac app replicates foobar2000's components and layouts or MusicBee's tagging and flexible layouts.

### Cited Findings
- foobar2000 on Mac: "A good player that doesn't feel native" — [ergaster.org, Jan 2025](https://ergaster.org/til/great-apps-local-music/)
- The components repository added macOS support on 2025-09-20 — [foobar2000 News](https://www.foobar2000.org/?page=News). One review of 2.25.9 counted "a grand total of four components" compatible with macOS — [Softpedia](https://mac.softpedia.com/get/Audio/foobar2000.shtml). Layout customization on Mac arrived only in 2.24 — [foobar2000 News](https://www.foobar2000.org/?page=News)
- The community is porting Windows components itself (SimPlaylist, Playlist Organizer, Waveform Seekbar, Last.fm scrobbler), which shows the demand — [GitHub fb2k-components-mac-suite](https://github.com/JendaT/fb2k-components-mac-suite)
- MusicBee FAQ: a Mac port has not been ruled out but "seems unlikely", and users are asked not to request it on the forum. The fact that a FAQ entry is needed implies frequent requests — [MusicBee FAQ](https://getmusicbee.com/help)

### Inferences
- What Mac users miss: scriptable title formatting and columns, a deep batch tagger (MusicBee/foobar-style auto-tag, ReplayGain scan, converter), layouts users can rearrange, and plugins (waveform seekbar, scrobbling, DSP chains). A native Mac app with a plugin or scripting API and a pro-grade tagger fills a real gap.

### Gaps
- Direct user quotes along the lines of "I miss MusicBee on Mac" were not retrievable (Reddit blocked).

## Lightweight Mac players (Colibri, Swinsian, Doppler, Vox, Decibel, Fidelia, plus legacy Amarra, Pure Music, BitPerfect)

### Takeaway
Each does one thing well, but common gaps are: no Mac to iPhone library or playlist sync, no proper album grid (Swinsian), thin features (Colibri), and uncertain maintenance for the legacy audiophile players. Fidelia 2 (2026) is the most aggressive new entrant: no subscription, Audio Unit hosting, AutoEQ import, multichannel and Qobuz.

### Cited Findings
- Swinsian: "generally feels overcomplicated," no simple album grid, "messed up tags" — [ergaster.org](https://ergaster.org/til/great-apps-local-music/). Desktop-only, so iPhone transfers still need Finder or Music — [Digr blog](https://getdigr.app/blog/best-music-players-for-mac/); dismissed as "purely desktop" — [Kelly Sims, Sept 2024](https://www.kellysims.com/notebook/music-servers-a-rabbit-hole-if-ever-there-was-one/)
- Doppler: "very slick" and respects tags, but there is "no sync" between the Mac and iOS apps, leading to "issues with duplicates and missing files" — [Kelly Sims](https://www.kellysims.com/notebook/music-servers-a-rabbit-hole-if-ever-there-was-one/). Liked songs can't be exported across devices — [ergaster.org](https://ergaster.org/til/great-apps-local-music/)
- Colibri: lightweight, bit-perfect, hog mode, low CPU; downsides are "limited advanced features" and a limited free version — [Eltima](https://mac.eltima.com/best-music-players.html), [fileminutes](https://www.fileminutes.com/blog/best-audio-players-for-macos-2025/)
- Vox: a blogger rejects its "superior" claim and says the UI resembles Winamp — [Kelly Sims](https://www.kellysims.com/notebook/music-servers-a-rabbit-hole-if-ever-there-was-one/)
- Fidelia 2 (MacRumors thread, June 2026): rebuilt engine with bit-perfect and gapless playback, crossfeed, psychoacoustic dither, 3 AU slots running out-of-process in the sandbox (a crashing plugin doesn't stop playback), album view, UPnP/Lyrion streamer output, multichannel up to 9.1.6, EQ with AutoEQ import, iOS app with CarPlay, folder watching, Qobuz (2.14), and "one-time unlock, no subscription". Users pushed back on undisclosed AI-assisted development and a confusing App Store listing — [MacRumors](https://forums.macrumors.com/threads/fidelia-2-the-mac-audiophile-player-rebuilt-from-scratch-audio-unit-hosting-bit-perfect-no-subscription.2484199/). App Store: $99.99 full license, macOS 14+ — [App Store](https://apps.apple.com/app/id416135376)
- Fidelia (2023): sample rate switches automatically per track, but "not that feature rich"; all bit depths appear to go out as 32-bit; built-in conversion is "Quite underrated." BitPerfect "seems to be almost abandonware", possibly because of sandbox limits on low-level audio access. macOS "does not automatically adjust sample rate for Apple Music which is annoying" — [Naim community, July 2023](https://community.naimaudio.com/t/fidelia-on-macos/29759)
- Amarra and Pure Music: status is unclear. Sources conflict (one aggregator says Amarra is discontinued, another says Amarra Luxe is maintained and native on Apple Silicon). The newest Pure Music reference found is a 2022 Stereophile listing at $129 — [Rosettacheck](https://rosettacheck.com/apps/viiu7uag), [Stereophile 2022](https://stereophile.com/content/recommended-components-2022-edition-computer-software)

### Inferences
- Combined wish: Colibri's lightness and hog mode, plus Doppler's polish, plus Swinsian's tagging, plus true two-way sync with an iOS companion. Fidelia 2 is the closest direct competitor to Orbis's positioning (native, DSP, AU, no subscription), so Orbis must differentiate (Rust engine, metadata and credits graph, upsampling quality, HQPlayer-like filters).

### Gaps
- No user-voice sources found for Decibel; Colibri sources are only blog round-ups.

## Self-hosted (Plexamp/Plex, Navidrome, Jellyfin, Lyrion/LMS): audiophile pain points

### Takeaway
These servers are video-first (Plex, Jellyfin) or lightweight (Navidrome, LMS). Audiophile pain points are: bit-perfect output and sample-rate matching depending on client, OS and settings; DSD transcoding mishandled over the Subsonic API and DLNA; metadata overridden (Plex); and fiddly DSD setup on LMS with Squeezelite.

### Cited Findings
- Plex "basically disregards what your files have" for music info and streamed poorly over Tailscale. Jellyfin "was just a mess with music." Navidrome "just works" but its PWA "isn't ideal" on mobile. LMS is "a bit too lightweight." Roon is "an expensive one" — [Kelly Sims, Sept 2024](https://www.kellysims.com/notebook/music-servers-a-rabbit-hole-if-ever-there-was-one/)
- Plexamp bit-perfect: historically no exclusive mode on Windows (posts about 8 years old) — [Plex forum](https://forums.plex.tv/t/plexamp-play-music-in-exclusive-mode-win10/230591). On Android it needs Sample Rate Matching (strict or smart) and Plex Pass, and is "a mixed bag and not totally a guarantee of bit perfect" — [Plex forum](https://forums.plex.tv/t/plexamp-playing-bitperfect-on-android-device-with-plex-pass/887305); [Head-Fi](https://www.head-fi.org/threads/does-plexamp-support-bitperfect-output-to-dac-on-windows.968551/)
- Plex DLNA sends DSD untranscoded to players that can't play it — [Plex forum](https://forums.plex.tv/t/dlna-configuration-how-to-optimize-transcoding-and-playback-for-heterogeneous-devices/933872)
- Navidrome: server-side transcoding was not honored by the client, so DSF wouldn't play. The Subsonic API's transcoding support is weak, and the maintainer promised to respect server-forced transcoding — [Symfonium support](https://support.symfonium.app/t/some-problems-in-useing-navidrome/1574). Later releases added format-aware, server-managed transcoding (OpenSubsonic extension) — [Navidrome releases](https://www.github.com/navidrome/navidrome/releases?page=2)
- Lyrion supports DSD64–256 through the DSDPlayer plugin and downsamples on the fly for older devices — [Lyrion](https://preview.lyrion.org/learn-more/). DSD setup with Squeezelite is a frequent help request (Dec 2024) — [Soundcheck RPi series](https://soundcheck-audio.blogspot.com/p/the-rpi-audio-streaming-series-dsd.html)

### Inferences
- Orbis opportunity: act as a first-class bit-perfect Mac client for a Subsonic/OpenSubsonic, Jellyfin or Plex library (hog mode, native DSD/DoP, sample-rate switching), or as an LMS/UPnP renderer target. This gives self-hosters a true audiophile front end.

### Gaps
- No Jellyfin-specific audiophile complaints retrieved. No current (2025-26) Plexamp macOS bit-perfect or hog mode statements found.

## What each app does uniquely well (to combine in one app)

### Takeaway
No single Mac app combines Audirvana's sound reputation and polish, HQPlayer's filters and modulators, JRiver's and foobar2000's power-user customization and tagging, Roon-style managed metadata, Doppler's native polish and iOS companion, and Fidelia 2's AU hosting and no-subscription model.

### Cited Findings
- Audirvana: "the most polished and arguably the best sounding player"; now has convolution and crossfeed — [Audirvana forum](https://community.audirvana.com/t/prices/47296), [hifi.blog](https://www.hifi.blog/audirvana-studio-3-0-announced/)
- HQPlayer: top-tier filters and modulators with network NAA offload, at a heavy CPU and complexity cost — [Audiophile Style](https://audiophilestyle.com/forums/topic/19715-hq-player/page/677/)
- JRiver: "super usable" depth once learned — [Canuck Audio Mart](https://www.canuckaudiomart.com/forum/viewtopic.php?t=50024)
- foobar2000: component ecosystem and layouts; the Mac port is still catching up — [foobar2000 News](https://www.foobar2000.org/?page=News), [GitHub suite](https://github.com/JendaT/fb2k-components-mac-suite)
- Doppler: "looks like it was made by Apple" — [ergaster.org](https://ergaster.org/til/great-apps-local-music/)
- Fidelia 2: sandboxed out-of-process AU hosting, AutoEQ, multichannel, one-time unlock — [MacRumors](https://forums.macrumors.com/threads/fidelia-2-the-mac-audiophile-player-rebuilt-from-scratch-audio-unit-hosting-bit-perfect-no-subscription.2484199/)
- Roon (as the reference users compare against): managed metadata and multiroom — [Audirvana forum](https://community.audirvana.com/t/prices/47296)

### Inferences
- Feature gaps no current app covers well, based on the complaints above:
  1. Guided, CPU-aware upsampling and filter selection with A/B comparison.
  2. Tag-faithful library with optional enrichment (credits, lineups).
  3. A remote or companion app that doesn't break with library grouping options.
  4. Two-way Mac to iOS sync.
  5. A plugin or scripting surface (foobar-style).
  6. A fair one-time license.
  7. A first-class client for self-hosted libraries.

### Gaps
- No user voices retrieved for Neutron or UAPP (reference only), Decibel or Amarra Luxe in 2024-26.
