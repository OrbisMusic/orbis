#![allow(clippy::unwrap_used)]
use super::*;

fn rec(artist: &str, title: &str, secs: f64, timing: Timing) -> Record {
    let yaml = "version: '1.0'\nlines:\n- text: La la\n  start_ms: 1000\n  end_ms: 2000\n  words:\n  - text: 'La '\n    start_ms: 1000\n  - text: la\n    start_ms: 1500\n";
    Record {
        artist_name: Some(artist.into()),
        track_name: Some(title.into()),
        duration: Some(secs),
        plain_lyrics: Some(format!("{artist} {secs}")),
        synced_lyrics: (timing > Timing::None).then(|| format!("[00:01.00]{artist} {secs}")),
        lyricsfile: Some(yaml.into()),
        has_word_sync: timing == Timing::Words,
        ..Default::default()
    }
}

#[test]
fn names_are_found_in_what_files_are_called() {
    assert_eq!(names("05 - Hoa Cuoi Mua"), ["Hoa Cuoi Mua"]);
    assert_eq!(names("05 Hoa Cuoi Mua"), ["Hoa Cuoi Mua"]);
    assert_eq!(names("An Nhiên - Hoa Cuối Mùa (Official MV) [8K9KS6YCvAs]"), ["An Nhiên", "Hoa Cuối Mùa"]);
    assert_eq!(names("Hoa Cuối Mùa ft. Bình ｜ An Nhiên Official"), ["Hoa Cuối Mùa", "An Nhiên Official", "An Nhiên"]);
    assert_eq!(names("9convert.com - Hoa_Cuối_Mùa Beat"), ["Hoa Cuối Mùa Beat", "Hoa Cuối Mùa"]);
    assert_eq!(names("Video Killed the Star"), ["Video Killed the Star"]);
    assert_eq!(names("1999"), ["1999"]);
    assert!(names("[Nhạc Sự Kiện]").is_empty());
    assert_eq!(Song::new("Unknown Artist", "[Nhạc Sự Kiện]", 60.0).titles, ["[Nhạc Sự Kiện]"], "never without a name");
    assert_eq!([lead_artist("Đen ft. MIN"), lead_artist("A, B"), lead_artist("Ft")], ["Đen", "A", "Ft"]);
}

#[test]
fn searches_go_from_sure_to_vague() {
    let of = |artist: &str, title: &str| {
        Song::new(artist, title, 200.0).searches().iter().map(|s| s.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&")).collect::<Vec<_>>()
    };
    assert_eq!(of("An Nhiên", "Hoa"), ["track_name=Hoa&artist_name=An Nhiên"]);
    assert_eq!(of("Unknown Artist", "An Nhiên - Hoa"), ["q=An Nhiên Hoa", "track_name=An Nhiên", "track_name=Hoa"]);
}

#[test]
fn another_song_is_refused() {
    let known = Song::new("An Nhiên", "Hoa Cuối Mùa", 200.0);
    let fits = |s: &Song, r: Record| s.distance(&r).is_some();
    assert!(fits(&known, rec("AN NHIEN", "Hoa cuoi mua (Live)", 210.0, Timing::Lines)));
    assert!(!fits(&known, rec("An Nhiên", "Hoa Cuối Mùa", 260.0, Timing::Lines)), "too long");
    assert!(!fits(&known, rec("Kẻ Khác", "Hoa Cuối Mùa", 200.0, Timing::Lines)), "another singer");
    assert!(!fits(&known, rec("An Nhiên", "Hoa", 210.0, Timing::Lines)), "part of the title needs the same length");
    assert!(!fits(&known, Record { instrumental: true, ..rec("An Nhiên", "Hoa Cuối Mùa", 200.0, Timing::Lines) }));

    let title_only = Song::new("Unknown Artist", "Hoa Cuối Mùa", 200.0);
    assert!(fits(&title_only, rec("An Nhiên", "Hoa Cuối Mùa", 201.0, Timing::Lines)));
    assert!(!fits(&title_only, rec("An Nhiên", "Hoa Cuối Mùa", 210.0, Timing::Lines)), "a title alone is not enough");

    let download = Song::new("Unknown Artist", "An Nhiên - Hoa Cuối Mùa (MV) [8K9KS6YCvAs]", 200.0);
    assert!(fits(&download, rec("An Nhiên", "An Nhiên - Hoa Cuối Mùa", 210.0, Timing::Lines)), "the name says who sings");
    assert!(!fits(&download, rec("An Nhiên", "An Nhiên - Bài Khác", 200.0, Timing::Lines)), "the artist's name is no title");
}

#[test]
fn timed_lyrics_of_the_same_recording_come_first_then_words() {
    let song = Song::new("An", "Hoa", 200.0);
    let pick = |list: &[(f64, Timing)]| song.pick(list.iter().map(|&(s, t)| rec("An", "Hoa", s, t)).collect()).unwrap();
    assert_eq!(pick(&[(200.0, Timing::None), (212.0, Timing::Lines)]).0, Timing::Lines, "untimed lyrics are the last resort");
    assert_eq!(pick(&[(200.5, Timing::Lines), (201.5, Timing::Words)]).0, Timing::Words);
    assert_eq!(pick(&[(212.0, Timing::Words), (200.5, Timing::Lines)]).0, Timing::Lines, "word times of another recording do not fit");
    assert_eq!(pick(&[(201.5, Timing::Lines), (200.5, Timing::Lines)]).1, "[00:01.00]An 200.5");
    let odd = Record { lyricsfile: Some("lines: {}".into()), ..rec("An", "Hoa", 200.0, Timing::Words) };
    assert_eq!(song.pick(vec![odd]).unwrap().0, Timing::Lines, "a file it cannot read still has line times");
}

#[test]
fn word_times_become_enhanced_lrc() {
    let yaml = "version: '1.0'\nmetadata:\n  title: 'x: y'\nlines:\n- text: Don't stay\n  start_ms: 61005\n  end_ms: 63000\n  words:\n  - text: 'Don''t '\n    start_ms: 61005\n  - text: \"st\"\n    start_ms: 61500\n  - text: ay\n    start_ms: 62000\n- text: No words <3\n  start_ms: 70000\n  end_ms: 71000\nplain: |\n  - text: not this\n";
    let lrc = lyricsfile_to_lrc(yaml).unwrap();
    assert_eq!(lrc, "[01:01.005]<01:01.005>Don't <01:01.500>stay<01:03.000>\n[01:10.000]No words 3\n");
    let parsed = parse_lrc(&lrc);
    assert_eq!(parsed.lines[0].text, "Don't stay");
    assert!((parsed.lines[0].words[1].end_sec - 63.0).abs() < 1e-6, "the last word ends with the line, not at the next one");
    let line_only = "lines:\n- text: a\n  start_ms: 1\n  end_ms: 2\n";
    assert_eq!((lyricsfile_to_lrc(line_only), lyricsfile_to_lrc("lines:\n- text: |-\n    a\n")), (None, None));
}

#[test]
fn the_same_words_are_known_by_their_order() {
    let own = "Trời xanh mây trắng bay về\nEm đi qua phố hoa vàng";
    assert!(same_words(own, "[00:01.00]Troi xanh may trang bay ve\n[00:05.00]Em di qua pho hoa vang"));
    assert!(!same_words(own, "[00:01.00]Hoa vàng em trắng phố xanh\n[00:05.00]Mây bay qua trời về đi"));
    assert!(!same_words("", "[00:01.00]a b"));
}
