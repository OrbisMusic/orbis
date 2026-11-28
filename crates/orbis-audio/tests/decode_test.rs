use orbis_audio::{AudioEngine, decoder::DecodedStream};
use orbis_types::DspConfig;
use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

fn write_stereo_wav(path: &Path, sample_rate: u32, freq_hz: f32, seconds: f32) {
    let frames = (sample_rate as f32 * seconds) as usize;
    let data_bytes = (frames * 4) as u32;
    let mut bytes = Vec::with_capacity(44 + data_bytes as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&2_u16.to_le_bytes()); // stereo
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..frames {
        let s = (2.0 * PI * freq_hz * (i as f32) / (sample_rate as f32)).sin() * 0.6;
        let q = (s * 32_767.0) as i16;
        bytes.extend_from_slice(&q.to_le_bytes());
        bytes.extend_from_slice(&q.to_le_bytes());
    }
    fs::write(path, bytes).expect("write wav fixture");
}

fn temp_wav_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("orbis-audio-test-{tag}-{}.wav", std::process::id()))
}

#[test]
fn decodes_seeks_and_reaches_eof_cleanly() {
    let wav = temp_wav_path("basic");
    write_stereo_wav(&wav, 48_000, 440.0, 0.5);

    let mut stream = DecodedStream::open(&wav, 48_000).expect("open synthetic WAV");
    let mut out = vec![0.0_f32; 4_096];
    let frames = stream.fill_stereo(&mut out);
    assert!(frames > 0);
    assert!(stream.seek(0.25));
    let after_seek = stream.fill_stereo(&mut out);
    assert!(after_seek > 0);

    while !stream.ended {
        stream.fill_stereo(&mut out);
    }
    assert!(stream.position_secs > 0.25);

    let _ = fs::remove_file(&wav);
}

#[test]
fn downsampling_attenuates_ultrasonic_aliasing() {
    let wav_hi = temp_wav_path("hi-40k");
    let wav_lo = temp_wav_path("lo-1k");
    write_stereo_wav(&wav_hi, 96_000, 40_000.0, 0.25);
    write_stereo_wav(&wav_lo, 96_000, 1_000.0, 0.25);

    let rms = |p: &Path| {
        let mut s = DecodedStream::open(p, 48_000).expect("open 96k WAV");
        let mut buf = vec![0.0_f32; 4_096];
        let mut sum_sq = 0.0_f64;
        let mut count = 0_usize;
        for _ in 0..3 {
            let n = s.fill_stereo(&mut buf);
            for &x in &buf[..n * 2] {
                sum_sq += f64::from(x) * f64::from(x);
                count += 1;
            }
        }
        (sum_sq / count.max(1) as f64).sqrt()
    };

    let rms_inband = rms(&wav_lo);
    let rms_ultra = rms(&wav_hi);
    assert!(
        rms_ultra < rms_inband * 0.35,
        "expected ultrasonic attenuation: inband={rms_inband}, ultra={rms_ultra}"
    );

    let _ = fs::remove_file(&wav_hi);
    let _ = fs::remove_file(&wav_lo);
}

#[test]
fn failed_load_clears_active_stream_and_reports_error() {
    let engine = AudioEngine::start(&DspConfig::default(), 0.0);
    let missing = std::env::temp_dir().join("orbis-does-not-exist-99999.flac");
    engine.load(missing, 0.0, true);

    let mut saw_error = false;
    for _ in 0..40 {
        if engine.take_load_failed() {
            saw_error = true;
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(saw_error, "worker should flag failed load");
    engine.set_playing(true);
    thread::sleep(Duration::from_millis(25));
    assert!(
        !engine.is_playing(),
        "SetPlaying(true) must stay false when no active stream"
    );
}
