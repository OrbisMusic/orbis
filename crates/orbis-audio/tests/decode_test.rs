use orbis_audio::decoder::DecodedStream;
use std::path::PathBuf;

#[test]
fn symphonia_decodes_seeded_lossless_flac_cleanly() {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let flac = PathBuf::from(home)
        .join("Library/Application Support/app.orbis.music/seed/blue-hour.flac");
    if !flac.exists() {
        return;
    }
    let mut stream = DecodedStream::open(&flac, 48_000).expect("open FLAC");
    let mut out = vec![0.0_f32; 4_096];
    let frames = stream.fill_stereo(&mut out);
    assert!(frames > 0);
    stream.seek(5.0);
    let frames_after_seek = stream.fill_stereo(&mut out);
    assert!(frames_after_seek > 0);
}
