//! The four bytes in front of an MPEG audio frame: `decode_header` of mpg123's `parse.c`.
//! Function and table follow mpg123 1.34.1, by Michael Hipp, Thomas Orgis and the mpg123
//! project, LGPL 2.1.

/// A header with a sync word, a layer, a bitrate and a rate: `head_check`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header(u32);

/// Frames with a longer body are not taken
pub const MAX_BODY: usize = 3456;

/// kbit/s by MPEG 1 or 2, layer and index
const BITRATES: [[[u32; 15]; 3]; 2] = [
    [
        [
            0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
        ],
        [
            0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
        ],
        [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ],
    ],
    [
        [
            0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
        ],
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    ],
];

impl Header {
    pub fn new(bits: u32) -> Option<Self> {
        let is_header = bits & 0xffe0_0000 == 0xffe0_0000
            && bits >> 17 & 3 != 0
            && bits >> 12 & 15 != 15
            && bits >> 10 & 3 != 3;
        is_header.then_some(Self(bits))
    }

    pub fn bytes(self) -> [u8; 4] {
        self.0.to_be_bytes()
    }

    /// 1, 2 or 3
    pub fn layer(self) -> u32 {
        4 - (self.0 >> 17 & 3)
    }

    /// The version bits: 3 is MPEG 1, 2 is MPEG 2, and the others count as MPEG 2.5.
    fn version(self) -> u32 {
        self.0 >> 19 & 3
    }

    /// MPEG 2 or 2.5, with low rates
    pub fn is_lsf(self) -> bool {
        self.version() != 3
    }

    pub fn is_mpeg25(self) -> bool {
        self.version() < 2
    }

    pub fn rate(self) -> u32 {
        let rate = [44100, 48000, 32000][(self.0 >> 10 & 3).min(2) as usize];
        match self.version() {
            3 => rate,
            2 => rate / 2,
            _ => rate / 4,
        }
    }

    pub fn is_mono(self) -> bool {
        self.0 >> 6 & 3 == 3
    }

    pub fn channels(self) -> usize {
        if self.is_mono() { 1 } else { 2 }
    }

    pub fn has_crc(self) -> bool {
        self.0 & 0x1_0000 == 0
    }

    pub fn padding(self) -> usize {
        (self.0 >> 9 & 1) as usize
    }

    pub fn is_free_format(self) -> bool {
        self.0 >> 12 & 15 == 0
    }

    /// Whether `other` can be the next frame of the same stream: `head_compatible`
    pub fn is_compatible(self, other: Self) -> bool {
        (self.0 ^ other.0) & 0xfffe_0c00 == 0 && self.is_mono() == other.is_mono()
    }

    /// What all frames of a free format stream have in common
    pub fn is_same_free_format(self, bits: u32) -> bool {
        (self.0 ^ bits) & 0xfffe_fcc0 == 0
    }

    /// Samples of one channel in a frame
    pub fn samples(self) -> usize {
        match self.layer() {
            1 => 384,
            3 if self.is_lsf() => 576,
            _ => 1152,
        }
    }

    /// The bytes of CRC and side info at the start of the body of a layer III frame
    pub fn side_info_len(self) -> usize {
        let side = match (self.is_lsf(), self.is_mono()) {
            (false, false) => 32,
            (false, true) | (true, false) => 17,
            (true, true) => 9,
        };
        side + if self.has_crc() { 2 } else { 0 }
    }

    /// The bytes after the header. Not for free format, whose header does not tell.
    pub fn body_len(self) -> usize {
        let lsf = usize::from(self.is_lsf());
        let layer = self.layer() as usize;
        let kbps = BITRATES[lsf][layer - 1][(self.0 >> 12 & 15).min(14) as usize] as usize;
        let rate = self.rate() as usize;
        let bytes = match layer {
            1 => (kbps * 12000 / rate + self.padding()) * 4,
            2 => kbps * 144_000 / rate + self.padding(),
            // The rate of MPEG 2.5 counts as that of MPEG 1 halved twice
            _ => kbps * 144_000 / (rate << lsf) + self.padding(),
        };
        bytes.saturating_sub(4)
    }
}
