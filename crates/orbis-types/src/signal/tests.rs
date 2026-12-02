use super::*;

#[test]
fn breaker_is_first_non_bitperfect_stage() {
    let st = |title: &str, tier| ChainStage { icon: String::new(), title: title.into(), detail: String::new(), tier };
    let mut l = FidelityLedger {
        stages: vec![st("Src", IntegrityTier::BitPerfect), st("DSP", IntegrityTier::StudioDsp64), st("Out", IntegrityTier::SystemResampled)],
        compute_headroom_x: 1.0,
        clipped_samples: 0,
    };
    assert_eq!(l.bit_perfect_breaker().map(|s| s.title.as_str()), Some("DSP"));
    l.stages.retain(|s| s.tier == IntegrityTier::BitPerfect);
    assert!(l.bit_perfect_breaker().is_none());
}
