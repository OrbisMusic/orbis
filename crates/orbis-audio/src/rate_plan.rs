use orbis_types::{DspConfig, StreamMode, UpsampleMode};

/// Maps track source rate into hardware PCM carrier rate, supporting Max Power-of-2 PCM upsampling bounded by DAC rates.
pub fn target_hw_rate(src_rate: u32, is_dsd: bool, mode: StreamMode) -> u32 {
    if !is_dsd {
        return src_rate.clamp(8_000, 768_000);
    }
    if mode == StreamMode::BitPerfectDoP {
        (src_rate / 16).clamp(88_200, 768_000)
    } else {
        orbis_decoder::dsf_dff::dsd_pcm_output_rate(src_rate).clamp(44_100, 768_000)
    }
}

/// DoP packs 16 DSD bits per PCM word, so DSD above 16 x 768 kHz (DSD512+) has no valid DoP carrier.
pub fn dop_carrier_fits(dsd_rate: u32) -> bool {
    dsd_rate / 16 <= 768_000
}

/// A rate the device lacks maps to the smallest supported rate above it (an exact multiple first), else the highest,
/// so hi-res never falls to whatever the device ran at before.
fn playable_rate(base: u32, supported: &[u32]) -> u32 {
    if base == 0 || supported.is_empty() || supported.contains(&base) {
        return base;
    }
    let above = || supported.iter().copied().filter(|&r| r > base);
    above().filter(|r| r % base == 0).min().or_else(|| above().min()).or_else(|| supported.iter().copied().max()).unwrap_or(base)
}

pub fn target_hw_rate_with_upsample(src_rate: u32, is_dsd: bool, mode: StreamMode, upsample: UpsampleMode, supported: &[u32]) -> u32 {
    let mut base = target_hw_rate(src_rate, is_dsd, mode);
    // A DoP carrier is fixed by the DSD rate: any other rate would break the stream.
    if !(is_dsd && mode == StreamMode::BitPerfectDoP) {
        base = playable_rate(base, supported);
    }
    if is_dsd || upsample != UpsampleMode::MaxPcmPow2 || base == 0 {
        return base;
    }
    supported.iter().copied().filter(|&r| r >= base && r % base == 0 && (r / base).is_power_of_two()).max().unwrap_or(base)
}

/// Resolves hardware rate accounting for PCM -> DSD DoP modulation (when Exclusive + DoP DAC supports carrier) and Max Pow2 upsampling.
pub fn resolve_dsp_hw_rate(src_rate: u32, is_dsd: bool, mode: StreamMode, dsp: &DspConfig, supported: &[u32], can_dop: bool) -> (u32, bool) {
    if !is_dsd
        && can_dop
        && let Some(carrier) = dsp.dsd_modulator.dop_carrier_rate()
        && supported.contains(&carrier)
    {
        return (carrier, true);
    }
    (target_hw_rate_with_upsample(src_rate, is_dsd, mode, dsp.upsample_mode, supported), false)
}

/// Decides whether `next` can swap gaplessly into the active hardware stream (including PCM -> DSD DoP sessions).
#[allow(clippy::too_many_arguments)]
pub fn can_gapless_swap(
    cur_src_rate: u32,
    cur_out_rate: u32,
    next_src_rate: u32,
    next_out_rate: u32,
    next_is_dsd: bool,
    prev_rate: u32,
    prev_mode: StreamMode,
    next_mode: StreamMode,
    sdm_on: bool,
    dsp: &DspConfig,
    supported: &[u32],
    can_dop: bool,
) -> bool {
    let (next_hw_rate, next_pcm_to_dop) = resolve_dsp_hw_rate(next_src_rate, next_is_dsd, next_mode, dsp, supported, can_dop);
    let next_hw_mode = if next_pcm_to_dop { StreamMode::BitPerfectDoP } else { next_mode };
    let rate_ok = if sdm_on {
        next_pcm_to_dop && next_hw_rate == prev_rate && next_out_rate == cur_out_rate
    } else {
        !next_pcm_to_dop && cur_src_rate == next_src_rate && next_hw_rate == prev_rate
    };
    rate_ok && prev_mode == next_hw_mode
}

#[cfg(test)]
mod tests {
    use super::{can_gapless_swap, resolve_dsp_hw_rate, target_hw_rate, target_hw_rate_with_upsample};
    use orbis_types::{DsdModulatorMode, DspConfig, StreamMode, UpsampleMode};

    #[test]
    fn hw_carrier_rates_pow2_upsample_and_sdm_gapless_swap_are_accurate() {
        assert_eq!(target_hw_rate(96_000, false, StreamMode::BitPerfectPcm), 96_000);
        assert_eq!(target_hw_rate(2_822_400, true, StreamMode::BitPerfectDoP), 176_400);
        assert_eq!(target_hw_rate(5_644_800, true, StreamMode::BitPerfectDoP), 352_800);
        assert_eq!(target_hw_rate(2_822_400, true, StreamMode::ActiveDspF64), 88_200);
        assert_eq!(target_hw_rate(5_644_800, true, StreamMode::ActiveDspF64), 88_200);
        let dac_rates = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000];
        assert_eq!(target_hw_rate_with_upsample(44_100, false, StreamMode::ActiveDspF64, UpsampleMode::MaxPcmPow2, &dac_rates), 352_800);
        assert_eq!(target_hw_rate_with_upsample(48_000, false, StreamMode::ActiveDspF64, UpsampleMode::MaxPcmPow2, &dac_rates), 384_000);
        let mut sdm_cfg = DspConfig { dsd_modulator: DsdModulatorMode::Dsd64DoP, ..Default::default() };
        assert_eq!(resolve_dsp_hw_rate(44_100, false, StreamMode::ActiveDspF64, &sdm_cfg, &dac_rates, true), (176_400, true));
        assert_eq!(resolve_dsp_hw_rate(44_100, false, StreamMode::ActiveDspF64, &sdm_cfg, &dac_rates, false), (44_100, false));
        assert!(can_gapless_swap(
            44_100,
            176_400,
            48_000,
            176_400,
            false,
            176_400,
            StreamMode::BitPerfectDoP,
            StreamMode::ActiveDspF64,
            true,
            &sdm_cfg,
            &dac_rates,
            true
        ));
        assert!(!can_gapless_swap(
            44_100,
            176_400,
            2_822_400,
            176_400,
            true,
            176_400,
            StreamMode::BitPerfectDoP,
            StreamMode::BitPerfectDoP,
            true,
            &sdm_cfg,
            &dac_rates,
            true
        ));
        // A rate the DAC lacks goes up to the nearest supported one, never down to CD.
        let dac_96 = [44_100, 48_000, 96_000, 192_000];
        assert_eq!(target_hw_rate_with_upsample(88_200, false, StreamMode::BitPerfectPcm, UpsampleMode::Off, &dac_96), 96_000);
        assert_eq!(target_hw_rate_with_upsample(352_800, false, StreamMode::BitPerfectPcm, UpsampleMode::Off, &dac_96), 192_000);
        sdm_cfg.dsd_modulator = DsdModulatorMode::Dsd128DoP;
        assert_eq!(resolve_dsp_hw_rate(48_000, false, StreamMode::ActiveDspF64, &sdm_cfg, &dac_rates, true), (352_800, true));
    }
}
