use super::Track;

#[test]
fn reads_the_number_a_file_name_starts_with() {
    let n = |name: &str| {
        Track {
            id: String::new(),
            title: String::new(),
            album: String::new(),
            artist: String::new(),
            genre: String::new(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: name.into(),
        }
        .file_position()
    };
    assert_eq!(n("/a/03 - Tim Em La Cua Anh.wav"), Some((None, 3)));
    assert_eq!(n("/a/7. Title.flac"), Some((None, 7)));
    assert_eq!(n("/a/12_Title.flac"), Some((None, 12)));
    assert_eq!(n("/a/07 Title.flac"), Some((None, 7)));
    assert_eq!(n("/a/1-03 Title.m4a"), Some((Some(1), 3)), "Apple Music multi-disc name");
    assert_eq!(n("/a/2-01 Title.m4a"), Some((Some(2), 1)));
    assert_eq!(n("/a/03-Title.flac"), Some((None, 3)));
    assert_eq!(n("/a/7 Years.flac"), None, "a bare number without zero is part of the title");
    assert_eq!(n("/a/1999 - Remaster.flac"), None, "a year is not a track number");
    assert_eq!(n("/a/Title.flac"), None);
}
