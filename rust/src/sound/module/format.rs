//! The structures of a module: `include/xmp.h` and `src/common.h`.

use super::midi::Midi;

pub const CHANNELS: usize = 64;
pub const MAX_KEYS: usize = 121;
pub const MAX_ENV_POINTS: usize = 32;
pub const MAX_SAMPLE_SIZE: i32 = 0x1000_0000;

pub const KEY_OFF: u8 = 0x81;
pub const KEY_CUT: u8 = 0x82;
pub const KEY_FADE: u8 = 0x83;

/// `XMP_CHANNEL_*`
pub const CHANNEL_MUTE: i32 = 1 << 1;
pub const CHANNEL_SURROUND: i32 = 1 << 4;

/// `XMP_ENVELOPE_*`
pub const ENVELOPE_ON: i32 = 1;
pub const ENVELOPE_SUS: i32 = 1 << 1;
pub const ENVELOPE_LOOP: i32 = 1 << 2;
pub const ENVELOPE_FLT: i32 = 1 << 3;
pub const ENVELOPE_SLOOP: i32 = 1 << 4;
pub const ENVELOPE_CARRY: i32 = 1 << 5;

/// `XMP_SAMPLE_*`
pub const SAMPLE_16BIT: i32 = 1;
pub const SAMPLE_LOOP: i32 = 1 << 1;
pub const SAMPLE_LOOP_BIDIR: i32 = 1 << 2;
pub const SAMPLE_SLOOP: i32 = 1 << 5;
pub const SAMPLE_SLOOP_BIDIR: i32 = 1 << 6;
pub const SAMPLE_STEREO: i32 = 1 << 7;

/// `XMP_INST_NNA_*` and `XMP_INST_DCT_*`
pub const NNA_CUT: i32 = 0;
pub const NNA_CONT: i32 = 1;
pub const NNA_OFF: i32 = 2;
pub const NNA_FADE: i32 = 3;
pub const DCT_OFF: i32 = 0;
pub const DCT_NOTE: i32 = 1;
pub const DCT_SMP: i32 = 2;
pub const DCT_INST: i32 = 3;

/// `QUIRK_*`
pub mod quirk {
    pub const S3MLOOP: u32 = 1 << 0;
    pub const ENVFADE: u32 = 1 << 1;
    pub const PROTRACK: u32 = 1 << 2;
    pub const ST3BUGS: u32 = 1 << 4;
    pub const FINEFX: u32 = 1 << 5;
    pub const VSALL: u32 = 1 << 6;
    pub const VOLPDN: u32 = 1 << 9;
    pub const UNISLD: u32 = 1 << 10;
    pub const ITVPOR: u32 = 1 << 11;
    pub const INSVOL: u32 = 1 << 14;
    pub const VIRTUAL: u32 = 1 << 15;
    pub const FILTER: u32 = 1 << 16;
    pub const IGSTPOR: u32 = 1 << 17;
    pub const KEYOFF: u32 = 1 << 18;
    pub const VIBHALF: u32 = 1 << 19;
    pub const VIBALL: u32 = 1 << 20;
    pub const VIBINV: u32 = 1 << 21;
    pub const PRENV: u32 = 1 << 22;
    pub const ITOLDFX: u32 = 1 << 23;
    pub const S3MRTG: u32 = 1 << 24;
    pub const FT2ENV: u32 = 1 << 25;
    pub const FT2BUGS: u32 = 1 << 26;
    pub const MARKER: u32 = 1 << 27;
    pub const ARPMEM: u32 = 1 << 29;
    pub const RSTCHN: u32 = 1 << 30;

    pub const ST3: u32 = S3MLOOP | VOLPDN | FINEFX | S3MRTG | MARKER | RSTCHN;
    pub const IT: u32 = S3MLOOP
        | FINEFX
        | VIBALL
        | ENVFADE
        | ITVPOR
        | KEYOFF
        | VIRTUAL
        | FILTER
        | RSTCHN
        | IGSTPOR
        | S3MRTG
        | MARKER;
}

/// `FLOW_*`: the modes that the four formats use
pub mod flow_mode {
    pub const GLOBAL_TARGET: u32 = 1 << 0;
    pub const GLOBAL_COUNT: u32 = 1 << 1;
    pub const END_ADVANCES: u32 = 1 << 2;
    pub const PATTERN_RESET: u32 = 1 << 4;
    pub const DELAY_BREAK: u32 = 1 << 9;
    pub const DELAY_JUMP: u32 = 1 << 10;
    pub const UNSET_BREAK: u32 = 1 << 11;
    pub const UNSET_JUMP: u32 = 1 << 12;
    pub const JUMP_NO_ROW_SET: u32 = 1 << 30;

    pub const GENERIC: u32 = 0;
    pub const ST3_321: u32 = GLOBAL_TARGET
        | GLOBAL_COUNT
        | PATTERN_RESET
        | END_ADVANCES
        | DELAY_BREAK
        | DELAY_JUMP
        | UNSET_BREAK
        | UNSET_JUMP
        | JUMP_NO_ROW_SET;
    pub const IT_210: u32 = UNSET_BREAK | UNSET_JUMP | JUMP_NO_ROW_SET | DELAY_BREAK | END_ADVANCES;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadEvent {
    #[default]
    Mod,
    Ft2,
    St3,
    It,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PeriodType {
    #[default]
    Amiga,
    ModRange,
    Linear,
}

#[derive(Clone, Copy, Default)]
pub struct Event {
    pub note: u8,
    pub ins: u8,
    pub vol: u8,
    pub fxt: u8,
    pub fxp: u8,
    pub f2t: u8,
    pub f2p: u8,
}

#[derive(Clone, Copy, Default)]
pub struct Channel {
    pub pan: i32,
    pub vol: i32,
    pub flg: i32,
}

pub struct Pattern {
    pub rows: i32,
    /// The track of each channel
    pub index: Vec<usize>,
}

#[derive(Clone)]
pub struct Envelope {
    pub flg: i32,
    pub npt: i32,
    pub sus: i32,
    pub sue: i32,
    pub lps: i32,
    pub lpe: i32,
    pub data: [i16; MAX_ENV_POINTS * 2],
}

impl Envelope {
    pub fn empty() -> Self {
        Self {
            flg: 0,
            npt: 0,
            sus: 0,
            sue: 0,
            lps: 0,
            lpe: 0,
            data: [0; MAX_ENV_POINTS * 2],
        }
    }

    /// `data[index]`, 0 behind the end
    pub fn value(&self, index: i32) -> i16 {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.data.get(index))
            .copied()
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Default)]
pub struct SubInstrument {
    pub vol: i32,
    pub gvl: i32,
    pub pan: i32,
    pub xpo: i32,
    pub fin: i32,
    pub vwf: i32,
    pub vde: i32,
    pub vra: i32,
    pub vsw: i32,
    pub rvv: i32,
    pub sid: i32,
    pub nna: i32,
    pub dct: i32,
    pub dca: i32,
    pub ifc: i32,
    pub ifr: i32,
}

#[derive(Clone, Copy, Default)]
pub struct KeyMap {
    pub ins: u8,
    pub xpo: i8,
}

pub struct Instrument {
    pub vol: i32,
    pub nsm: i32,
    pub rls: i32,
    pub aei: Envelope,
    pub pei: Envelope,
    pub fei: Envelope,
    pub map: [KeyMap; MAX_KEYS],
    pub sub: Vec<SubInstrument>,
}

impl Default for Instrument {
    fn default() -> Self {
        Self {
            vol: 0,
            nsm: 0,
            rls: 0,
            aei: Envelope::empty(),
            pei: Envelope::empty(),
            fei: Envelope::empty(),
            map: [KeyMap::default(); MAX_KEYS],
            sub: Vec::new(),
        }
    }
}

/// `struct xmp_sample` with `struct extra_sample_data`
#[derive(Default)]
pub struct Sample {
    pub len: i32,
    pub lps: i32,
    pub lpe: i32,
    pub flg: i32,
    pub data: Pcm,
    pub c5spd: f64,
    pub sus: i32,
    pub sue: i32,
}

/// Values before the first frame of a sample
pub const GUARD: usize = 4;

/// The values of a sample, between `GUARD` values before and four frames after it that the
/// interpolation reads. Those of the two channels of a stereo sample take turns.
#[derive(Default)]
pub enum Pcm {
    /// No sample
    #[default]
    None,
    Narrow(Vec<i8>),
    Wide(Vec<i16>),
}

/// `struct xmp_module` with `struct module_data`
pub struct Song {
    pub chn: usize,
    pub spd: i32,
    pub bpm: i32,
    /// Number of orders
    pub len: i32,
    pub rst: i32,
    pub gvl: i32,
    pub xxc: [Channel; CHANNELS],
    pub xxo: [u8; 256],
    /// As many as `pat`; `None` is one that the file did not make
    pub patterns: Vec<Option<Pattern>>,
    pub tracks: Vec<Vec<Event>>,
    pub instruments: Vec<Instrument>,
    pub samples: Vec<Sample>,
    pub midi: Option<Box<Midi>>,

    pub rrate: f64,
    pub time_factor: f64,
    pub c4rate: i32,
    pub volbase: i32,
    pub gvolbase: i32,
    pub gvol: i32,
    pub mvolbase: i32,
    pub mvol: i32,
    pub quirk: u32,
    pub flow_mode: u32,
    pub read_event: ReadEvent,
    pub period_type: PeriodType,
}

impl Song {
    /// `libxmp_load_prologue`
    pub fn new() -> Box<Self> {
        let mut xxc = [Channel::default(); CHANNELS];
        for (i, channel) in xxc.iter_mut().enumerate() {
            let pan = (((i as i32 + 1) / 2) % 2) * 0xff;
            channel.pan = 0x80 + (pan - 0x80);
            channel.vol = 0x40;
        }
        Box::new(Self {
            chn: 4,
            spd: 6,
            bpm: 125,
            len: 0,
            rst: 0,
            gvl: 0,
            xxc,
            xxo: [0; 256],
            patterns: Vec::new(),
            tracks: Vec::new(),
            instruments: Vec::new(),
            samples: Vec::new(),
            midi: None,
            rrate: 250.0,
            time_factor: 10.0,
            c4rate: 8287,
            volbase: 0x40,
            gvolbase: 0x40,
            gvol: 0x40,
            mvolbase: 0,
            mvol: 0,
            quirk: 0,
            flow_mode: flow_mode::GENERIC,
            read_event: ReadEvent::Mod,
            period_type: PeriodType::Amiga,
        })
    }

    pub fn has_quirk(&self, quirk: u32) -> bool {
        self.quirk & quirk != 0
    }

    pub fn has_flow_mode(&self, mode: u32) -> bool {
        self.flow_mode & mode != 0
    }

    pub fn pat(&self) -> i32 {
        self.patterns.len() as i32
    }

    pub fn pattern(&self, number: i32) -> Option<&Pattern> {
        usize::try_from(number)
            .ok()
            .and_then(|number| self.patterns.get(number))
            .and_then(Option::as_ref)
    }

    /// The rows of a pattern, 0 if there is none
    pub fn rows(&self, number: i32) -> i32 {
        self.pattern(number).map_or(0, |pattern| pattern.rows)
    }

    /// `EVENT(pattern, channel, row)`. An empty one if there is none.
    pub fn event(&self, pattern: i32, channel: usize, row: i32) -> Event {
        let event = || {
            let track = *self.pattern(pattern)?.index.get(channel)?;
            let row = usize::try_from(row).ok()?;
            self.tracks.get(track)?.get(row).copied()
        };
        event().unwrap_or_default()
    }

    /// `libxmp_get_instrument`
    pub fn instrument(&self, number: i32) -> Option<&Instrument> {
        usize::try_from(number)
            .ok()
            .and_then(|number| self.instruments.get(number))
    }

    /// `libxmp_get_sample`
    pub fn sample(&self, number: i32) -> Option<&Sample> {
        usize::try_from(number)
            .ok()
            .and_then(|number| self.samples.get(number))
    }

    /// `IS_VALID_INSTRUMENT`
    pub fn is_valid_instrument(&self, number: i32) -> bool {
        self.instrument(number).is_some_and(|i| i.nsm > 0)
    }

    /// `IS_VALID_SAMPLE`
    pub fn is_valid_sample(&self, number: i32) -> bool {
        self.sample(number)
            .is_some_and(|s| !matches!(s.data, Pcm::None))
    }
}
