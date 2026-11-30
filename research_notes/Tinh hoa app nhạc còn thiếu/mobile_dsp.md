# Mobile audiophile players: signature DSP and playback features Orbis may lack

Research date: 2026-11-30. Orbis baseline (already has): 64-bit PEQ + AutoEQ/OPRA, convolution IR, HeadSpace crossfeed, R128 loudness, mastering-grade SRC, noise-shaped dither, DSD/DoP, PCM-to-DSD SDM, speaker delay/trim, AU host.

Source note: several primary pages could not be fetched (Poweramp forum changelog returned 403, the Neutron PDF user guide returned 404, Google Play pages failed on socket errors). Findings lean on official product pages and the App Store, plus Head-Fi and Roon forums. No Reddit thread was retrieved.

## Q1. Which signature features do users praise in each app? (with evidence)

### Takeaway
Poweramp (build 1035) now has the broadest consumer DSP set: per-output, per-device and per-song EQ presets, about 20.5k AutoEq presets suggested when a device connects, a "Perfect Bit Perfect" bypass, and Fidelity/DSP scores. Neutron is the DSP kitchen sink: adaptive loudness, Ambiophonic R.A.C.E., polarity inversion, speaker protection, reverb, pitch/tempo, and Gemini-generated EQ. UAPP is valued mainly for its own USB driver, MQA and ToneBoosters/MorphIt. HiBy is valued for MSEB, which offers "perceptual" tuning sliders.

### Cited Findings

**Poweramp (Android), build 1035 per official site**
- Parametric EQ up to 64 bands, ±24 dB preamp. Graphic EQ 5–32 bands including ISO layouts. Filter types LP/HP/BP/peak/shelf. ±15 dB per band, Q 0.1–12 — [powerampapp.com](https://powerampapp.com/)
- Separate Bass/Treble tone controls with adjustable frequency and Q (up to +22.5 dB bass, +15 dB treble) — [powerampapp.com](https://powerampapp.com/)
- **"Smooth Tone Gains"** automatically reduces bass/treble boost near maximum volume. This is a volume-dependent tone taper, a cousin of loudness compensation — [powerampapp.com](https://powerampapp.com/)
- **Preset hierarchy: per-output presets** (Wired, Speaker, Bluetooth, USB, Chromecast, Other), **per-device and per-song presets** that override the output preset — [powerampapp.com](https://powerampapp.com/)
- **20,500+ built-in AutoEq presets for 7,200+ headphone models, suggested automatically when a BT/USB device connects** — [powerampapp.com](https://powerampapp.com/). The standalone Poweramp Equalizer app also suggests matching earbud presets on connect — [Android Authority](https://www.androidauthority.com/third-party-eq-apps-are-better-than-most-companion-app-eqs-3330999/)
- **"Fidelity and DSP scores" in the Audio Info dialog** tell the user how far the path is from bit-perfect — [powerampapp.com](https://powerampapp.com/)
- Peak limiter at 0 dBFS with a visible **"Limit" indicator** — [powerampapp.com](https://powerampapp.com/)
- Dither with 9 modes up to Shibata noise shaping. SoX resampler with **adjustable cutoff 80–99%**. Optional Float64 pipeline — [powerampapp.com](https://powerampapp.com/)
- **Reverb and Tempo effects** in the 64-bit pipeline. Stereo expand / stereo separation and "Extra gain" live in Advanced Tweaks — [powerampapp.com](https://powerampapp.com/); the DSP for Equalizer/Tone/Stereo expand/Reverb/Tempo was updated in build 1006 — [APKMirror build 1006](https://www.apkmirror.com/?p=10821559)
- **"Allowed sample rate" settings and "base-rate sync scaling"**: the user whitelists rates, and the app resamples within a rate family (44.1k vs 48k) — [powerampapp.com](https://powerampapp.com/)
- Four bit-perfect modes: 64-bit Pipeline, Follow Track Sample Rate, DSD Remastering, and **"Perfect Bit Perfect"**, which sends "decoder output straight to the output: no EQ, DSP, software volume or fades" — [powerampapp.com](https://powerampapp.com/)
- **DSD Remastering** (PCM→DSD after EQ, remaster gain -6..0 dB, default -2 dB). Native DSD/DoP up to DSD1024 — [powerampapp.com](https://powerampapp.com/)
- **Volume: DVC (Direct Volume Control)** applies volume inside the DSP for a wider EQ range. **USB DAC hardware volume with two-way sync. Hardware vs software volume chosen per output** — [powerampapp.com](https://powerampapp.com/); DVC requires Absolute Volume to be disabled and can cause volume problems on some devices — [Android Authority](https://www.androidauthority.com/third-party-vs-companion-eq-apps-3330999)
- Bluetooth codec sample-rate/bit-depth matching. Chromecast streams uncompressed PCM with EQ/DSP applied on the phone — [powerampapp.com](https://powerampapp.com/)
- Tracker module decoding with 5 interpolation modes — [powerampapp.com](https://powerampapp.com/)

**Neutron Music Player (Android/iOS), iOS v2.30.1, Nov 2025**
- Parametric EQ **up to 130 bands per channel** plus graphic EQ mode — [App Store](https://apps.apple.com/app/id766858884)
- Frequency Response Correction: "5,000+ AutoEq presets for 2,500+ headphone models, fully user-definable" — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- **Adaptive Loudness Compensation (ALC)** — [App Store](https://apps.apple.com/app/id766858884); [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- **"Surround Sound (Ambiophonic R.A.C.E.)"** — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- **"Polarity / Phase inversion"** — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- Crossfeed, compressor/limiter, "Time Delay alignment (speaker distance compensation)", **speaker protection filters**, **reverberator (added with presets in 2.30.0, Nov 2025)**, **pitch/tempo control** ("improved Pitch Shifter quality" in 2.30.x), dithering — [App Store](https://apps.apple.com/app/id766858884)
- **AI-assisted generation of queues and EQ/correction presets using Google Gemini** — [App Store](https://apps.apple.com/app/id766858884)
- Resampling with "optional Quality and Audiophile modes". Bit-perfect. Direct USB DAC output "up to 32-bit, 1.536 MHz" — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- **Multi-channel native DSD (4.0–5.1: ISO, DFF, DSF)**. Real-time PCM→DSD (DSD64–DSD256). Native DSD or DoP — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- Library/analysis extras: **BPM analysis, spectrum/waveform/RMS analyzers, A-B repeat**, UPnP renderer + server, Chromecast. Reviewers praise A-B loop, PEQ and depth of customization — [App Store](https://apps.apple.com/app/id766858884)

**USB Audio Player PRO (UAPP, Android)**
- **Custom USB audio driver that "bypasses the Android audio system completely"**, up to 32-bit/384 kHz. **HiRes Direct driver for internal DACs** gives bit-perfect 24-bit without resampling — [extreamsd.com](https://www.extreamsd.com/index.php/products/usb-audio-player-pro)
- **MQA decoder**, the "first generic MQA-capable player on Android". DSD via DoP, with DSD→PCM when the DAC lacks DSD — [extreamsd.com](https://www.extreamsd.com/index.php/products/usb-audio-player-pro)
- MQA options include deep scan and playback-info display. Full MQA rendering when streaming Tidal through UAPP. Setup involves a "Bit perfect mode", DSD=DoP and "sample-rate limit: none" — [THX Onyx for UAPP guide (2021)](https://www.thx.com/wp-content/uploads/2021/04/THX-Onyx-for-UAPP-User-Guide.pdf) *(2021, older)*
- **ToneBoosters parametric EQ (IAP about €1.99) and ToneBoosters MorphIt (IAP about €3.29)** — [Head-Fi UAPP thread](https://www.head-fi.org/threads/usb-audio-player-pro-uapp-24-and-32-bit-playback-ubiquitous-usb-audio-support-for-android.704065/page-318) *(2021, older)*
- MorphIt = headphone **correction and simulation**: it makes your headphone sound like a chosen target model, with optional Harman target curves. Recent versions add HE1000se, Audeze MM-100/MM-500 — [TB MorphIt App Store](https://apps.apple.com/app/id1487595036)
- Hardware volume control of the USB DAC works where other apps fail (example: a Meizu DAC worked in UAPP but not in Roon) — [Roon Community](https://community.roonlabs.com/t/arc-bit-perfect-in-android-phone/224694)

**HiBy Music (iOS/Android)**
- **MSEB (MageSound 8-Ball)**: "a hearing-oriented parametric tuning engine" built on the PEQ core "plus dynamic algorithms". It has 10 perceptual sliders: Overall Temperature, Bass Extension, Bass Texture, Note Thickness, Voice, Female overtones, Sibilance LF, Sibilance HF, Impulse Response (transient speed), Air. Presets can be shared. PCM only — [HiBy guide](https://guide.hiby.com/en/docs/guides/audioprocess/mseb)
- Sibling DSP pages on the HiBy guide: **Sankofa AI, PEQ, Pitch432** (retune to A=432 Hz) — [HiBy guide](https://guide.hiby.com/en/docs/guides/audioprocess/mseb)
- Reviewers: "great to have this much detail in terms of sound effects" but "not fully natural sounding" — [Headfonia](https://www.headfonia.com/hiby-rs6-review/2/); "all the tools to sculpt the sound" — [Prime Audio](https://primeaudio.org/hiby-r6-iii-2025-review/)
- iOS app: 64-bit float decode / "128-bit internal precision", USB DAC with DoP and DXD, ReplayGain with **gain for untagged tracks**, crossfade, MQA (3.4.1), **Spatializer and SVirtualizer plugins** (3.3.0), HiByLink (remote control of the app from another device). Last iOS update 3.5.0 on 11/12/2024 — [App Store HiByMusic](https://apps.apple.com/us/app/hibymusic/id1048838844)

**Apple-platform equivalents**
- **Flacbox** (iOS + separate macOS app): EQ with presets you can save and share, **distortion**, compressor, crossfeed, and a **user-built "signal chain" from pro filters** (a modular DSP graph). Plays DSF — [App Store Flacbox](https://apps.apple.com/us/app/-/id1097564256); [Flacbox macOS](https://apps.apple.com/us/app/flacbox/id1594027432?mt=12)
- **VOX**: EQ presets, bass booster, crossfade, bs2b crossfeed. Engine built on BASS. Subscription at $49.99/yr — [App Store VOX](https://apps.apple.com/app/apple-store/id916215494); [vox.rocks](https://vox.rocks/iphone-music-player)

### Inferences
- The common thread across the leaders is **context-aware presets** (per output, per device, per song, auto-suggested on connect), not raw DSP quality. Orbis has the DSP but the notes do not show it has this automation layer.
- Poweramp's "Fidelity/DSP score" and "Limit indicator" show that **making the path transparent to the user** is a feature in its own right.

### Gaps
- Exact Poweramp build dates for 1006–1035 were not retrieved, because the forum returned 403.
- The UAPP official manual was not found online. Its per-device settings screen is unverified.
- Evermusic was not researched.

## Q2. Which features are truly unique?

### Takeaway
Truly distinctive features: Neutron's **Ambiophonic R.A.C.E.**, **speaker protection filters**, **multichannel DSD**, **Gemini-generated EQ** and **130-band PEQ**. HiBy's **MSEB perceptual-slider tuning** and **Pitch432**. UAPP's **MQA decoder + own USB driver + MorphIt headphone simulation**. Poweramp's **per-song presets**, **Smooth Tone Gains**, **Fidelity/DSP score** and **"Perfect Bit Perfect"** mode. A "psychoacoustic loudness" label for Neutron could not be confirmed. Neutron officially calls it "Adaptive Loudness Compensation".

### Cited Findings
- Neutron Ambiophonic R.A.C.E. surround — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- Neutron ALC is listed without being described as psychoacoustic. No source found called it psychoacoustic — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- Neutron multichannel DSD 4.0–5.1 and speaker protection filters — [neutroncode.com/apps/player](https://neutroncode.com/apps/player); [App Store](https://apps.apple.com/app/id766858884)
- Neutron Gemini AI presets — [App Store](https://apps.apple.com/app/id766858884)
- HiBy MSEB perceptual dimensions, Pitch432, Sankofa AI — [HiBy guide](https://guide.hiby.com/en/docs/guides/audioprocess/mseb)
- UAPP "first generic MQA-capable player on Android" — [extreamsd.com](https://www.extreamsd.com/index.php/products/usb-audio-player-pro)
- MorphIt headphone-to-headphone simulation — [TB MorphIt](https://apps.apple.com/app/id1487595036)
- Poweramp per-song presets, Smooth Tone Gains, Fidelity/DSP scores, Perfect Bit Perfect — [powerampapp.com](https://powerampapp.com/)

### Inferences
- Many "unique" mobile features exist only because Android's mixer is hostile. Bypass drivers, "bit-perfect modes" and DVC solve an Android problem. On macOS, hog mode / integer mode in CoreAudio solves most of it already.
- MQA is a dead end in 2024–2026. Tidal moved away from MQA (not researched here, verify). The weak point at this level is MQA crashes in HiBy iOS (see Q4).

### Gaps
- Details of the Neutron ALC algorithm (ISO 226 equal-loudness? volume-tracking?) were not retrieved, because the PDF user guide returned 404.
- How Sankofa AI works is unknown. Only the page name was seen.

## Q3. Which features make sense for a desktop Mac player with a USB DAC? (candidate gap list for Orbis)

### Takeaway
High-value and cheap: per-output/per-device auto-switching presets with auto-suggested AutoEq on device connect, per-track/per-album preset override, a volume-dependent loudness/tone taper, a polarity-invert toggle, a limiter with a visible clip indicator, a path-transparency "fidelity score", a true-bypass mode, an allowed-sample-rate whitelist with rate-family sync, DAC hardware-volume sync, and A-B repeat. Medium: Ambiophonic R.A.C.E. (for speaker users), headphone-simulation (MorphIt-style target = other headphone's curve), speaker protection HPF, tempo/pitch, reverb, a perceptual "tone sliders" layer over PEQ (MSEB-style), and an AI-generated PEQ from text. Low: MQA, Pitch432, distortion.

### Cited Findings (feature → source → Orbis status)
- Per-output + per-device + per-song preset hierarchy — [powerampapp.com](https://powerampapp.com/) — Orbis has per-output? *verify in codebase*
- AutoEq preset auto-suggested when device connects — [powerampapp.com](https://powerampapp.com/); [Android Authority](https://www.androidauthority.com/third-party-eq-apps-are-better-than-most-companion-app-eqs-3330999/)
- Smooth Tone Gains / Adaptive Loudness Compensation (volume-dependent EQ) — [powerampapp.com](https://powerampapp.com/); [neutroncode.com/apps/player](https://neutroncode.com/apps/player). Orbis has R128 normalization, which differs from equal-loudness compensation
- Polarity/phase inversion — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- Ambiophonic R.A.C.E. (crosstalk cancellation for near-field speakers) — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- Speaker protection filters — [App Store Neutron](https://apps.apple.com/app/id766858884)
- Limiter with "Limit" indicator, Fidelity/DSP score, Perfect Bit Perfect — [powerampapp.com](https://powerampapp.com/)
- Allowed sample rates + base-rate sync scaling, SoX cutoff adjustable — [powerampapp.com](https://powerampapp.com/)
- USB DAC hardware volume with two-way sync, hardware/software volume per output — [powerampapp.com](https://powerampapp.com/)
- Reverb, tempo, pitch shifter — [powerampapp.com](https://powerampapp.com/); [App Store Neutron](https://apps.apple.com/app/id766858884)
- Headphone simulation/correction with target curves (MorphIt) — [TB MorphIt](https://apps.apple.com/app/id1487595036). It also ships as AUv3, so Orbis's AU host might already run it on macOS if an AU build exists (*verify*)
- Perceptual tuning sliders (MSEB) — [HiBy guide](https://guide.hiby.com/en/docs/guides/audioprocess/mseb)
- AI-generated EQ/correction presets — [App Store Neutron](https://apps.apple.com/app/id766858884)
- User-built DSP signal chain (reorderable) — [Flacbox](https://apps.apple.com/us/app/-/id1097564256)
- Multichannel DSD — [neutroncode.com/apps/player](https://neutroncode.com/apps/player)
- Spectrum/waveform/RMS analyzers, BPM analysis, A-B repeat — [App Store Neutron](https://apps.apple.com/app/id766858884)
- ReplayGain with fallback gain for untagged tracks — [App Store HiByMusic](https://apps.apple.com/us/app/hibymusic/id1048838844)

### Inferences
- Not found in any source checked: frequency-response *measurement* (mic-based room correction) inside these players. Neutron's "Frequency Response Correction" is preset/AutoEq-based, not measurement-based. A mic-measure + auto-PEQ fit would set Orbis apart rather than close a gap.
- No evidence found of "crossfade by BPM" or "silence detection/skip silence" in these specific apps (Neutron has BPM *analysis* only). Treat both as unverified rather than as gaps to close.

### Gaps
- No source confirmed Poweramp or Neutron "silence detection". The Poweramp settings pages were unreachable.
- Orbis's current per-output preset support was not checked in the codebase (out of scope).

## Q4. What do users complain about?

### Takeaway
The complaints are mostly not about DSP quality. They are about: (1) DSP silently breaking bit-perfect output (UAPP), (2) erratic DAC hardware volume and volume jumps, (3) dense, dated UIs and too many options, (4) instability, heat and crashes (Neutron, HiBy iOS with MQA), and (5) device-specific regressions (DoP on newer iPhones, DVC on some Androids).

### Cited Findings
- UAPP: enabling ToneBoosters EQ automatically disables bit-perfect. All 6 PEQ sections process even at 0 dB. The 10-band mode has no labels or help. Presets and the output level were lost after an update — [Head-Fi UAPP p.318](https://www.head-fi.org/threads/usb-audio-player-pro-uapp-24-and-32-bit-playback-ubiquitous-usb-audio-support-for-android.704065/page-318) *(2021)*
- UAPP: the "Bit Perfect" icon disappears when PEQ is enabled — [user review summary via Head-Fi/listing](https://www.head-fi.org/threads/usb-audio-player-pro-uapp-24-and-32-bit-playback-ubiquitous-usb-audio-support-for-android.704065/page-421)
- UAPP: volume jumps loud at startup. DACs without proper hardware volume play at max. Hardware volume and volume buttons are erratic on some DACs — [Head-Fi UAPP thread](https://www.head-fi.org/threads/usb-audio-player-pro-uapp-24-and-32-bit-playback-ubiquitous-usb-audio-support-for-android.704065/page-318); [Roon Community](https://community.roonlabs.com/t/arc-bit-perfect-in-android-phone/224694)
- UAPP: "interface feels a bit outdated"; "too many configuration options for the average user" — [SourceForge](https://sourceforge.net/software/product/USB-Audio-Player-PRO/)
- Poweramp Equalizer: the limiter appeared to have no effect for one reviewer. DVC needs Absolute Volume off and breaks volume on some devices — [Android Authority](https://www.androidauthority.com/third-party-vs-companion-eq-apps-3330999)
- Neutron iOS: "seems to overheat my phone", freezes (02/2025) — [App Store Neutron](https://apps.apple.com/app/id766858884)
- HiBy iOS: crashes when an MQA track plays. EQ does not apply to Apple Music imports. DoP fails on iPhone 15 Pro Max (11/2023). Playlist and sorting issues (10/2025). Rated 3.4/5 — [App Store HiByMusic](https://apps.apple.com/us/app/hibymusic/id1048838844); [search summary of App Store reviews](https://apps.apple.com/app/id1048838844)
- HiBy MSEB "not fully natural sounding" — [Headfonia](https://www.headfonia.com/hiby-rs6-review/2/)

### Inferences
- For Orbis, the lesson is: **make bit-perfect vs processed state explicit and never silently drop it** (Poweramp's Fidelity score addresses exactly this), **persist presets safely across updates**, and **guard startup volume**.
- Power and CPU complaints (Neutron overheating) suggest that heavy DSP must stay cheap. That matters less on a Mac desktop but still applies to laptops on battery.

### Gaps
- No Reddit (r/androidapps, r/headphones) or Audio Science Review threads were retrieved, so complaint coverage is forum- and App-Store-heavy. 2024–2026 Poweramp user complaints in particular were not sourced.
