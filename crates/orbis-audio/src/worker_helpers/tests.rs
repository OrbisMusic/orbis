use super::direct_hal::f32_to_i32_msb;
use super::target_hw_rate;
use orbis_types::StreamMode;

#[test]
fn f32_to_i32_msb_and_hw_carrier_rates_are_accurate() {
    assert_eq!(f32_to_i32_msb(0.0), 0);
    assert_eq!(f32_to_i32_msb(1.0), i32::MAX);
    assert_eq!(f32_to_i32_msb(-1.0), -i32::MAX);
    assert_eq!(f32_to_i32_msb(f32::NAN), 0);
    assert_eq!(
        target_hw_rate(96_000, false, StreamMode::BitPerfectPcm),
        96_000
    );
    assert_eq!(
        target_hw_rate(2_822_400, true, StreamMode::BitPerfectDoP),
        176_400
    );
    assert_eq!(
        target_hw_rate(5_644_800, true, StreamMode::BitPerfectDoP),
        352_800
    );
    assert_eq!(
        target_hw_rate(2_822_400, true, StreamMode::ActiveDspF64),
        88_200
    );
}
