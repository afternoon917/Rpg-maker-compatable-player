//! System exclusive messages: resets, drum channels of GS, and tunings. From FluidSynth 2.6.4
//! (`src/synth/fluid_synth.c`, `fluid_synth_sysex`), Copyright (C) 2003 Peter Hanappe and
//! others, LGPL 2.1 or later.

use super::channel::BankStyle;
use super::tuning::TuningId;

/// What a system exclusive message wants. Everything else is ignored.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Reset(BankStyle),
    /// Only if the banks are those of GS
    SetDrums {
        channel: usize,
        is_drum: bool,
    },
    TuneKeys {
        tuning: TuningId,
        /// Keys and their pitches in cents
        keys: Vec<(u8, f64)>,
        /// Also the notes that already sound
        is_immediate: bool,
    },
    /// The first tuning, for some channels
    TuneOctaves {
        differences: [f64; 12],
        /// A bit for each channel
        channels: u16,
        is_immediate: bool,
    },
}

/// `synth.device-id`
const DEVICE: u8 = 16;
const ALL_DEVICES: u8 = 127;

impl Command {
    /// `data`: without the first byte (F0) and the last (F7)
    pub fn parse(data: &[u8]) -> Option<Self> {
        let &[maker, device, kind, ref rest @ ..] = data else {
            return None;
        };
        if !matches!(device, DEVICE | ALL_DEVICES) {
            return None;
        }
        match (maker, kind, rest) {
            (0x7E | 0x7F, 0x08, &[message, ref rest @ ..]) => tuning(message, rest, maker == 0x7F),
            (0x7E, 0x09, [1, ..]) => Some(Self::Reset(BankStyle::Gm)),
            (0x7E, 0x09, [3, ..]) => Some(Self::Reset(BankStyle::Gm2)),
            (0x41, 0x42, [0x12, rest @ ..]) => roland(rest),
            (0x43, 0x4C, [0, 0, 0x7E | 0x7F, 0]) => Some(Self::Reset(BankStyle::Xg)),
            _ => None,
        }
    }
}

/// `fluid_synth_sysex_gs_dt1`
fn roland(message: &[u8]) -> Option<Command> {
    let (&checksum, sent) = message.split_last()?;
    let sum = sent
        .iter()
        .fold(checksum, |sum, &byte| sum.wrapping_add(byte));
    if sum & 127 != 0 || checksum > 127 {
        return None;
    }
    // The library reads the bytes as signed numbers, so it takes those above 127 for small.
    match *sent {
        [0x40, 0, 0x7F, 0] | [0, 0, 0x7F, 0 | 1 | 0x80..] => Some(Command::Reset(BankStyle::Gs)),
        [0x40, 0, 0x7F, 0x7F] => Some(Command::Reset(BankStyle::Gm)),
        [0x40, part @ 0x10..=0x1F, 0x15, value @ (0..=2 | 0x80..)] => Some(Command::SetDrums {
            channel: match part & 15 {
                0 => 9,
                part @ 1..=9 => usize::from(part) - 1,
                part => part.into(),
            },
            is_drum: value != 0,
        }),
        _ => None,
    }
}

/// `fluid_synth_sysex_midi_tuning`
fn tuning(message: u8, data: &[u8], is_immediate: bool) -> Option<Command> {
    if !data.is_ascii() {
        return None;
    }
    match (message, data) {
        (2, &[program, count, ref entries @ ..]) => {
            tune_keys(TuningId { bank: 0, program }, count, entries, is_immediate)
        }
        (7, &[bank, program, count, ref entries @ ..]) => {
            tune_keys(TuningId { bank, program }, count, entries, is_immediate)
        }
        (8 | 9, &[a, b, c, ref values @ ..]) => Some(Command::TuneOctaves {
            differences: if message == 8 {
                let values: &[u8; 12] = values.try_into().ok()?;
                values.map(|value| f64::from(value) - 64.0)
            } else {
                let values: &[u8; 24] = values.try_into().ok()?;
                std::array::from_fn(|key| {
                    let value = number([values[2 * key], values[2 * key + 1]]);
                    (value - 8192.0) * (200.0 / 16384.0)
                })
            },
            channels: u16::from(a & 3) << 14 | u16::from(b) << 7 | u16::from(c),
            is_immediate,
        }),
        _ => None,
    }
}

/// Of 14 bits
fn number([high, low]: [u8; 2]) -> f64 {
    f64::from(u16::from(high) << 7 | u16::from(low))
}

fn tune_keys(tuning: TuningId, count: u8, entries: &[u8], is_immediate: bool) -> Option<Command> {
    let (entries, rest) = entries.as_chunks::<4>();
    if usize::from(count) != entries.len() || !rest.is_empty() {
        return None;
    }
    let keys: Vec<(u8, f64)> = entries
        .iter()
        // 127 is "no change".
        .filter(|&&[_, pitch, high, low]| [pitch, high, low] != [127; 3])
        .map(|&[key, pitch, high, low]| {
            (
                key,
                f64::from(pitch) * 100.0 + (number([high, low]) * 100.0 / 16384.0),
            )
        })
        .collect();
    (!keys.is_empty()).then_some(Command::TuneKeys {
        tuning,
        keys,
        is_immediate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resets() {
        let parse = Command::parse;
        assert_eq!(
            parse(&[0x7E, 0x7F, 9, 1]),
            Some(Command::Reset(BankStyle::Gm))
        );
        assert_eq!(parse(&[0x7E, 0x7F, 9, 2]), None);
        assert_eq!(
            parse(&[0x7E, 0x10, 9, 3]),
            Some(Command::Reset(BankStyle::Gm2))
        );
        assert_eq!(parse(&[0x7E, 0x11, 9, 3]), None);
        let xg = [0x43, 0x10, 0x4C, 0, 0, 0x7E, 0];
        assert_eq!(parse(&xg), Some(Command::Reset(BankStyle::Xg)));
        let gs = [0x41, 0x10, 0x42, 0x12, 0x40, 0, 0x7F, 0, 0x41];
        assert_eq!(parse(&gs), Some(Command::Reset(BankStyle::Gs)));
        assert_eq!(
            parse(&[0x41, 0x10, 0x42, 0x12, 0x40, 0, 0x7F, 0, 0x42]),
            None
        );
        assert_eq!(parse(&[]), None);
    }

    #[test]
    fn drums_of_gs() {
        let drums = |part: u8, value: u8| {
            let sum = 0x40_u8
                .wrapping_add(part)
                .wrapping_add(0x15)
                .wrapping_add(value);
            let checksum = sum.wrapping_neg() & 127;
            Command::parse(&[0x41, 0x10, 0x42, 0x12, 0x40, part, 0x15, value, checksum])
        };
        let command = |channel, is_drum| Some(Command::SetDrums { channel, is_drum });
        assert_eq!(drums(0x10, 1), command(9, true));
        assert_eq!(drums(0x1A, 2), command(10, true));
        assert_eq!(drums(0x11, 0), command(0, false));
        assert_eq!(drums(0x11, 3), None);
        assert_eq!(drums(0x21, 1), None);
    }

    #[test]
    fn tunings() {
        let keys = Command::parse(&[0x7F, 0x7F, 8, 2, 5, 2, 60, 61, 64, 0, 61, 127, 127, 127]);
        let expected = Command::TuneKeys {
            tuning: TuningId {
                bank: 0,
                program: 5,
            },
            keys: vec![(60, 6150.0)],
            is_immediate: true,
        };
        assert_eq!(keys, Some(expected));
        // One entry less than it says
        assert_eq!(
            Command::parse(&[0x7F, 0x7F, 8, 2, 5, 2, 60, 61, 64, 0]),
            None
        );

        let mut octaves = vec![0x7E, 0x7F, 8, 8, 0, 0, 3];
        octaves.extend([64, 65, 63, 64, 64, 64, 64, 64, 64, 64, 64, 0]);
        let Some(Command::TuneOctaves {
            differences,
            channels,
            ..
        }) = Command::parse(&octaves)
        else {
            panic!("not parsed");
        };
        assert_eq!(
            (differences[..3].to_vec(), differences[11]),
            (vec![0.0, 1.0, -1.0], -64.0)
        );
        assert_eq!(channels, 3);
    }
}
