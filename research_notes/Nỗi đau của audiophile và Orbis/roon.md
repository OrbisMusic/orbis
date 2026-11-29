# Audiophile pain points with Roon (as of late Nov 2026)

Research date: 2026-11-29. Most evidence comes from the Roon Community forum (community.roonlabs.com), plus trade press and other forums. Reddit (r/roon, r/audiophile) did not show up in search results, and the Steve Hoffman forum returned HTTP 403, so Reddit voices are **not** represented (see Gaps).

## 1. Most-voted feature requests that are still open (Roon Community "Feature Suggestions", sorted by votes)

### Takeaway
Users have voted most for **access outside the Core**: ARC on desktop (1,028 votes), multiple streaming accounts and family profiles (497), Atmos playback (325), and ARC support for SD cards (228). Library-curation requests have been open since 2015-2017: personal notes on albums, shuffle by album, saved zone groups, party mode, a podcast section, and search by label. Many have waited 4-11 years. Roon also caps how many votes each user can cast, so the counts understate demand.

### Cited Findings
Vote counts come from the category JSON sorted by votes, fetched 2026-11-29 — [Feature Suggestions by votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes). Age is measured from the date the thread was created.

| Rank | Request | Votes | Created (age) | Status / last activity |
|---|---|---|---|---|
| 1 | Roon ARC for Desktop / Laptop (Win, Mac, Linux) | **1028** | Sep 2022 (~4 yrs) | Open, last post Nov 2026 |
| 2 | Multiple Streaming / Family Accounts and Roon Profiles (Tidal, Qobuz) | 497 | May 2017 (~9.5 yrs) | Open, Jul 2026 |
| 3 | Playback of Atmos | 325 | Jan 2020 (~7 yrs) | Open, Nov 2026 |
| 4 | ARC: Support External Storage (SD / microSD) | 228 | Sep 2022 | Open, Nov 2026 |
| 5 | Search by record label outside library | 197 | Aug 2020 (~6 yrs) | Open |
| 6 | Hi-Res on Android? UAPP integration? | 195 | Sep 2021 (~5 yrs) | Open |
| 7 | Podcast section | 184 | Jun 2015 (**~11.5 yrs**) | Open, Oct 2026 |
| 10 | Shuffle albums (Roon picks albums at random) | 160 | Mar 2017 (~9.7 yrs) | Open, Jul 2026 |
| 11 | Save Grouped Zones | 152 | Feb 2017 (~9.8 yrs) | Open, Sep 2026 |
| 13 | My Live Radio in ARC | 147 | Sep 2022 | Open |
| 14 | **Adding own notes (reviews, biographies, web links) to albums, artists, compositions, playlists** | 143 | Jun 2015 (**~11.5 yrs**) | Open, Oct 2026 |
| 15 | ARC for Android Automotive | 131 | Jan 2023 | Open |
| 16 | Tidal Daily Discovery / My New Arrivals | 128 | Mar 2022 | Open |
| 17 | Bandcamp integration (or Bandcamp metadata) | 118 | Jan 2016 (~11 yrs) | Open |
| 18 | Google Nest Hub as Roon Display | 112 | May 2020 | Open |
| 19 | Automate Qobuz library album replacement | 106 | Apr 2024 | Open |
| 20 | Party Mode / "Do No Harm" profile security | 103 | Jul 2015 (~11 yrs) | Tagged "On roadmap, low on list" for years |
| 21 | Bookmarks on ARC | 101 | Sep 2022 | Open |
| 22 | Linux Roon Control GUI | 95 | Mar 2017 | Tagged "not on roadmap, you may try to use Wine" |
| 23 | Customize home screen and menus | 95 | Feb 2021 | Open |
| 25 | Apple Music integration | 92 (622 posts, 69k views) | Jun 2017 | Open |
| 27 | 1.536 MHz PCM / DSD1024 support | 89 | Mar 2022 | Open |
| 28 | Recognize / list duplicate songs in playlists | 88 | Jan 2018 | Open |
| 29 | Roon Radio: ban artists completely | 86 | Jan 2019 | Open, last post May 2024 |
| 30 | Integration with Discogs | 83 | Dec 2019 | Open |

The same listing shows these as delivered: remote streaming outside the home (ARC, 168 votes, delivered with 2.0 in Sep 2022), native Apple Silicon (165), Qobuz-over-Tidal preference (build 987), and ARC CarPlay — [same source](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes).

Other open threads from the all-time top list (votes / likes):
- "Solve the library/non-library conundrum and all the complexities it creates for tagging, focus, playlists etc" (31 votes, 252 likes, 2021) — [top.json](https://community.roonlabs.com/c/roon/feature-suggestions/12/l/top.json?period=all)
- "Please make it NOT skip songs when 'audio file is loading slowly' error occurs" (73 votes, 2020) — same source
- "Roon, could you please get the basic usability stuff out of the way whilst you blaze new trails" (248 likes, 205 posts, 2020) — same source
- "Getting back to Roon's core purpose" (2017) and "Roon 1.4 request: rethink UX for consistency and convenience" (2017) — same source

Comments about the voting process itself:
- Users complain that the vote allowance per user is too small. Staff replied that unlimited votes "would be detrimental" — [Increase number of votes (resolved: not going to happen)](https://community.roonlabs.com/t/increase-number-of-votes-resolved-not-going-to-happen/168310)
- One member: "Feature suggestions have had a very low conversion rate to product." Another counters that ARC was a widely voted request that got built — [Feature suggestions: are we happy with where they are?](https://community.roonlabs.com/t/feature-suggestions-are-we-happy-with-where-they-are/228603)

### Inferences
- The most-voted gap (ARC on desktop, 1,028 votes) is essentially "let me play my library on a laptop away from the server, without running a Core." A native macOS app that plays a local library on its own, with no server, answers this request by design.
- Many of the oldest open requests are about curation and personal data: personal notes and reviews, banning artists from radio, shuffling by album, finding duplicates, browsing by label, Bandcamp and Discogs metadata. Roon has favoured streaming integrations instead. These features are cheap for a local-first player and are differentiators with high goodwill.
- Requests for Atmos playback and DSD1024 / 1.536 MHz show that the high-end segment wants format support that Roon has not shipped.

### Gaps
- Vote counts understate demand, because each user has a limited number of votes. The JSON gave no open/closed flag, so status is inferred from title tags and last activity.
- The vote-sorted list covered only the top 30. Requests ranked below 30 (convolution and PEQ UX, tag editing) were not enumerated.

## 2. Recurring complaints by theme

### Takeaway
Six complaints come up again and again. Updates break things and cannot be declined. The architecture is fragile: a Core server, auto-discovery networking, and minimum OS requirements that removed support for 2026-era NAS and Mac setups. Databases corrupt. Large libraries get slow. Roon's metadata overrides users' file tags. Classical music handling is poor. On pricing, the lifetime licence went from $499 to $699 (2019) to $829.99 (2023), against a stated intent to eventually eliminate it. The 2023 Harman (Samsung) acquisition left people worried about the company's future.

### Cited Findings

**Reliability and updates (2024-2026)**
- In May 2026, a thread titled "Another Update, Another Bunch of Problems" reported that after an update the iPhone app intermittently could not find the server, zone icons became generic, and there were gaps between tracks. An August 2026 follow-up said music stopping mid-song had returned. Other users complained that every update "breaks just as many things as it fixes." No staff reply was visible on page 1 — [community.roonlabs.com/t/319983](https://community.roonlabs.com/t/another-update-another-bunch-of-problems/319983)
- A February 2026 thread reported slowness after an update. In March 2026, users reported lag across all controllers, and one said "the last Roon update bricked Roon Core on my Synology DS218+" — [search summary of community threads, incl. Roon turned to mush on latest update](https://community.roonlabs.com/t/roon-turned-to-mush-on-latest-update/315466)
- February 2024, from a lifetime subscriber since 2017: zone dropouts that support called a "well-known issue with no current solution in sight". He was also angry about "not giving users the ability to say 'do not update'!!!" and cited the 2021 Build 880 failure. Another user wrote: "Roon support was always mediocre and has recently become catastrophically bad." — [Alternatives to Roon (Feb 2024)](https://community.roonlabs.com/t/alternatives-to-roon/264675)
- Roon Server 2.65+ moved to .NET 10 with new minimum requirements (announced for Apr 20, 2026, effective Apr 27). Incompatible servers simply do not start, and there is "no easy way to revert." This drops macOS 10/11, Synology DSM ≤7.1, QNAP QTS/QuTS 5.x, Linux from before ~2019, and some boutique high-end servers. Owners reacted "with anger and despair." 2.71 (Aug 2026) reportedly caused problems on macOS 12/13; the source calls these reports unconfirmed. Caveat: the article's own dates are inconsistent — [StereoGuide](https://stereoguide.com/guides/streaming-en/roon-server-no-longer-running-update-renders-many-macs-qnap-synology-and-high-end-servers-unusable/)
- The same 2026 update worried users of other vendors' Roon-based products — [dCS Community: "Roon new version to come, shall Roon users worry?"](https://dcs.community/t/roon-new-version-to-come-shall-roon-users-worry/8715); [Antipodes forum: New Roon on 20 April](https://antipodes.support/t/new-roon-on-20-april/4372)

**Architecture and networking complexity**
- May 2025, "Giving up Roon": the original poster wants "something that does what Roon does but is reliable." A reply argues: "Ultimately, Roon should be adapting to the user, not expecting the user to adapt to Roon." Another says: "Roon's reliance purely on auto discovery is its biggest Achilles heel," and wants a way to connect by manual IP. Defenders answer with Roon's guidance to keep a simple, all-wired network — [Giving up Roon](https://community.roonlabs.com/t/giving-up-roon/300580.md)
- A March 2026 blog post notes that people looking for Roon alternatives on r/selfhosted often cite setup complexity as the main pain point. This is a secondary source — [blog](https://homepage-41o.pages.dev/podcasts/roon-alternative-nas-webdav-smb)
- When Roon is used across many platforms, QA has to cover all of them. A forum member suggests Roon underestimated this — [Alternatives to Roon](https://community.roonlabs.com/t/alternatives-to-roon/264675)

**Offline and internet dependence (Roon 2.0, Sep 2022; partly reversed)**
- Roon 2.0 removed the local search engine, so search failed with no internet. Users reported that offline playback of local files was crippled. Staff said users could stay on 1.8 Legacy, or use ARC for offline listening (the Core must still be online). The restore-offline request became a top-voted thread, and some users moved to Audirvana — [Roon 2.0 and internet connectivity](https://community.roonlabs.com/t/roon-2-0-and-internet-connectivity/215464?page=3); [So to implement ARC you had to... disable playback of local files when Internet is down?](https://community.roonlabs.com/t/so-to-implement-arc-you-had-to/215466)
- Local search and offline functionality were later restored in Build 1365 (2023), per the thread title — [Bring back local search / offline functionality [restored with Build 1365]](https://community.roonlabs.com/t/bring-back-local-search-offline-functionality-for-offline-roon-core-restored-with-build-1365/214005/484)
- Album and artist information is moving to the cloud rather than the local database — [Roon 2.0 and internet connectivity](https://community.roonlabs.com/t/roon-2-0-and-internet-connectivity/215464?page=3)

**Database corruption and large-library performance**
- Support's standard advice for corruption is to restore the oldest backup that predates it. Corruption can be silent and surface during a database-format upgrade. Users cite LevelDB corruption messages, backups Roon cannot recognize, and recurring corruption on a Nucleus One during the library build (2025-26 ref# threads) — [Recurring database corruption on Nucleus One](https://community.roonlabs.com/t/recurring-database-corruption-on-roon-nucleus-one-during-library-build-ref-a6smow/325532); [Roon unable to recognize database backups](https://community.roonlabs.com/t/roon-unable-to-recognize-database-backups-due-to-possible-corruption-ref-tyhl2l/324914); [There was an issue loading your database every few days](https://community.roonlabs.com/t/there-was-an-issue-loading-your-database-every-few-days/233914)
- Large libraries: one user with 200K+ FLAC tracks reports slow search and slow album display. A 280,000-track library had slow search that was blamed on corruption and folder structure. Another reports 10-30 second delays loading albums or starting tracks, for both local files and Qobuz — [Large Collection (280,000 Tracks) Slow search](https://community.roonlabs.com/t/large-collection-280-000-tracks-slow-search/236416?page=8); [Sluggish performance, large collection](https://community.roonlabs.com/t/sluggish-performance-large-collection/243781?page=11); [Long delays (10-30 s)](https://community.roonlabs.com/t/long-delays-up-to-10-30-seconds-for-loading-albums-or-start-playing-tracks-both-local-and-qobuz/317137?page=3)

**Metadata overriding user tags**
- Roon's help docs say that by default "Roon's metadata overrides the information from your file tags". "Prefer File" does not mean "File Tags Only." Roon cannot edit file tags at all — [Roon help: Editing and Grooming](https://help.roonlabs.com/portal/en/kb/articles/editing-and-grooming-your-collection); [File Tag Best Practice](https://help.roonlabs.com/portal/en/kb/articles/file-tag-best-practice)
- Thread titles show how long this has gone on: "Despite all Prefer File settings Roon often decides to use its own track names", "Roon refuses to use my metadata tags, insists on tags from first file in directory", "Roon is ignoring my file data", "Can't set preference for track artist metadata from file" — [90201](https://community.roonlabs.com/t/despite-all-prefer-file-settings-roon-often-decides-to-use-its-own-track-names/90201); [195371](https://community.roonlabs.com/t/roon-refuses-to-use-my-metadata-tags-insists-on-tags-from-first-file-in-directory/195371); [38027](https://community.roonlabs.com/t/roon-is-ignoring-my-file-data/38027); [314114](https://community.roonlabs.com/t/cant-set-preference-for-track-artist-metadata-from-file-ref-n0lyl1/314114)
- Some fields, such as composer, cannot be set to Prefer File. The library-wide preference applies only to new imports and albums never edited, so users fix albums one at a time — [Question about metadata preference](https://community.roonlabs.com/t/question-about-metadata-preference/7640); [Using local file tags](https://community.roonlabs.com/t/using-local-file-tags/182546)

**Classical music**
- Thread titles span 2018-2025: "Roon is simply unusable for classical collectors", "Classical Search Still Sucks", "Still severely flawed for classical music", "Terrible classical music interface", "Still Very Frustrating Search" — [101937](https://community.roonlabs.com/t/roon-is-simply-unusable-for-classical-collectors/101937?page=10); [59299](https://community.roonlabs.com/t/classical-search-still-sucks/59299); [142905](https://community.roonlabs.com/t/still-severely-flawed-for-classical-music/142905); [320796](https://community.roonlabs.com/t/still-very-frustrating-search/320796)
- Specific failures:
  - Composers tagged as performers break composer views.
  - Orchestras appear as composers.
  - Composer searches miss box sets.
  - "Complete Works of Composer X" doesn't show up under that composer.
  - Albums credited to "Various Artists" on streaming services are hard to find.
  
  Sources — [305231](https://community.roonlabs.com/t/complete-works-of-composer-x-dont-appear-if-i-search-for-the-composer/305231.md); [242423](https://community.roonlabs.com/t/composer-search-problems/242423); [119015](https://community.roonlabs.com/t/problem-in-composer-view-displaying-only-partial-data/119015)
- Roon overhauled search in Dec 2021, including a classifier for classical queries. Some classical users said search got much better — [Roon blog](https://blog.roonlabs.com/overhauled-search/); [Search Overhauled thread](https://community.roonlabs.com/t/roon-search-overhauled-2021-12/181368)
- Audirvana is said to have "UI issues esp on Classical" too, so classical handling is weak across the category — [Giving up Roon](https://community.roonlabs.com/t/giving-up-roon/300580.md)

**DSP (MUSE) limitations**
- Roon's clipping indicator fires on a single clipped sample. Roon clamps overs, and the official advice is to add headroom by hand. There is no automatic post-DSP gain management. A request for a "Post-DSP Volume Limiter / Auto Headroom Management" exists. Users report needing -10 dB headroom with REW convolution filters, and clipping with PEQ on bass-heavy tracks — [Roon help: Headroom Management](https://help.roonlabs.com/portal/en/kb/articles/dsp-engine-headroom-management); [Post-DSP Volume Limiter request](https://community.roonlabs.com/t/post-dsp-volume-limiter-auto-headroom-management/307812); [PEQ clipping thread](https://community.roonlabs.com/t/peq-in-roons-dsp-leads-to-clipping-on-some-bass-heavy-tracks/30158); [Convolution Filters and Headroom](https://community.roonlabs.com/t/convolution-filters-and-headroom-correlation/243506)
- The convolution engine uses 64-bit float throughout, so the complaint is about UX and gain staging, not precision. Some users move DSP to HQPlayer or Dirac — [Roon help: Convolution](https://help.roonlabs.com/portal/en/kb/articles/dsp-engine-convolution)

**Pricing and subscription**
- Nov 2019: the lifetime price went from $499 to $699 with no advance notice. Roon said "lifetime is not a viable business model for our future" and "We will eventually eliminate the lifetime entirely." Users called it a 40% jump, and some threatened to move to Audirvana — [Lifetime price increase, $499 -> $699](https://community.roonlabs.com/t/lifetime-price-increase-499-699/84339); [Roon Lifetime Pricing](https://community.roonlabs.com/t/roon-lifetime-pricing/96601)
- Jan 1, 2023: monthly and annual prices changed, and lifetime became $829.99. The thread was mostly complaints — [Upcoming change to Roon subscription prices](https://community.roonlabs.com/t/upcoming-change-to-roon-subscription-prices-january-1st-2023/222476); [Audiophile Style: New Roon Pricing 2023](https://audiophilestyle.com/forums/topic/67038-new-roon-pricing-2023/); [AVS Forum: Roon Price Increase](https://www.avsforum.com/threads/roon-price-increase.3104034/)
- Current (Black Friday, Nov 27-30 2026): $14.99/month, annual $99.99 for the first year then the regular rate (not shown), lifetime $749.99. The page is unclear whether lifetime stays on offer after the promotion — [roon.app/en/pricing](https://roon.app/en/pricing)

**Harman / Samsung acquisition (Nov 2023)**
- Harman said Roon would run as a standalone business with its existing team — [Samsung Newsroom](https://news.samsung.com/global/harman-acquires-roon-a-popular-multi-device-multi-room-audio-technology-platform); [What Hi-Fi](https://www.whathifi.com/us/news/harman-acquires-roon-heres-what-that-means-for-subscribers)
- Users worried that lifetime licences would not be honoured, that new purchases could be cut off, and that Samsung might charge for updates or new features. Commenters noted lifetime had gone from $499 to $829.99 — [Roon acquired by Harman International [Feedback]](https://community.roonlabs.com/t/roon-acquired-by-harman-international-feedback/259783); [Audiophile Style thread](https://audiophilestyle.com/forums/topic/69011-article-harman-acquires-roon)

**Mobile and platform coverage**
- Votes for: ARC on desktop (1,028), ARC SD-card storage (228), hi-res on Android / UAPP (195), ARC bookmarks (101), Linux control GUI (95, "not on roadmap, try Wine"). Together these show that mobile and offline-portable use remains a sore point — [votes listing](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes)

**Radio / Valence**
- "Roon Radio: Option to ban artists completely" (86 votes, open since Jan 2019) — [votes listing](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes)

### Inferences
- The main underlying complaint is a **loss of control**:
  - Forced updates that can't be declined or rolled back.
  - The server stops starting after an OS-requirement bump.
  - Roon's cloud metadata wins over the user's tags.
  - Gain staging is left to the user.
  
  A standalone app that is file-tag-first, keeps old versions available, and supports a "never override my tags" mode answers each of these directly.
- Database fragility on libraries of 200-300K tracks shows there is room for a Rust-native, crash-safe library database (WAL, checksums, versioned backups) that rescans fast.
- On DSP, the opportunity is automatic headroom: measure peak gain after the filter, offer an optional limiter, and plot the clipping per track. That beats a single blinking clipping light.
- Classical metadata is still unsolved across the category, both in Roon and in Audirvana. A work/movement/performer model that follows the user's tags is a real differentiator.

### Gaps
- No r/roon or r/audiophile threads surfaced in search, so I have no Reddit upvote counts. Head-Fi and Audio Science Review threads were not fetched. The Steve Hoffman forum thread "Anybody else having issues w/ Roon lately?" returned HTTP 403.
- I found no confirmed 2025-2026 announcement that the lifetime plan was discontinued. The Black Friday 2026 page still lists lifetime at $749.99.
- I found no source on specific UI-redesign backlash in 2025-2026, or on a new "Roon 3".
- Complaints about Valence and recommendation quality beyond the ban-artists request were not researched.

## 3. Why people leave Roon and what they switch to

### Takeaway
People leave because of instability after updates, network and Core complexity, poor support, cost, and fears about the acquisition. The usual destinations are Plexamp (named "closest"), Audirvana, LMS (Lyrion), JRiver, Apple Music for non-technical users, and the apps that streamer makers ship. Many long-time users insist that nothing matches Roon's full feature set, especially its metadata-rich browsing and multi-room.

### Cited Findings
- Plexamp with Plex Pass streaming to Raspberry Pi/ropieee endpoints "works flawlessly" as a fallback when Roon misbehaves. Audirvana gets suggestions, but Audirvana Studio "has serious shortfalls compared to Roon". Apple Music is suggested for non-technical users. Others say there is "no alternative that comes close" — [Alternatives to Roon (Feb 2024)](https://community.roonlabs.com/t/alternatives-to-roon/264675)
- May 2025: LMS is called "free and excellent"; PlexAmp "comes closest"; JRiver is "an excellent UPnP product but no streaming"; Audirvana has "UI issues esp on Classical"; Naim and Cambridge Audio's own apps "do well". One user would rather return to vinyl and CD than find a replacement — [Giving up Roon](https://community.roonlabs.com/t/giving-up-roon/300580.md)
- After Roon 2.0 removed offline search, some users moved to Audirvana to keep offline access to local files — [Roon 2.0 and internet connectivity](https://community.roonlabs.com/t/roon-2-0-and-internet-connectivity/215464?page=3)
- After the 2019 price increase, users threatened to switch to Audirvana — [Lifetime price increase thread](https://community.roonlabs.com/t/lifetime-price-increase-499-699/84339)
- On r/selfhosted, setup complexity is cited as the main reason people look for alternatives. Volumio is the most-listed self-hosted alternative, and foobar2000 tops AlternativeTo overall — [blog (secondary)](https://homepage-41o.pages.dev/podcasts/roon-alternative-nas-webdav-smb); [AlternativeTo](https://alternativeto.net/software/roon-music-player-)
- Other "alternatives" threads: [ROON alternatives, software or hardware](https://community.roonlabs.com/t/roon-alternatives-software-or-hardware/99226); [Roon is not for me, but what is?](https://community.roonlabs.com/t/roon-is-not-for-me-but-what-is/59764?page=3); [WhatsBestForum: Roon alternatives?](https://www.whatsbestforum.com/goto/post?id=1013634)

### Inferences
- The people who leave rarely find an app with an equivalent feature set. They trade features for reliability (Plexamp, LMS) or for sound and simplicity (Audirvana). The open niche is **Roon-grade metadata and browsing in a reliable, standalone, local-first app with no Core server**: a single native macOS app.
- Plexamp being called "closest" suggests users value its offline and mobile story and its fluid UI. Audirvana's appeal is its single-machine simplicity. Orbis already has that simplicity on macOS.

### Gaps
- I found no quantitative churn data such as subscriber numbers or surveys. All departure evidence is anecdotal forum posts.
- Reddit "what did you switch to" threads with vote counts were not reachable in this session.
