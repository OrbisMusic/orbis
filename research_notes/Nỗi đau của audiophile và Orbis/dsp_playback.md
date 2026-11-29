# Audiophile wishes and pain points: DSP, EQ, room correction, upsampling/DSD, volume, playback, testing, spatial (as of late 2026)

Method note: about 20 web searches and fetches (WebSearch/WebFetch). Search mostly surfaced Roon Labs Community, Audiophile Style, Head-Fi, Apple Community, GitHub and blog sources. **Reddit (r/headphones, r/audiophile, r/oratory1990) threads did not come up in any search**, so Reddit sentiment is a gap: none of the claims below are sourced from Reddit. Several forum threads are older than 2023; this is flagged where it matters.

## 1. Headphone EQ: AutoEq integration, per-device profiles, auto-switching, targets, loudness compensation, preamp/clipping

### Takeaway
Mac users get headphone correction from a patchwork of system-wide menu-bar apps (FineTune, DeviceEQ, SoundMax, eqMac, SoundSource, HeadphoneEQ, an open-source Rust "EQ" built on CoreAudio process taps), each with limits: capped filter counts, the default device only, unsigned builds. Desktop players do not switch an EQ profile automatically when the output device changes. Roon only does this in its mobile ARC app. A player that is bit-perfect when EQ is off and switches AutoEq profiles by output device and DAC is a clear gap.

### Cited Findings
- **Per-device profiles exist only in system-wide utilities.** FineTune (open source, macOS menu bar): "Each device remembers its assigned profile independently"; it imports EqualizerAPO ParametricEQ.txt (PK/LS/HS only); limits are "Up to 10 filters per profile", with profiles "fetched on demand from the AutoEQ database and cached locally". Its guide does not mention auto-switching. — [FineTune AutoEq guide](https://github.com/ronitsingh10/FineTune/blob/main/guide/autoeq.md)
- DeviceEQ gives each output device its own EQ, can switch the Mac's output when a device connects, and reads AutoEq parametric files as-is. — [DeviceEQ](https://device-eq.martijndierckx.be/)
- SoundMax (free) has per-device profiles and about 150 built-in AutoEq presets, but only a fixed 10 bands, "so it can't match every AutoEQ profile exactly". — [SoundMax GitHub](https://github.com/snap-sites/SoundMax); summarized in search results
- An open-source "free system-wide parametric EQ for macOS… No audio driver needed. Built in Rust with Core Audio process taps" imports AutoEq/EqualizerAPO files. It is not notarized, so Gatekeeper blocks the first launch. — [dylenq/macos-parametric-eq](https://github.com/dylenq/macos-parametric-eq). This shows Rust plus CoreAudio taps is a workable path, and that the competition is hobby-grade.
- A user reported that SoundSource applies parametric EQ with AutoEq presets **only to the default output device**. — [Headphones.com community "EQ for both iOS & Mac"](https://forum.headphones.com/t/eq-for-both-ios-mac/4874?page=3)
- HeadphoneEQ is a $7 one-time purchase that applies AutoEq system-wide. Universally HiFi is a subscription player with built-in live AutoEq. — [AlternativeTo HeadphoneEQ](https://alternativeto.net/software/headphoneeq), [AlternativeTo Universally](https://alternativeto.net/software/universally-hifi-music-player/about)
- **Android sets the bar for ease of use:** Wavelet is free, system-wide and has "over 5,000 AutoEq profiles, custom bass tuning, and virtualizer"; it works in Spotify, YouTube and other apps. Reviewers say "I didn't realize my headphones could sound this good". There is no Mac version; people point Mac users to eqMac instead. — [MakeUseOf](https://www.makeuseof.com/didnt-realize-my-headphones-could-sound-this-good-until-used-app/), [MakeUseOf Wavelet BT](https://www.makeuseof.com/wavelet-app-makes-bluetooth-headphones-sound-better/), [MakeUseOf fix](https://www.makeuseof.com/headphones-probably-sound-worse-than-they-should-how-to-fix/)
- AutoEq itself says a "parametric equalizer is typically the safe bet if your system, app or player has that available", and that accuracy depends on how many filters are available. — summarized via [AutoEq forks / guides](https://github.com/sabretou/AutoEq), [techbloat AutoEq guide](https://www.techbloat.com/how-to-use-autoeq-to-boost-your-headphone-sound-quality-free-tool.html)
- **Roon:** DSP is per zone; users make a DSP preset per headphone and must "select the appropriate preset according to headphone or speakers" by hand. **Roon ARC (mobile) "will automatically switch presets when you connect a different device"** (example: DragonFly Cobalt on a Pixel). Desktop zones have no auto-switching, and I found no formal feature request. — [Roon community: headphone PEQ/convolution](https://community.roonlabs.com/t/headphone-settings-for-parametric-and-convolution-equalizer/63730?page=8), [SoundStage! Simplifi on ARC](https://www.soundstagesimplifi.com/index.php/feature-articles/238-out-and-about-using-roon-away-from-home), [Roon Procedural EQ docs](https://help.roonlabs.com/portal/en/kb/articles/dsp-engine-procedural-equalizer)
- **Loudness compensation (ISO 226) is missing in Roon:** Archimago (July 2026) wishes Roon had "an ISO 226 equal-loudness compensation volume control", noting that Audyssey and RME ADI-2 have one. — [Archimago, Room Target Curves (2026)](http://archimago.blogspot.com/2026/07/room-target-curves-then-now-and-options.html)
- Players with built-in PEQ that people suggest on Mac: JRiver ("decent built-in PEQ that works in Mac OS X"), Neutron (AutoEq built in, paid), Roon (parametric and procedural EQ, convolution, crossfeed). — [Headphones.com forum](https://forum.headphones.com/t/eq-for-both-ios-mac/4874?page=3), [Neutron](https://neutroncode.com/player), [Roon sound quality](https://roon.app/en/sound-quality)
- New indie players advertise AutoEq, headphone profiles and a draggable PEQ graph with compressor/limiter as headline features. This signals that AutoEq support is now expected. — [local-audiophile-player GitHub](https://github.com/HarshithReddyDev/local-audiophile-player)
- Preamp and headroom: the AutoEq file format carries a `Preamp` line, "a global gain offset to prevent clipping" (FineTune guide). Roon convolution users report "the exported impulse files do not have volume information in them" and suggest a -3 dB safety margin. — [FineTune guide](https://github.com/ronitsingh10/FineTune/blob/main/guide/autoeq.md), [Roon REW thread](https://community.roonlabs.com/t/using-rew-to-do-room-correction/19742?page=6)

### Inferences
- Unmet wish, Orbis-ready: **automatic EQ profile per output device and DAC** (CoreAudio device UID to profile) in the player itself. Combine it with bit-perfect bypass when EQ is off, unlimited PEQ bands so AutoEq/oratory1990 files load exactly, and an in-app AutoEq search instead of fetching files by hand. Today Mac users need a separate utility, which in turn breaks the bit-perfect/exclusive path.
- Add **automatic preamp from the computed peak filter gain plus inter-sample clip detection** with a visible headroom meter. No source showed a player doing this well. People set -3 dB by guesswork.
- **ISO 226 loudness compensation tied to the volume knob** has a named advocate (Archimago) and exists only in hardware (RME ADI-2) or AVRs (Audyssey).
- Target-curve choice (Harman 2018, oratory1990 variants, custom tilt) with Squiglink-style graph overlays inside the player is plausible, but I found no direct user quote asking for Squiglink in a player (see Gaps).

### Gaps
- No Reddit r/headphones or r/oratory1990 threads were retrieved, so I have no quotes on Squiglink, oratory1990 or Harman target switching wishes.
- I could not check eqMac GitHub issues (sample-rate problems, driver breakage on new macOS releases). Not fetched.
- Whether any desktop Mac player auto-switches EQ by output device: I found none, but did not exhaustively check JRiver, Swinsian, Colibri, Doppler or Vox.

## 2. Room correction and convolution: REW, Dirac, CamillaDSP, HQPlayer/Roon convolution, measuring in-app

### Takeaway
Room correction on computer playback still means a multi-tool workflow: a USB mic (UMIK-1), REW, exported impulse WAVs, zipping, loading into Roon or HQPlayer. Each player has its own format quirks, and results often disappoint ("dull and lifeless"). Dirac is easy but tied to hardware. Nobody offers guided measurement inside the player.

### Cited Findings
- Typical Roon workflow: USB mic, then REW, export impulse WAVs, zip, load into Roon's convolution. "REW can now export the impulse response of its EQ filters to a .wav file for import as a convolution filter in Roon." — [Roon: Creating convolution files with REW Inversion](https://community.roonlabs.com/t/creating-convolution-files-for-roon-in-the-new-room-eq-wizard-rew-with-inversion/208776?page=21), [Roon: A guide how to do room correction](https://community.roonlabs.com/t/a-guide-how-to-do-room-correction-and-use-it-in-roon/23800?page=44)
- Format incompatibility: "HQPlayer doesn't accept stereo convolution files", so you save mono files for L and R. One user says HQPlayer's convolution beats Roon's "but it also introduces more latency". — [Roon: HQPlayer REW Tutorial PEQ](https://community.roonlabs.com/t/hqplayer-rew-tutorial-parametric-eq/234516?page=3), [Audiophile Style: step-by-step REW + HQPlayer](https://audiophilestyle.com/forums/topic/55675-step-by-step-guide-for-rew-hq-player-room-correction/)
- Bad results are common: users report a "dull and lifeless sound after loading convolution files into Roon", and impulse files carry no level information. (These threads are 3–10 years old but still active.) — [Roon: Using REW to do Room Correction p.6/p.10](https://community.roonlabs.com/t/using-rew-to-do-room-correction/19742?page=10)
- Simpler fallback people suggest: let REW auto-generate PEQ and type the values into Roon's PEQ by hand. — [Roon HQPlayer REW tutorial](https://community.roonlabs.com/t/hqplayer-rew-tutorial-parametric-eq/234516)
- Dirac Live in miniDSP SHD: easy, but "the full-range Dirac license is hardware locked to SHD unit". — [miniDSP SHD](https://www.minidsp.com/products/streaming-hd-series/shd)
- Expert guidance (Archimago, 2026): "there is no single universally correct target curve"; target curves "can be considered as starting points"; "Deep nulls cannot be EQ'ed… I would limit this to +6dB"; correct modal bass and the transition zone, then go gentler higher up. Simple AVR systems (YPAO, stock Audyssey, MCACC) lack frequency-dependent windowing and excess-phase correction. Audiolense and Acourate have both but are expert tools. — [Archimago 2026](http://archimago.blogspot.com/2026/07/room-target-curves-then-now-and-options.html)
- Archimago readers criticised a new target-curve app ("Magic Beans True Target") and asked for a white paper with metrics. The objectivist community wants evidence-backed DSP, not black boxes. — same source
- An Android player guide argues that speaker-specific room correction should be **suspended automatically** when output moves to a different renderer, because it was calibrated for other speakers. — [Echobox guide](https://ombs.io/guides/audiophile-music-player/)

### Inferences
- Opportunity: a **guided "measure your room/speakers" wizard inside the player**. It would play a sweep through the same bit-perfect CoreAudio path, record from a UMIK-1 or Mac mic with a calibration file, show the response against a selectable target, generate bass-focused PEQ (boost capped at about +6 dB, cuts preferred), and bind the result to that output device. It would remove the REW, export, zip and import loop.
- Accept REW exports directly (PEQ text, stereo and mono WAV impulses), normalize levels automatically, and set headroom. Each of these addresses a documented complaint.
- Orbis's existing "speaker setup" feature could grow into per-output-device correction profiles that switch automatically, which matches the Echobox point.

### Gaps
- No CamillaDSP GitHub issues or ASR room-correction threads were retrieved. I found no 2025–2026 source specifically about in-app mic measurement demand (the inference rests on workflow complexity, not explicit wishes).

## 3. Upsampling, filters, DSD (HQPlayer vs others, apodizing, NOS, CPU), and the ASR vs Head-Fi conflict

### Takeaway
HQPlayer is the reference for filters and DSD modulators. It is loved by subjectivists, but it is heavy on CPU, slow to start with some filters, and complex. The objectivist side holds that any differences come from filter frequency and phase response and are small or inaudible in blind tests. Evidence on both sides is mostly anecdotal. The one blind-test source found found filter differences audible to some listeners.

### Cited Findings
- **CPU and heat:** On older Intel Macs, poly-sinc-2s at DSD256 runs HQPlayer at about 145% CPU (another setting about 215%). Standard poly-sinc at DSD256 can take very long to start: "almost two orders of magnitude" slower than -2s. A Mac mini M2 Pro shows about 60% CPU at about 80°C (poly-sinc-ext2 + ASDM7, 44.1×256), and about 36%/70°C with the EC variant. EC modulators are described as "so much better, and more processor intensive"; "the main priority is cooling". — [Audiophile Style HQ Player thread p.172/198/378](https://audiophilestyle.com/forums/topic/19715-hq-player/page/172/), [HQPlayer 4 & Mac mini M1](https://audiophilestyle.com/forums/topic/61312-hqplayer-4-and-mac-mini-m1/page/30/), [Roon: Newbe question on HW spec](https://community.roonlabs.com/t/newbe-question-on-hw-spec/259097), [Roon: CPU utilization](https://community.roonlabs.com/t/cpu-utilization/106630)
- **Is it audible? Split opinions:** One user says Roon alone vs Roon + HQPlayer DSD upsampling is "maybe a point or two, at most". Another reviewer says Roon's own upsampling "sounds better without it". There is a long thread titled "Not hearing any difference with HQP upsampling vs direct DAC". — [Roon: Not hearing any difference](https://community.roonlabs.com/t/not-hearing-any-difference-with-hqp-upsampling-vs-direct-dac/321542?page=3), [Roon: HQPlayer vs Roon](https://community.roonlabs.com/t/hqplayer-vs-roon/68327), [audioshark](https://www.audioshark.org/threads/roon-vs-roon-with-hq-player.19552/)
- Subjectivist enthusiasm: Audiophile Style published "HQPilled: How a PCM-loving Audirvana partisan came around to DSD upsampling with HQPlayer" (page returned 403, so its contents were not verified). — [Audiophile Style](https://audiophilestyle.com/ca/bits-and-bytes/hqpilled-how-a-pcm-loving-audirvana-partisan-came-around-to-dsd-upsampling-with-hqplayer-r1432/)
- **Blind evidence:** Archimago's blind test (2019) found differences audible to some listeners and attributed any differences to "the different filters frequency and phase response". He reported being able to tell HQPlayer filters apart blind. — [Archimago blind test part 4](http://archimago.blogspot.com/2019/05/blind-test-results-part-4-do-digital.html)
- An ASR thread on upsampling suggests a difference is "maybe a slight one" in blind testing. — [ASR: To upsample or not](https://www-audiosciencereview-com.translate.goog/forum/index.php?threads%2Fto-upsample-or-not.33617%2F=&_x_tr_sl=en&_x_tr_tl=id&_x_tr_hl=id&_x_tr_pto=tc)
- **NOS DACs:** Head-Fi users call NOS "very natural though a bit less detailed" and like HQPlayer filters plus DSD modulators feeding Holo DACs as "the best of both worlds". Skeptics on Audiophile Style note that NOS at 96 kHz is "droopy in the audio band", so the comparison may be "a very nice filter in HQPlayer against a not very good one inside the unit". Another poster says "upsampling to 705.6 without filtering will give very poor THD on an NOS DAC". — [Head-Fi NOS dacs and upsampling](https://www.head-fi.org/threads/nos-dacs-and-upsampling.976278/page-2), [Audiophile Style: Denafrips might not be NOS](https://audiophilestyle.com/forums/topic/62872-denafrips-dacs-might-not-actually-be-nos/page/4/), [Roon: HQP and NOS DACs](https://community.roonlabs.com/t/hqp-and-nos-dacs/18636)
- **A structural cause of the conflict:** a Head-Fi moderator notes that discussing science "isn't allowed in this or any other forum on Head-Fi except the sound science forum". — [Head-Fi HQPlayer rolling thread](https://www.head-fi.org/threads/hqplayer-impressions-and-settings-rolling-thread.968141/page-58)
- Filter trade-off: digital filters can be short in time or steep in frequency, "but not both". — summarized in [Roon HQPlayer vs Roon](https://community.roonlabs.com/t/hqplayer-vs-roon/68327)

### Inferences
- Orbis already has a sinc resampler and an SDM DSD modulator. It can win by making filter and modulator choice **transparent and testable**: show each filter's impulse and frequency response, publish CPU cost per setting on Apple Silicon, start instantly (precompute or cache filter coefficients, which HQPlayer's slow poly-sinc starts show matters), and offer a **built-in level-matched blind A/B of filters**. That respects ASR (evidence) and Head-Fi (choice) at once.
- Offer thermal and CPU-aware presets for fanless Macs (MacBook Air, M-series minis).

### Gaps
- I could not retrieve HQPlayer 5 (2024–2026) release-specific complaints or pricing. No ASR measurement thread on HQPlayer was fetched. No 2023+ controlled blind test of DSD vs PCM upsampling was found.

## 4. Volume: bit-perfect vs digital volume, ReplayGain/EBU R128, hardware volume, spike protection

### Takeaway
Two pains dominate. On macOS, Apple Music does not switch the device sample rate to the track, so users go to Audio MIDI Setup by hand or install LosslessSwitcher. Loudness normalization is often implemented badly: Roon's album gain uses the loudest track (complaint from Oct 2025), and track/album/shuffle modes are confusing. Headphone volume-spike protection on Mac has no software solution in the sources.

### Cited Findings
- **macOS sample-rate switching:** "Unlike iOS, the sample rate and bit depth are not automatically adjusted… Lossless and Hi-Res tracks are resampled unnecessarily, which prevents true bit-perfect playback"; users are forced "to manually change the settings in Audio MIDI Setup". Workarounds: LosslessSwitcher (streaming), BitPerfect (local files), Roon and Audirvana. No Apple response. — [Apple Community 255993822 (2025)](https://discussions.apple.com/thread/255993822), [Apple Community 256138473](https://discussions.apple.com/thread/256138473), [MacRumors: Apple Music quietly ruining hi-res](https://forums.macrumors.com/threads/apple-music-on-macos-is-quietly-ruining-high-resolution-audio-playback.2449151), [Apple Community 253134937](https://discussions.apple.com/thread/253134937)
- **Roon album gain (Oct 19 2025):** "Roon album gain calculation uses maximum gain of all album tracks… This often leads to significant volume differences between albums". Example: *Blizzard of Ozz*, album gain -8.6 dB equal to track 7, while track 3 is -6.7 dB. The user asks for averaging like ReplayGain ("REPLAYGAIN never clips"). Another user defends Roon as intentional, to limit clipping with stacked DSP. There was no staff reply in the thread. Elsewhere a counter-claim says "Roon does not use peak value". — [Roon: Improve Album Gain Calculation](https://community.roonlabs.com/t/improve-album-gain-calculation/308373), [Roon: Is Roon album gain calculation wrong?](https://community.roonlabs.com/t/is-roon-album-gain-calculation-wrong/245712)
- Roon target level discrepancy: current help says -14 LUFS (EBU R128-based); an older guide says -23 LUFS. — [Roon Import Settings](https://help.roonlabs.com/portal/en/kb/articles/import-settings), [old Roon user guide PDF](https://1crm.com/docs/Roon_User_Guide.pdf)
- **"Auto" mode is a recurring request:** MusicBee uses album gain when shuffling is grouped by album, otherwise track gain. MusicSpin issue #139 proposes Auto (album gain when an album plays in order, track gain for shuffle and radio). The vivi issue #88 bundles ReplayGain, gapless, a loudnorm fallback for untagged files, and crossfade. Roon has Off/Track/Album/Auto. — [MusicSpin #139](https://github.com/vgabi94/MusicSpin/issues/139), [vivi #88](https://github.com/Loafer19/vivi/issues/88), [Roon feature thread](https://community.roonlabs.com/t/volume-normalization-rg-vs-r128-album-vs-track-adjustment-use-tag-info-done-in-1-3/9101), [MusicBee forum](https://getmusicbee.com/forum/index.php?topic=10394.55%3Bwap2)
- Bit-perfect is defined as passing data unchanged. Digital volume, EQ, crossfeed, ReplayGain and limiting all change samples (a definitional point, not an audibility claim). — [Echobox bit-perfect myth vs reality](https://ombs.io/guides/bit-perfect-playback-android/), [Head-Fi bit perfect audio](https://www.head-fi.org/threads/bit-perfect-audio.832142/)
- **Volume safety:** EU rules require music players to limit output to about 85 dB SPL by default (user can override). iOS has a Music volume limit; I found no macOS equivalent. A low-quality source claims some USB DACs send full-scale signal on connect (unverified). — [SoundGuys volume limiter guide](https://www.soundguys.com/volume-limiter-guide-58264/), [SonusGearFlow (treat skeptically)](https://sonusgearflow.com/audioequipment/how-to-adjust-connecting-volume-on-wireless-headphones), [Gearspace: loud noise blast prevention](https://gearspace.com/board/music-computers/760081-loud-noise-blast-prevention-when-using-headphones.html)

### Inferences
- Orbis already does bit-perfect CoreAudio with sample-rate switching, which is a documented unmet macOS need. It should be marketed explicitly with a "bit-perfect" indicator that shows *why* it is not bit-perfect when DSP or volume is active.
- Loudness: implement an **Auto (album in order, track on shuffle) EBU R128 mode with true ReplayGain album averaging**, an on-the-fly scan fallback for untagged files, and a clip guard that uses true-peak. This addresses the Roon complaint directly.
- **Volume protection:** cap volume per device and per headphone, mute or ramp up on device change and on sample-rate switches, and warn on jumps of more than N dB. No Mac player was found doing this.
- Hardware volume through the DAC (CoreAudio volume controls or HID) versus 64-bit dithered digital volume: let users choose, and show the trade-off.

### Gaps
- I found no sources on DAC HID volume control demand or 64-bit volume claims. Reddit complaints about volume spikes on Mac were not retrieved.

## 5. Gapless, crossfade, RAM pre-buffering, NAS stability, jitter claims

### Takeaway
Reliability problems (stopping after one or two tracks, gapless failing with UPnP renderers, NAS issues, crashes when switching DACs) are among the most common complaints about Audirvana, the main Mac audiophile incumbent. Its move to a subscription adds resentment. Sources here are mostly 2021–2024 and anecdotal.

### Cited Findings
- Audirvana issues: playback freezes after one or two tracks, crashes and hangs when changing DACs (Linux, 2025-era thread "Sonic Magic and Technical Frustration"), Remote app disconnects, universal gapless inactive, UPnP stopping at the end of the first track, library analysis on by default hurting NAS-over-Wi-Fi performance, a report that Studio modified files on a NAS (unconfirmed cause), and subscription resentment ("historically a one-time license"). — [Audirvana: stops after one or two songs](https://community.audirvana.com/t/audirvana-stops-playing-after-one-or-two-songs/36411), [A Month with Audirvana on Linux](https://community.audirvana.com/t/a-month-with-audirvana-on-linux-sonic-magic-and-technical-frustration/45522), [UPnP stops at end of first track](https://community.audirvana.com/t/upnp-stops-at-end-of-first-track-v1-5-7/28117), [Naim: Audirvana Studio modifies your files](https://community.naimaudio.com/t/warning-audirvana-studio-modifies-your-files/16848), [Audirvana Studio feedback](https://community.audirvana.com/t/audirvana-studio-feedback/25256?page=38)
- A macOS 15 local-network permission bug hit Audirvana and Roon. An Oct 2025 Apple thread reports skipping when playing a NAS library on macOS 26. — [Apple Community: Music app skips with local ALAC](https://discussions-cn-prz.apple.com/thread/256169990), search summary of [Audirvana forum](https://community.audirvana.com/t/audirvana-studio-problems-and-the-help-desk/40727)

### Inferences
- Load the whole track (and the next one) into RAM before playback, so NAS hiccups can't cause dropouts. Add per-album gapless and an album-aware crossfade policy that never crossfades within live or classical albums. Make library scans gentle on NAS. These target documented incumbent failures.
- Present jitter and latency claims cautiously. I found no 2023+ evidence in this pass, and ASR-style users will push back.

### Gaps
- I retrieved no specific sources on crossfade-for-classical wishes or jitter claims. Reddit complaints about Apple Music and Swinsian gapless were not retrieved.

## 6. Blind A/B / ABX inside the player; measurement and visualization

### Takeaway
I found no music player with a built-in level-matched ABX mode. People use web tools (FunkyABX, The Audio Stuff, Acusticax), DAW plugins (Noisebud), hardware (Van Alstine ABX) or foobar2000's ABX component. Level matching is the most requested part, because a 0.5 dB difference is heard as "better".

### Cited Findings
- FunkyABX user request: automatic loudness matching on upload, since "there is no good reason to skip level matching. It would need to be done for the ABX function anyway." — [Gearspace FunkyABX p.2](https://gearspace.com/board/new-product-alert-2-older-threads/1367151-funkyabx-blind-tests-your-browser-2.html)
- Existing tools: The Audio Stuff ABX (exact gain-ratio leveling), Acusticax (matched levels and a p-value), Van Alstine ABX Comparator (0.1 dB steps), Noisebud ABX plugin (loudness matching). foobar2000 "always pops up as choice for AB blind comparison". — [The Audio Stuff](https://theaudiostuff.com/tools/abx-test/), [Acusticax](https://acusticax.com/en/abx-test/), [Audiophile Style: Can I tell transparent DACs apart (Van Alstine)](https://audiophilestyle.com/ca/bits-and-bytes/updated-can-i-tell-audibly-transparent-dacs-apart-blind-testing-with-the-van-alstine-abx-comparator-r1440/), [Gearspace simple A/B player](https://gearspace.com/threads/simple-audio-player-for-a-b-comparisons.1278135/), [abx.bzwrd](https://abx.bzwrd.co.uk/)
- A 2026 Headphonesty piece lists "12 blind audio tests that could save you from buying upgrades you can't hear". Blind testing is mainstream consumer content now. — [Headphonesty (Mar 2026)](https://www.headphonesty.com/2026/03/blind-audio-tests-buying-gear/)

### Inferences
- A **native ABX/A-B mode** would be unique among players: compare two masters, two DSP/filter settings, EQ on vs off, or two output devices. It would level-match automatically with an R128 or RMS-matched gain, randomize, sync positions, and report a p-value. It turns the ASR/Head-Fi conflict into a feature both camps can use.
- Visualization (spectrum, spectrogram, true-peak, DR meter, "is this hi-res fake?" detection): the sources did not surface direct wishes in this pass. See Gaps.

### Gaps
- No sources were retrieved on demand for in-player spectrogram, DR meter or fake-hi-res detection (Spek and similar tools exist, but this was not verified here).

## 7. Spatial audio, crossfeed, HRTF, multichannel, Atmos on Mac

### Takeaway
Crossfeed is now showing up in hardware (Topping DX5 II firmware added convolution crossfeed that simulates HRTF and room). Software crossfeed and virtualization are strong on Windows (HeSuVi) and Linux (JamesDSP) but thin on Mac. Personalized HRTF is predicted, not shipped. I found nothing on Atmos playback in third-party Mac players.

### Cited Findings
- Crossfeed parameters: crosstalk arrives about 270–300 μs later and 6–9 dB quieter. Start at about 280 μs and 7–8 dB for open-backs. Sonarworks expects personalised HRTF modelling to grow (a forward-looking claim). — [Sonarworks blog](https://www.sonarworks.com/blog/learn/mixing-headphones-speaker-translation)
- Topping DX5 II added a convolution-based crossfeed that "simulates HRTF and room acoustics". — [the-ear.net](https://the-ear.net/news/topping-dx5-ii-headphone-amp-crossfeed/)
- Software options: HeSuVi (Windows), JamesDSP (Linux), ToneBoosters Isone, MathAudio Headphone EQ. — [Well-Tempered Computer: Crossfeed](https://www.thewelltemperedcomputer.com/HW/Headphone/Crossfeed.htm)
- Hobbyist HRTF-derived crossfeed matrix builders exist. — [evoeram/hrtf-crossfeed](https://github.com/evoeram/hrtf-crossfeed)
- Research: HRTF individualisation affects more than localisation accuracy. — [arXiv 2609.08422](https://arxiv.org/pdf/2609.08422)

### Inferences
- Orbis's BS2B crossfeed is table stakes. A differentiator would be **HRTF and virtual-speaker convolution (load SOFA/HeSuVi impulses) on Mac**, with multichannel-to-binaural downmix for 5.1/7.1 FLAC and DSD rips.

### Gaps
- No sources on Atmos (ADM/E-AC-3 JOC) playback in non-Apple Mac players, or on demand for it. No Reddit spatial-audio wishlist threads were found.

## 8. "Dream player" / features-I-wish lists

### Takeaway
No consolidated "dream audiophile player" thread surfaced in search. The wish list has to be pieced together from the specific complaints above.

### Cited Findings
- A 2025 roundup notes that users of streamers with fixed correction want built-in EQ and DSP. — [bingleymusiclive roundup](https://bingleymusiclive.com/buying-guides/best-room-correction-systems/)
- Roon lists the expected feature set: parametric and procedural EQ, volume leveling, upsampling, room correction, convolution, headphone crossfeed. That is the bar to match. — [Roon sound quality](https://roon.app/en/sound-quality)

### Inferences (synthesized top wishes, ranked by evidence strength)
1. Bit-perfect CoreAudio with automatic sample-rate switching on Mac (strong, many Apple Community threads).
2. AutoEq/PEQ inside the player with **automatic profile switching per output device and DAC**, an unlimited band count and automatic preamp (strong: the many single-purpose Mac utilities show demand; only Roon ARC auto-switches).
3. Correct loudness normalization: ReplayGain-style album averaging, an Auto mode, and true-peak clip safety (medium-strong: Roon complaint Oct 2025, GitHub issues).
4. Guided room and speaker measurement plus correction inside the player (medium: workflow pain documented, no explicit "in-app mic" wish found).
5. A built-in level-matched ABX for masters, filters and DSP (medium: no player has it, users ask for level matching).
6. HQPlayer-class filters and DSD without the CPU load and slow starts, with transparent filter graphs (medium).
7. ISO 226 loudness compensation linked to volume (one strong expert voice).
8. Reliability: RAM buffering, NAS-safe scanning, gapless that just works, no subscription (medium, mostly Audirvana anecdotes).
9. Headphone safety: per-device volume caps and ramp-up on device or rate changes (weak evidence, logical gap).
10. HRTF and virtual-speaker convolution on Mac (weak-medium).

### Gaps
- Reddit was not reached at all, so "top voted wishes" from r/headphones and r/audiophile are missing. A follow-up using the Reddit API, the `last30days` skill, or a direct Reddit fetch is recommended before finalizing priorities.
