#![allow(clippy::unwrap_used)]
use orbis_library::read_local_lyrics;

#[test]
fn reads_sibling_lrc_over_txt_cleanly() {
    let dir = std::env::temp_dir().join(format!("orbis-lyrics-local-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let audio = dir.join("eventide.flac");
    std::fs::write(&audio, b"fake").unwrap();
    assert!(read_local_lyrics(&audio).is_none());

    let txt = dir.join("eventide.txt");
    std::fs::write(&txt, "Plain line one\nPlain line two\n").unwrap();
    let (body, src) = read_local_lyrics(&audio).expect("reads txt");
    assert_eq!(src, "Local .txt");
    assert!(body.contains("Plain line one"));

    let lrc = dir.join("eventide.lrc");
    std::fs::write(&lrc, "[00:01.00]Synced line one\n").unwrap();
    let (body2, src2) = read_local_lyrics(&audio).expect("prefers lrc");
    assert_eq!(src2, "Local .lrc");
    assert!(body2.contains("[00:01.00]Synced line one"));

    let _ = std::fs::remove_dir_all(&dir);
}
