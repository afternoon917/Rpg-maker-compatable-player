//! `load_module` of `src/load.c`, with `src/common.c` and `src/load_helpers.c`.

use super::format::{
    ENVELOPE_LOOP, ENVELOPE_ON, ENVELOPE_SUS, Event, Pattern, SAMPLE_SLOOP, SAMPLE_SLOOP_BIDIR,
    Song, quirk,
};
use super::hio::{Input, byte};
use super::sample::{Budget, MOST_SAMPLE_BYTES};
use super::{it_load, mod_load, s3m_load, xm_load};

/// The bytes that the tests of the four formats look at
pub const TEST_BYTES: usize = 1084;

#[derive(Clone, Copy)]
enum Loader {
    Xm,
    Mod,
    It,
    S3m,
}

/// `test_module`: the first of the loaders, in the order of the library, that knows the file.
/// `start` holds its first `TEST_BYTES`, or all of it.
fn find_loader(start: &[u8]) -> Option<Loader> {
    let at = |from: usize, mark: &[u8]| start.get(from..from + mark.len()) == Some(mark);
    if at(0, b"Extended Module: ") {
        Some(Loader::Xm)
    } else if start.get(1080..1084).is_some_and(mod_load::is_magic) {
        Some(Loader::Mod)
    } else if at(0, b"IMPM") {
        Some(Loader::It)
    } else if at(44, b"SCRM") && byte(start, 29) == 0x10 {
        Some(Loader::S3m)
    } else {
        None
    }
}

/// `xmp_test_module`
pub fn test(start: &[u8]) -> bool {
    find_loader(start).is_some()
}

/// `load_module` up to the scan. `clamps`: see `Input::new`.
pub fn load(data: &[u8], clamps: bool) -> Option<Box<Song>> {
    let loader = find_loader(data)?;
    let mut file = Input::new(data, clamps);
    let mut song = Song::new();
    let budget = &mut Budget(MOST_SAMPLE_BYTES);
    match loader {
        Loader::Xm => xm_load::load(&mut song, &mut file, budget)?,
        Loader::Mod => mod_load::load(&mut song, &mut file, budget)?,
        Loader::It => it_load::load(&mut song, &mut file, budget)?,
        Loader::S3m => s3m_load::load(&mut song, &mut file, budget)?,
    }

    let len_is_bad = song.len > 256;
    let channel_is_bad =
        |c: &super::format::Channel| c.vol < 0 || c.vol > 0xff || c.pan < 0 || c.pan > 0xff;
    if len_is_bad || song.xxc.iter().take(song.chn).any(channel_is_bad) {
        return None;
    }
    // Every pattern has to be there, and all its tracks
    for pattern in &song.patterns {
        let index = &pattern.as_ref()?.index;
        if index.len() < song.chn
            || index
                .iter()
                .take(song.chn)
                .any(|&t| t >= song.tracks.len() || song.tracks[t].is_empty())
        {
            return None;
        }
    }
    epilogue(&mut song);
    Some(song)
}

/// `libxmp_load_epilogue`
fn epilogue(song: &mut Song) {
    song.gvl = song.gvol;
    song.len = song.len.clamp(0, 256);
    if song.rst >= song.len {
        song.rst = 0;
    }
    if song.spd <= 0 || song.spd > 255 {
        song.spd = 6;
    }
    song.bpm = song.bpm.clamp(20, 1000);

    let keeps_volumes = song.has_quirk(quirk::INSVOL);
    let volbase = song.volbase;
    for instrument in &mut song.instruments {
        if !keeps_volumes {
            instrument.vol = volbase;
            for sub in &mut instrument.sub {
                sub.gvl = volbase;
            }
        }
        for envelope in [
            &mut instrument.aei,
            &mut instrument.fei,
            &mut instrument.pei,
        ] {
            if envelope.npt <= 0 || envelope.npt > 32 {
                envelope.flg &= !ENVELOPE_ON;
            }
            if envelope.lps >= envelope.npt || envelope.lpe >= envelope.npt {
                envelope.flg &= !ENVELOPE_LOOP;
            }
            if envelope.sus >= envelope.npt || envelope.sue >= envelope.npt {
                envelope.flg &= !ENVELOPE_SUS;
            }
        }
        let envelope = &mut instrument.aei;
        if envelope.flg & ENVELOPE_ON != 0 {
            let points = envelope.npt.max(0) as usize;
            for value in envelope.data.iter_mut().skip(1).step_by(2).take(points) {
                // `CLAMP`, which also works if `volbase` were below 0
                if *value < 0 {
                    *value = 0;
                } else if i32::from(*value) > volbase {
                    *value = volbase as i16;
                }
            }
        }
    }

    for sample in &mut song.samples {
        sample.sus = sample.sus.max(0);
        sample.sue = sample.sue.min(sample.len);
        if sample.sus >= sample.len || sample.sus >= sample.sue {
            sample.sus = 0;
            sample.sue = 0;
            sample.flg &= !(SAMPLE_SLOOP | SAMPLE_SLOOP_BIDIR);
        }
    }
}

impl Song {
    /// `libxmp_init_instrument`
    pub fn init_instruments(&mut self, instruments: i32, samples: i32) -> Option<()> {
        self.instruments
            .resize_with(usize::try_from(instruments).ok()?, Default::default);
        if samples > 1024 {
            return None;
        }
        self.resize_samples(usize::try_from(samples).ok()?);
        Some(())
    }

    /// `libxmp_realloc_samples`
    pub fn resize_samples(&mut self, count: usize) {
        let c5spd = f64::from(self.c4rate);
        self.samples.resize_with(count, || super::format::Sample {
            c5spd,
            ..Default::default()
        });
    }

    /// `libxmp_init_pattern`
    pub fn init_patterns(&mut self, patterns: i32, tracks: i32) -> Option<()> {
        self.patterns
            .resize_with(usize::try_from(patterns).ok()?, || None);
        self.tracks
            .resize_with(usize::try_from(tracks).ok()?, Vec::new);
        Some(())
    }

    /// `libxmp_alloc_track`
    pub fn alloc_track(&mut self, number: usize, rows: i32) -> Option<()> {
        let track = self.tracks.get_mut(number)?;
        if !track.is_empty() || rows <= 0 {
            return None;
        }
        let rows = rows as usize;
        track.try_reserve_exact(rows).ok()?;
        track.resize(rows, Event::default());
        Some(())
    }

    /// `libxmp_alloc_pattern`
    pub fn alloc_pattern(&mut self, number: i32, rows: i32) -> Option<()> {
        let chn = self.chn;
        let pattern = self.patterns.get_mut(usize::try_from(number).ok()?)?;
        if pattern.is_some() {
            return None;
        }
        *pattern = Some(Pattern {
            rows,
            index: vec![0; chn],
        });
        Some(())
    }

    /// `libxmp_alloc_tracks_in_pattern`: a track for each channel of a pattern
    pub fn alloc_tracks_in_pattern(&mut self, number: i32) -> Option<()> {
        let rows = self.pattern(number)?.rows;
        let first = usize::try_from(number).ok()? * self.chn;
        for channel in 0..self.chn {
            self.alloc_track(first + channel, rows)?;
            let pattern = self.patterns.get_mut(number as usize)?.as_mut()?;
            *pattern.index.get_mut(channel)? = first + channel;
        }
        Some(())
    }

    /// `libxmp_alloc_pattern_tracks`
    pub fn alloc_pattern_tracks(&mut self, number: i32, rows: i32) -> Option<()> {
        if rows <= 0 || rows > 256 {
            return None;
        }
        self.alloc_pattern(number, rows)?;
        self.alloc_tracks_in_pattern(number)
    }

    /// `EVENT(pattern, channel, row)` to write to
    pub fn event_mut(&mut self, pattern: i32, channel: usize, row: i32) -> Option<&mut Event> {
        let track = *self.pattern(pattern)?.index.get(channel)?;
        self.tracks
            .get_mut(track)?
            .get_mut(usize::try_from(row).ok()?)
    }

    /// `libxmp_c2spd_to_note`: the transpose and finetune of a sample rate
    pub fn c2spd_to_note(c2spd: i32) -> (i32, i32) {
        if c2spd <= 0 {
            return (0, 0);
        }
        let c = (1536.0 * (f64::from(c2spd) / 8363.0).ln() / std::f64::consts::LN_2) as i32;
        (c / 128, c % 128)
    }
}
