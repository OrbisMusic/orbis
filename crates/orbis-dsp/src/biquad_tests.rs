use super::SlewedSection;
use orbis_types::BiquadCoeffs;

#[test]
fn section_stops_slewing_once_settled_and_bypasses_identity() {
    let mut sec = SlewedSection::default();
    sec.set_target(BiquadCoeffs { b0: 0.5, ..Default::default() });
    for _ in 0..20_000 {
        sec.slew(0.002);
    }
    assert!(sec.settled && !sec.bypass && sec.cur.b0 == 0.5, "must snap exactly to target");
    sec.set_target(BiquadCoeffs::default());
    assert!(!sec.settled);
    for _ in 0..20_000 {
        sec.slew(0.002);
    }
    assert!(sec.settled && sec.bypass);
}
