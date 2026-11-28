# Audiophile and collector pain points: library management, metadata, tagging, in-collection discovery (late 2026)

Scope note: about 20 searches and fetches. Most evidence comes from user forums (Roon Community, MetaBrainz, Apple Community, Plex forums, Head-Fi), so it shows what users say, not measured prevalence. Reddit could not be read directly; only cached mirror pages turned up, so no Reddit quotes are cited here. Many of the strongest Roon threads are from 2020-2022. They are kept because the problems are structural and later threads show they are still open.

## 1. Classical music: works, movements, composers, performers, comparing recordings

### Takeaway
Even the best tool (Roon) gets composer vs performer wrong, splits works, mishandles box sets and mixes up recordings, because it depends on third-party metadata that users cannot fix. Tags don't solve it either: the community agrees MusicBrainz has the data, but "playback apps should handle composer, work and performer". A Composer → Work → Recording hierarchy that respects the user's tags, with recording comparison, is still the most-wanted missing feature.

### Cited Findings
- Roon "attributes albums to composers and not artists & vice versa with no level of consistency" (Nostro). Another user wants a Composer → Work → Album hierarchy: "This is something I'm missing in Roon" (Walter Horn). A works chooser was also requested. Thread title: "Roon is simply unusable for classical collectors", May 2020 — [Roon Community](https://community.roonlabs.com/t/roon-is-simply-unusable-for-classical-collectors/101937?page=18)
- Box sets: "Box Sets have been on the feature request list for years… Roon make no comment so we must assume no change"; "Box set handling is the most obvious but not the only example" — [same thread](https://community.roonlabs.com/t/roon-is-simply-unusable-for-classical-collectors/101937?page=18)
- Primary-artist inconsistency: "Why is he a primary artist on the Mozart and not on the Bach and Vivaldi?… I can't control this behaviour in order to achieve consistency" — [same thread](https://community.roonlabs.com/t/roon-is-simply-unusable-for-classical-collectors/101937?page=18)
- Fatalism and a wish for control: "Classical is an essentially impossible genre, and Roon will never get it 'right'". Users need enough options to present classical "their way" — [same thread](https://community.roonlabs.com/t/roon-is-simply-unusable-for-classical-collectors/101937?page=18)
- Editing the performer field doesn't remove Beethoven as "artist". After the 1.8 update, performers who also composed were shown only under their composer credits — [Roon: Performer/Composer segmentation in 1.8](https://community.roonlabs.com/t/performer-composer-segmentation-in-roon-1-8/141730)
- Works split wrongly (a Bach Christmas Oratorio listed as single-track works). The Glenn Gould Complete Original Jacket Collection box is not split into works. One user spent "around six hours manually cleaning up classical metadata" — [Roon: Classical Metadata AGAIN](https://community.roonlabs.com/t/classical-metadata-again/57724); [Can't get Roon to combine PARTs to WORKs](https://community.roonlabs.com/t/cant-get-roon-to-combine-parts-to-works/23109)
- Recordings confused: Roon matched MTT's 1999 LSO Mahler 7 to his 2005 SFS recording. Staff: it was being "mis-equivalenced in our database", passed to the metadata provider (Rovi/AllMusic), with no promise of a quick fix (May 2022) — [Roon Community](https://community.roonlabs.com/t/roon-confuses-two-recordings-of-mahlers-7th/201008)
- Tags side, July 2024: "Currently, when coping with classical music, it feels like one big workaround…"; "The current tagging system requires to put multiple artists in one single field"; in Plex, "combined release artists form a separate entry". A MusicBrainz veteran replied that the data is fine and players should handle composer, work and performer. The Classical Extras plugin author praised Muso's support for sub-parts, but "Muso is being retired" — [MetaBrainz: Problematic tagging for classical music](https://community.metabrainz.org/t/problematic-tagging-for-classical-music/703557)
- Vanilla Picard wrote no Work or MusicBrainz Work Id tags even when work relationships existed. The Classical Extras plugin needs to be run on one or a few releases at a time, has tracebacks, and doesn't write the movement tag for m4a in iTunes — [MetaBrainz Classical Extras threads](https://community.metabrainz.org/t/classical-extras-2-0/394627/177); [search summary of plugin threads](https://community.metabrainz.org/t/classical-extras-plugin/300217/154)
- Apple Music Classical: streaming only. "Only music tagged as classical" plays. No shuffle ("there is no way to shuffle tracks"), no radio, downloads mean switching to the main Apple Music app, buffering "takes 1 to 2 seconds". The review praises its recording comparison, not its library — [Unpixelated, first-year review](https://unpixelated.substack.com/p/apple-music-classical-high-notes)
- Users ask how to import their CD collection into Apple Music Classical; the answer is that you can't — [Apple Community](https://discussions.apple.com/thread/255592175). Library sections only partly populate: "'Library' is a complete miss right now" — [MacRumors](https://forums.macrumors.com/threads/hands-on-with-apples-new-classical-music-app.2385091/page-4)

### Inferences
- Opening for Orbis: a local-first work graph that treats the user's tags (WORK, MOVEMENT, COMPOSER, CONDUCTOR, ORCHESTRA, PERFORMER:role) as authoritative and online data as suggestions. Add a "Recordings of this work" view that lines up all local copies by conductor, year and timing. Nothing found does all of this for local files: Apple Music Classical has no local files, and Muso, the closest, is being retired.
- Box sets, meaning one release containing many works and many performers, are a test case Orbis can demo.
- An AI-assisted fix that writes back to tags (with preview and undo) answers "six hours of manual cleanup" and "can't control consistency".

### Gaps
- No 2025-2026 sources found on Idagio, Presto Music app, foobar2000 classical handling, or how opus and catalogue numbers (BWV, K., Op.) are handled. Not researched in depth.
- Roon's current (2.x / Harman-era) classical status not confirmed. No official roadmap found.

## 2. Editions, versions, remasters, needle-drops, duplicates

### Takeaway
Collectors keep several masterings and want to know which one is objectively better (DR / loudness) and how versions differ (track lists, lengths). Roon has a basic Versions tab with R128-based DR, but users want crest-factor DR to match the DR Database, track-level DR, side-by-side diffs and DR for streaming copies.

### Cited Findings
- Album diff request: "Imagine a 'winmerge/windiff' for music/albums". Select two albums and compare track lengths, explicit status, and missing or extra tracks. The Versions tab only shows track counts: "how do you decide which version of an album you'll listen to?" (Aug 2022) — [Roon Community](https://community.roonlabs.com/t/add-diffing-comparison-of-albums-functionality/209508)
- Users want a choice between R128 and crest-factor DR, because Roon's numbers don't match dr.loudness-war.info — [Roon: Select R128 or Crest Factor DR](https://community.roonlabs.com/t/select-r128-or-crest-factor-dr/76100); [DR measurement differs from DR database](https://community.roonlabs.com/t/dynamic-range-measurement-is-different-than-http-dr-loudness-war-info/115994)
- Request for track-level DR in search, to pick the best version of a song — [Roon](https://community.roonlabs.com/t/show-dynamic-range-at-the-track-level/125577). Roon shows DR only for local files, not streaming — [Roon Help: Dynamic Range](https://help.roonlabs.com/portal/en/kb/articles/dynamic-range). DR for Tidal and Qobuz has been requested for years — [Roon](https://community.roonlabs.com/t/waveform-and-dynamic-range-for-tidal-and-qobuz/7041?page=2)
- A 2026 collector study: about 2,100 ripped CDs; of 127 albums with two or more versions, 79 differed by at least 1 DR. Remasters won only 16. "The original pressing usually wins." Genesis 1994 remasters beat the 2007 remixes (DR13 vs DR8). The author built his own site ("The Shelf") to compare, because Roon makes him choose a "primary" copy without telling him which is better. "DR measures dynamics, and dynamics are one ingredient" — [elezea.com, Aug 2026](https://elezea.com/2026/08/do-remasters-ever-win/)
- Vinyl rips score higher DR than the digital release "even though it's exactly the same master", so naive DR comparison misleads with needle-drops — [diyAudio DR Database thread](https://www.diyaudio.com/community/goto/post?id=4051810)
- Collectors use mastering-engineer credits (Steve Hoffman, Kevin Gray, George Horn) to judge remasters — [Head-Fi: Tools for analyzing mastering quality](https://www.head-fi.org/threads/tools-for-analyzing-the-quality-of-mastering.735405)
- Plexamp users also ask for album "versions" grouping — [Plex forum](https://forums.plex.tv/t/plexamp-feature-request-album-versions/688739). Swinsian's library database "seems to spawn duplicates that aren't in the actual library" — [Head-Fi](https://www.head-fi.org/threads/how-do-you-organise-manage-and-use-your-digital-music-collection-software.896968/post-14730507)

### Inferences
- Feature gap: a "Versions lab" showing crest-factor DR and R128/LUFS per track, true peak, a track-alignment diff (durations, missing tracks), a waveform overlay, the mastering engineer from credits, a vinyl/needle-drop flag that corrects DR expectations, and a "prefer best-DR version" playback rule. No current app combines these. (Synthesis, not directly sourced.)

### Gaps
- No direct 2023-2026 Steve Hoffman forum quotes captured (the forum was not fetched).

## 3. Tagging pain and players overriding or ignoring tags

### Takeaway
Users spend hours in Picard and Mp3tag, then players ignore the tags. Apple Music has no real multi-artist support and splits compilations. Roon replaces tags with its own metadata. Plex creates entries for combined artists. The wish: a player that reads rich multi-value tags faithfully and lets the user decide, per field, whether file tags or online data wins.

### Cited Findings
- Apple Music: "Apple have, so far, not implemented any feature that directly supports multiple artists". The workaround is putting guests in the title. Compilations split by artist name even with the compilation flag set. Selecting 12 songs and setting Album Artist to "Various Artists" saves nothing in a multi-select edit; editing each track one at a time works — [Apple Community: split albums](https://discussions.apple.com/thread/256047178); [compilation not consolidating](https://discussions.apple.com/thread/255558049); [Music importing nightmare "Album is a compilation"](https://discussions.apple.com/thread/254515797)
- Apple Music on macOS shows duplicated albums; downloaded albums split into two — [Apple Community](https://discussions.apple.com/thread/255683680); [Apple Community](https://discussions.apple.com/thread/256108540)
- iCloud Music Library swapping local files for cloud matches, changing artwork and tags is a long-standing fear. 2025 reports describe missing music and playlists after migration (Sequoia 15.5) and playlist artwork vanishing — [Apple Community: syncing issues 2025](https://discussions.apple.com/thread/256189330); [What causes Apple Music to delete my files?](https://discussions.apple.com/thread/256084829); [iCloud Music Library destroyed my library (older)](https://discussions.apple.com/thread/7104745?page=16)
- In Picard the composer tag "is not used" for the user's needs, and multiple artists end up in one field (2024) — [MetaBrainz](https://community.metabrainz.org/t/problematic-tagging-for-classical-music/703557)
- Usual workflow: Picard plus Mp3tag for tagging, foobar2000 for playback, so tagging and playing happen in separate tools — [Medium workflow write-up](https://medium.com/@chyyran/990b464b3387)
- Performance at scale: on DataHoarder, foobar2000 was the only player that did not fully crash loading one user's library — [r/DataHoarder mirror, Jul 2024](https://red.127.pp.ua/r/DataHoarder/comments/1e4k20j/what_media_player_do_you_use_for_music)
- Users who leave Roon say no alternative has the full feature set; Plex reportedly downsamples hi-res — [Roon Community: Alternatives to Roon](https://community.roonlabs.com/t/alternatives-to-roon/264675). On price and stability: "at $150+ for a year subscription I think table stakes are stability and a good user experience" — [Roon: Leaving Roon](https://community.roonlabs.com/t/leaving-roon/279261)

### Inferences
- Orbis can stand out with a native macOS player that is also a good tag editor: multi-value fields, a sane album artist and compilation model, box-set and multi-disc grouping, batch edits that actually save, and a strict "your tags are never overwritten" mode. It would win over people who use Yate or Mp3tag next to Apple Music.

### Gaps
- No 2023-2026 Yate or Kid3 user complaints captured.
- Roon multi-value genre and tag-precedence complaints were not fetched in detail.

## 4. Credits, liner notes, booklets, artwork, lyrics

### Takeaway
Digital booklets (PDFs, sometimes more than 100 pages for classical) are a widely requested missing feature across Roon, Plex, Emby and moOde, with requests going back to 2016 and still open in 2025. JRiver is the one player praised for showing album PDFs.

### Cited Findings
- Roon is blind to the PDF liner notes in downloads; classical buyers get "full liner notes, sometimes more than 100 pages" — [Roon: Incorporate PDF liner notes](https://community.roonlabs.com/t/incorporate-pdf-liner-notes-in-1-3/12326); [Incorporation of album liners from downloads](https://community.roonlabs.com/t/incorporation-of-album-liners-from-downloads/2021)
- Plex staff: "Booklets & liner notes are not currently supported". A 2022 thread was closed unresolved. A 2025 request for showing the complete booklet and back cover says no other player does this — [Plex forum 2022](https://forums.plex.tv/t/digital-booklets-liner-notes/780442); [Plex 2025 liner notes](https://forums.plex.tv/t/liner-notes-for-music-albums/582046); [Plex extras request](https://forums.plex.tv/t/feature-request-extras-support-for-music-albums-pdf-liner-notes-music-videos-etc/882135)
- Emby: PDF notes appear as a blown-up, greyed, unreadable background (2025 bump) — [Emby community](https://emby.media/community/topic/85761-integrate-booklets-for-music)
- moOde: users want a separate scrollable booklet window "without disturbing the player" and a naming convention such as "0-Liner Notes" for booklet files — [moOde forum](https://moodeaudio.org/forum/showthread.php?tid=3589)
- Plex users also ask for album data and liner credits (performers, producers) — [Plex forum](https://forums.plex.tv/t/album-data-or-liner-notes-performers-producers-etc/919471/2)

### Inferences
- An easy, distinctive win: detect booklet.pdf and scans in album folders, show them in a native PDF viewer (PDFKit) beside playback, and optionally OCR or AI-extract personnel from the booklet into the credits graph.

### Gaps
- No sources gathered on synced lyrics (LRC) for local files or on high-res artwork sourcing complaints. Not researched.

## 5. Discovery inside your own collection

### Takeaway
Collectors with large libraries forget what they own. Requests ask for random-album lists (not radio), an "album of the day", played/unplayed tracking, and resurfacing neglected albums. Players mostly answer with shuffle or streaming-based radio.

### Cited Findings
- Plex: random-album selection requested because it helps "rediscover old albums they haven't listened to in a while". Album shuffle was later added — [Plex: Random Album](https://forums.plex.tv/t/feature-request-random-album/160742); [Random Album List (not radio)](https://forums.plex.tv/t/plexamp-request-random-album-list-not-an-auto-play-radio/709328)
- "Featured / today's album" request, to "pick up and listen to music long forgotten in the library", with genre or style filters — [Plex forum](https://forums.plex.tv/t/plexamp-featured-or-todays-album/897457)
- Show played/unplayed tracks, because library-wide shuffle leaves many tracks unheard — [Plex forum](https://forums.plex.tv/t/feature-suggestion-show-played-unplayed-tracks-in-the-app/601628)
- Option to replace "Recently Added" with a random album — [Plex forum](https://forums.plex.tv/t/plexamp-feedback-request-option-to-replace-recently-added-music-with-random-album/771399)
- Roon radio stops working when a subscription lapses, a point about dependence on the cloud — [Roon Community](https://community.roonlabs.com/t/issues-with-roon-radio-functionality-amid-subscription-expiry-ref-tsvplc/272314)

### Inferences
- Orbis could offer an on-device "forgotten shelf" (owned but unplayed for N months, weighted by past love), albums that are "never fully heard", and local-only similarity radio from on-device analysis, with no cloud dependency.

### Gaps
- No sources fetched on Last.fm / ListenBrainz import, local stats, or BPM/key/mood analysis demand. Not covered.

## 6. File integrity and authenticity

### Takeaway
Fake hi-res (upsampled CD or lossy sources sold or shared as 24-bit FLAC) is widely discussed, and users rely on separate tools (spectrograms, fakeflac, AudioCheckr, Audio Fake Detector) that are not part of any player. These tools give false positives and can be fooled, so a confidence-scored, explained verdict is better than a pass/fail.

### Cited Findings
- June 2025: experts say most 24-bit files are upsampled CDs, and any file can be upsampled to 48/24 and labelled hi-res — [Headphonesty](https://www.headphonesty.com/2025/06/audio-files-upsampled-cds-higher-price-tag/)
- Tools: fakeflac-go (CLI); AudioCheckr, a pure-DSP Rust tool with upsampling detection and spectrograms (relevant to Orbis's Rust stack); browser FFT checker that flags a brick-wall cutoff at 20-22 kHz; Audio Fake Detector PRO (hi-res added in v7.7); a macOS fake-lossless detector app — [fakeflac-go](https://pkg.go.dev/github.com/drichline/fakeflac-go); [AudioCheckr (Codeberg)](https://codeberg.org/abksh/audiocheckr); [theaudiostuff checker](https://theaudiostuff.com/tools/hires-audio-checker/); [VideoHelp: Audio Fake Detector PRO](https://forum.videohelp.com/threads/420390-Audio-Fake-Detector-PRO); [dev.to macOS app](https://dev.to/doublelab/i-built-a-macos-app-to-detect-fake-lossless-audio-a46)
- Caveats: an MP3-like spectrogram can be made to look "full", and "you get more wrong guesses by that tool than anything" — [Head-Fi fake FLAC thread](https://www.head-fi.org/threads/fake-flac-identification.826737/page-2). Real hi-res shows gradual high-frequency tapering; a hard cutoff suggests a lossy source (Mar 2026 guide) — [SoniqTools](https://soniqtools.pages.dev/blog/how-to-tell-if-flac-is-real)

### Inferences
- A built-in "authenticity badge" (effective bit depth, effective bandwidth, lossy-origin likelihood, with an explanation and spectrogram) shown next to the claimed format, plus FLAC MD5 or checksum bit-rot checks on rescan, would replace three or four outside tools.

### Gaps
- AccurateRip / CUETools / bit-rot user complaints were not fetched; no sources gathered.

## 7. Mixing local files with streaming catalogs

### Takeaway
Users who mix local and streaming copies see problems: Roon's DR and analysis don't cover streaming copies, Apple's cloud matching has changed or lost local files, and some users drift away from Roon as Qobuz and Tidal Connect get good enough.

### Cited Findings
- Roon DR is shown only for local files — [Roon Help](https://help.roonlabs.com/portal/en/kb/articles/dynamic-range); Qobuz often has several editions of one album, which drives the diff request — [Roon](https://community.roonlabs.com/t/add-diffing-comparison-of-albums-functionality/209508)
- "Who's using Roon way less now that Qobuz and Tidal Connect are so stable?" (thread exists; contents not readable) — [Roon Community](https://community.roonlabs.com/t/who-s-using-roon-way-less-now-that-qobuz-and-tidal-connect-are-so-stable/324178)
- Apple Music: local files don't show up in the library, or playback comes from the cloud instead of the local drive — [Apple Community](https://discussions.apple.com/thread/256136220); [Apple Community](https://discussions.apple.com/thread/255748357)

### Inferences
- For a local-first player, the safest position is to treat local files as the master copy and never silently swap them for a streaming copy, while letting streaming fill gaps. "Your files are never replaced" is a trust selling point, given Apple's history.

### Gaps
- No 2025-2026 data on how many audiophiles mix local and streaming; no Audirvana or JRiver hybrid-library complaints gathered.
