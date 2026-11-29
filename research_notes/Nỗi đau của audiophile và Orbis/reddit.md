# Reddit voices: audiophile music player pain points and wished-for features (as of Nov 2026)

**Access method (what worked):**
- WebFetch on old.reddit.com was blocked ("unable to fetch"). curl to `www.reddit.com/.../search.json` returned 403, and `old.reddit.com` returned a 302 redirect to a login/block page. PullPush returned 429 (rate-limited).
- **What worked:** the **Arctic Shift Reddit archive API** (`https://arctic-shift.photon-reddit.com/api/posts/search?subreddit=..&title=..` and `/api/comments/tree?link_id=t3_<id>`). Every post and comment below came from that API's raw Reddit JSON: real titles, bodies, scores, dates and permalinks. Full-text `query=` searches often timed out. `title=` searches with retries worked better.
- **Caveat on scores:** Arctic Shift takes its score snapshot when it archives a post, often within hours or days of posting. The vote counts below (`N^`) are therefore lower bounds and may undercount the final Reddit score. Comment scores are taken the same way.
- WebSearch with `reddit` queries returned only Roon/Audirvana/Head-Fi forum pages and no Reddit threads, so I didn't use it as evidence.
- Subreddits I reached with results: r/audiophile, r/headphones, r/musichoarder, r/macapps, r/selfhosted, r/qobuz, r/TIdaL, r/Audirvana, r/plexamp. Searches of r/roon, r/foobar2000 and r/oratory1990 timed out repeatedly and returned nothing usable (see Gaps).

---

## Q1. Which apps do Reddit users recommend or abandon on macOS for hi-fi playback, and why?

### Takeaway
No macOS player is a clear winner. Roon is praised as the gold standard for metadata and bit-perfect playback, but people leave it over price, RAM bloat, mobile UX and slow development. Swinsian is the go-to "iTunes replacement" but is seen as barely developed. foobar2000 for Mac is called weak next to the Windows version. Apple Music's hi-res needs manual Audio MIDI fiddling. "I wish MusicBee was on Mac" comes up again and again. In 2025-26, r/macapps, r/audiophile and r/qobuz filled with indie (often "vibe-coded") native Mac players, and they meet real skepticism about longevity.

### Cited Findings
- **"Why is there not one good looking music player for mac??"** (r/audiophile, 14^, 54 comments, 2025-10-01). Top reply: "Roon? Too bad it's so expensive" (27^). "I'm not converting FLAC to ALAC every damn time" (8^, a jab at Apple Music's lack of FLAC). "unfortunately foobar on mac is kinda shit" (5^). "I wish musicbee was available for mac" (4^). Audirvana Studio is quoted at "$69,99/year or $199,99 for a one-time purchase license… pretty expensive". A Roon lifetime buyer: "boy oh boy do you ever pay for it." — [Reddit](https://reddit.com/r/audiophile/comments/1nv4dxq/why_is_there_not_one_good_looking_music_player/)
- **"Building a music player, what's something no one gets right?"** (r/musichoarder, 95^, 166 comments, 2025-12-10). "just copy musicbee but for mac please!!" (36^). "i switched back to windows just for musicbee" (6^). "Foobar 2k already almost everything everyone here wants" (7^). — [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/)
- **"Seeking an alternative to Music (formerly iTunes) on Mac"** (r/musichoarder, 29 comments, 2026-08-06). "Swinsian. That's pretty much it for the Music app design clone choices" (8^). Other picks: JRiver, Evermusic, foobar2000, Cog, Mooziac. On foobar2000: "I've found very little similarities between the Windows and Mac versions of fb2k. The Mac version needs work." One user "finally gave up and vibe coded my own iTunes replacement". Complaint about Apple Music: "change for the sake of change… They put all their resources into supporting the iOS version." — [Reddit](https://reddit.com/r/musichoarder/comments/1vhggv5/seeking_an_alternative_to_music_formerly_itunes/)
- Swinsian praise with a stagnation caveat: "I use Swinsian for about 8 years and it is just 'perfect'… pity it is not developed further" (3^). "I would pay $100 for Swinsian." (r/musichoarder, 2023-03-29) — [Reddit](https://reddit.com/r/musichoarder/comments/1263ixq/hearing_a_lot_about_swinsian_but_not_sure_it_has/)
- Doppler criticism: "literally hasn't been updated since 2023, and it makes a folder with another copy of all your music." Users also dislike buying the macOS and iOS apps separately: "Ideally, it would be a single purchase for both." — [Reddit (HiFidelity thread, r/macapps, 49^, 2025-12-16)](https://reddit.com/r/macapps/comments/1po0bzu/hifidelity_v106_released_a_native_macos_offline/)
- **Apple Music hi-res friction:** "Just got a Mac Mini for streaming" (r/audiophile, **763^**, 212 comments, 2025-10-26). OP: "It's a bit deceiving when Apple Music says it's playing hi-res lossless but you still have to go through the midi settings to get the real hi-res lossless" (104^). The LosslessSwitcher GitHub link got 23^, with the reply "I don't get why Apple don't make this a native function" (19^). Another user recommends the iTunes Remote app but notes "you can't search new music in that app" (30^). — [Reddit](https://reddit.com/r/audiophile/comments/1ogcp5s/just_got_a_mac_mini_for_streaming_i_should_have/)
- **New native/indie Mac players getting traction (2025-26):**
  - "Finally got my Bit-Perfect Audiophile Player approved for the Mac App Store! (Free & Open Source)" (r/audiophile, **305^**, 78 comments, 2026-09-11). Feedback: compilations shown as separate albums ("Plexamp handles these compilation as one album"), no DSD yet, "Damn only m1+ support", "I'd be interested in Apple Music support", and "I'm just wary of new apps recently because of lots of AI code." One user mentions buying Lysoniq to "control the Mac app residing on my Mac mini M1 with an iPhone." — [Reddit](https://reddit.com/r/audiophile/comments/1wdanqf/finally_got_my_bitperfect_audiophile_player/)
  - HiFidelity (r/macapps, 43^ on 2025-11-30 and 49^ on 2025-12-16). Requests: Homebrew install, Plex/NAS support ("NAS/ DLNA support is a deal breaker"), ReplayGain EBU R128, gapless, Atmos M4A, SACD ISO, liquid-glass design. Crash during initial library scan. — [Reddit 1](https://reddit.com/r/macapps/comments/1pab046/hifidelity_a_native_macos_offline_music_player/), [Reddit 2](https://reddit.com/r/macapps/comments/1po0bzu/hifidelity_v106_released_a_native_macos_offline/)
  - Sorana free FLAC player (r/audiophile, 11^, 2026-02-12). Users asked for an iTunes-style column browser, a promise never to "organise" or touch their library ("I will definitely not allow any software to 'organise' my library"), and DLNA streaming. A DSD playback bug: "playback stops around 30 seconds… crackling" on a FiiO K11. — [Reddit](https://reddit.com/r/audiophile/comments/1r2peqc/i_built_a_free_flac_player_for_mac_looking_for/)
  - Other r/macapps launches seen by title (score, date): Cog (39^, 2025-03-05), Musicer (77^, 2025-05), Vibe waveform player (62^, 2026-09-30), Spectro fake-lossless checker (26^, 2026-11-09), RTFM Player (2^), MadTunes ($25, 1^). Title-only evidence. — [Cog](https://reddit.com/r/macapps/comments/1j4dgud/cog_free_and_opensource_local_only_music_player/), [Vibe](https://reddit.com/r/macapps/comments/1wu6mhj/os_vibe_fast_waveformfocused_music_file_player/), [Spectro](https://reddit.com/r/macapps/comments/1xrsqtl/spectro_17_for_mac_my_fakelossless_checker_after/)
- **Qobuz's own Mac app is seen as neglected.** "Has the Qobuz Mac app been abandoned?" (r/qobuz, 10^, 2025-09-01). One user: "Extremely frustrated to the point that I started an Audirvana subscription. A subscription to make my other subscription bearable! Yuck." Another asks for the iOS app on Apple Silicon Macs (7^). — [Reddit](https://reddit.com/r/qobuz/comments/1n615zf/has_the_qobuz_mac_app_been_abandoned/). Third-party Qobuz clients drew interest: "QBZ v2.0.0… free, open source Qobuz client for Linux and Mac" (128^, 2026-07-05) — [Reddit](https://reddit.com/r/qobuz/comments/1unvfx0/qbz_v200_is_out_free_open_source_qobuz_client_for/). Loupe (10^) and MuStreamer (9^) are title-only.
- **Fidelia 2.14 with built-in Qobuz** (r/qobuz, 16^, 2026-11-25) met hostility. On the separate server fee: "'servers are a separate $49.99' - lol ... No thanks." "its like QBZ, but 99.-". Users pushed back on "vinyl-like" sound claims: "Real audiophiles don't fall for the snake oil" and "I just want my music player to play my music. Exactly how the file is." — [Reddit](https://reddit.com/r/qobuz/comments/1y5jnot/fidelia_214_a_mac_player_for_the_music_you_own/)

### Inferences
- The Mac niche looks open but crowded with low-trust newcomers. Visible maintenance and a credible long-term commitment may count for as much as features.
- "MusicBee for Mac" and "Swinsian, but developed" are the clearest wishes for a positioning shorthand.
- Sound-quality marketing ("vinyl-like", "pure") draws backlash on Reddit. Bit-perfect, transparent claims go over better.

### Gaps
- r/roon and r/foobar2000 searches timed out, so I have no direct r/roon threads on why users leave.
- I found no Reddit evidence on Amarra, HQPlayer desktop UX or JRiver Mac quality, apart from one-line mentions.

---

## Q2. Top recurring complaints

### Takeaway
The pains that come up most are: (1) subscription fatigue (strongest signal, hundreds of upvotes), (2) Roon cost, bloat and slow development, (3) multi-value tag, compilation and classical metadata handling, (4) bit-perfect and exclusive-mode breakage in streaming apps, (5) players that modify or duplicate the user's files, and (6) local-only players lacking NAS/remote support.

### Cited Findings
**Pricing and subscriptions**
- "Headphones.com has released a subscription based system-wide EQ…" (r/headphones, 121^, 160 comments, 2026-10-25). Top comment: "'Oh great ANOTHER subscription'… Id rather pay a fair price for a premium piece of software than this death by a thousand subscriptions" (**322^**). Others: "F*** subscriptions" (258^), "No lifetime access option is insane" (85^), "The ability to eq shouldn't be a subscription model… period" (69^), "It's like having a TV's picture settings behind a subscription" (27^). The vendor replied that a one-time price was coming (75^). — [Reddit](https://reddit.com/r/headphones/comments/1xfbh2d/headphonescom_has_released_a_subscription_based/)
- Roon cost: "Would love to pay for a solid app, just not Roon level of pay" (4^). "Roon was the first subscription I cut" after a job loss. "their subscription model that makes you pay money for listening your own collection." (r/audiophile "Finally got rid of Roon", 45^, 2026-11-18) — [Reddit](https://reddit.com/r/audiophile/comments/1xzqrxv/finally_got_rid_of_roon/)
- Audirvana Studio pricing was quoted in a thread as "$69,99/year or $199,99 for a one-time purchase license" and called "pretty expensive". — [Reddit](https://reddit.com/r/audiophile/comments/1nv4dxq/why_is_there_not_one_good_looking_music_player/)

**Roon reliability, UX and privacy**
- "Used Roon for 8 years. Finally walked away this year after continued RAM bloat… reboot my computer and Roon server every 1-2 days" (2^). "I think there's a market for a light weight option." — [Reddit (r/audiophile "free open source Roon alternative?", 2026-10-22)](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/)
- "The product is getting outdated with every day. On my iPhone some of the controls can not be accessed… So many unresolved issues with merging streaming services and your own library" (12^). "their Android UI is super-slow and laggy." Defenders point out that Roon already does multi-version albums, per-field metadata preference and bit-perfect playback (12^). — [Reddit](https://reddit.com/r/audiophile/comments/1xzqrxv/finally_got_rid_of_roon/)
- "Roon makes me sad every Fridays" (r/audiophile, 35^, 2025-07-25). New Tidal/Qobuz releases arrive late in Roon: "If I pay $10 sub for Tidal and paid off for Roon, I expect to use them without restrictions like these" (15^). — [Reddit](https://reddit.com/r/audiophile/comments/1m9es8d/roon_makes_me_sad_every_fridays/)
- "FYI - Roon has backdoor access to every installation" (r/audiophile, 112^, 72 comments, 2023-10-10). "Proper secure implementation would require a customer-initiated log transfer" (19^). "on a Linux box Roon runs as root… for Arc they want you to enable upnp" (18^). — [Reddit](https://reddit.com/r/audiophile/comments/174zeng/fyi_roon_has_backdoor_access_to_every_installation/)
- Other r/audiophile Roon titles (title-only): "Roon removing always on Internet requirement" (56^, 2024-02-08), "HARMAN Acquires Roon" (131^, 2023-11-27), "Qubuz/Roon made my CD collection useless" (54^, 2023-11-19). — [1](https://reddit.com/r/audiophile/comments/1alpmqr/roon_removing_always_on_internet_requirement/), [2](https://reddit.com/r/audiophile/comments/185bjjo/harman_acquires_roon_a_popular_multidevice/), [3](https://reddit.com/r/audiophile/comments/17ypubn/qubuzroon_made_my_cd_collection_useless/)

**Library and metadata**
- Top comment in the r/musichoarder player thread: "Multiple tag fields and filtering multiple tags" (**73^**). Also "Record label, perhaps producer and musician fields" (9^). — [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/)
- Multi-artist delimiter handling: "having softwares understanding that there's a delimiter (',') used for separating multiple artists and genres… Roon used to understand it but not anymore." Players confuse "Mr. Belt & Wezol" for two acts. Serato "will merge multi-artists and multi-genres into one field with no separator" (7^). — [Reddit (r/musichoarder, 31^, 2025-04-10)](https://reddit.com/r/musichoarder/comments/1jw4rwo/im_developing_a_solution_for_music_hoarders/)
- Compilations split into separate albums was the first bug report on the 305^ Mac App Store player. — [Reddit](https://reddit.com/r/audiophile/comments/1wdanqf/finally_got_my_bitperfect_audiophile_player/)
- Library integrity: "I will definitely not allow any software to 'organise' my library." — [Reddit](https://reddit.com/r/audiophile/comments/1r2peqc/i_built_a_free_flac_player_for_mac_looking_for/). Doppler makes "another copy of all your music." — [Reddit](https://reddit.com/r/macapps/comments/1po0bzu/hifidelity_v106_released_a_native_macos_offline/). "my current player (quodlibet) cannot be trusted to leave them [playlists] alone - hence my requirement to 'lock' playlists." — [Reddit](https://reddit.com/r/musichoarder/comments/1jw4rwo/im_developing_a_solution_for_music_hoarders/)
- Roon's metadata engine is what switchers miss most: "All I missed was how perfectly roon indexes even the messiest libraries." "Roon's essential features are metadata fixing and bit perfect playback." — [Reddit](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/)

**Bit-perfect and exclusive mode**
- Tidal desktop 2.46 (Oct 2026) broke exclusive mode on macOS: "DAC exclusive mode on Mac is not working after recent update" (11^, 2026-10-27), with "no sound at all" for some and "cutting off the first 2-3 [seconds]" for others. Fixed in 2.47 ("Fixed no sound in Exclusive Mode on some external DACs on macOS"). One user: "exclusive mode Tidal bug that forced my Windows volume to 100%… my ears are still ringing. I am now a Qobuz user." — [Reddit](https://reddit.com/r/TIdaL/comments/1xgncc9/dac_exclusive_mode_on_mac_is_not_working_after/)
- Recurring r/TIdaL titles on Android exclusive-mode loss (2024-2026, 11-26^ each). Title-only. — [Megathread](https://reddit.com/r/TIdaL/comments/1fhigcq/android_usb_dac_exclusivebitperfect_mode_bug/), [Request](https://reddit.com/r/TIdaL/comments/1novtgf/request_to_get_back_exclusive_mode_for_usb_dacs/)
- Apple Music sample-rate switching is manual. See the 763^ Mac Mini thread and LosslessSwitcher in Q1.

**Classical**
- "Some kind of sorting that makes sense for classical music 🥲" (5^). — [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/)
- "Best practices for the dreaded classical music tagging" (r/musichoarder, 10^, 27 comments, 2025-04-15). "most media players do support the Composer tag. However… you get all the tracks so 1-Allegro, 1-Allegro etc of all the compositions… The problem (and the work) starts when you want to have compositions… a custom tag e.g. Work." Conductor tag: "Very few things support it… depending on the device there might not even be a way to see it." Users don't want "a ton of soloists and conductors and orchestras" cluttering the artist list. — [Reddit](https://reddit.com/r/musichoarder/comments/1jzyr51/best_practices_for_the_dreaded_classical_music/)
- "Streamer for classical music" (r/audiophile, 9^, 2025-12-25). Users report that Volumio and moOde lack a Composer sort and that "Roon is smart about composers vs artists." One user tried to retag via ChatGPT and found that "the LLM regularly skips data packages." Another went back to CDs because "Everything just works." — [Reddit](https://reddit.com/r/audiophile/comments/1pv306s/streamer_for_classical_music/)
- Boolean AND search for classical: "a HUGE livability increase for calssical fans who might be looking through several copies of Norma with maria callas." — [Reddit](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/)

**Mobile and remote**
- Plexamp, Navidrome+Tailscale, Plex+WiiM and Jellyfin are common NAS setups. In "Anyone here running a NAS just for lossless playback?" (r/audiophile, 27^, 70 comments, 2026-02-07), the top comment is "I host FLAC on my Plex media server. Play it on WiiM" (23^). — [Reddit](https://reddit.com/r/audiophile/comments/1qy3t8r/anyone_here_running_a_nas_just_for_lossless/)
- "You know if apple let us do lossless hi res airplay, i wouldn't even bother with this shit. Software with network features is painful… very fragile." — [Reddit](https://reddit.com/r/audiophile/comments/1xzqrxv/finally_got_rid_of_roon/)
- "I want streaming to my devices to work every time, without fail… start songs from the beginning rather than having my AVR cut in 5 seconds into the song." — [Reddit](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/)
- r/TIdaL: "Many users have been demanding to remote Tidal on PC with the Tidal mobile app for a long time" (21^, 2023-12-26). Title-only. — [Reddit](https://reddit.com/r/TIdaL/comments/18r3tnt/many_users_have_been_demanding_to_remote_tidal_on/)

**EQ**
- Interest in Mac EQ without virtual devices: "Built a free and open-source macOS EQ app that works without virtual devices and supports AutoEQ/REW profile import" (r/headphones, 53^, 2026-06-08). Title-only. — [Reddit](https://reddit.com/r/headphones/comments/1u0dbrl/built_a_free_and_opensource_macos_eq_app_that/)
- EQ is divisive. "Does anyone else just not EQ and not care?" (151^, 249 comments, 2026-10-30) vs "always EQ their headphones" (29^, 41 comments). Title-only. — [Reddit](https://reddit.com/r/headphones/comments/1xjezsy/does_anyone_else_just_not_eq_and_not_care_about/)
- oratory1990's preset list is still maintained and reposted ("update 26.11.26", 40^). — [Reddit](https://reddit.com/r/headphones/comments/1y61yoc/oratory1990s_list_of_eq_presets_update_261126/)

### Inferences
- A one-time or fair-priced licence is a strong differentiator. The 322^/258^ anti-subscription comments are the highest-voted single data points I found.
- "Never modify or duplicate my files; keep your own database" is a near-universal demand. It matches Roon's praised design, which keeps its database separate and offers a per-field metadata preference.
- Exclusive-mode regressions in Tidal show that bit-perfect output is fragile even at large vendors. A player that reliably holds hog mode and switches sample rate on macOS addresses a live pain.

### Gaps
- I found no Reddit threads specifically about "fake hi-res" beyond the Spectro fake-lossless checker launch (title only).
- There was no r/oratory1990 data (timeouts). The per-device AutoEQ-on-Mac evidence is limited to titles.

---

## Q3. Explicit feature wishes no app (or few apps) provide

### Takeaway
The concrete wishes are: multi-value tag filtering and boolean AND search, real (non-repeating) shuffle and "shuffle from here", ReplayGain, synced lyrics from LRC/LYRICS tags, waveform seekbar, global hotkeys, FLAC+CUE playback without splitting into tracks, classical work/composer views, multi-version album handling, NAS/SMB/Subsonic sources, an iPhone remote for a Mac player, a folder-tree browser plus queue, a column browser, and one purchase covering Mac and iOS.

### Cited Findings (all from r/musichoarder 95^ thread unless noted — [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/))
- "Multiple tag fields and filtering multiple tags" (73^). Adding BPM and Key: "a playlist with music from 1985, in the key of A in the range of a certain BPM" (17^). Custom overlapping tags (slow/fast/romantic/christmas) (7^).
- "Replay gain is a must." (20^)
- "Global keyboard shortcuts to Play/pause, Next, previous songs. Foobar 2k has this feature." (16^)
- "some people like to listen full albums, some people like to listen to playlists... your UI should work for both" (14^). "make the albums stand out in the list" (9^, MusicBee screenshot).
- Shuffle: "Shuffle never shuffles" (9^). "random with a criteria… don't repeat a single freaking song… deduplicating song names before randomizing" across remix and quality versions (8^). "Randomize after this song. Remove tracks before or after this song" (8^).
- "Waveform Display as Progress Bar. like foobar2000 plugin waveform seekbar" (9^)
- Synced lyrics: "I don't know of any that would read LYRICS tags with timestamps and display the lyrics like on Spotify/Apple Music" (7^).
- "NAS music playback support" (11^). Jellyfin, Plex or SMB as sources (5^).
- "Why does seemingly every music app decide that the track is the primary unit? If I rip a cd, I'd like to be able to add the flac/cue (possibly embedded cue) to my library." (5^)
- "Basically Symfonium with a crossfader" (5^).
- **Boolean AND search:** "only hits that match both show up… Been begging roon for this for literally years… I would leave them over this issue in a heartbeat." — [Reddit (r/audiophile, 2026-10-22)](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/)
- **"I wish I could more easily just see a list of songs for an artist"** in Roon. "Plexamp is a terrible user experience." — [same thread](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/)
- **Multiple versions of the same album** (CD rip, SACD rip, vinyl rip, remasters) shown as identifiable editions. A user built a tagging tool for exactly this after leaving Roon for Lyrion. — [same thread](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/)
- **Folder tree plus queue on macOS:** "Is there any macOS music player with a real folder tree (sidebar) + queue?" (r/musichoarder, 4^, 2026-02-27). Answers point to monoPlayer, foobar2000 with layout editing, Cog and QuodLibet. The OP still found that the experience "isn't really there without some kind of library/indexing step." — [Reddit](https://reddit.com/r/musichoarder/comments/1rg83vg/is_there_any_macos_music_player_with_a_real/)
- **Column browser (iTunes-style)** and a read-only library guarantee. — [Reddit](https://reddit.com/r/audiophile/comments/1r2peqc/i_built_a_free_flac_player_for_mac_looking_for/)
- **Sort Album Artist / last-name sorting** that Swinsian only picks up after a restart. — [Reddit](https://reddit.com/r/musichoarder/comments/1vhggv5/seeking_an_alternative_to_music_formerly_itunes/)
- **iPhone remote for a Mac-based player.** The iTunes Remote app can't search new music (30^ comment), and a user bought Lysoniq to control a Mac mini from an iPhone. — [Reddit](https://reddit.com/r/audiophile/comments/1ogcp5s/just_got_a_mac_mini_for_streaming_i_should_have/), [Reddit](https://reddit.com/r/audiophile/comments/1wdanqf/finally_got_my_bitperfect_audiophile_player/)
- **Auto sample-rate switching for Apple Music** as a native feature ("I don't get why Apple don't make this a native function", 19^). — [Reddit](https://reddit.com/r/audiophile/comments/1ogcp5s/just_got_a_mac_mini_for_streaming_i_should_have/)
- **Day-one new releases** from streaming services inside the audiophile player. — [Reddit](https://reddit.com/r/audiophile/comments/1m9es8d/roon_makes_me_sad_every_fridays/)
- **Plexamp wish list** (r/plexamp, 14^, 2024-03-29) and "I wish PlexAmp had Siri shortcut support" (6^, 2023-09-22). Title-only. — [Reddit](https://reddit.com/r/plexamp/comments/1bqawha/plexamp_wish_list/), [Reddit](https://reddit.com/r/plexamp/comments/16pimvt/i_wish_plexamp_had_siri_shortcut_support/)
- **Lean, local-first preference** from a minority: "extremely lean… no streaming support, assumption is that all files are local… only replay gain support". — [Reddit](https://reddit.com/r/musichoarder/comments/1jw4rwo/im_developing_a_solution_for_music_hoarders/)

### Inferences
- Orbis features that match Reddit wishes directly: multi-value tag and credit handling, band lineups and credits, verified artist/album renames, and classical-aware views. Boolean AND filtering across tags and labels, multi-edition albums, real shuffle and synced LRC lyrics are cheap but visible wins.
- An iPhone remote or companion for a Mac-hosted player, plus one licence covering both, is an underserved combination on Mac.

### Gaps
- I couldn't verify Reddit claims that specific apps already support these wishes (for example foobar2000 Mac layouts). Those are user assertions.
- I have no upvote data for features in r/roon's own feature-request threads, because r/roon was unreachable via the archive.
