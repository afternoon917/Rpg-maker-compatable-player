//! `src/player.c`: plays a song frame by frame. In each frame every channel works out its
//! volume, pitch, pan and filter and hands them to the mixer.

use super::effects::{ex, fx};
use super::filter;
use super::flow::{Flow, ROWDELAY_FIRST_FRAME};
use super::format::{
    CHANNEL_MUTE, CHANNEL_SURROUND, ENVELOPE_FLT, ENVELOPE_LOOP, ENVELOPE_ON, ENVELOPE_SUS,
    Envelope, Event, PeriodType, ReadEvent, Song, quirk,
};
use super::lfo::Lfo;
use super::midi::{self, Target, Values};
use super::mixer::{Mixer, PAN_SURROUND, RATE};
use super::period;
use super::rng::Rng;
use super::scan::Scan;
use super::virt::{Virt, action};

/// The bits of `ChannelData::flags` and `per_flags`
pub mod flag {
    pub const VOL_SLIDE: u32 = 1 << 0;
    pub const PAN_SLIDE: u32 = 1 << 1;
    pub const TONEPORTA: u32 = 1 << 2;
    pub const PITCHBEND: u32 = 1 << 3;
    pub const VIBRATO: u32 = 1 << 4;
    pub const TREMOLO: u32 = 1 << 5;
    pub const FINE_VOLS: u32 = 1 << 6;
    pub const FINE_BEND: u32 = 1 << 7;
    pub const OFFSET: u32 = 1 << 8;
    pub const TRK_VSLIDE: u32 = 1 << 9;
    pub const TRK_FVSLIDE: u32 = 1 << 10;
    pub const NEW_INS: u32 = 1 << 11;
    pub const NEW_VOL: u32 = 1 << 12;
    pub const VOL_SLIDE_2: u32 = 1 << 13;
    pub const NEW_NOTE: u32 = 1 << 16;
    pub const RETRIG: u32 = 1 << 18;
    pub const PANBRELLO: u32 = 1 << 19;
    pub const GVOL_SLIDE: u32 = 1 << 20;
    pub const TEMPO_SLIDE: u32 = 1 << 21;
    pub const VENV_PAUSE: u32 = 1 << 22;
    pub const PENV_PAUSE: u32 = 1 << 23;
    pub const FENV_PAUSE: u32 = 1 << 24;
    pub const FINE_VOLS_2: u32 = 1 << 25;
    pub const KEY_OFF: u32 = 1 << 26;
    pub const TREMOR: u32 = 1 << 27;
    pub const MIDI_MACRO: u32 = 1 << 28;
}

/// The bits of `ChannelData::note_flags`
pub mod note_flag {
    pub const FADEOUT: u32 = 1 << 0;
    pub const ENV_RELEASE: u32 = 1 << 1;
    pub const END: u32 = 1 << 2;
    pub const CUT: u32 = 1 << 3;
    pub const ENV_END: u32 = 1 << 4;
    pub const SAMPLE_END: u32 = 1 << 5;
    pub const SET: u32 = 1 << 6;
    pub const SUSEXIT: u32 = 1 << 7;
    pub const KEY_CUT: u32 = 1 << 8;
    pub const GLISSANDO: u32 = 1 << 9;
    pub const SAMPLE_RELEASE: u32 = 1 << 10;
    pub const RELEASE: u32 = ENV_RELEASE | SAMPLE_RELEASE;
}

pub const TREMOR_SUPPRESS: u8 = 0x40;
const TREMOR_ON: u8 = 0x80;

#[derive(Clone, Copy, Default)]
pub struct Oscillator {
    pub lfo: Lfo,
    pub memory: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Arpeggio {
    pub val: [i8; 16],
    pub size: i32,
    pub count: i32,
    pub memory: i32,
}

#[derive(Clone, Copy, Default)]
pub struct InstrumentVibrato {
    pub lfo: Lfo,
    pub sweep: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Offset {
    pub val: i32,
    pub val2: i32,
    pub memory: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Retrig {
    pub val: i32,
    pub count: i32,
    pub kind: i32,
    pub limit: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Tremor {
    pub up: u8,
    pub down: u8,
    pub count: u8,
    pub memory: i32,
}

#[derive(Clone, Copy, Default)]
pub struct VolumeSlide {
    pub slide: i32,
    pub fslide: i32,
    pub slide2: i32,
    pub memory: i32,
    pub fslide2: i32,
    pub memory2: i32,
}

#[derive(Clone, Copy, Default)]
pub struct FineMemory {
    pub up_memory: i32,
    pub down_memory: i32,
    pub xf_up_memory: i32,
    pub xf_down_memory: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Slide {
    pub slide: i32,
    pub fslide: i32,
    pub memory: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Frequency {
    pub slide: i32,
    pub fslide: f64,
    pub memory: i32,
    pub down_memory: i32,
}

#[derive(Clone, Copy, Default)]
pub struct TonePorta {
    pub target: f64,
    pub dir: i32,
    pub slide: i32,
    pub memory: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Pan {
    pub val: i32,
    pub slide: i32,
    pub fslide: i32,
    pub memory: i32,
    pub surround: i32,
}

#[derive(Clone, Copy, Default)]
pub struct FilterState {
    pub cutoff: i32,
    pub resonance: i32,
    pub envelope: i32,
    pub can_disable: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Macro {
    pub val: f32,
    pub target: f32,
    pub slide: f32,
    pub active: i32,
    pub finalvol: i32,
    pub notepan: i32,
}

/// `struct channel_data`
#[derive(Clone, Copy, Default)]
pub struct ChannelData {
    pub flags: u32,
    pub per_flags: u32,
    pub note_flags: u32,
    pub note: i32,
    pub key: i32,
    pub period: f64,
    pub finetune: i32,
    pub ins: i32,
    pub old_ins: i32,
    pub smp: i32,
    pub mastervol: i32,
    pub delay: i32,
    pub keyoff: i32,
    pub fadeout: i32,
    pub ins_fade: i32,
    pub volume: i32,
    pub gvl: i32,
    pub rvv: i32,
    pub rpv: i32,
    pub v_idx: i32,
    pub p_idx: i32,
    pub f_idx: i32,
    pub key_porta: i32,
    pub vibrato: Oscillator,
    pub tremolo: Oscillator,
    pub panbrello: Oscillator,
    pub arpeggio: Arpeggio,
    pub insvib: InstrumentVibrato,
    pub offset: Offset,
    pub retrig: Retrig,
    pub tremor: Tremor,
    pub vol: VolumeSlide,
    pub fine_vol: FineMemory,
    pub gvol: Slide,
    pub trackvol: Slide,
    pub freq: Frequency,
    pub porta: TonePorta,
    pub fine_porta: FineMemory,
    pub pan: Pan,
    pub tempo_slide: i32,
    pub filter: FilterState,
    pub midi: Macro,
    pub delayed_event: Event,
    pub delayed_ins: i32,
    pub key_memory: i32,
    pub info_finalpan: i32,
}

impl ChannelData {
    pub fn test(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    /// `TEST(x) || TEST_PER(x)`
    fn either(&self, flag: u32) -> bool {
        (self.flags | self.per_flags) & flag != 0
    }

    pub fn has_note_flag(&self, flag: u32) -> bool {
        self.note_flags & flag != 0
    }

    /// The key is up: `SET_NOTE(NOTE_RELEASE)`
    pub fn release(&mut self) {
        self.note_flags |= note_flag::RELEASE;
    }

    pub fn fade_out(&mut self) {
        self.note_flags |= note_flag::FADEOUT;
    }

    /// `DOENV_RELEASE`: the envelopes leave their sustain
    fn is_released(&self, act: i32) -> bool {
        self.has_note_flag(note_flag::ENV_RELEASE) || act == action::OFF
    }

    /// What the effect `FX_SETPAN` does
    pub fn pan_effect(&mut self, pan: i32) {
        self.pan.val = pan;
        self.pan.surround = 0;
        // A panning that is set comes before the random one
        self.rpv = 0;
    }
}

/// `struct player_data`, with the song, its scan and the mixer
pub struct Player {
    pub song: Box<Song>,
    pub scan: Scan,
    pub virt: Virt,
    pub mixer: Mixer,
    pub xc: Vec<ChannelData>,
    pub flow: Flow,
    pub rng: Rng,
    ord: i32,
    pos: i32,
    pub row: i32,
    pub frame: i32,
    pub speed: i32,
    pub bpm: i32,
    pub gvol: i32,
    /// Milliseconds
    time: f64,
    loop_count: i32,
    sequence: u8,
    bad_sequence: bool,
}

impl Player {
    /// `xmp_start_player`
    pub fn new(song: Box<Song>, rng: Rng) -> Self {
        let scan = Scan::new(&song);
        let mut muted = [false; 64];
        for (i, muted) in muted.iter_mut().enumerate() {
            *muted = i < song.chn && song.xxc[i].flg & CHANNEL_MUTE != 0;
        }
        let virt = Virt::new(song.chn, &song, muted);
        let mut player = Self {
            scan,
            mixer: Mixer::new(),
            xc: vec![ChannelData::default(); virt.len()],
            virt,
            flow: Flow::new(),
            rng,
            ord: 0,
            pos: 0,
            row: 0,
            frame: -1,
            speed: 0,
            bpm: 0,
            gvol: song.volbase,
            time: 0.0,
            loop_count: 0,
            sequence: 0,
            bad_sequence: false,
            song,
        };
        let skipped = player.skip_invalid_orders();
        if skipped.is_none() {
            player.scan.end.ord = 0;
            player.scan.end.row = 0;
            player.bad_sequence = true;
        }
        player.update_from_order_info();
        player.flow = Flow::new();
        if skipped.is_some() {
            player.flow.num_rows = player.order_rows();
            player.flow.end_point = player.scan.end.num;
        }
        player.reset_channels();
        player
    }

    /// `libxmp_reset_flow` and `xmp_restart_module`: from the start at the next frame
    pub fn restart(&mut self) {
        self.loop_count = 0;
        self.pos = -1;
        self.flow = Flow {
            num_rows: self.flow.num_rows,
            end_point: self.flow.end_point,
            ..Flow::new()
        };
    }

    pub fn loop_count(&self) -> i32 {
        self.loop_count
    }

    /// `info.time`
    pub fn time(&self) -> i32 {
        self.time.clamp(0.0, f64::from(i32::MAX)) as i32
    }

    fn order_pattern(&self, ord: i32) -> i32 {
        usize::try_from(ord)
            .ok()
            .and_then(|ord| self.song.xxo.get(ord))
            .map_or(0, |&pat| i32::from(pat))
    }

    fn order_rows(&self) -> i32 {
        self.song.rows(self.order_pattern(self.ord))
    }

    /// `skip_invalid_orders`: goes on to the next order that has a pattern
    fn skip_invalid_orders(&mut self) -> Option<()> {
        self.ord = self.ord.max(0);
        loop {
            if self.ord >= self.song.len {
                return None;
            }
            let pat = self.order_pattern(self.ord);
            if self.song.has_quirk(quirk::MARKER) && pat == 0xff {
                return None;
            }
            if pat < self.song.pat() {
                return Some(());
            }
            self.ord += 1;
        }
    }

    /// `next_order`
    fn next_order(&mut self, mut last: i32) -> Option<()> {
        self.ord += 1;
        if self.skip_invalid_orders().is_none() {
            // The first sequence starts at order 0
            let entry = 0;
            let rst = self.song.rst;
            if rst > self.song.len || self.order_pattern(rst) >= self.song.pat() || self.ord < entry
            {
                self.ord = entry;
            } else if self.scan.sequence_of(&self.song, rst) == self.sequence {
                self.ord = rst;
            } else {
                self.ord = entry;
            }
            if self.skip_invalid_orders().is_none() {
                self.bad_sequence = true;
                return None;
            }
            self.gvol = self.scan.orders.get(self.ord as usize)?.gvl;
            last = -1;
        }
        self.bad_sequence = false;
        if last != self.ord {
            self.time = self.scan.orders.get(self.ord as usize)?.time;
        }
        self.flow.num_rows = self.order_rows();
        if self.flow.jumpline >= self.flow.num_rows {
            self.flow.jumpline = 0;
        }
        self.row = self.flow.jumpline;
        self.flow.jumpline = 0;
        self.pos = self.ord;
        self.frame = 0;
        if self
            .song
            .has_flow_mode(super::format::flow_mode::PATTERN_RESET)
        {
            self.flow.reset_loops();
        }
        Some(())
    }

    /// `next_row`
    fn next_row(&mut self) -> Option<()> {
        let last = self.ord;
        self.frame = 0;
        self.flow.delay = 0;
        self.flow.loop_param = -1;
        if self.flow.pbreak {
            self.flow.pbreak = false;
            self.flow.loop_dest = -1;
            if self.flow.jump != -1 {
                self.ord = self.flow.jump - 1;
                self.flow.jump = -1;
            }
            self.next_order(last)?;
        } else {
            if self.flow.rowdelay == 0 {
                self.row += 1;
                self.flow.rowdelay_set = 0;
            } else {
                self.flow.rowdelay -= 1;
            }
            if self.flow.loop_dest >= 0 {
                self.row = self.flow.loop_dest;
                self.flow.loop_dest = -1;
            }
            if self.row >= self.flow.num_rows {
                self.next_order(last)?;
            }
        }
        Some(())
    }

    /// `update_from_ord_info`
    fn update_from_order_info(&mut self) {
        let Some(info) = usize::try_from(self.ord)
            .ok()
            .and_then(|ord| self.scan.orders.get(ord))
        else {
            return;
        };
        if info.speed != 0 {
            self.speed = info.speed;
        }
        self.bpm = info.bpm;
        self.gvol = info.gvl;
        self.time = info.time;
    }

    /// `reset_channels`
    fn reset_channels(&mut self) {
        for xc in &mut self.xc {
            *xc = ChannelData {
                ins: -1,
                old_ins: 0,
                key: -1,
                volume: self.song.volbase,
                ..Default::default()
            };
        }
        for (xc, channel) in self
            .xc
            .iter_mut()
            .zip(&self.song.xxc)
            .take(self.virt.num_tracks)
        {
            xc.mastervol = channel.vol;
            xc.pan.val = channel.pan;
            xc.filter.cutoff = 0xff;
            if channel.flg & CHANNEL_SURROUND != 0 {
                xc.pan.surround = 1;
            }
        }
    }

    /// `check_end_of_module`
    fn check_end(&mut self) {
        if self.ord == self.scan.end.ord && self.row == self.scan.end.row {
            if self.flow.end_point == 0 {
                self.loop_count = self.loop_count.wrapping_add(1);
                self.flow.end_point = self.scan.end.num;
            }
            self.flow.end_point -= 1;
        }
    }

    /// `check_delay`: whether the event is one that is read some frames later
    fn check_delay(&mut self, event: &Event, chn: usize) -> bool {
        for (effect, param) in [(event.fxt, event.fxp), (event.f2t, event.f2p)] {
            if ((effect == fx::SPEED && param < 0x20) || effect == fx::S3M_SPEED) && param != 0 {
                self.speed = i32::from(param);
            }
        }
        for (effect, param) in [(event.fxt, event.fxp), (event.f2t, event.f2p)] {
            if effect == fx::EXTENDED && param >> 4 == ex::DELAY && param & 0x0f != 0 {
                let xc = &mut self.xc[chn];
                xc.delay = i32::from(param & 0x0f) + 1;
                xc.delayed_event = *event;
                if event.ins != 0 {
                    xc.delayed_ins = i32::from(event.ins);
                }
                return true;
            }
        }
        false
    }

    /// `read_row`
    fn read_row(&mut self, pattern: i32, row: i32) {
        for chn in 0..self.song.chn {
            let event = self.song.event(pattern, chn, row);
            if self.song.read_event == ReadEvent::Ft2 {
                let xc = &mut self.xc[chn];
                xc.keyoff = 0;
                xc.flags &= !flag::TREMOR;
            }
            if !self.check_delay(&event, chn) {
                if self.flow.rowdelay_set == 0
                    || (self.flow.rowdelay_set & ROWDELAY_FIRST_FRAME != 0
                        && self.flow.rowdelay > 0)
                {
                    self.read_event(&event, chn);
                }
            } else if self.song.read_event == ReadEvent::It {
                self.xc[chn].flags = 0;
            }
        }
    }

    /// `is_first_frame`
    fn is_first_frame(&self) -> bool {
        match self.song.read_event {
            ReadEvent::It | ReadEvent::St3 => self.frame % self.speed.max(1) == 0,
            _ => self.frame == 0,
        }
    }

    /// `get_channel_vol`
    fn channel_volume(&self, chn: usize) -> i32 {
        if chn < self.virt.num_tracks {
            return 100;
        }
        if self.virt.root(chn) < 0 { 0 } else { 100 }
    }

    /// `delayed_keyoff`, which is `FX_KEYOFF` after its frames have passed
    fn key_off_now(&mut self, chn: usize) {
        let ft2 = self.song.read_event == ReadEvent::Ft2;
        if ft2 && self.frame >= self.speed {
            return;
        }
        let has_envelope = ft2
            && self
                .song
                .instrument(self.xc[chn].ins)
                .is_some_and(|i| i.aei.flg & ENVELOPE_ON != 0);
        let xc = &mut self.xc[chn];
        if !ft2 {
            xc.release();
            return;
        }
        if has_envelope {
            xc.release();
        } else {
            xc.volume = 0;
        }
        xc.fade_out();
    }

    /// `update_midi_macro`: the Zxx effects
    fn update_midi_macro(&mut self, chn: usize) {
        let xc = &mut self.xc[chn];
        if !xc.test(flag::MIDI_MACRO) || !self.song.has_quirk(quirk::FILTER) {
            return;
        }
        let m = &mut xc.midi;
        if m.slide > 0.0 {
            m.val += m.slide;
            if m.val > m.target {
                m.val = m.target;
                m.slide = 0.0;
            }
        } else if m.slide < 0.0 {
            m.val += m.slide;
            if m.val < m.target {
                m.val = m.target;
                m.slide = 0.0;
            }
        } else if self.frame != 0 {
            return;
        }
        let value = m.val as i32;
        let midi = self.song.midi.as_deref();
        let text = if value >= 0x80 {
            midi.and_then(|midi| midi.fixed.get(value as usize - 0x80))
        } else {
            usize::try_from(m.active)
                .ok()
                .and_then(|active| midi?.param.get(active))
        };
        let active = m.active;
        let (volume, pan) = (m.finalvol, m.notepan);
        let voice = self.virt.map(chn);
        let mut target = Target {
            cutoff: &mut xc.filter.cutoff,
            resonance: &mut xc.filter.resonance,
        };
        if let Some(text) = text {
            let instrument_volume = self.song.instrument(xc.ins).map_or(0x40, |i| i.vol);
            let velocity = (self.gvol as u32)
                .wrapping_mul(xc.volume as u32)
                .wrapping_mul(xc.mastervol as u32)
                .wrapping_mul(xc.gvl as u32)
                .wrapping_mul(instrument_volume as u32)
                >> 24;
            let values = Values {
                parameter: value,
                key: xc.key,
                channel: chn as i32,
                offset: xc.offset.memory,
                reverse: voice.is_some_and(|v| self.virt.voices[v].is_reversed()) as i32,
                velocity: (velocity as i32).clamp(1, 127),
                volume: (volume >> 3).clamp(1, 127),
                pan: (pan >> 1).clamp(0, 127),
                final_pan: (xc.info_finalpan >> 1).clamp(0, 127),
            };
            midi::execute(text, &values, &mut target);
        } else if midi.is_none() {
            // What the macros of a new Impulse Tracker file do
            if value >= 0x80 {
                if value < 0x90 {
                    target.apply(1, (value - 0x80) << 3);
                }
            } else if active == 0 {
                target.apply(0, value);
            }
        }
    }

    /// `get_envelope` and the two ways in which an envelope goes on
    fn update_envelope(&self, envelope: &Envelope, x: i32, release: bool, key_off: bool) -> i32 {
        let mut x = x;
        if x < 0xffff {
            x = x.wrapping_add(1);
        }
        if x < 0 {
            return -1;
        }
        if envelope.flg & ENVELOPE_ON == 0 || envelope.npt <= 0 {
            return x;
        }
        let point = |i: i32| i32::from(envelope.value(i));
        let has_loop = envelope.flg & ENVELOPE_LOOP != 0;
        let has_sustain = envelope.flg & ENVELOPE_SUS != 0;
        let lps = envelope.lps.wrapping_shl(1);
        let lpe = envelope.lpe.wrapping_shl(1);
        let sus = envelope.sus.wrapping_shl(1);
        if self.song.read_event == ReadEvent::It {
            let sue = envelope.sue.wrapping_shl(1);
            if has_sustain && key_off && x == point(sue) + 1 {
                x = point(sus);
            } else if has_sustain && !release {
                if x == point(sue) + 1 {
                    x = point(sus);
                }
            } else if has_loop && x > point(lpe) {
                x = point(lps);
            }
        } else {
            let mut release = release;
            if has_sustain && x > point(sus) + 1 {
                release = true;
            }
            if has_sustain && !release && x >= point(sus) {
                x = point(sus);
            }
            if has_loop
                && x == point(lpe)
                && !(release && has_sustain && envelope.sus == envelope.lpe)
            {
                x = point(lps);
            }
        }
        x
    }

    /// `ft2_arpeggio` and `arpeggio`
    fn arpeggio(&mut self, chn: usize) -> i32 {
        let speed = self.speed.max(1);
        let frame = self.frame;
        let arpeggio = &mut self.xc[chn].arpeggio;
        let value = if self.song.has_quirk(quirk::FT2BUGS) {
            if (arpeggio.val[1] == 0 && arpeggio.val[2] == 0) || frame == 0 {
                0
            } else {
                // Fast Tracker 2 counts the frames backwards
                match speed - (frame % speed) {
                    16 => 0,
                    i if i > 16 => arpeggio.val[2],
                    i => arpeggio.val[(i % 3) as usize],
                }
            }
        } else {
            usize::try_from(arpeggio.count)
                .ok()
                .and_then(|i| arpeggio.val.get(i))
                .copied()
                .unwrap_or(0)
        };
        arpeggio.count += 1;
        if arpeggio.size != 0 {
            arpeggio.count %= arpeggio.size;
        }
        i32::from(value)
    }

    /// `process_volume`
    fn process_volume(&mut self, chn: usize, act: i32) {
        let first_frame = self.is_first_frame();
        let song = &*self.song;
        let ft2 = song.read_event == ReadEvent::Ft2;
        let Some(instrument) = song.instrument(self.xc[chn].ins) else {
            return;
        };
        let aei = &instrument.aei;
        let envelope_on = aei.flg & ENVELOPE_ON != 0;
        let xc = &mut self.xc[chn];
        let release = xc.is_released(act);

        let mut fade = false;
        if song.has_quirk(quirk::KEYOFF) {
            if release && (!envelope_on || aei.flg & ENVELOPE_LOOP != 0) {
                fade = true;
            }
        } else if !ft2 {
            if !envelope_on && xc.has_note_flag(note_flag::ENV_RELEASE) {
                xc.fadeout = 0;
            }
            if release {
                fade = true;
            }
        }

        if xc.per_flags & flag::VENV_PAUSE == 0 {
            let (v_idx, key_off) = (xc.v_idx, xc.test(flag::KEY_OFF));
            let v_idx = self.update_envelope(aei, v_idx, release, key_off);
            self.xc[chn].v_idx = v_idx;
        }
        let xc = &mut self.xc[chn];
        let vol_envelope = envelope_value(aei, xc.v_idx, 64) as u16;
        if envelope_ended(aei, xc.v_idx) {
            if vol_envelope == 0 {
                xc.note_flags |= note_flag::END;
            }
            xc.note_flags |= note_flag::ENV_END;
        }
        match envelope_fade(aei, xc.v_idx) {
            -1 => xc.note_flags |= note_flag::END,
            0 => {}
            _ => {
                if song.has_quirk(quirk::ENVFADE) {
                    xc.fade_out();
                }
            }
        }
        if xc.has_note_flag(note_flag::FADEOUT) || act == action::FADE {
            fade = true;
        }
        if fade {
            if xc.fadeout > xc.ins_fade {
                xc.fadeout = xc.fadeout.wrapping_sub(xc.ins_fade);
            } else {
                xc.fadeout = 0;
                xc.note_flags |= note_flag::END;
            }
        }
        if xc.has_note_flag(note_flag::END) && chn >= self.virt.num_tracks {
            self.virt.reset_channel(chn);
            return;
        }

        let mut volume = xc.volume;
        if song.read_event == ReadEvent::It {
            volume = volume.wrapping_mul(100 - xc.rvv) / 100;
        }
        if xc.test(flag::TREMOLO) {
            if !first_frame || !song.has_quirk(quirk::PROTRACK) {
                let wave = xc.tremolo.lfo.get(song.read_event, false, &mut self.rng);
                volume = volume.wrapping_add(wave / (1 << 6));
            }
            if !first_frame || song.has_quirk(quirk::VIBALL) {
                xc.tremolo.lfo.update();
            }
        }
        volume = volume.min(song.volbase).max(0);
        volume = volume.wrapping_mul(xc.fadeout) >> 6;
        let scale = i32::from(vol_envelope)
            .wrapping_mul(self.gvol)
            .wrapping_mul(xc.mastervol)
            / song.gvolbase.max(1);
        volume = ((scale.wrapping_mul(volume.wrapping_mul(0x40) / song.volbase.max(1))) as u32
            >> 18) as i32;
        let channel = self.channel_volume(chn);
        volume = volume.wrapping_mul(channel) / 100;
        let song = &*self.song;
        let xc = &mut self.xc[chn];
        if song.has_quirk(quirk::INSVOL) {
            let instrument_volume = song.instrument(xc.ins).map_or(0, |i| i.vol);
            volume = volume.wrapping_mul(instrument_volume).wrapping_mul(xc.gvl) >> 12;
        }

        let tremor = &mut xc.tremor;
        if ft2 {
            if xc.flags & flag::TREMOR != 0 && self.frame != 0 {
                tremor.count &= !TREMOR_SUPPRESS;
                if tremor.count == 0 {
                    tremor.count = tremor.up | TREMOR_ON;
                } else if tremor.count == TREMOR_ON {
                    tremor.count = tremor.down;
                } else {
                    tremor.count = tremor.count.wrapping_sub(1);
                }
            }
            if tremor.count & (TREMOR_ON | TREMOR_SUPPRESS) == 0 {
                volume = 0;
            }
        } else if xc.flags & flag::TREMOR != 0 {
            if tremor.count == 0 {
                tremor.count = tremor.up | TREMOR_ON;
            } else if tremor.count == TREMOR_ON {
                tremor.count = tremor.down;
            }
            tremor.count = tremor.count.wrapping_sub(1);
            if tremor.count & TREMOR_ON == 0 {
                volume = 0;
            }
        }

        xc.midi.finalvol = volume;
        self.virt.set_volume(chn, volume);
    }

    /// `process_frequency`
    fn process_frequency(&mut self, chn: usize, act: i32) {
        let first_frame = self.is_first_frame();
        let ins = self.xc[chn].ins;
        let Some(instrument) = self.song.instrument(ins) else {
            return;
        };
        let xc = &self.xc[chn];
        let mut f_idx = xc.f_idx;
        if xc.per_flags & flag::FENV_PAUSE == 0 {
            let release = xc.is_released(act);
            f_idx = self.update_envelope(&instrument.fei, f_idx, release, xc.test(flag::KEY_OFF));
        }
        let envelope = envelope_value(&instrument.fei, f_idx, 0);
        let is_filter = instrument.fei.flg & ENVELOPE_FLT != 0;

        let song = &*self.song;
        let xc = &mut self.xc[chn];
        xc.f_idx = f_idx;
        let protrack = song.has_quirk(quirk::PROTRACK);
        let wave = xc.insvib.lfo.get(song.read_event, true, &mut self.rng);
        let mut vibrato =
            f64::from(wave) / f64::from(4096i32.wrapping_mul(1i32.wrapping_add(xc.insvib.sweep)));
        xc.insvib.lfo.update();
        if xc.insvib.sweep > 1 {
            xc.insvib.sweep -= 2;
        } else {
            xc.insvib.sweep = 0;
        }
        if xc.either(flag::VIBRATO) {
            if !first_frame || !protrack {
                let shift = if song.has_quirk(quirk::VIBHALF) {
                    10
                } else {
                    9
                };
                let wave = xc.vibrato.lfo.get(song.read_event, true, &mut self.rng);
                let value = f64::from(wave / (1 << shift));
                if song.has_quirk(quirk::VIBINV) {
                    vibrato -= value;
                } else {
                    vibrato += value;
                }
            }
            if !first_frame || song.has_quirk(quirk::VIBALL) {
                xc.vibrato.lfo.update();
            }
        }

        let mut period = xc.period;
        if song.has_quirk(quirk::ST3BUGS) && period < 0.25 {
            self.virt.reset_channel(chn);
        }
        if period < 0.1 {
            period = 0.1;
        }
        let mut arp = self.arpeggio(chn);
        let song = &*self.song;
        let xc = &self.xc[chn];
        let note = xc.note;
        let mut bend = period::period_to_bend(song.period_type, period + vibrato, note);
        if xc.has_note_flag(note_flag::GLISSANDO) && xc.test(flag::TONEPORTA) {
            if bend > 0 {
                bend = bend.wrapping_add(6400) / 12800 * 12800;
            } else if bend < 0 {
                bend = bend.wrapping_sub(6400) / 12800 * 12800;
            }
        }
        if song.has_quirk(quirk::FT2BUGS) && arp != 0 {
            bend = (bend / 12800 * 12800).wrapping_add(xc.finetune.wrapping_mul(100));
            let speed = self.speed.max(1);
            if note.wrapping_add(arp) > 107 && speed - (self.frame % speed) > 0 {
                arp = 108 - note;
            }
        }
        if f_idx >= 0 && !is_filter {
            bend = bend.wrapping_add(envelope.wrapping_mul(128));
        }
        let mut silence = false;
        if arp != 0 {
            bend = bend.wrapping_add(arp.wrapping_mul(100 << 7));
            if protrack {
                if note.wrapping_add(arp) > 83 + 1 {
                    bend = bend.wrapping_sub(12800 * 36);
                } else if note.wrapping_add(arp) > 83 {
                    silence = true;
                }
            }
        }
        if silence {
            self.virt.set_volume(chn, 0);
        }
        let mut last = period::note_to_period_mix(note, bend);
        if song.has_quirk(quirk::ST3BUGS) && last < 16.239270 {
            last = 16.239270;
        }
        if let Some(voice) = self.virt.voice(chn) {
            voice.set_period(last);
        }

        if !song.has_quirk(quirk::FILTER) {
            return;
        }
        let xc = &mut self.xc[chn];
        let cutoff = if f_idx >= 0 && is_filter {
            if envelope < 0xfe {
                xc.filter.envelope = envelope;
            }
            xc.filter.cutoff.wrapping_mul(xc.filter.envelope) >> 8
        } else {
            xc.filter.cutoff
        };
        let resonance = xc.filter.resonance;
        let cutoff = cutoff.min(0xff);
        if cutoff < 0xfe || resonance > 0 || xc.filter.can_disable {
            let (a0, b0, b1) = filter::setup(RATE, cutoff, resonance);
            xc.filter.can_disable = false;
            if let Some(voice) = self.virt.voice(chn) {
                voice.filter.a0 = a0;
                voice.filter.b0 = b0;
                voice.filter.b1 = b1;
                voice.filter.resonance = resonance;
                voice.filter.cutoff = cutoff;
            }
        }
    }

    /// `process_pan`
    fn process_pan(&mut self, chn: usize, act: i32) {
        let first_frame = self.is_first_frame();
        let Some(instrument) = self.song.instrument(self.xc[chn].ins) else {
            return;
        };
        let xc = &self.xc[chn];
        let mut p_idx = xc.p_idx;
        if xc.per_flags & flag::PENV_PAUSE == 0 {
            let release = xc.is_released(act);
            p_idx = self.update_envelope(&instrument.pei, p_idx, release, xc.test(flag::KEY_OFF));
        }
        let envelope = envelope_value(&instrument.pei, p_idx, 32);

        let song = &*self.song;
        let xc = &mut self.xc[chn];
        xc.p_idx = p_idx;
        let mut panbrello = 0;
        if xc.test(flag::PANBRELLO) {
            panbrello = xc.panbrello.lfo.get(song.read_event, false, &mut self.rng) / 512;
            if first_frame {
                xc.panbrello.lfo.update();
            }
        }
        let pan = xc.pan.val.wrapping_add(panbrello);
        xc.midi.notepan = pan.wrapping_add(0x80);
        let side = 128 - xc.pan.val.wrapping_sub(128).wrapping_abs();
        let mut last = pan.wrapping_add((envelope - 32).wrapping_mul(side) / 32);
        if song.read_event == ReadEvent::It {
            last = last.wrapping_add(xc.rpv.wrapping_mul(4));
        }
        last = last.clamp(0, 255);
        let surround = xc.pan.surround != 0;
        last = if surround { 0 } else { last - 0x80 };
        xc.info_finalpan = last + 0x80;
        if let Some(voice) = self.virt.voice(chn) {
            voice.pan = if surround { PAN_SURROUND } else { last };
        }
    }

    /// `update_volume`
    fn update_volume(&mut self, chn: usize) {
        let on_row = self.frame % self.speed.max(1) == 0;
        let first_of_delay =
            self.flow.rowdelay_set == 0 || self.flow.rowdelay_set & ROWDELAY_FIRST_FRAME != 0;
        let xc = &mut self.xc[chn];
        let gvol = &mut self.gvol;
        if !on_row || self.song.has_quirk(quirk::VSALL) {
            if xc.test(flag::GVOL_SLIDE) {
                *gvol = gvol.wrapping_add(xc.gvol.slide);
            }
            if xc.either(flag::VOL_SLIDE) {
                xc.volume = xc.volume.wrapping_add(xc.vol.slide);
            }
            if xc.test(flag::VOL_SLIDE_2) {
                xc.volume = xc.volume.wrapping_add(xc.vol.slide2);
            }
            if xc.test(flag::TRK_VSLIDE) {
                xc.mastervol = xc.mastervol.wrapping_add(xc.trackvol.slide);
            }
        }
        if on_row {
            if xc.test(flag::FINE_VOLS) {
                xc.volume = xc.volume.wrapping_add(xc.vol.fslide);
            }
            if xc.test(flag::FINE_VOLS_2) && first_of_delay {
                xc.volume = xc.volume.wrapping_add(xc.vol.fslide2);
            }
            if xc.test(flag::TRK_FVSLIDE) {
                xc.mastervol = xc.mastervol.wrapping_add(xc.trackvol.fslide);
            }
            if xc.test(flag::GVOL_SLIDE) {
                *gvol = gvol.wrapping_add(xc.gvol.fslide);
            }
        }
        xc.volume = xc.volume.min(self.song.volbase).max(0);
        *gvol = (*gvol).min(self.song.gvolbase).max(0);
        xc.mastervol = xc.mastervol.min(self.song.volbase).max(0);
    }

    /// `update_frequency`
    fn update_frequency(&mut self, chn: usize) {
        let first_frame = self.is_first_frame();
        let song = &*self.song;
        let protrack = song.has_quirk(quirk::PROTRACK);
        let xc = &mut self.xc[chn];
        if !first_frame {
            if xc.either(flag::PITCHBEND) {
                xc.period += f64::from(xc.freq.slide);
                if protrack {
                    xc.porta.target = xc.period;
                }
            }
            if xc.either(flag::TONEPORTA) && xc.porta.target > 0.0 {
                let slide = f64::from(xc.porta.slide);
                let end = if xc.porta.dir > 0 {
                    xc.period += slide;
                    xc.period >= xc.porta.target
                } else {
                    xc.period -= slide;
                    xc.period <= xc.porta.target
                };
                if end {
                    xc.period = xc.porta.target;
                    xc.porta.dir = 0;
                    xc.flags &= !flag::TONEPORTA;
                    xc.per_flags &= !flag::TONEPORTA;
                    if protrack {
                        xc.porta.target = -1.0;
                    }
                }
            }
        }
        if first_frame && xc.test(flag::FINE_BEND) {
            xc.period += xc.freq.fslide;
        }
        match song.period_type {
            PeriodType::Linear => xc.period = xc.period.clamp(0.0, f64::from(0x1e00)),
            PeriodType::ModRange => {
                let low = period::note_to_period(song.period_type, 83, xc.finetune);
                let high = period::note_to_period(song.period_type, 48, xc.finetune);
                if xc.period < low {
                    xc.period = low;
                } else if xc.period > high {
                    xc.period = high;
                }
            }
            PeriodType::Amiga => {}
        }
        if xc.period < 0.25 {
            self.virt.set_volume(chn, 0);
        }
    }

    /// `update_pan`
    fn update_pan(&mut self, chn: usize) {
        let first_frame = self.is_first_frame();
        let xc = &mut self.xc[chn];
        if xc.test(flag::PAN_SLIDE) {
            let slide = if first_frame {
                xc.pan.fslide
            } else {
                xc.pan.slide
            };
            xc.pan.val = xc.pan.val.wrapping_add(slide).clamp(0, 255);
        }
    }

    /// `play_channel`: one frame of a channel
    fn play_channel(&mut self, chn: usize) {
        let first_frame = self.is_first_frame();
        let xc = &mut self.xc[chn];
        if !first_frame && xc.test(flag::TEMPO_SLIDE) {
            self.bpm = self.bpm.wrapping_add(xc.tempo_slide).clamp(0x20, 0xff);
        }
        if xc.delay > 0 {
            xc.delay -= 1;
            if xc.delay == 0 {
                let event = xc.delayed_event;
                self.read_event(&event, chn);
            }
        }
        self.update_midi_macro(chn);
        let Some(act) = self.virt.state(chn) else {
            self.update_volume(chn);
            return;
        };
        let valid = self.song.is_valid_instrument(self.xc[chn].ins);
        if self.frame == 0 && act != action::ACTIVE && (!valid || act == action::CUT) {
            self.virt.reset_channel(chn);
            return;
        }
        if !valid {
            return;
        }

        let xc = &mut self.xc[chn];
        if xc.test(flag::RETRIG) {
            xc.retrig.count = xc.retrig.count.wrapping_sub(1);
            let now = if self.song.has_quirk(quirk::S3MRTG) {
                xc.retrig.count <= 0
            } else {
                xc.retrig.count == 0
            };
            if now {
                if xc.retrig.kind < 0x10 {
                    if let Some(voice) = self.virt.voice(chn) {
                        voice.set_position(0.0, true, &self.song, &mut self.xc);
                    }
                } else {
                    xc.note_flags |= note_flag::END;
                }
                let xc = &mut self.xc[chn];
                let (add, times, by) = retrig_change(xc.retrig.kind);
                xc.volume = xc.volume.wrapping_add(add).wrapping_mul(times) / by;
                xc.retrig.count = xc.retrig.val;
                if xc.retrig.limit > 0 {
                    xc.retrig.limit -= 1;
                    if xc.retrig.limit == 0 {
                        xc.flags &= !flag::RETRIG;
                    }
                }
            }
        }
        let xc = &mut self.xc[chn];
        if xc.keyoff != 0 {
            xc.keyoff -= 1;
            if xc.keyoff == 0 {
                self.key_off_now(chn);
            }
        }
        let release = self.xc[chn].has_note_flag(note_flag::SAMPLE_RELEASE);
        if let Some(voice) = self.virt.voice(chn) {
            voice.release(release, &self.song);
        }

        self.update_volume(chn);
        self.update_frequency(chn);
        self.update_pan(chn);
        self.process_volume(chn, act);
        self.process_frequency(chn, act);
        self.process_pan(chn, act);

        let xc = &mut self.xc[chn];
        if xc.has_note_flag(note_flag::SUSEXIT) {
            xc.note_flags |= note_flag::ENV_RELEASE;
        }
    }

    /// `xmp_play_frame`: the next frame of the song, which the mixer then holds. `None` if the
    /// song has no frame to give.
    pub fn play_frame(&mut self) -> Option<()> {
        if self.song.len <= 0 {
            return None;
        }
        if self.ord != self.pos {
            let start = 0;
            if self.pos == -1 {
                self.pos = start;
            }
            if self.pos == start {
                self.flow.end_point = self.scan.end.num;
            }
            if self.pos > self.scan.end.ord {
                self.flow.end_point = 0;
            }
            self.flow.jump = -1;
            self.ord = self.pos - 1;
            if self.ord < start {
                self.ord = start - 1;
            }
            self.next_order(-1)?;
            self.update_from_order_info();
            self.virt.reset();
            self.reset_channels();
        } else {
            if self.bad_sequence {
                return None;
            }
            self.frame = self.frame.wrapping_add(1);
            if self.frame >= self.speed.wrapping_mul(1i32.wrapping_add(self.flow.delay)) {
                // Protracker stays at a row that is both delayed and broken off
                if self.song.has_quirk(quirk::PROTRACK) && self.flow.delay != 0 && self.flow.pbreak
                {
                    self.next_row()?;
                    self.check_end();
                }
                self.next_row()?;
            }
        }
        for xc in self.xc.iter_mut().take(self.song.chn) {
            xc.flags &= !flag::KEY_OFF;
        }
        if self.frame == 0 {
            self.check_end();
            self.read_row(self.order_pattern(self.ord), self.row);
        }
        for chn in 0..self.xc.len() {
            self.play_channel(chn);
        }
        self.flow.rowdelay_set &= !ROWDELAY_FIRST_FRAME;
        if self.bpm != 0 {
            self.time += self.song.time_factor * self.song.rrate / f64::from(self.bpm);
        }
        self.mixer
            .render(&mut self.song, &mut self.virt, &mut self.xc, self.bpm);
        Some(())
    }
}

/// `rval`: what each kind of multi retrig does to the volume: add, then times, then by
fn retrig_change(kind: i32) -> (i32, i32, i32) {
    match kind {
        1 => (-1, 1, 1),
        2 => (-2, 1, 1),
        3 => (-4, 1, 1),
        4 => (-8, 1, 1),
        5 => (-16, 1, 1),
        6 => (0, 2, 3),
        7 => (0, 1, 2),
        9 => (1, 1, 1),
        10 => (2, 1, 1),
        11 => (4, 1, 1),
        12 => (8, 1, 1),
        13 => (16, 1, 1),
        14 => (0, 3, 2),
        15 => (0, 2, 1),
        // A note cut
        16 => (0, 0, 1),
        _ => (0, 1, 1),
    }
}

/// `check_envelope_end`
fn envelope_ended(envelope: &Envelope, x: i32) -> bool {
    if envelope.flg & ENVELOPE_ON == 0 || envelope.npt <= 0 {
        return false;
    }
    let last = (envelope.npt - 1).wrapping_mul(2);
    (x >= i32::from(envelope.value(last)) || last == 0) && envelope.flg & ENVELOPE_LOOP == 0
}

/// `check_envelope_fade`: -1 the note ends, 1 it starts to fade
fn envelope_fade(envelope: &Envelope, x: i32) -> i32 {
    if envelope.flg & ENVELOPE_ON == 0 {
        return 0;
    }
    let last = (envelope.npt - 1).wrapping_mul(2);
    if x > i32::from(envelope.value(last)) {
        if envelope.value(last.wrapping_add(1)) == 0 {
            -1
        } else {
            1
        }
    } else {
        0
    }
}

/// `get_envelope`
fn envelope_value(envelope: &Envelope, x: i32, default: i32) -> i32 {
    if x < 0 || envelope.flg & ENVELOPE_ON == 0 || envelope.npt <= 0 {
        return default;
    }
    let point = |i: i32| i32::from(envelope.value(i));
    let mut i = (envelope.npt - 1).wrapping_mul(2).min(64);
    let mut x1 = point(i);
    if x >= x1 || i == 0 {
        return point(i + 1);
    }
    loop {
        i -= 2;
        x1 = point(i);
        if i <= 0 || x1 <= x {
            break;
        }
    }
    let (y1, x2, y2) = (point(i + 1), point(i + 2), point(i + 3));
    if x < x1 || x2 < x1 {
        return y1;
    }
    if x2 == x1 {
        y2
    } else {
        (y2 - y1).wrapping_mul(x - x1) / (x2 - x1) + y1
    }
}
