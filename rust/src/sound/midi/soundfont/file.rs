//! Reads soundfont files of version 2. From FluidSynth 2.6.4 (`src/sfloader/fluid_sffile.c`),
//! which comes from the Smurf SoundFont Editor: Copyright (C) 1999-2001 Josh Green, (C) 2003
//! Peter Hanappe and others, LGPL 2.1 or later.
//!
//! Files that end too early are refused; FluidSynth goes on with whatever was in its memory.

use std::io::{self, Read, Seek, SeekFrom};

use super::generator;
use super::wave::Waveforms;
use crate::files::Stream;

/// The numbers of a modulator: source, destination, amount, source of the amount, transform
pub type ModulatorRecord = [u16; 5];

/// Generators and modulators for a range of keys and velocities
#[derive(Debug, Default)]
pub struct Zone {
    pub generators: Vec<(u8, [u8; 2])>,
    pub modulators: Vec<ModulatorRecord>,
}

#[derive(Debug)]
pub struct PresetRecord {
    pub bank: u16,
    pub program: u16,
    pub zones: Vec<Zone>,
}

#[derive(Debug)]
pub struct SampleRecord {
    pub start: u32,
    pub end: u32,
    pub loop_start: u32,
    pub loop_end: u32,
    pub rate: u32,
    pub key: u8,
    /// In cents
    pub correction: i8,
    pub kind: u16,
}

/// All parts of a file, as they are there
#[derive(Debug, Default)]
pub struct FontFile {
    pub waveforms: Waveforms,
    /// Bytes of the waveforms with 16 bits. An odd number is possible.
    pub waveforms_size: u32,
    /// Instead of the default modulators
    pub modulators: Vec<ModulatorRecord>,
    pub presets: Vec<PresetRecord>,
    pub instruments: Vec<Vec<Zone>>,
    pub samples: Vec<SampleRecord>,
}

struct ChunkHeader {
    id: [u8; 4],
    size: u32,
}

const HEADER_SIZE: u32 = 8;
const MODULATOR_SIZE: usize = 10;

struct FontReader {
    stream: Stream,
    version: (u16, u16),
}

impl FontFile {
    /// `fluid_sffile_open` and `fluid_sffile_parse_presets`. `None` if it is no soundfont or
    /// damaged.
    pub fn read(stream: Stream) -> Option<Self> {
        let version = (0, 0);
        let mut reader = FontReader { stream, version };
        let mut font = Self::default();
        reader.read_font(&mut font).ok()??;
        Some(font)
    }
}

impl FontReader {
    fn read_font(&mut self, font: &mut FontFile) -> io::Result<Option<()>> {
        let size = self.stream.seek(SeekFrom::End(0))?;
        self.stream.rewind()?;
        let header = self.header()?;
        if header.id != *b"RIFF"
            || u64::from(header.size) + u64::from(HEADER_SIZE) != size
            || self.array()? != *b"sfbk"
        {
            return Ok(None);
        }
        let Some(size) = self.list(*b"INFO")? else {
            return Ok(None);
        };
        if self.read_info(size, font)?.is_none() {
            return Ok(None);
        }
        let Some(size) = self.list(*b"sdta")? else {
            return Ok(None);
        };
        let end = self.stream.stream_position()? + u64::from(size);
        if size > 0 && self.read_waveforms(size, font)?.is_none() {
            return Ok(None);
        }
        self.stream.seek(SeekFrom::Start(end))?;
        let Some(size) = self.list(*b"pdta")? else {
            return Ok(None);
        };
        // This list is the last one. Its size can be too large, that of its chunks cannot.
        // FluidSynth takes it for a number with a sign.
        if size > i32::MAX.cast_unsigned() {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        self.stream
            .by_ref()
            .take(size.into())
            .read_to_end(&mut bytes)?;
        Ok(Records { bytes: &bytes }.parse(font))
    }

    fn array<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut bytes = [0; N];
        self.stream.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn bytes(&mut self, size: u32) -> io::Result<Vec<u8>> {
        // Not all at once, the size can be wrong.
        let mut bytes = Vec::new();
        self.stream
            .by_ref()
            .take(size.into())
            .read_to_end(&mut bytes)?;
        if bytes.len() == size as usize {
            Ok(bytes)
        } else {
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    }

    fn header(&mut self) -> io::Result<ChunkHeader> {
        let id = self.array()?;
        let size = u32::from_le_bytes(self.array()?);
        Ok(ChunkHeader { id, size })
    }

    /// `read_listchunk`: returns the size of the content of the list if it is the right one.
    fn list(&mut self, kind: [u8; 4]) -> io::Result<Option<u32>> {
        let header = self.header()?;
        let is_right = header.id == *b"LIST" && self.array()? == kind;
        Ok(header.size.checked_sub(4).filter(|_| is_right))
    }

    /// `process_info`
    fn read_info(&mut self, mut size: u32, font: &mut FontFile) -> io::Result<Option<()>> {
        while size > 0 {
            let header = self.header()?;
            let Some(rest) = size
                .checked_sub(HEADER_SIZE)
                .and_then(|size| size.checked_sub(header.size))
            else {
                return Ok(None);
            };
            match &header.id {
                b"ifil" | b"iver" if header.size != 4 => return Ok(None),
                b"ifil" => {
                    let [a, b, c, d] = self.array()?;
                    self.version = (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]));
                    // Version 3 has packed samples, FluidSynth is built without them as well.
                    if self.version.0 != 2 {
                        return Ok(None);
                    }
                }
                b"DMOD" => {
                    let bytes = self.bytes(header.size)?;
                    let (records, []) = bytes.as_chunks::<MODULATOR_SIZE>() else {
                        return Ok(None);
                    };
                    let Some((_, records)) = records.split_last() else {
                        return Ok(None);
                    };
                    let records = records.iter().map(modulator);
                    font.modulators.splice(0..0, records.rev());
                }
                b"iver" => {
                    self.stream.seek_relative(4)?;
                }
                _ if header.size % 2 != 0 => return Ok(None),
                _ => self.stream.seek_relative(header.size.into())?,
            }
            size = rest;
        }
        Ok(Some(()))
    }

    /// `process_sdta` and `fluid_sffile_read_wav`
    fn read_waveforms(&mut self, size: u32, font: &mut FontFile) -> io::Result<Option<()>> {
        let header = self.header()?;
        let Some(rest) = size
            .checked_sub(HEADER_SIZE)
            .and_then(|size| size.checked_sub(header.size))
            .filter(|_| header.id == *b"smpl")
        else {
            return Ok(None);
        };
        font.waveforms_size = header.size;
        let count = header.size / 2;
        font.waveforms.values = self.values(count)?;
        self.stream.seek_relative(i64::from(header.size % 2))?;

        if self.version.1 >= 4 && rest > HEADER_SIZE {
            let header = self.header()?;
            let has_low_bytes = header.id == *b"sm24"
                && header.size <= rest - HEADER_SIZE
                && header.size == count.next_multiple_of(2);
            if has_low_bytes {
                font.waveforms.low_bytes = Some(self.bytes(count)?);
            }
        }
        Ok(Some(()))
    }

    /// The waveforms can be 150 MB, so they are not copied. There are also soundfonts of more than
    /// 1 GB, which a program with 32 bits cannot hold: that is an error, as in the original.
    fn values(&mut self, count: u32) -> io::Result<Vec<i16>> {
        let position = self.stream.stream_position()?;
        let end = self.stream.seek(SeekFrom::End(0))?;
        self.stream.seek(SeekFrom::Start(position))?;
        if position + u64::from(count) * 2 > end {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut left = count as usize;
        let mut values = Vec::new();
        values.try_reserve_exact(left)?;
        let mut buffer = vec![0; 1 << 16];
        while left > 0 {
            let part = &mut buffer[..(left * 2).min(1 << 16)];
            self.stream.read_exact(part)?;
            let part = part.as_chunks().0;
            values.extend(part.iter().map(|&bytes| i16::from_le_bytes(bytes)));
            left -= part.len();
        }
        Ok(values)
    }
}

fn modulator(record: &[u8; MODULATOR_SIZE]) -> ModulatorRecord {
    let mut numbers = [0; 5];
    for (number, &bytes) in numbers.iter_mut().zip(record.as_chunks().0) {
        *number = u16::from_le_bytes(bytes);
    }
    numbers
}

fn number(record: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([record[offset], record[offset + 1]])
}

/// Where the zones of a preset or an instrument are
struct ZoneRange {
    first: u16,
    end: u16,
}

/// The chunks with the presets, instruments and samples
struct Records<'a> {
    bytes: &'a [u8],
}

impl<'a> Records<'a> {
    /// `process_pdta`
    fn parse(mut self, font: &mut FontFile) -> Option<()> {
        let presets = self.chunk::<38>(*b"phdr")?;
        let ranges = zone_ranges(presets, 24)?;
        let zones = self.zones(
            [*b"pbag", *b"pmod", *b"pgen"],
            &ranges,
            generator::INSTRUMENT,
        )?;
        font.presets = presets
            .iter()
            .zip(zones)
            .map(|(record, zones)| PresetRecord {
                program: number(record, 20),
                bank: number(record, 22),
                zones,
            })
            .collect();

        let instruments = self.chunk::<22>(*b"inst")?;
        let ranges = zone_ranges(instruments, 20)?;
        font.instruments =
            self.zones([*b"ibag", *b"imod", *b"igen"], &ranges, generator::SAMPLE)?;

        let (_, samples) = self.chunk::<46>(*b"shdr")?.split_last()?;
        font.samples = samples.iter().map(sample).collect();
        Some(())
    }

    /// `pdtahelper`: the next chunk, which must be this one
    fn chunk<const SIZE: usize>(&mut self, id: [u8; 4]) -> Option<&'a [[u8; SIZE]]> {
        let (header, rest) = self.bytes.split_first_chunk::<8>()?;
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let (chunk, rest) = rest.split_at_checked(size as usize)?;
        self.bytes = rest;
        match chunk.as_chunks() {
            (records, []) if header.starts_with(&id) => Some(records),
            _ => None,
        }
    }

    /// `load_pbag`, `load_pmod`, `load_pgen` and the same for instruments. A zone ends with the
    /// generator `last`.
    fn zones(
        &mut self,
        [bags, modulators, generators]: [[u8; 4]; 3],
        ranges: &[ZoneRange],
        last: usize,
    ) -> Option<Vec<Vec<Zone>>> {
        let bags = self.chunk::<4>(bags)?;
        // They are read from the start, wherever the first range starts.
        let count: usize = ranges
            .iter()
            .map(|range| usize::from(range.end - range.first))
            .sum();
        if bags.len() != count + 1 {
            return None;
        }
        let mut modulators = self.chunk::<MODULATOR_SIZE>(modulators)?;
        let mut generators = self.chunk::<4>(generators)?;
        let mut bags = bags.windows(2);
        let mut lists = Vec::with_capacity(ranges.len());
        for range in ranges {
            let mut zones = Vec::with_capacity(usize::from(range.end - range.first));
            for index in range.first..range.end {
                let [bag, next] = bags.next()? else {
                    return None;
                };
                let count = |offset| number(next, offset).checked_sub(number(bag, offset));
                let mut zone = Zone::default();
                let records;
                (records, generators) = generators.split_at_checked(count(0)?.into())?;
                let is_complete = zone.set_generators(records, last);
                let records;
                (records, modulators) = modulators.split_at_checked(count(2)?.into())?;
                // Only the first zone can be without instrument or sample.
                if is_complete || index == range.first {
                    zone.modulators = records.iter().map(modulator).collect();
                    zones.push(zone);
                }
            }
            lists.push(zones);
        }
        // Not more than the last record, which has no meaning
        (modulators.len() <= 1 && generators.len() <= 1).then_some(lists)
    }
}

/// `load_phdr` and `load_ihdr`: the last record only has the end of the zones.
fn zone_ranges<const SIZE: usize>(records: &[[u8; SIZE]], offset: usize) -> Option<Vec<ZoneRange>> {
    let (last, _) = records.split_last()?;
    records
        .windows(2)
        .map(|pair| {
            let first = number(&pair[0], offset);
            let end = number(pair.get(1).unwrap_or(last), offset);
            (first <= end).then_some(ZoneRange { first, end })
        })
        .collect()
}

fn sample(record: &[u8; 46]) -> SampleRecord {
    let long = |offset: usize| {
        let low = number(record, offset);
        u32::from(number(record, offset + 2)) << 16 | u32::from(low)
    };
    SampleRecord {
        start: long(20),
        end: long(24),
        loop_start: long(28),
        loop_end: long(32),
        rate: long(36),
        key: record[40],
        correction: record[41].cast_signed(),
        kind: number(record, 44),
    }
}

impl Zone {
    /// Returns whether there was the `last` one, an instrument or a sample. What comes after it
    /// or at a wrong place is left out.
    fn set_generators(&mut self, records: &[[u8; 4]], last: usize) -> bool {
        let mut are_all_key_ranges = true;
        for (index, &[low, high, amount @ ..]) in records.iter().enumerate() {
            let id = usize::from(u16::from_le_bytes([low, high]));
            let is_allowed = match id {
                generator::KEY_RANGE => index == 0,
                generator::VELOCITY_RANGE => are_all_key_ranges,
                _ => id == last || is_valid(id, last == generator::INSTRUMENT),
            };
            are_all_key_ranges &= id == generator::KEY_RANGE;
            if is_allowed {
                // It is less than 59.
                let id = low;
                match self.generators.iter_mut().find(|(other, _)| *other == id) {
                    Some((_, value)) => *value = amount,
                    None => self.generators.push((id, amount)),
                }
            }
            if id == last {
                return true;
            }
        }
        false
    }
}

/// `valid_inst_genid` and `valid_preset_genid`
fn is_valid(id: usize, is_preset: bool) -> bool {
    use generator::*;
    match id {
        14 | 18..=20 | INSTRUMENT | 42 | 49 | 55 | PITCH.. => false,
        START_OFFSET..=START_COARSE_OFFSET
        | END_COARSE_OFFSET
        | LOOP_START_COARSE_OFFSET
        | KEY
        | VELOCITY
        | LOOP_END_COARSE_OFFSET
        | SAMPLE
        | SAMPLE_MODE
        | EXCLUSIVE_CLASS
        | ROOT_KEY => !is_preset,
        _ => true,
    }
}
