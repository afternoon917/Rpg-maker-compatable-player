//! The two packets at the start of an Opus stream, and positions in the sound.
//!
//! After `info.c` and `opusfile.c` of opusfile 0.12, by the Xiph.Org Foundation and
//! contributors, BSD licence.

use kodecs_opus::Mapping;

use crate::sound::ogg::known;
use crate::sound::ogg::loops::LoopTags;

/// Position of a frame in a stream, a number without a sign. The highest one stands for "no
/// position" and never occurs here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Granule(u64);

impl Granule {
    pub const ZERO: Self = Self(0);

    /// From the number in a page
    pub fn new(granule: i64) -> Option<Self> {
        known(granule).map(|granule| Self(granule as u64))
    }

    /// `op_granpos_add`: `None` if the result is no position.
    pub fn plus(self, frames: i64) -> Option<Self> {
        Self::new(self.0.checked_add_signed(frames)? as i64)
    }

    /// `op_granpos_diff`: `None` if the difference is too large.
    pub fn minus(self, other: Self) -> Option<i64> {
        self.0.checked_signed_diff(other.0)
    }

    /// `None` for the half that the original sees as negative
    pub fn as_signed(self) -> Option<i64> {
        self.0.try_into().ok()
    }
}

/// The first packet: `OpusHead`
pub struct Head {
    pub mapping: Mapping,
    /// Frames at the start that are not heard
    pub pre_skip: u16,
    /// In 1/256 decibels
    pub gain: i16,
}

/// Why a packet is no [`Head`]
pub enum NoHead {
    OtherFormat,
    Damaged,
}

impl Head {
    /// `opus_head_parse`
    pub fn read(packet: &[u8]) -> Result<Self, NoHead> {
        let packet = packet.strip_prefix(b"OpusHead");
        Self::read_rest(packet.ok_or(NoHead::OtherFormat)?).ok_or(NoHead::Damaged)
    }

    fn read_rest(bytes: &[u8]) -> Option<Self> {
        let (fixed, rest) = bytes.split_first_chunk()?;
        let &[
            version,
            channels,
            skip_low,
            skip_high,
            _,
            _,
            _,
            _,
            gain_low,
            gain_high,
            family,
        ] = fixed;
        let is_exact = version <= 1;
        let mapping = match (family, channels) {
            (0, 1..=2) if rest.is_empty() || !is_exact => Mapping {
                streams: 1,
                coupled: channels - 1,
                table: (0..channels).collect(),
            },
            (1, 1..=8) => {
                let (&[streams, coupled], rest) = rest.split_first_chunk()?;
                let (table, rest) = rest.split_at_checked(channels.into())?;
                let count = u16::from(streams) + u16::from(coupled);
                let is_known = |&stream: &u8| u16::from(stream) < count || stream == 255;
                let is_fine = streams >= 1
                    && coupled <= streams
                    && table.iter().all(is_known)
                    && (rest.is_empty() || !is_exact);
                is_fine.then(|| Mapping {
                    streams,
                    coupled,
                    table: table.to_vec(),
                })?
            }
            _ => return None,
        };
        (version <= 15).then_some(Self {
            mapping,
            pre_skip: u16::from_le_bytes([skip_low, skip_high]),
            gain: i16::from_le_bytes([gain_low, gain_high]),
        })
    }

    pub fn channels(&self) -> usize {
        self.mapping.table.len()
    }

    pub fn pre_skip(&self) -> i64 {
        self.pre_skip.into()
    }
}

/// The second packet: `opus_tags_parse`
pub fn read_tags(packet: &[u8]) -> Option<LoopTags> {
    LoopTags::read(packet.strip_prefix(b"OpusTags")?).map(|(tags, _)| tags)
}

/// `op_get_packet_duration`: `None` if it is not 1 to 5760, which is 120 milliseconds.
pub fn frames_of_packet(packet: &[u8]) -> Option<u16> {
    let first = *packet.first()?;
    let parts = match first & 3 {
        0 => 1,
        3 => u16::from(packet.get(1)? & 0x3f),
        _ => 2,
    };
    let size = first >> 3 & 3;
    let frames = match first >> 5 {
        4.. => 120 << size,
        3 => 480 << (size & 1),
        _ if size == 3 => 2880,
        _ => 480 << size,
    };
    // Up to 63 parts of 2880 frames do not fit into 16 bits
    let frames = parts.checked_mul(frames)?;
    (1..=5760).contains(&frames).then_some(frames)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn head(channels: u8, pre_skip: u16) -> Vec<u8> {
        let mut packet = b"OpusHead\x01".to_vec();
        packet.push(channels);
        packet.extend(pre_skip.to_le_bytes());
        packet.extend([0; 7]);
        packet
    }

    #[test]
    fn heads_are_checked() {
        let is_fine = |packet: &[u8]| Head::read(packet).is_ok();
        let stereo = head(2, 312);
        assert!(is_fine(&stereo));
        assert!(!is_fine(&[&stereo[..], &[0]].concat()));
        assert!(!is_fine(&stereo[..18]) && !is_fine(&head(3, 0)) && !is_fine(&head(0, 0)));
        let mut later_version = [&stereo[..], &[0]].concat();
        later_version[8] = 15;
        assert!(is_fine(&later_version));
        later_version[8] = 16;
        assert!(!is_fine(&later_version));
        assert!(matches!(Head::read(b"OpusHea"), Err(NoHead::OtherFormat)));

        let mut surround = head(3, 0);
        surround[18] = 1;
        surround.extend([2, 1, 0, 2, 1]);
        assert!(Head::read(&surround).is_ok_and(|head| head.mapping.table == [0, 2, 1]));
        for (index, value) in [(19, 0), (20, 3), (21, 3)] {
            let mut surround = surround.clone();
            surround[index] = value;
            assert!(!is_fine(&surround), "{index}");
        }
        surround[21] = 255;
        assert!(is_fine(&surround) && !is_fine(&surround[..23]));
    }

    #[test]
    fn first_byte_tells_the_length() {
        let cases: [(&[u8], Option<u16>); 10] = [
            (&[], None),
            (&[0], Some(480)),
            (&[0x18], Some(2880)),
            (&[0x19], Some(5760)),
            (&[0x68], Some(960)),
            (&[0xf8], Some(960)),
            (&[0x83, 0x81], Some(120)),
            (&[0xfb, 7], None),
            (&[0xfb, 0], None),
            (&[0x1b, 23], None),
        ];
        for (packet, frames) in cases {
            assert_eq!(frames_of_packet(packet), frames, "{packet:?}");
        }
    }

    #[test]
    fn granules_have_no_sign() {
        let granule = |number| Granule::new(number).unwrap();
        assert_eq!(Granule::new(-1), None);
        assert!(granule(-2) > granule(i64::MAX));
        assert_eq!(granule(i64::MAX).plus(1), Granule::new(i64::MIN));
        assert_eq!((granule(-3).plus(2), granule(3).plus(-4)), (None, None));
        assert_eq!(granule(3).minus(granule(8)), Some(-5));
        assert_eq!(granule(-2).minus(granule(8)), None);
    }
}
