/// DoP Open Standard v1.1 packer (`0x05` / `0xFA` MSB framing + `0x69` DSD zero-modulation).
#[derive(Debug, Default, Clone)]
pub struct DopPacker {
    alt_marker: bool,
}

impl DopPacker {
    pub const MARKER_A: u8 = 0x05;
    pub const MARKER_B: u8 = 0xFA;
    pub const DSD_SILENCE_BYTE: u8 = 0x69;

    #[inline]
    pub fn next_marker(&mut self) -> u8 {
        let marker = if self.alt_marker { Self::MARKER_B } else { Self::MARKER_A };
        self.alt_marker = !self.alt_marker;
        marker
    }

    #[inline]
    pub fn pack_dsd16_to_24bit(&mut self, dsd_msb: u8, dsd_lsb: u8) -> u32 {
        let marker = u32::from(self.next_marker());
        (marker << 16) | (u32::from(dsd_msb) << 8) | u32::from(dsd_lsb)
    }

    /// Generates valid DSD silence frames (`0x6969` payload inside alternating `0x05`/`0xFA`)
    /// so USB DACs never lose DSD lock or pop during transitions.
    pub fn fill_dsd_silence_stereo(&mut self, out_24bit_stereo: &mut [[u32; 2]]) {
        for pair in out_24bit_stereo {
            let marker = u32::from(self.next_marker());
            let word = (marker << 16)
                | (u32::from(Self::DSD_SILENCE_BYTE) << 8)
                | u32::from(Self::DSD_SILENCE_BYTE);
            *pair = [word, word];
        }
    }
}
