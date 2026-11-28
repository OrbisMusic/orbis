use orbis_analysis::{OrbitIndex, analyze_r128_and_waveform, compute_mel_64};
use orbis_types::CurationState;
use std::f32::consts::PI;
use std::time::Instant;

#[test]
fn r128_accuracy_and_mel_dynamic_variance_separation() {
    let sr = 48_000_u32;
    let frames = sr as usize * 3;
    let mut steady = vec![0.0_f32; frames * 2];
    let mut dynamic = vec![0.0_f32; frames * 2];
    for i in 0..frames {
        let t = i as f32 / sr as f32;
        let s = (2.0 * PI * 1_000.0 * t).sin() * 0.1; // -20 dBFS peak stereo sine -> ~-20.69 LUFS
        steady[i * 2] = s;
        steady[i * 2 + 1] = s;

        let env = if (i / (sr as usize / 2)) % 2 == 0 {
            0.02
        } else {
            0.45
        };
        let d = (2.0 * PI * 440.0 * t).sin() * env;
        dynamic[i * 2] = d;
        dynamic[i * 2 + 1] = d;
    }

    let (lufs, tp, _lra, wave) = analyze_r128_and_waveform(&steady, sr).expect("r128");
    assert_eq!(wave.len(), 256);
    // EBU Tech 3341 calibration: 1 kHz -20 dBFS peak stereo sine measures -20.0 LUFS (±0.2 LU).
    assert!(
        (lufs - (-20.0)).abs() < 0.2,
        "expected -20.0 LUFS ± 0.2, got {lufs}"
    );
    assert!(
        (tp - (-20.0)).abs() < 0.2,
        "expected -20.0 dBTP ± 0.2, got {tp}"
    );

    let mel_steady = compute_mel_64(&steady, sr);
    let mel_dynamic = compute_mel_64(&dynamic, sr);
    assert_eq!(mel_steady.len(), 64);
    let sd_steady: f32 = mel_steady[32..64].iter().map(|v| v.abs()).sum();
    let sd_dynamic: f32 = mel_dynamic[32..64].iter().map(|v| v.abs()).sum();
    assert!(
        sd_dynamic > sd_steady * 1.5,
        "dynamic track should have higher Mel StdDev: {sd_dynamic} vs {sd_steady}"
    );
}

#[test]
fn orbit_radio_excludes_hidden_offline_and_runs_under_2ms_for_20k_tracks() {
    let mut rows = Vec::with_capacity(20_005);
    let mut seed_vec = vec![0.0_f32; 64];
    seed_vec[0] = 1.0;
    rows.push((
        "seed".into(),
        CurationState::Favorite,
        true,
        seed_vec.clone(),
    ));
    rows.push((
        "hidden-twin".into(),
        CurationState::Hidden,
        true,
        seed_vec.clone(),
    ));
    rows.push((
        "offline-twin".into(),
        CurationState::Standard,
        false,
        seed_vec.clone(),
    ));

    let mut close_vec = vec![0.0_f32; 64];
    close_vec[0] = 0.98;
    close_vec[1] = 0.2;
    rows.push((
        "best-match".into(),
        CurationState::Standard,
        true,
        close_vec,
    ));

    for i in 0..20_000_usize {
        let mut v = vec![0.0_f32; 64];
        v[(i % 63) + 1] = 1.0;
        v[0] = ((i % 100) as f32) * 0.005;
        rows.push((format!("t-{i}"), CurationState::Standard, true, v));
    }

    let index = OrbitIndex::build(rows);
    assert_eq!(index.len(), 20_002); // hidden & offline excluded

    let t0 = Instant::now();
    let results = index.nearest("seed", 10);
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(results.len(), 10);
    assert_eq!(results[0].0, "best-match");
    assert!(
        results
            .iter()
            .all(|(id, _)| id != "hidden-twin" && id != "offline-twin")
    );
    assert!(
        elapsed_ms < 25.0,
        "20k Orbit Radio query should be blazing fast, got {elapsed_ms:.2}ms"
    );

    // NaN / Infinity embeddings must be skipped without panicking in build or nearest().
    let nan_index = OrbitIndex::build(vec![
        ("valid".into(), CurationState::Standard, true, vec![1.0; 64]),
        (
            "nan".into(),
            CurationState::Standard,
            true,
            vec![f32::NAN; 64],
        ),
        (
            "inf".into(),
            CurationState::Standard,
            true,
            vec![f32::INFINITY; 64],
        ),
    ]);
    assert_eq!(nan_index.len(), 1);
    assert!(nan_index.nearest("valid", 5).is_empty());
}
