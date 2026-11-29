# Audiophile trên Mac vẫn chưa có app nào làm đủ

Điều audiophile muốn nhất mà chưa app nào làm trọn là **một app native trên macOS gộp đủ các thứ sau**: phát bit-perfect ổn định với sample rate tự đổi theo bài, metadata tốt ngang Roon nhưng **coi tag của người dùng là chuẩn**, hiểu nhạc cổ điển theo tác phẩm, DSP thông minh (EQ tự đổi theo thiết bị, headroom tự động, so sánh A/B mù), và **trả tiền một lần, không cần server, không phụ thuộc cloud**. Mỗi đối thủ chỉ làm được một phần. Roon có metadata tốt nhưng đắt, cồng kềnh và mỗi lần cập nhật lại hỏng thứ khác. Audirvana nghe hay nhưng chuyển sang thu phí thuê bao và remote hay lỗi. Apple Music đến cuối 2026 vẫn chưa tự đổi sample rate. Spotify Exclusive Mode chỉ có trên Windows. Swinsian và Doppler gần như không còn được phát triển. foobar2000 bản Mac không có cảm giác native, còn MusicBee không có bản Mac. Dữ liệu cho thấy nỗi đau lớn nhất không nằm ở âm thanh mà ở **cảm giác mất quyền kiểm soát**: bản cập nhật không từ chối được, metadata cloud ghi đè tag, app tự sửa hoặc nhân bản file, thuê bao "để nghe chính bộ sưu tập của mình". Orbis đã có sẵn nền tảng cho khoảng một nửa danh sách cơ hội (bit-perfect CoreAudio, DSD/DoP, PEQ, crossfeed, gear profile kèm safe headroom, đồ thị work/performer cho nhạc cổ điển, edition label, lời bài hát, fingerprint). Nửa còn lại chủ yếu là việc **kết nối các phần có sẵn thành tính năng nhìn thấy được**: EQ tự đổi theo DAC, Versions lab với DR, chế độ ABX, xem booklet PDF, bảo vệ âm lượng. Fidelia 2 là đối thủ gần nhất về định vị và đã chiếm câu "không thuê bao", nên Orbis phải khác biệt bằng chiều sâu thư viện và DSP có bằng chứng, không chỉ bằng giá.

> **Phương pháp và giới hạn.** Báo cáo tổng hợp sáu bộ ghi chú nghiên cứu (tháng 11/2026): Reddit (đọc qua Arctic Shift archive, điểm vote là cận dưới), Roon Community (số vote feature request lấy trực tiếp từ JSON), diễn đàn Audirvana, Audiophile Style, Head-Fi, Apple Community, MacRumors, Plex, MetaBrainz, GitHub và báo chuyên ngành. Thiếu dữ liệu từ r/roon, r/foobar2000, r/oratory1990 (bị timeout), Steve Hoffman (403) và phần lớn Head-Fi/ASR (bị chặn bot). Độ mạnh bằng chứng được gắn như sau: **Mạnh** là nhiều nguồn độc lập hoặc lượng vote/upvote lớn (≥100). **TB** (trung bình) là vài nguồn hoặc một thread lớn. **Yếu** là một nguồn, chỉ có tiêu đề, hoặc là suy luận từ khoảng trống trong workflow.

## Mười sáu nhóm nỗi đau, từ ví tiền đến ống nghe

Bảng dưới đây liệt kê **toàn bộ** pain point tìm được, chia theo nhóm. Mỗi dòng có nguồn để kiểm chứng và mức độ bằng chứng. Mức lặp lại giữa các nhóm cũng là một tín hiệu: thiếu metadata cổ điển, thiếu bit-perfect trên Mac và phản đối thuê bao xuất hiện ở gần như mọi nguồn.

### A. Giá và mô hình kinh doanh

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| A1 | Mệt mỏi vì thuê bao, đặc biệt với các thứ "cơ bản" như EQ | Bình luận "death by a thousand subscriptions" được **322^**, "F*** subscriptions" được 258^ ([Reddit r/headphones](https://reddit.com/r/headphones/comments/1xfbh2d/headphonescom_has_released_a_subscription_based/)) | Mạnh |
| A2 | Roon quá đắt: lifetime tăng từ $499 lên $699 (2019) rồi $829.99 (2023), kèm tuyên bố "sẽ bỏ lifetime" | [Roon Community](https://community.roonlabs.com/t/lifetime-price-increase-499-699/84339), [giá 2023](https://community.roonlabs.com/t/upcoming-change-to-roon-subscription-prices-january-1st-2023/222476); "trả tiền để nghe chính bộ sưu tập của mình" ([Reddit](https://reddit.com/r/audiophile/comments/1xzqrxv/finally_got_rid_of_roon/)) | Mạnh |
| A3 | Audirvana chuyển sang thuê bao, bỏ rơi người mua "lifetime" ở bản cũ, rồi tăng giá Studio (€79.99/năm từ 01/2026) | [hifi.blog](https://www.hifi.blog/audirvana-studio-3-0-announced/), [Audirvana forum](https://community.audirvana.com/t/prices/47296), [Steve Hoffman (snippet)](https://forums.stevehoffman.tv/threads/audirvana-pros-and-cons.1198554/) | Mạnh |
| A4 | Phải trả thuê bao chồng thuê bao: "A subscription to make my other subscription bearable" | [Reddit r/qobuz](https://reddit.com/r/qobuz/comments/1n615zf/has_the_qobuz_mac_app_been_abandoned/) | TB |
| A5 | Phải mua riêng bản macOS và iOS (Doppler), hoặc trả thêm phí server (Fidelia "servers are a separate $49.99") | [Reddit r/macapps](https://reddit.com/r/macapps/comments/1po0bzu/hifidelity_v106_released_a_native_macos_offline/), [Reddit r/qobuz](https://reddit.com/r/qobuz/comments/1y5jnot/fidelia_214_a_mac_player_for_the_music_you_own/) | TB |
| A6 | Lo ngại về tương lai sau vụ Harman/Samsung mua Roon (lifetime có còn được tôn trọng?) | [Roon Community](https://community.roonlabs.com/t/roon-acquired-by-harman-international-feedback/259783) | TB |
| A7 | Tính năng phụ thuộc thuê bao: Roon Radio ngừng chạy khi hết hạn | [Roon Community](https://community.roonlabs.com/t/issues-with-roon-radio-functionality-amid-subscription-expiry-ref-tsvplc/272314) | Yếu |

### B. Độ tin cậy, cập nhật và kiến trúc server

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| B1 | Cập nhật bắt buộc, không từ chối hay rollback được, "sửa bao nhiêu thì hỏng bấy nhiêu" | [Roon 2026](https://community.roonlabs.com/t/another-update-another-bunch-of-problems/319983), [Alternatives to Roon](https://community.roonlabs.com/t/alternatives-to-roon/264675) | Mạnh |
| B2 | Roon Server 2.65+ (.NET 10) không khởi động trên macOS 10/11, Synology DSM ≤7.1, QNAP 5.x | [StereoGuide](https://stereoguide.com/guides/streaming-en/roon-server-no-longer-running-update-renders-many-macs-qnap-synology-and-high-end-servers-unusable/) | TB |
| B3 | Kiến trúc Core/endpoint dễ vỡ, phụ thuộc auto-discovery, không nhập IP thủ công được | [Giving up Roon](https://community.roonlabs.com/t/giving-up-roon/300580.md) | TB |
| B4 | Database hỏng âm thầm, backup không nhận | [Nucleus One](https://community.roonlabs.com/t/recurring-database-corruption-on-roon-nucleus-one-during-library-build-ref-a6smow/325532), [backup](https://community.roonlabs.com/t/roon-unable-to-recognize-database-backups-due-to-possible-corruption-ref-tyhl2l/324914) | TB |
| B5 | Thư viện 200K–280K track bị chậm, mở album hoặc bắt đầu phát mất 10–30 giây | [280K tracks](https://community.roonlabs.com/t/large-collection-280-000-tracks-slow-search/236416?page=8), [10–30s](https://community.roonlabs.com/t/long-delays-up-to-10-30-seconds-for-loading-albums-or-start-playing-tracks-both-local-and-qobuz/317137?page=3) | TB |
| B6 | Roon phình RAM, phải reboot 1–2 ngày một lần; "có thị trường cho bản nhẹ" | [Reddit](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/) | Yếu |
| B7 | Phụ thuộc internet: Roon 2.0 từng làm hỏng search offline (sau khôi phục ở build 1365), thông tin album đang dần chuyển lên cloud | [Roon 2.0](https://community.roonlabs.com/t/roon-2-0-and-internet-connectivity/215464?page=3), [restored](https://community.roonlabs.com/t/bring-back-local-search-offline-functionality-for-offline-roon-core-restored-with-build-1365/214005/484) | TB |
| B8 | Quyền riêng tư: Roon có "backdoor" truy cập mọi bản cài, chạy root trên Linux | [Reddit 112^](https://reddit.com/r/audiophile/comments/174zeng/fyi_roon_has_backdoor_access_to_every_installation/) | TB |
| B9 | Support kém ("catastrophically bad"), lỗi zone dropout "chưa có giải pháp" | [Alternatives to Roon](https://community.roonlabs.com/t/alternatives-to-roon/264675) | TB |
| B10 | Audirvana dừng phát sau 1–2 bài, crash khi đổi DAC, UPnP dừng sau bài đầu | [stops](https://community.audirvana.com/t/audirvana-stops-playing-after-one-or-two-songs/36411), [UPnP](https://community.audirvana.com/t/upnp-stops-at-end-of-first-track-v1-5-7/28117) | TB |
| B11 | Roon tự skip bài khi "audio file is loading slowly" (73 vote) | [top.json](https://community.roonlabs.com/c/roon/feature-suggestions/12/l/top.json?period=all) | TB |
| B12 | Nhà phát triển phản hồi chậm: feature request mở 4–11 năm, "tỷ lệ chuyển thành sản phẩm rất thấp" | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes), [meta thread](https://community.roonlabs.com/t/feature-suggestions-are-we-happy-with-where-they-are/228603) | Mạnh |
| B13 | Không tin app indie mới: "lots of AI code", lo về độ bền lâu dài; Fidelia bị phản ứng vì không công khai việc dùng AI | [Reddit 305^](https://reddit.com/r/audiophile/comments/1wdanqf/finally_got_my_bitperfect_audiophile_player/), [MacRumors](https://forums.macrumors.com/threads/fidelia-2-the-mac-audiophile-player-rebuilt-from-scratch-audio-unit-hosting-bit-perfect-no-subscription.2484199/) | TB |

### C. Bit-perfect và macOS như một nền tảng âm thanh

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| C1 | Apple Music trên Mac **không tự đổi sample rate**, phải chỉnh tay trong Audio MIDI Setup hoặc dùng LosslessSwitcher | Thread **763^** ([Reddit](https://reddit.com/r/audiophile/comments/1ogcp5s/just_got_a_mac_mini_for_streaming_i_should_have/)), [Apple Community](https://discussions.apple.com/thread/256138473), [MacRumors](https://forums.macrumors.com/threads/apple-music-on-macos-is-quietly-ruining-high-resolution-audio-playback.2449151) | Mạnh |
| C2 | LosslessSwitcher đổi rate *sau khi* bài đã bắt đầu, gây ngắt tiếng vài giây | [Softpedia](https://mac.softpedia.com/get/Audio/LosslessSwitcher.shtml) | TB |
| C3 | Spotify Exclusive Mode chỉ có trên Windows (03/2026), Mac vẫn là "future release" | [Spotify support](https://support.spotify.com/lt-lt/article/exclusive-mode/), [Engadget](https://engadget.com/entertainment/music/spotify-rolls-out-bit-perfect-playback-in-windows-app-211036176.html) | Mạnh |
| C4 | Tidal 2.46 làm hỏng exclusive mode trên macOS (mất tiếng, cắt 2–3 giây đầu) | [Reddit r/TIdaL](https://reddit.com/r/TIdaL/comments/1xgncc9/dac_exclusive_mode_on_mac_is_not_working_after/) | TB |
| C5 | Qobuz app Mac trước đây không có hog mode, bị coi là bị bỏ rơi | [Reddit](https://reddit.com/r/qobuz/comments/1n615zf/has_the_qobuz_mac_app_been_abandoned/), [Head-Fi](https://www.head-fi.org/threads/qobuz-lossless-streaming-service-thread.856101/page-130) | TB (dữ liệu 2021–23) |
| C6 | macOS Tahoe 26.x lỗi "Failed to initialize" khi đổi rate, 705.6 kHz hỏng, crackle, SPDIF méo tiếng | [Roon 306818](https://community.roonlabs.com/t/failed-to-initialize-when-switching-sample-rates-on-macos-tahoe-ticket-in/306818), [Apple Community](https://discussions.apple.com/thread/256140785) | Mạnh |
| C7 | Hog mode làm phím âm lượng "chết" và tắt âm thanh hệ thống, người dùng không hiểu vì sao | [JRiver forum 2025](https://yabb.jriver.com/interact/index.php/topic,141169.0.html), [Roon help](https://help.roonlabs.com/portal/en/kb/articles/exclusive-mode) | TB |
| C8 | Hardware volume chỉ có khi DAC hỗ trợ UAC volume, nên trade-off với digital volume khó hiểu | [Apple coreaudio-api](https://lists.apple.com/archives/coreaudio-api/2012/Feb/msg00114.html) | Yếu |
| C9 | AirPlay 2 giới hạn 16/44.1 (có báo cáo rơi về AAC), không có hi-res không dây | [Apple Community](https://discussions.apple.com/thread/252848734); "nếu Apple cho AirPlay hi-res thì tôi chẳng cần mấy thứ này" ([Reddit](https://reddit.com/r/audiophile/comments/1xzqrxv/finally_got_rid_of_roon/)) | TB |
| C10 | Bluetooth trên Mac chỉ có AAC, không có LDAC hay aptX | [SoundGuys](https://www.soundguys.com/bluetooth-codecs-ultimate-guide-20026/) | TB |
| C11 | Mac không có thứ tương đương UAPP (Android), một stack tự chủ không bị ảnh hưởng mỗi khi macOS cập nhật | [AlternativeTo](https://alternativeto.net/software/usb-audio-player-pro/) | Yếu (suy luận) |
| C12 | App indie bit-perfect phần lớn chưa hoàn thiện: chỉ chạy trên M1+, chưa có DSD, lỗi DSD dừng ở giây 30 | [Reddit 305^](https://reddit.com/r/audiophile/comments/1wdanqf/finally_got_my_bitperfect_audiophile_player/), [Sorana](https://reddit.com/r/audiophile/comments/1r2peqc/i_built_a_free_flac_player_for_mac_looking_for/) | TB |

### D. Streaming

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| D1 | Album biến mất khỏi catalog vì bản quyền, favourite và playlist bị vỡ ("5–10 album mỗi tháng") | [Roon](https://community.roonlabs.com/t/vanishing-unavailable-albums-in-qobuz-same-with-tidal/295631), [Naim](https://community.naimaudio.com/t/disappearing-albums/33221) | Mạnh |
| D2 | Bản phát hành mới thứ Sáu vào Roon chậm | [Reddit 35^](https://reddit.com/r/audiophile/comments/1m9es8d/roon_makes_me_sad_every_fridays/) | TB |
| D3 | Tidal 192 kHz buffer hoặc glitch trên Mac, không nhớ cài đặt exclusive, **volume tự nhảy lên 100%** | [Head-Fi](https://www.head-fi.org/threads/tidal-lossless-streaming.733233/page-346), [Reddit](https://reddit.com/r/TIdaL/comments/1xgncc9/dac_exclusive_mode_on_mac_is_not_working_after/) | TB |
| D4 | Qobuz Connect luôn chọn loa máy làm mặc định, lỗi qua lại giữa các bên | [WiiM forum](https://forum.wiimhome.com/threads/qobuz-connect-released.7129/page-15) | Yếu |
| D5 | Gộp thư viện local với streaming rất rắc rối ("library/non-library conundrum", 252 like) | [Roon top.json](https://community.roonlabs.com/c/roon/feature-suggestions/12/l/top.json?period=all), [Reddit](https://reddit.com/r/audiophile/comments/1xzqrxv/finally_got_rid_of_roon/) | TB |
| D6 | Không dùng được nhiều tài khoản streaming hoặc profile gia đình (497 vote) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | Mạnh |
| D7 | Không có Apple Music trong các player audiophile (Roon, 92 vote, 69k view) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes), [Reddit](https://reddit.com/r/audiophile/comments/1wdanqf/finally_got_my_bitperfect_audiophile_player/) | TB |
| D8 | Thiếu Bandcamp và Discogs (118 và 83 vote) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | TB |
| D9 | Apple Music Classical không có app Mac, không nhập được CD của người dùng | [TechRadar](https://www.techradar.com/audio/apple-music/apple-music-classical-is-now-available-on-the-web-but-its-mac-app-is-still-nowhere-in-sight), [Apple Community](https://discussions.apple.com/thread/255592175) | Mạnh |
| D10 | Spotify Lossless có độ phân giải trần thấp (không có 96/192), phải tắt mọi tính năng để đạt bit-perfect | [What Hi-Fi](https://www.whathifi.com/us/streaming-entertainment/music-streaming/spotifys-new-exclusive-mode-gives-you-bit-perfect-playback-from-the-windows-app) | TB |

### E. Thư viện, tag và quyền sở hữu file

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| E1 | **Thiếu tag đa giá trị và lọc nhiều tag**, comment đứng đầu thread 166 bình luận | **73^** ([Reddit r/musichoarder](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/)) | Mạnh |
| E2 | Nhầm dấu phân cách khi có nhiều nghệ sĩ ("Mr. Belt & Wezol"), Roon bỏ hỗ trợ "," | [Reddit](https://reddit.com/r/musichoarder/comments/1jw4rwo/im_developing_a_solution_for_music_hoarders/), [MetaBrainz](https://community.metabrainz.org/t/problematic-tagging-for-classical-music/703557) | TB |
| E3 | **Metadata của player ghi đè tag file**: "Prefer File" không có nghĩa là chỉ dùng tag file, một số field không chọn được, Roon không sửa được tag | [Roon help](https://help.roonlabs.com/portal/en/kb/articles/editing-and-grooming-your-collection), [thread 90201](https://community.roonlabs.com/t/despite-all-prefer-file-settings-roon-often-decides-to-use-its-own-track-names/90201); Plex "bỏ qua những gì file có" ([Kelly Sims](https://www.kellysims.com/notebook/music-servers-a-rabbit-hole-if-ever-there-was-one/)) | Mạnh |
| E4 | Compilation bị tách thành nhiều album (Apple Music, các app indie) | [Apple Community](https://discussions.apple.com/thread/255558049), [Reddit 305^](https://reddit.com/r/audiophile/comments/1wdanqf/finally_got_my_bitperfect_audiophile_player/) | Mạnh |
| E5 | Apple Music không hỗ trợ nhiều nghệ sĩ, sửa nhiều track một lúc không lưu, album bị nhân đôi | [Apple Community](https://discussions.apple.com/thread/256047178), [254515797](https://discussions.apple.com/thread/254515797) | TB |
| E6 | **App tự "organise", sửa hoặc nhân bản file**: Doppler copy toàn bộ thư viện, Audirvana Studio bị báo sửa file trên NAS, iCloud thay file local | [Reddit](https://reddit.com/r/audiophile/comments/1r2peqc/i_built_a_free_flac_player_for_mac_looking_for/), [Naim](https://community.naimaudio.com/t/warning-audirvana-studio-modifies-your-files/16848), [Apple Community](https://discussions.apple.com/thread/7104745?page=42) | Mạnh |
| E7 | Playlist bị player sửa, muốn "khoá" playlist | [Reddit](https://reddit.com/r/musichoarder/comments/1jw4rwo/im_developing_a_solution_for_music_hoarders/) | Yếu |
| E8 | Tag ở một tool (Picard/Mp3tag), phát ở tool khác | [Medium](https://medium.com/@chyyran/990b464b3387) | TB |
| E9 | Thiếu field label, producer, musician, BPM, Key; tìm theo label ngoài thư viện (197 vote) | [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/), [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | Mạnh |
| E10 | Không có boolean AND search: "xin Roon nhiều năm… sẵn sàng bỏ đi vì chuyện này" | [Reddit](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/) | TB |
| E11 | Sort Album Artist hoặc sort theo họ chỉ nhận sau khi restart (Swinsian) | [Reddit](https://reddit.com/r/musichoarder/comments/1vhggv5/seeking_an_alternative_to_music_formerly_itunes/) | Yếu |
| E12 | Swinsian tự sinh bản trùng không có trong thư viện; khó xem danh sách bài của một nghệ sĩ trong Roon | [Head-Fi](https://www.head-fi.org/threads/how-do-you-organise-manage-and-use-your-digital-music-collection-software.896968/post-14730507), [Reddit](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/) | Yếu |
| E13 | Coi track là đơn vị chính nên không thêm được FLAC+CUE (kể cả CUE nhúng) | [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/) | Yếu |
| E14 | Thư viện lớn làm crash player (chỉ foobar2000 chịu được) | [r/DataHoarder mirror](https://red.127.pp.ua/r/DataHoarder/comments/1e4k20j/what_media_player_do_you_use_for_music) | Yếu |
| E15 | Thiếu ghi chú cá nhân (review, bio, link) cho album/nghệ sĩ/tác phẩm, **mở 11,5 năm** (143 vote) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | Mạnh |
| E16 | Không nhận diện bài trùng trong playlist (88 vote) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | TB |

### F. Nhạc cổ điển, nỗi đau dai dẳng nhất của cả ngành

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| F1 | Lẫn composer với performer, dàn nhạc hiện ra như composer, không nhất quán ai là primary artist | ["Roon is simply unusable for classical collectors"](https://community.roonlabs.com/t/roon-is-simply-unusable-for-classical-collectors/101937?page=18), [1.8](https://community.roonlabs.com/t/performer-composer-segmentation-in-roon-1-8/141730) | Mạnh |
| F2 | Không có cấp Composer → Work → Recording; danh sách bài chỉ toàn "1-Allegro, 1-Allegro…" | [Reddit](https://reddit.com/r/musichoarder/comments/1jzyr51/best_practices_for_the_dreaded_classical_music/), [Roon](https://community.roonlabs.com/t/roon-is-simply-unusable-for-classical-collectors/101937?page=18) | Mạnh |
| F3 | Tách work sai, box set không được chia ra; một người mất "sáu tiếng dọn metadata" | [Roon](https://community.roonlabs.com/t/classical-metadata-again/57724), [PARTs to WORKs](https://community.roonlabs.com/t/cant-get-roon-to-combine-parts-to-works/23109) | Mạnh |
| F4 | Nhầm hai bản thu (Mahler 7 năm 1999 LSO bị khớp với bản 2005 SFS), người dùng không tự sửa được | [Roon](https://community.roonlabs.com/t/roon-confuses-two-recordings-of-mahlers-7th/201008) | TB |
| F5 | Tag Conductor gần như không được hỗ trợ; soloist và dàn nhạc làm rối danh sách nghệ sĩ | [Reddit](https://reddit.com/r/musichoarder/comments/1jzyr51/best_practices_for_the_dreaded_classical_music/) | TB |
| F6 | Tìm kiếm cổ điển kém: composer không ra box set, "Complete Works" không hiện | [305231](https://community.roonlabs.com/t/complete-works-of-composer-x-dont-appear-if-i-search-for-the-composer/305231.md), [320796](https://community.roonlabs.com/t/still-very-frustrating-search/320796) | Mạnh |
| F7 | Volumio và moOde không sort được theo Composer; LLM khi retag bỏ sót dữ liệu | [Reddit](https://reddit.com/r/audiophile/comments/1pv306s/streamer_for_classical_music/) | TB |
| F8 | Picard không ghi tag Work mặc định; plugin Classical Extras phức tạp; Muso (app tốt nhất) đang ngừng | [MetaBrainz](https://community.metabrainz.org/t/problematic-tagging-for-classical-music/703557) | TB |
| F9 | Audirvana cũng có "UI issues esp on Classical", tức cả ngành đều yếu mảng này | [Giving up Roon](https://community.roonlabs.com/t/giving-up-roon/300580.md) | TB |

### G. Edition, remaster và chất lượng mastering

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| G1 | Nhiều bản (CD, SACD, vinyl rip, remaster) không hiện thành edition phân biệt được | [Reddit](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/), [Plex](https://forums.plex.tv/t/plexamp-feature-request-album-versions/688739) | TB |
| G2 | Không so sánh (diff) được hai bản album (độ dài track, track thiếu hoặc thừa) | [Roon](https://community.roonlabs.com/t/add-diffing-comparison-of-albums-functionality/209508) | TB |
| G3 | DR của Roon (theo R128) không khớp DR Database (crest factor); không có DR theo track hay cho bản streaming | [Roon](https://community.roonlabs.com/t/select-r128-or-crest-factor-dr/76100), [track DR](https://community.roonlabs.com/t/show-dynamic-range-at-the-track-level/125577) | TB |
| G4 | Bắt người dùng chọn bản "primary" mà không cho biết bản nào tốt hơn. Trong 127 album có nhiều bản, remaster chỉ thắng 16 | [elezea.com 2026](https://elezea.com/2026/08/do-remasters-ever-win/) | TB |
| G5 | DR của vinyl rip cao hơn dù cùng master, nên so DR thô dễ dẫn đến kết luận sai | [diyAudio](https://www.diyaudio.com/community/goto/post?id=4051810) | Yếu |
| G6 | Tự động thay album trong thư viện bằng bản Qobuz (106 vote) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | TB |

### H. Credits, booklet, artwork, lời bài hát

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| H1 | **Không hiển thị booklet PDF** (bản cổ điển có thể dài hơn 100 trang) trên Roon, Plex, Emby, moOde. Yêu cầu có từ 2016 và vẫn mở năm 2025 | [Roon](https://community.roonlabs.com/t/incorporate-pdf-liner-notes-in-1-3/12326), [Plex 2025](https://forums.plex.tv/t/liner-notes-for-music-albums/582046), [Emby](https://emby.media/community/topic/85761-integrate-booklets-for-music) | Mạnh |
| H2 | Thiếu credits (performer, producer, kỹ sư mastering) để đánh giá remaster | [Plex](https://forums.plex.tv/t/album-data-or-liner-notes-performers-producers-etc/919471/2), [Head-Fi](https://www.head-fi.org/threads/tools-for-analyzing-the-quality-of-mastering.735405) | TB |
| H3 | Không có player nào đọc tag LYRICS có timestamp để hiện như Spotify | [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/) | Yếu |

### I. Khám phá lại bộ sưu tập và shuffle

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| I1 | "Shuffle never shuffles", lặp bài, không loại trùng giữa bản remix và các bản chất lượng khác nhau | [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/) | TB |
| I2 | Không có "shuffle albums" (160 vote, mở 9,7 năm) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | Mạnh |
| I3 | Quên mất mình đang có gì: cần album ngẫu nhiên (không phải radio), "album of the day", trạng thái đã nghe/chưa nghe | [Plex](https://forums.plex.tv/t/plexamp-featured-or-todays-album/897457), [played/unplayed](https://forums.plex.tv/t/feature-suggestion-show-played-unplayed-tracks-in-the-app/601628) | TB |
| I4 | Radio không cấm hẳn được một nghệ sĩ (86 vote, từ 2019) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | TB |
| I5 | UI phải hợp cả người nghe theo album lẫn người nghe theo playlist; muốn "randomize after this song" | [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/) | TB |
| I6 | Không tuỳ biến được home screen và menu (95 vote) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | TB |

### J. EQ, phòng nghe và headroom

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| J1 | **EQ không tự đổi theo thiết bị output** trên desktop. Roon chỉ làm được ở ARC mobile, người dùng phải chọn preset bằng tay | [Roon](https://community.roonlabs.com/t/headphone-settings-for-parametric-and-convolution-equalizer/63730?page=8), [SoundStage! Simplifi](https://www.soundstagesimplifi.com/index.php/feature-articles/238-out-and-about-using-roon-away-from-home) | TB |
| J2 | Trên Mac, AutoEq phải dùng tool chắp vá (FineTune, SoundMax, SoundSource…): giới hạn 10 band, chỉ chạy cho output mặc định, bản build chưa notarize, và làm vỡ đường bit-perfect | [FineTune](https://github.com/ronitsingh10/FineTune/blob/main/guide/autoeq.md), [SoundMax](https://github.com/snap-sites/SoundMax), [Headphones.com](https://forum.headphones.com/t/eq-for-both-ios-mac/4874?page=3) | Mạnh |
| J3 | Mac không có thứ như Wavelet (Android, hơn 5.000 profile AutoEq) | [MakeUseOf](https://www.makeuseof.com/didnt-realize-my-headphones-could-sound-this-good-until-used-app/) | TB |
| J4 | **Clipping sau DSP**: Roon chỉ báo đèn clip, người dùng phải tự thêm headroom (-3 đến -10 dB), không có auto headroom hay limiter | [Roon help](https://help.roonlabs.com/portal/en/kb/articles/dsp-engine-headroom-management), [request](https://community.roonlabs.com/t/post-dsp-volume-limiter-auto-headroom-management/307812) | Mạnh |
| J5 | Room correction phải đi nhiều bước: mic → REW → export WAV → zip → import; HQPlayer không nhận file stereo; kết quả "dull and lifeless" | [Roon guide](https://community.roonlabs.com/t/a-guide-how-to-do-room-correction-and-use-it-in-roon/23800?page=44), [HQP](https://community.roonlabs.com/t/hqplayer-rew-tutorial-parametric-eq/234516?page=3), [REW](https://community.roonlabs.com/t/using-rew-to-do-room-correction/19742?page=10) | TB |
| J6 | Dirac bị khoá theo phần cứng | [miniDSP](https://www.minidsp.com/products/streaming-hd-series/shd) | TB |
| J7 | Thiếu bù loudness ISO 226 gắn với núm volume (chỉ có trên RME ADI-2 và Audyssey) | [Archimago 2026](http://archimago.blogspot.com/2026/07/room-target-curves-then-now-and-options.html) | Yếu (một chuyên gia) |
| J8 | Room correction không tự tắt khi chuyển sang loa hoặc renderer khác | [Echobox](https://ombs.io/guides/audiophile-music-player/) | Yếu |
| J9 | EQ bị khoá sau thuê bao ("như khoá cài đặt hình ảnh TV sau thuê bao") | [Reddit](https://reddit.com/r/headphones/comments/1xfbh2d/headphonescom_has_released_a_subscription_based/) | Mạnh |
| J10 | Cộng đồng objectivist từ chối DSP "hộp đen" và đòi white paper kèm số đo | [Archimago 2026](http://archimago.blogspot.com/2026/07/room-target-curves-then-now-and-options.html); "vinyl-like" bị gọi là snake oil ([Reddit](https://reddit.com/r/qobuz/comments/1y5jnot/fidelia_214_a_mac_player_for_the_music_you_own/)) | TB |

### K. Upsampling, filter và DSD

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| K1 | HQPlayer quá phức tạp: người mới không biết chọn filter, modulator, dither nào | [Audiophile Style](https://audiophilestyle.com/forums/topic/19715-hq-player/page/80/), [Roon beginner](https://community.roonlabs.com/t/hqplayer-maybe-silly-questions-for-a-beginner/282629) | TB |
| K2 | Filter tốt thì ngốn CPU và nóng máy (M2 Pro ~60%/80°C), poly-sinc khởi động chậm "gần hai bậc độ lớn" | [Audiophile Style](https://audiophilestyle.com/forums/topic/19715-hq-player/page/172/), [Mac mini M1](https://audiophilestyle.com/forums/topic/61312-hqplayer-4-and-mac-mini-m1/page/30/) | TB |
| K3 | CUDA offload chỉ có trên NVIDIA, NAA trên Pi bị giật, DSD1024 lỗi buffer | [Audiophile Style p.677](https://audiophilestyle.com/forums/topic/19715-hq-player/page/677/) | TB |
| K4 | License HQPlayer Desktop và Embedded tách riêng, khoá theo fingerprint phần cứng | [Roon](https://community.roonlabs.com/t/what-hqp-products-do-i-need-to-buy/179337) | TB |
| K5 | Tranh cãi có nghe ra khác biệt hay không, mà không có công cụ để tự kiểm chứng | [Roon](https://community.roonlabs.com/t/not-hearing-any-difference-with-hqp-upsampling-vs-direct-dac/321542?page=3), [Archimago blind](http://archimago.blogspot.com/2019/05/blind-test-results-part-4-do-digital.html) | TB |
| K6 | Đòi PCM 1.536 MHz / DSD1024 (89 vote), SACD ISO | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes), [Reddit](https://reddit.com/r/macapps/comments/1pab046/hifidelity_a_native_macos_offline_music_player/) | TB |
| K7 | Dùng DAC NOS cần filter tốt phía phần mềm, upsample không filter thì THD cao | [Head-Fi](https://www.head-fi.org/threads/nos-dacs-and-upsampling.976278/page-2), [Audiophile Style](https://audiophilestyle.com/forums/topic/62872-denafrips-dacs-might-not-actually-be-nos/page/4/) | Yếu |

### L. Loudness, âm lượng và an toàn thính giác

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| L1 | Thiếu ReplayGain hoặc làm sai: "Replay gain is a must" (20^); album gain của Roon lấy track to nhất thay vì trung bình | [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/), [Roon 10/2025](https://community.roonlabs.com/t/improve-album-gain-calculation/308373) | TB |
| L2 | Muốn chế độ Auto (album gain khi nghe theo thứ tự, track gain khi shuffle) và fallback quét cho file chưa có tag | [MusicSpin #139](https://github.com/vgabi94/MusicSpin/issues/139), [vivi #88](https://github.com/Loafer19/vivi/issues/88) | TB |
| L3 | **Volume nhảy lên tối đa**: Tidal đẩy volume lên 100% ("tai tôi vẫn còn ù"), Mac nhảy lên max khi đổi zone | [Reddit](https://reddit.com/r/TIdaL/comments/1xgncc9/dac_exclusive_mode_on_mac_is_not_working_after/), [Roon](https://community.roonlabs.com/t/exclusive-mode-and-volume-control-imac/182894) | TB |
| L4 | macOS không có giới hạn âm lượng như iOS | [SoundGuys](https://www.soundguys.com/volume-limiter-guide-58264/) | Yếu |
| L5 | Không hiểu khi nào app không còn bit-perfect (do volume, EQ, ReplayGain) | [Echobox](https://ombs.io/guides/bit-perfect-playback-android/), [What Hi-Fi](https://www.whathifi.com/us/streaming-entertainment/music-streaming/spotifys-new-exclusive-mode-gives-you-bit-perfect-playback-from-the-windows-app) | TB |

### M. Gapless, NAS, remote và di động

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| M1 | **ARC cho desktop/laptop**, tức nghe thư viện khi không ở cạnh server: **1.028 vote**, feature request số 1 của Roon | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | Mạnh |
| M2 | Player local không đọc được NAS, SMB, DLNA, Plex, Jellyfin, Subsonic ("deal breaker") | [Reddit](https://reddit.com/r/macapps/comments/1pab046/hifidelity_a_native_macos_offline_music_player/), [r/musichoarder 11^](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/) | Mạnh |
| M3 | Thiếu remote iPhone cho player chạy trên Mac (iTunes Remote không tìm nhạc mới được) | [Reddit 763^ thread, comment 30^](https://reddit.com/r/audiophile/comments/1ogcp5s/just_got_a_mac_mini_for_streaming_i_should_have/) | TB |
| M4 | Remote iOS của Audirvana hỏng khi bật "Group by Album Artist" | [Audirvana forum](https://community.audirvana.com/t/audirvana-apparently-doesnt-want-my-money/47196) | TB |
| M5 | Không có sync hai chiều Mac ↔ iOS (Doppler, Swinsian), liked songs không export được | [Kelly Sims](https://www.kellysims.com/notebook/music-servers-a-rabbit-hole-if-ever-there-was-one/), [ergaster.org](https://ergaster.org/til/great-apps-local-music/) | TB |
| M6 | Phát qua mạng không ổn định, AVR cắt mất 5 giây đầu bài | [Reddit](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/) | Yếu |
| M7 | Skip khi phát từ NAS trên macOS 26; Audirvana bật phân tích thư viện mặc định làm NAS qua Wi-Fi chậm | [Apple Community](https://discussions-cn-prz.apple.com/thread/256169990), [Audirvana](https://community.audirvana.com/t/audirvana-studio-feedback/25256?page=38) | TB |
| M8 | Hi-res trên Android, ARC lưu vào thẻ SD, Linux GUI, Android Automotive (195/228/95/131 vote) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | Mạnh (nhưng ngoài phạm vi Mac) |
| M9 | Không lưu được nhóm zone, thiếu party mode (152/103 vote) | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes) | TB |

### N. Kiểm chứng: file giả, ABX và đo lường

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| N1 | "Hi-res" giả (CD hoặc lossy được upsample); phải dùng tool riêng (Spek, fakeflac, AudioCheckr), tool lại hay báo sai | [Headphonesty 2025](https://www.headphonesty.com/2025/06/audio-files-upsampled-cds-higher-price-tag/), [Head-Fi](https://www.head-fi.org/threads/fake-flac-identification.826737/page-2), [Spectro](https://reddit.com/r/macapps/comments/1xrsqtl/spectro_17_for_mac_my_fakelossless_checker_after/) | TB |
| N2 | **Không player nào có ABX cân bằng mức** (chỉ có foobar2000 qua component); lệch 0.5 dB đã bị nghe thành "hay hơn" | [Gearspace](https://gearspace.com/board/new-product-alert-2-older-threads/1367151-funkyabx-blind-tests-your-browser-2.html), [Headphonesty 2026](https://www.headphonesty.com/2026/03/blind-audio-tests-buying-gear/) | TB |
| N3 | Thiếu waveform seekbar | 9^ ([Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/)), [Vibe 62^](https://reddit.com/r/macapps/comments/1wu6mhj/os_vibe_fast_waveformfocused_music_file_player/) | TB |

### O. Không gian âm thanh, crossfeed, đa kênh

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| O1 | Không phát được Atmos (325 vote, mở 7 năm); muốn Atmos M4A | [Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes), [Reddit](https://reddit.com/r/macapps/comments/1pab046/hifidelity_a_native_macos_offline_music_player/) | Mạnh |
| O2 | Crossfeed và HRTF trên Mac còn mỏng so với HeSuVi (Windows) và JamesDSP (Linux) | [Well-Tempered Computer](https://www.thewelltemperedcomputer.com/HW/Headphone/Crossfeed.htm) | Yếu |

### P. UX, sự "native" và khả năng tuỳ biến

| # | Pain point | Bằng chứng tiêu biểu | Độ mạnh |
|---|---|---|---|
| P1 | "Sao không có music player nào đẹp cho Mac??"; "just copy MusicBee but for Mac" (36^) | [Reddit](https://reddit.com/r/audiophile/comments/1nv4dxq/why_is_there_not_one_good_looking_music_player/), [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/) | Mạnh |
| P2 | foobar2000 Mac "không có cảm giác native", chỉ khoảng 4 component; MusicBee không có bản Mac ("unlikely") | [ergaster.org](https://ergaster.org/til/great-apps-local-music/), [Softpedia](https://mac.softpedia.com/get/Audio/foobar2000.shtml), [MusicBee FAQ](https://getmusicbee.com/help) | Mạnh |
| P3 | JRiver mạnh nhưng "clunky", phải học nhiều, cài đặt rải khắp nơi | [Canuck Audio Mart](https://www.canuckaudiomart.com/forum/viewtopic.php?t=50024), [Audiophile Style](https://audiophilestyle.com/forums/topic/12308-jriver-media-center-on-mac/page/20/) | TB |
| P4 | Swinsian "perfect" nhưng không phát triển nữa, không có album grid; Doppler không cập nhật từ 2023 | [Reddit](https://reddit.com/r/musichoarder/comments/1263ixq/hearing_a_lot_about_swinsian_but_not_sure_it_has/), [ergaster.org](https://ergaster.org/til/great-apps-local-music/) | TB |
| P5 | Thiếu global hotkey (16^), column browser kiểu iTunes, cây thư mục cạnh hàng đợi | [Reddit](https://reddit.com/r/musichoarder/comments/1pj0jdx/building_a_music_player_whats_something_no_one/), [folder tree](https://reddit.com/r/musichoarder/comments/1rg83vg/is_there_any_macos_music_player_with_a_real/) | TB |
| P6 | Apple Music "đổi để mà đổi", dồn nguồn lực vào iOS | [Reddit](https://reddit.com/r/musichoarder/comments/1vhggv5/seeking_an_alternative_to_music_formerly_itunes/) | Yếu |
| P7 | Roon trên iPhone và Android chậm, lag, có control không bấm được; nhu cầu "lo phần usability cơ bản trước" (248 like) | [Reddit](https://reddit.com/r/audiophile/comments/1xzqrxv/finally_got_rid_of_roon/), [Roon top.json](https://community.roonlabs.com/c/roon/feature-suggestions/12/l/top.json?period=all) | TB |
| P8 | Không có Siri Shortcuts (Plexamp), không có Homebrew install | [Reddit](https://reddit.com/r/plexamp/comments/16pimvt/i_wish_plexamp_had_siri_shortcut_support/), [Reddit](https://reddit.com/r/macapps/comments/1pab046/hifidelity_a_native_macos_offline_music_player/) | Yếu |

## Người rời Roon đổi tính năng lấy sự yên tâm

Đọc kỹ các bảng trên sẽ thấy một mô thức: người dùng hiếm khi rời Roon vì *thiếu* tính năng. Họ rời vì **ổn định, giá và cảm giác bị điều khiển**. Khi rời đi, họ chấp nhận mất tính năng để đổi lấy sự yên tâm. Plexamp được gọi là "closest", LMS "free and excellent", Audirvana vì đơn giản trên một máy, nhưng nhiều người khẳng định "no alternative that comes close" ([Alternatives to Roon](https://community.roonlabs.com/t/alternatives-to-roon/264675), [Giving up Roon](https://community.roonlabs.com/t/giving-up-roon/300580.md)). Thứ họ nhớ nhất là **"cách Roon index hoàn hảo kể cả thư viện lộn xộn nhất"** ([Reddit](https://reddit.com/r/audiophile/comments/1xck5na/what_would_you_want_from_a_free_open_source_roon/)). Vì vậy khoảng trống thật sự là **metadata và browsing ngang Roon trong một app độc lập, local-first, không cần Core server**. Feature request số một của Roon (ARC cho desktop, **1.028 vote**) về bản chất chính là đòi hỏi này: được nghe thư viện trên laptop mà không cần server ([Roon votes](https://community.roonlabs.com/c/roon/feature-suggestions/12.json?order=votes)).

Ở phía Mac, thị trường chia làm hai nửa không gặp nhau. Một bên là **"engine tốt, thư viện yếu"** (Colibri, Decibel, YM Pro, Tonal, đa số app indie mới). Bên kia là **"thư viện tốt, không bit-perfect"** (Apple Music) ([TechRadar về YM Pro](https://www.techradar.com/audio/dacs/this-new-free-bit-perfect-hi-res-audio-player-for-mac-was-apparently-a-nightmare-to-make-but-could-become-the-lossless-player-of-your-dreams)). Cộng đồng cũng cảnh giác với marketing âm thanh: câu "vinyl-like" của Fidelia bị chế giễu, trong khi "I just want my music player to play my music. Exactly how the file is" nhận được đồng tình ([Reddit](https://reddit.com/r/qobuz/comments/1y5jnot/fidelia_214_a_mac_player_for_the_music_you_own/)). Nghĩa là cách định vị hiệu quả là **minh bạch và kiểm chứng được**, không phải "âm thanh huyền diệu".

### Fidelia 2 là đối thủ trực tiếp, nhưng để ngỏ mảng thư viện

Fidelia 2 (06/2026) đã có engine bit-perfect và gapless, crossfeed, dither psychoacoustic, **3 slot Audio Unit chạy out-of-process** (plugin crash không làm dừng nhạc), đa kênh đến 9.1.6, EQ import AutoEq, UPnP/Lyrion output, app iOS có CarPlay, Qobuz (bản 2.14), giá **$99.99 mua một lần**, macOS 14+ ([MacRumors](https://forums.macrumors.com/threads/fidelia-2-the-mac-audiophile-player-rebuilt-from-scratch-audio-unit-hosting-bit-perfect-no-subscription.2484199/), [App Store](https://apps.apple.com/app/id416135376)). Điểm yếu của nó cũng rõ: phí server riêng $49.99 bị chê, marketing "vinyl-like" bị gọi là snake oil, việc dùng AI trong phát triển không được công khai, và trong các nguồn không có bằng chứng Fidelia có metadata cổ điển, credits graph hay quản lý edition. Như vậy câu "không thuê bao" **không còn đủ để khác biệt**. Orbis cần thắng ở phần Fidelia để trống: **thư viện thông minh** (classical, edition, credits, booklet, lens) và **DSP có bằng chứng** (headroom tự động, ABX, đồ thị filter).

## Hai mươi cơ hội "unmet feature" xếp hạng cho Orbis

Thứ hạng dựa trên ba yếu tố: (1) mức độ và độ rộng của bằng chứng nhu cầu, (2) mức độ đối thủ chưa làm hoặc làm kém, (3) độ phù hợp với nền tảng hiện có của Orbis. Cột "Trạng thái Orbis" chỉ dựa trên bản đồ codebase được cung cấp và **không khẳng định tính năng đã hoàn chỉnh trước người dùng**. "Đã có nền tảng" nghĩa là có module lõi liên quan, phần còn thiếu thường là logic kết nối và UI. "Cần làm mới" nghĩa là chưa thấy module tương ứng.

| Hạng | Cơ hội | Giải quyết pain point | Vì sao chưa ai làm tốt | Trạng thái Orbis |
|---|---|---|---|---|
| 1 | **Bit-perfect "không cần nghĩ"**: tự đổi sample rate *trước* mẫu đầu tiên của bài, hog mode, tự mở lại thiết bị khi gặp lỗi Tahoe "failed to initialize", kèm **signal path view** đưa ra kết luận bit-perfect trung thực (và giải thích vì sao không bit-perfect khi bật DSP, volume, Bluetooth AAC) | C1–C7, C12, L5 | Apple Music không làm; LosslessSwitcher đổi rate muộn; Spotify chỉ có trên Windows; Tidal hay lỗi | **Đã có nền tảng** (CoreAudio hog mode, HAL device watching, auto sample-rate targeting). Cần làm thêm: tự khôi phục thiết bị, signal-path UI |
| 2 | **Hợp đồng "tag của bạn là chuẩn"**: không bao giờ sửa, nhân bản hay "organise" file; database riêng; chọn theo từng field giữa tag file và dữ liệu online; dữ liệu online/AI chỉ là *gợi ý* có preview và undo trước khi ghi lại vào tag | E3, E6, E7, B7 | Roon ghi đè tag; Plex bỏ qua tag; Doppler copy file; iCloud thay file | **Đã có nền tảng** (tag-credit extraction, AI metadata, online lookup, fingerprint). Cần làm thêm: chính sách ưu tiên theo field, cam kết read-only công khai, preview/undo |
| 3 | **Nhạc cổ điển làm đúng**: Composer → Work → Movement → Recording; view "các bản thu của tác phẩm này" sắp theo nhạc trưởng, năm, thời lượng; hỗ trợ box set; tách composer, performer, conductor; boolean AND search ("Norma" + "Callas") | F1–F9, E10 | Roon bị gọi là "unusable"; Audirvana yếu; Apple Music Classical không có file local và không có app Mac; Muso đang ngừng | **Đã có nền tảng** (classical work/performer graph index, lens queries, FTS). Cần làm thêm: view so sánh recording, xử lý box set, cú pháp AND trong search |
| 4 | **Tag đa giá trị và bộ lọc kết hợp**: multi-artist/genre với dấu phân cách cấu hình được, lọc nhiều tag cùng lúc, BPM/Key/label/producer, smart lens kiểu "năm 1985, Key A, BPM X–Y" | E1, E2, E9, E10 | Comment đứng đầu (73^) của thread "no one gets right" | **Đã có nền tảng** (lens queries, FTS, credits). Cần làm thêm: UI lọc nhiều tag, field BPM/Key |
| 5 | **EQ tự đổi theo DAC và tai nghe**: gắn CoreAudio device UID với profile, tìm AutoEq ngay trong app, PEQ không giới hạn band, preamp tự động, bypass bit-perfect khi tắt EQ | J1–J3, J9 | Desktop chưa ai tự đổi (chỉ Roon ARC mobile); tool Mac giới hạn 10 band hoặc chỉ output mặc định | **Đã có nền tảng** (biquad PEQ, gear profile store, HAL device watching). Cần làm thêm: liên kết device với profile tự động, import và tìm AutoEq |
| 6 | **Headroom tự động sau DSP**: tính peak gain của chuỗi filter, phát hiện clip inter-sample/true-peak, limiter tuỳ chọn, meter headroom hiển thị | J4, L1 | Roon chỉ có đèn clip, khuyên chỉnh tay; feature request vẫn mở | **Đã có nền tảng** (automatic safe-headroom enforcement, meter taps). Cần làm thêm: true-peak, công khai như tính năng chủ lực |
| 7 | **Một lần mua, không server, không cloud bắt buộc, cập nhật không ép buộc** (giữ bản cũ để rollback), chạy offline hoàn toàn | A1–A7, B1–B3, B7, M1 | Roon và Audirvana Studio thu thuê bao; Roon ép cập nhật; Fidelia thu thêm phí server | Quyết định kinh doanh và phát hành; kiến trúc native một máy **đã phù hợp** (offline/online volume reconciliation) |
| 8 | **Versions lab**: gộp edition, DR theo crest factor *và* LUFS theo track, true peak, diff track list và thời lượng, kỹ sư mastering lấy từ credits, gắn cờ vinyl rip, quy tắc "ưu tiên bản DR tốt nhất" | G1–G6, H2 | Roon chỉ có tab Versions với DR R128 cho file local; một người dùng phải tự làm website riêng | **Đã có nền tảng** (edition labels, fingerprint, credits). Cần làm mới: phân tích DR/LUFS, UI diff |
| 9 | **Loudness đúng**: EBU R128 với album gain *trung bình* đúng chuẩn, chế độ Auto (album khi nghe theo thứ tự, track khi shuffle), quét nhanh cho file chưa có tag, chặn clip bằng true-peak | L1, L2 | Album gain của Roon gây tranh cãi; app indie thiếu ReplayGain | **Cần làm mới** phần quét và áp R128 (dùng lại TPDF dither và headroom có sẵn) |
| 10 | **ABX/A-B mù ngay trong player**: so hai master, hai filter, EQ bật/tắt, hai DAC; tự cân bằng mức, ngẫu nhiên hoá, đồng bộ vị trí, trả về p-value | N2, K5, J10 | Không player nào có (chỉ foobar2000 qua component) | **Cần làm mới** (dùng lại resampler, PEQ, crossfade engine). Đây là tính năng khác biệt mạnh, cả phe ASR lẫn Head-Fi đều dùng được |
| 11 | **Upsampling và DSD minh bạch**: hiện impulse và frequency response của từng filter, chi phí CPU trên Apple Silicon, preset theo loại DAC (NOS, delta-sigma) và theo nhiệt độ cho máy không quạt, khởi động tức thì nhờ cache coefficient | K1–K3, K7 | HQPlayer mạnh nhưng phức tạp, tốn CPU, CUDA chỉ có trên NVIDIA, license rắc rối | **Đã có nền tảng** (sinc resampler, sigma-delta DSD modulator, DoP). Cần làm thêm: đồ thị filter, preset hướng dẫn, đo CPU |
| 12 | **Booklet PDF và liner notes** hiện cạnh trình phát (PDFKit); tuỳ chọn trích nhân sự từ booklet vào credits graph | H1, H2 | Roon, Plex, Emby, moOde đều chưa làm, yêu cầu mở từ 2016 | **Cần làm mới**, chi phí thấp (artwork store và AI metadata có thể dùng để trích credits) |
| 13 | **Bảo vệ âm lượng**: không bao giờ bắt đầu ở 100% khi chiếm hog, ramp lên khi đổi thiết bị hoặc đổi rate, giới hạn theo từng thiết bị/tai nghe, cảnh báo khi volume nhảy | L3, L4, D3 | Tidal và Roon có báo cáo volume nhảy max; macOS không có volume limit | **Đã có nền tảng** (gear profile, safe-headroom, device watching). Cần làm thêm: giới hạn và ramp theo thiết bị |
| 14 | **Khám phá lại bộ sưu tập**: shuffle album, shuffle thật (không lặp, loại trùng giữa các bản), "shuffle from here", "kệ bị lãng quên", "album hôm nay", trạng thái đã nghe/chưa nghe, ghi chú cá nhân | I1–I5, E15 | Roon để 9–11 năm chưa làm; Plex mới làm một phần | **Đã có nền tảng** (lens queries, MCP/slash commands). Cần làm thêm: thống kê nghe, ghi chú, logic shuffle |
| 15 | **Nguồn NAS/self-hosted**: SMB đọc an toàn (pre-buffer cả track vào RAM, quét nhẹ nhàng), client Subsonic/OpenSubsonic/Jellyfin/Plex bit-perfect | M2, M7, B10 | App indie Mac thiếu; Plexamp không đảm bảo bit-perfect; DSD qua Subsonic hay lỗi | **Một phần** (folder watcher, volume reconciliation cho ổ offline). Client Subsonic/Jellyfin **cần làm mới** |
| 16 | **Kiểm tra tính xác thực của file**: độ sâu bit và băng thông thực tế, khả năng xuất xứ lossy kèm giải thích và spectrogram, kiểm tra MD5 FLAC chống bit-rot khi rescan | N1 | Phải dùng 3–4 tool ngoài, hay báo sai | **Một phần** (fingerprint, meter/spectrum taps). Phân tích "fake hi-res" **cần làm mới** (AudioCheckr bằng Rust là tham chiếu) |
| 17 | **Remote và companion iPhone** cho Orbis chạy trên Mac, tìm và duyệt toàn bộ thư viện, không vỡ khi đổi cách nhóm; một license cho cả hai | M3–M5, A5 | iTunes Remote không tìm nhạc mới được; remote Audirvana lỗi; Doppler bán riêng | **Cần làm mới** (lớp MCP/AI control có thể dùng làm API điều khiển) |
| 18 | **Room/speaker correction có hướng dẫn**: phát sweep qua đúng đường bit-perfect, đo bằng UMIK-1, sinh PEQ ưu tiên bass (boost tối đa +6 dB), gắn kết quả với output; import trực tiếp file REW (PEQ text, WAV mono/stereo) và tự chuẩn hoá mức | J5, J6, J8 | Workflow REW → zip → import; Dirac khoá theo phần cứng | **Đã có nền tảng** (speaker setup processor, PEQ, headroom). Đo bằng mic và convolution **cần làm mới** |
| 19 | **Moddable như foobar/MusicBee nhưng native**: layout, theme, widget, waveform seekbar, global hotkey, column browser, cây thư mục cạnh hàng đợi, slash command và tự động hoá qua AI | P1–P5, P8, N3, I6 | foobar Mac không native và ít component; MusicBee không có bản Mac; JRiver clunky | **Đã có nền tảng mạnh** (moddable UI deck, MCP/slash commands). Cần làm thêm: waveform, hotkey, column browser |
| 20 | **Lời bài hát đồng bộ từ tag LRC/LYRICS** (word-level), FLAC+CUE như album, crossfade không bao giờ áp trong album live hoặc cổ điển | H3, E13 | Người dùng nói "không biết player nào đọc LYRICS có timestamp" | **Đã có** lyrics word-level và crossfade. Cần thêm: CUE, chính sách crossfade theo album |

Một số yêu cầu có bằng chứng mạnh nhưng **nên cân nhắc kỹ trước khi làm**. Atmos (O1, 325 vote) cần giải mã Dolby và đa kênh, chi phí lớn và có rủi ro license. HRTF/SOFA convolution (O2) có bằng chứng yếu, phù hợp làm phần mở rộng của BS2B sau này. Tích hợp Qobuz/Tidal (D1–D8) mở ra "bảo hiểm catalog" (phát hiện album biến mất và khớp với bản local) nhưng phụ thuộc API đối tác. Multiroom, ARC mobile, Android và Linux (M8, M9) nằm ngoài định vị native macOS. Bù loudness ISO 226 (J7) rẻ và độc đáo nhưng hiện chỉ có một chuyên gia lên tiếng.

## Kết luận

Hình mẫu "audiophile chỉ quan tâm âm thanh" không khớp với dữ liệu. Những nỗi đau được upvote cao nhất là chuyện **niềm tin**: thuê bao (322^), sample rate tự đổi trên Mac (763^), app không đụng vào file, bản cập nhật không phá hệ thống. Chất lượng âm thanh thuần tuý gần như đã được giải quyết bởi bất kỳ engine bit-perfect tử tế nào. Vì vậy với Orbis, **độ tin cậy và sự minh bạch chính là tính năng**: signal path trung thực, tag là chuẩn, DSP có số đo và có ABX để tự kiểm chứng. Cách này cũng hoá giải được xung đột ASR với Head-Fi, vì app cho người dùng công cụ để tự kiểm chứng thay vì hứa hẹn âm thanh "vinyl-like".

Lợi thế chiến lược của Orbis là nhiều module khác biệt nhất (đồ thị work/performer cổ điển, edition label, credits, gear profile kèm safe headroom, lens, MCP) **đã tồn tại nhưng có thể chưa được đóng gói thành câu chuyện người dùng nhìn thấy ngay**. Ưu tiên hợp lý không phải là thêm engine mới mà là ghép các phần có sẵn thành ba tính năng chủ lực mà cả Roon lẫn Fidelia 2 đều chưa có: **"Classical done right"**, **"Versions lab"** và **"EQ tự đổi theo DAC kèm headroom tự động"**. Đồng thời cần cam kết công khai về mô hình mua một lần và về việc không bao giờ sửa file. Thị trường Mac đang có nhiều app indie "vibe-coded" khiến người dùng ngờ vực, nên **bằng chứng về sự bền bỉ** (changelog đều đặn, roadmap công khai, cho phép rollback) sẽ có sức nặng ngang bất kỳ tính năng nào.

---

*Chưa kiểm tra: trạng thái thực tế của từng module Orbis trong code (cột "Trạng thái Orbis" dựa trên bản đồ codebase được cung cấp); số liệu Reddit là cận dưới; không có dữ liệu r/roon, r/foobar2000, Steve Hoffman và phần lớn Head-Fi/ASR; một số báo cáo về Qobuz/Tidal là từ 2021–24.*
