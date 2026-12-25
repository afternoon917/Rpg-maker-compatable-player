//! The instruments of a soundfont as the synthesizer needs them. From FluidSynth 2.6.4
//! (`src/sfloader/fluid_defsfont.c`, `fluid_sfont.c`), Copyright (C) 2003 Peter Hanappe and
//! others, LGPL 2.1 or later.

use std::collections::BTreeMap;

use super::file::{FontFile, SampleRecord, Zone};
use super::generator;
use super::modulator::{self, Modulator};
use super::tone::SILENCE;
use super::wave::Waveforms;

/// A part of the waveforms
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// The indices of the first and the last value
    pub start: u32,
    pub end: u32,
    pub loop_start: u32,
    /// The value after the last one of the loop
    pub loop_end: u32,
    pub rate: u32,
    /// The key at which it is played as it is
    pub key: u8,
    /// In cents
    pub correction: i8,
    /// The amplitude at that its loop cannot be heard any more
    pub silence: f64,
}

/// The keys and velocities that make a zone sound, with both ends
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    keys: [u8; 2],
    velocities: [u8; 2],
}

impl Default for Range {
    fn default() -> Self {
        Self {
            keys: [0, 128],
            velocities: [0, 128],
        }
    }
}

impl Range {
    pub fn contains(&self, key: i32, velocity: u8) -> bool {
        let [low, high] = self.keys.map(i32::from);
        let [quiet, loud] = self.velocities;
        (low..=high).contains(&key) && (quiet..=loud).contains(&velocity)
    }

    /// What is in both
    pub fn and(&self, other: &Self) -> Self {
        let both = |a: [u8; 2], b: [u8; 2]| [a[0].max(b[0]), a[1].min(b[1])];
        Self {
            keys: both(self.keys, other.keys),
            velocities: both(self.velocities, other.velocities),
        }
    }
}

/// What a zone changes. The settings of the global zone of its instrument or preset are
/// already here.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub range: Range,
    pub generators: Vec<(u8, f32)>,
    pub modulators: Vec<Modulator>,
}

#[derive(Debug)]
pub struct InstrumentZone {
    pub settings: Settings,
    pub sample: Sample,
}

/// A zone of a preset adds its settings to those of all zones of an instrument.
#[derive(Debug)]
pub struct PresetZone {
    pub settings: Settings,
    /// An index of [`Instruments::instruments`]
    pub instrument: usize,
    /// The number of its first zone, if each preset had its own copy of the instruments
    pub first_zone: usize,
}

#[derive(Debug)]
struct Preset {
    bank: u16,
    program: u16,
    /// In the order in which they are played
    zones: Vec<PresetZone>,
}

/// The presets and instruments of a soundfont
#[derive(Debug)]
pub struct Instruments {
    /// Sorted by bank and program
    presets: Vec<Preset>,
    pub instruments: Vec<Vec<InstrumentZone>>,
    /// Those that every voice has
    pub modulators: Vec<Modulator>,
}

impl Instruments {
    /// `fluid_defsfont_load`. `None` if a zone belongs to an instrument or a sample that is not
    /// there.
    pub fn new(file: &FontFile) -> Option<Self> {
        let modulators = file
            .modulators
            .iter()
            .filter_map(|&record| Modulator::from_file(record));
        let mut modulators: Vec<_> = modulators.take(modulator::MAX_COUNT).collect();
        if modulators.is_empty() {
            modulators = modulator::DEFAULTS.to_vec();
        }

        let mut importer = Importer::new(file);
        let presets = file.presets.iter().map(|preset| {
            Some(Preset {
                bank: preset.bank,
                program: preset.program,
                zones: importer.preset(&preset.zones)?,
            })
        });
        let mut presets = presets.collect::<Option<Vec<_>>>()?;
        // The last one of several with the same numbers is used.
        presets.reverse();
        presets.sort_by_key(Preset::id);
        presets.dedup_by_key(|preset| preset.id());
        Some(Self {
            presets,
            instruments: importer.instruments,
            modulators,
        })
    }

    /// `fluid_defsfont_get_preset`: the index for [`Self::zones`]
    pub fn find(&self, bank: u16, program: u8) -> Option<usize> {
        let id = (bank, program.into());
        self.presets.binary_search_by_key(&id, Preset::id).ok()
    }

    pub fn zones(&self, preset: usize) -> &[PresetZone] {
        self.presets.get(preset).map_or(&[], |preset| &preset.zones)
    }
}

impl Preset {
    fn id(&self) -> (u16, u16) {
        (self.bank, self.program)
    }
}

struct Importer<'a> {
    file: &'a FontFile,
    samples: Vec<Option<Sample>>,
    instruments: Vec<Vec<InstrumentZone>>,
    /// The new indices of the instruments that are already there
    indices: BTreeMap<u16, usize>,
    zone_count: usize,
}

impl<'a> Importer<'a> {
    /// FluidSynth makes something for each zone of an instrument in each preset. That needs too
    /// much memory if a damaged file has many of both.
    const MAX_ZONES: usize = 1 << 22;

    fn new(file: &'a FontFile) -> Self {
        // For samples that share their waveforms: more than this is not a normal soundfont.
        let mut most_values = file.waveforms.values.len().saturating_mul(16);
        let samples = file.samples.iter();
        Self {
            file,
            samples: samples
                .map(|record| sample(record, file, &mut most_values))
                .collect(),
            instruments: Vec::new(),
            indices: BTreeMap::new(),
            zone_count: 0,
        }
    }

    /// `fluid_defpreset_import_sfont`
    fn preset(&mut self, records: &[Zone]) -> Option<Vec<PresetZone>> {
        let mut zones = Vec::with_capacity(records.len());
        let mut global = Settings::default();
        for (index, record) in records.iter().enumerate() {
            let settings = Settings::new(record, &global);
            let Some(instrument) = record.number(generator::INSTRUMENT) else {
                if index == 0 {
                    global = settings;
                }
                continue;
            };
            let instrument = self.instrument(instrument)?;
            zones.push(PresetZone {
                settings,
                instrument,
                first_zone: self.zone_count,
            });
            self.zone_count += self.instruments[instrument].len();
            if self.zone_count > Self::MAX_ZONES {
                return None;
            }
        }
        zones.reverse();
        Some(zones)
    }

    /// `fluid_inst_import_sfont`: only those that a preset needs, so the others can be damaged.
    fn instrument(&mut self, index: u16) -> Option<usize> {
        if let Some(&index) = self.indices.get(&index) {
            return Some(index);
        }
        let records = self.file.instruments.get(usize::from(index))?;
        let mut zones = Vec::with_capacity(records.len());
        let mut global = Settings::default();
        for (index, record) in records.iter().enumerate() {
            let settings = Settings::new(record, &global);
            let sample = match record.number(generator::SAMPLE) {
                Some(sample) => *self.samples.get(usize::from(sample))?,
                None => None,
            };
            match sample {
                Some(sample) => zones.push(InstrumentZone { settings, sample }),
                None if index == 0 => global = settings,
                None => {}
            }
        }
        zones.reverse();
        self.instruments.push(zones);
        let new_index = self.instruments.len() - 1;
        self.indices.insert(index, new_index);
        Some(new_index)
    }
}

impl Zone {
    fn number(&self, generator: usize) -> Option<u16> {
        let mut generators = self.generators.iter();
        let (_, amount) = generators.find(|(id, _)| usize::from(*id) == generator)?;
        Some(u16::from_le_bytes(*amount))
    }
}

impl Settings {
    /// `fluid_zone_gen_import_sfont` and `fluid_zone_mod_import_sfont`
    fn new(zone: &Zone, global: &Self) -> Self {
        let mut range = global.range;
        let mut generators = Vec::with_capacity(zone.generators.len());
        for &(id, amount) in &zone.generators {
            let number = f64::from(i16::from_le_bytes(amount));
            let value = match usize::from(id) {
                generator::KEY_RANGE => {
                    range.keys = amount;
                    continue;
                }
                generator::VELOCITY_RANGE => {
                    range.velocities = amount;
                    continue;
                }
                generator::INSTRUMENT | generator::SAMPLE => continue,
                // `EMU_ATTENUATION_FACTOR`: soundfonts are made for a sound card that does this.
                generator::ATTENUATION => number * f64::from(0.4_f32),
                generator::KEY | generator::VELOCITY | generator::ROOT_KEY
                    if !(-1.0..=127.0).contains(&number) =>
                {
                    -1.0
                }
                _ => number,
            };
            generators.push((id, value as f32));
        }
        let is_new = |(id, _): &&(u8, f32)| !generators.iter().any(|(other, _)| other == id);
        let global_ones: Vec<_> = global.generators.iter().filter(is_new).copied().collect();
        generators.extend(global_ones);

        let records = zone.modulators.iter();
        let local: Vec<_> = records
            .filter_map(|&record| Modulator::from_file(record))
            .collect();
        Self {
            range,
            generators,
            modulators: modulator::with_global(&modulator::checked(&local), &global.modulators),
        }
    }
}

const RIGHT_LEFT_MONO_LINKED: u16 = 1 | 2 | 4 | 8;

/// `fluid_sample_import_sfont`. `None` for a sample in the ROM of a sound card, a packed one or
/// one that is not in the waveforms. `most_values`: how many values may still be looked at.
fn sample(record: &SampleRecord, file: &FontFile, most_values: &mut usize) -> Option<Sample> {
    let count = file.waveforms_size / 2;
    let end = record.end.saturating_sub(1);
    let is_valid = record.kind & !RIGHT_LEFT_MONO_LINKED == 0
        && file.waveforms_size.is_multiple_of(2)
        && end < count
        && record.start < end;
    if !is_valid {
        return None;
    }
    // `fluid_sample_sanitize_loop`
    let loop_start = record.loop_start.min(record.loop_end);
    let loop_end = record.loop_start.max(record.loop_end);
    let in_waveforms = record.start..=count;
    let mut sample = Sample {
        start: record.start,
        end,
        loop_start: if in_waveforms.contains(&loop_start) {
            loop_start
        } else {
            record.start
        },
        loop_end: if in_waveforms.contains(&loop_end) {
            loop_end
        } else {
            end + 1
        },
        rate: record.rate,
        key: if record.key <= 127 { record.key } else { 60 },
        correction: record.correction,
        silence: SILENCE,
    };
    let loop_length = sample.loop_end.saturating_sub(sample.loop_start) as usize;
    if let Some(left) = most_values.checked_sub(loop_length) {
        *most_values = left;
        sample.silence = SILENCE / loudness(&sample, &file.waveforms);
    }
    Some(sample)
}

/// `fluid_voice_optimize_sample`: the highest amplitude in the loop. 1 is the highest possible.
fn loudness(sample: &Sample, waveforms: &Waveforms) -> f64 {
    let range = sample.loop_start as usize..sample.loop_end as usize;
    let (low, high) = match &waveforms.low_bytes {
        None => {
            let values = waveforms.values.get(range).unwrap_or_default().iter();
            let (low, high) = values.fold((0, 0), |(low, high), &value| {
                (value.min(low), value.max(high))
            });
            (i32::from(low) << 8, i32::from(high) << 8)
        }
        Some(_) => range.fold((0, 0), |(low, high), index| {
            let value = waveforms.value(index);
            (value.min(low), value.max(high))
        }),
    };
    f64::from(high.max(-low).max(1)) / 8_388_608.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> FontFile {
        FontFile {
            waveforms: Waveforms {
                values: vec![0, 100, -200, 50, 30000, 0, 0, 0],
                low_bytes: None,
            },
            waveforms_size: 16,
            ..FontFile::default()
        }
    }

    fn record() -> SampleRecord {
        SampleRecord {
            start: 1,
            end: 7,
            loop_start: 1,
            loop_end: 4,
            rate: 44100,
            key: 60,
            correction: 0,
            kind: 1,
        }
    }

    #[test]
    fn samples_are_checked() {
        let import = |record| sample(&record, &file(), &mut 100);
        let normal = import(record()).expect("a sample");
        assert_eq!((normal.start, normal.end), (1, 6));
        assert_eq!(normal.silence, SILENCE / (200.0 * 256.0 / 8_388_608.0));

        let rom = SampleRecord {
            kind: 0x8001,
            ..record()
        };
        let packed = SampleRecord {
            kind: 0x11,
            ..record()
        };
        let too_long = SampleRecord {
            end: 10,
            ..record()
        };
        let empty = SampleRecord { end: 2, ..record() };
        for record in [rom, packed, too_long, empty] {
            assert!(import(record).is_none());
        }
        let wrong_loop = SampleRecord {
            loop_start: 5,
            loop_end: 0,
            ..record()
        };
        let sample = import(wrong_loop).expect("a sample");
        assert_eq!((sample.loop_start, sample.loop_end), (1, 5));
        let wrong_loop = SampleRecord {
            loop_start: 0,
            loop_end: 99,
            ..record()
        };
        let sample = import(wrong_loop).expect("a sample");
        assert_eq!((sample.loop_start, sample.loop_end), (1, 7));
    }

    fn zone(generators: &[(usize, i16)]) -> Zone {
        let generators = generators.iter();
        Zone {
            generators: generators
                .map(|&(id, amount)| (id as u8, amount.to_le_bytes()))
                .collect(),
            modulators: Vec::new(),
        }
    }

    #[test]
    fn global_zone_gives_what_a_zone_does_not_have() {
        let global = Settings::new(
            &zone(&[
                (generator::KEY_RANGE, 0x3010),
                (generator::PAN, 5),
                (generator::KEY, 200),
            ]),
            &Settings::default(),
        );
        let local = Settings::new(&zone(&[(generator::PAN, -7)]), &global);
        assert_eq!(local.generators, [(17, -7.0), (46, -1.0)]);
        assert!(local.range.contains(16, 1) && local.range.contains(48, 128));
        assert!(!local.range.contains(15, 1) && !local.range.contains(49, 1));
    }
}
