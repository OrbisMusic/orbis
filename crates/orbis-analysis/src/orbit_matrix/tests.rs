use super::*;
use crate::tempo_key::TempoKey;
use orbis_types::PlayHistoryEntry;

fn tk(bpm: f32, chroma: [f32; 12]) -> TempoKey {
    TempoKey { bpm: Some(bpm), key: None, stability: 0.5, chroma }
}

#[test]
fn harmony_is_transposition_invariant_and_tempo_octave_folded() {
    let c_major = [1.0, 0.0, 0.5, 0.0, 0.8, 0.6, 0.0, 0.9, 0.0, 0.5, 0.0, 0.3];
    let mut d_major = c_major;
    d_major.rotate_right(2);
    let (mel, sp) = (vec![0.1; 64], [1.0; 8]);
    let a = embed(&mel, &sp, &tk(60.0, c_major), -14.0, 6.0, Some(10.0));
    let b = embed(&mel, &sp, &tk(120.0, d_major), -14.0, 6.0, None);
    assert_eq!(a.len(), EMBEDDING_DIM);
    for d in HARMONY.0..HARMONY.1 {
        assert!((a[d] - b[d]).abs() < 1e-5, "dim {d}: {} vs {}", a[d], b[d]);
    }
    assert_eq!((a[72], b[72]), (120.0, 120.0), "60 BPM folds to 120");
    assert_eq!(b[82], 0.0, "unknown DR stays 0 (= missing)");
}

#[test]
fn learns_to_trust_the_group_that_predicts_skips() {
    // Timbre is random noise; rhythm (tempo) alone decides whether the next track was kept or skipped.
    let mut rows = Vec::new();
    let mut seed = 7_u32;
    let mut rnd = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    for i in 0..60 {
        let bpm = if i % 2 == 0 { 90.0 } else { 150.0 };
        let mel: Vec<f32> = (0..64).map(|_| rnd()).collect();
        let sp: [f32; 8] = std::array::from_fn(|_| rnd());
        let mut chroma = [0.0; 12];
        chroma.iter_mut().for_each(|c| *c = rnd());
        rows.push((format!("t{i}"), CurationState::Standard, true, embed(&mel, &sp, &tk(bpm, chroma), -14.0 + rnd(), 5.0 + rnd(), Some(8.0 + rnd()))));
    }
    let mut pairs = Vec::new();
    for i in 0..58 {
        pairs.push((format!("t{i}"), format!("t{}", i + 2), true)); // same tempo -> kept
        pairs.push((format!("t{i}"), format!("t{}", i + 1), false)); // other tempo -> skipped
    }
    let w = OrbitIndex::build_personalized(rows.clone(), &pairs).weights();
    assert!(w[2] > DEFAULT_WEIGHTS[2] * 1.5, "rhythm weight should grow: {w:?}");
    assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5);
    assert_eq!(OrbitIndex::build_personalized(rows, &pairs[..10]).weights(), DEFAULT_WEIGHTS, "thin history keeps the prior");
}

#[test]
fn pairs_from_history_mark_flow_and_skips() {
    let e = |id: u64, t: &str, at: u64, pct: u8| PlayHistoryEntry { id, track_id: t.into(), played_at_unix: at, played_pct: pct, duration: 200.0 };
    // Newest first, like the UI stores it.
    let h = vec![e(4, "d", 5_000, 100), e(3, "c", 420, 10), e(2, "b", 400, 95), e(1, "a", 200, 100)];
    assert_eq!(orbit_pairs(&h), vec![("a".into(), "b".into(), true), ("b".into(), "c".into(), false)], "d is hours later: no pair");
}
