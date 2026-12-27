//! `src/effects.c`: what the two effect columns of an event do to their channel.

use super::flow::{ROWDELAY_FIRST_FRAME, ROWDELAY_ON};
use super::format::{ENVELOPE_SUS, Event, NNA_CONT, NNA_CUT, NNA_FADE, NNA_OFF, ReadEvent, quirk};
use super::period;
use super::player::{Player, flag, note_flag};
use super::virt::action;

/// `FX_*` of `src/effects.h`
pub mod fx {
    pub const ARPEGGIO: u8 = 0x00;
    pub const PORTA_UP: u8 = 0x01;
    pub const PORTA_DN: u8 = 0x02;
    pub const TONEPORTA: u8 = 0x03;
    pub const VIBRATO: u8 = 0x04;
    pub const TONE_VSLIDE: u8 = 0x05;
    pub const VIBRA_VSLIDE: u8 = 0x06;
    pub const TREMOLO: u8 = 0x07;
    pub const SETPAN: u8 = 0x08;
    pub const OFFSET: u8 = 0x09;
    pub const VOLSLIDE: u8 = 0x0a;
    pub const JUMP: u8 = 0x0b;
    pub const VOLSET: u8 = 0x0c;
    pub const BREAK: u8 = 0x0d;
    pub const EXTENDED: u8 = 0x0e;
    pub const SPEED: u8 = 0x0f;
    pub const GLOBALVOL: u8 = 0x10;
    pub const GVOL_SLIDE: u8 = 0x11;
    pub const KEYOFF: u8 = 0x14;
    pub const ENVPOS: u8 = 0x15;
    pub const PANSLIDE: u8 = 0x19;
    pub const MULTI_RETRIG: u8 = 0x1b;
    pub const TREMOR: u8 = 0x1d;
    pub const XF_PORTA: u8 = 0x21;
    pub const TRK_VOL: u8 = 0x80;
    pub const TRK_VSLIDE: u8 = 0x81;
    pub const TRK_FVSLIDE: u8 = 0x82;
    pub const IT_INSTFUNC: u8 = 0x83;
    pub const FLT_CUTOFF: u8 = 0x84;
    pub const FLT_RESN: u8 = 0x85;
    pub const IT_BPM: u8 = 0x87;
    pub const IT_ROWDELAY: u8 = 0x88;
    pub const IT_PANSLIDE: u8 = 0x89;
    pub const PANBRELLO: u8 = 0x8a;
    pub const PANBRELLO_WF: u8 = 0x8b;
    pub const HIOFFSET: u8 = 0x8c;
    pub const SURROUND: u8 = 0x8d;
    pub const IT_BREAK: u8 = 0x8e;
    pub const REVERSE: u8 = 0x8f;
    pub const S3M_SPEED: u8 = 0xa3;
    pub const VOLSLIDE_2: u8 = 0xa4;
    pub const FINETUNE: u8 = 0xa6;
    pub const S3M_BPM: u8 = 0xab;
    pub const FINE_VIBRATO: u8 = 0xac;
    pub const F_VSLIDE_UP: u8 = 0xad;
    pub const F_VSLIDE_DN: u8 = 0xae;
    pub const F_PORTA_UP: u8 = 0xaf;
    pub const F_PORTA_DN: u8 = 0xb0;
    pub const PATT_DELAY: u8 = 0xb3;
    pub const S3M_ARPEGGIO: u8 = 0xb4;
    pub const PANSL_NOMEM: u8 = 0xb5;
    pub const MACRO_SET: u8 = 0xbd;
    pub const MACRO: u8 = 0xbe;
    pub const MACROSMOOTH: u8 = 0xbf;
    pub const VSLIDE_UP_2: u8 = 0xc0;
    pub const VSLIDE_DN_2: u8 = 0xc1;
    pub const F_VSLIDE_UP_2: u8 = 0xc2;
    pub const F_VSLIDE_DN_2: u8 = 0xc3;
}

/// `EX_*`: the extended effects
pub mod ex {
    pub const F_PORTA_UP: u8 = 0x1;
    pub const F_PORTA_DN: u8 = 0x2;
    pub const GLISS: u8 = 0x3;
    pub const VIBRATO_WF: u8 = 0x4;
    pub const FINETUNE: u8 = 0x5;
    pub const PATTERN_LOOP: u8 = 0x6;
    pub const TREMOLO_WF: u8 = 0x7;
    pub const SETPAN: u8 = 0x8;
    pub const RETRIG: u8 = 0x9;
    pub const F_VSLIDE_UP: u8 = 0xa;
    pub const F_VSLIDE_DN: u8 = 0xb;
    pub const CUT: u8 = 0xc;
    pub const DELAY: u8 = 0xd;
    pub const PATT_DELAY: u8 = 0xe;
}

const MIN_BPM: i32 = 20;

/// `EFFECT_MEMORY`: a parameter of 0 means the last one
fn remember(param: &mut i32, memory: &mut i32) {
    if *param == 0 {
        *param = *memory;
    } else {
        *memory = *param;
    }
}

impl Player {
    /// `EFFECT_MEMORY`, where Scream Tracker 3 has one memory for all effects
    fn effect_memory(
        &mut self,
        chn: usize,
        param: &mut i32,
        memory: fn(&mut Player, usize) -> &mut i32,
    ) {
        if self.song.has_quirk(quirk::ST3BUGS) {
            remember(param, &mut self.xc[chn].vol.memory);
        } else {
            remember(param, memory(self, chn));
        }
    }

    /// `do_toneporta`
    fn start_toneporta(&mut self, chn: usize, mut note: i32) {
        let song = &*self.song;
        let xc = &mut self.xc[chn];
        let Some(instrument) = song.instrument(xc.ins) else {
            return;
        };
        let map = |key: i32| {
            usize::try_from(key)
                .ok()
                .and_then(|key| instrument.map.get(key))
        };
        let mut mapped = map(xc.key).map_or(0, |m| i32::from(m.ins));
        if mapped >= instrument.nsm {
            mapped = 0;
        }
        let Some(sub) = usize::try_from(mapped)
            .ok()
            .and_then(|i| instrument.sub.get(i))
        else {
            return;
        };
        if (1..122).contains(&note) {
            note -= 1;
            let xpo = map(xc.key_porta).map_or(0, |m| i32::from(m.xpo));
            xc.porta.target = period::note_to_period(
                song.period_type,
                note.wrapping_add(sub.xpo).wrapping_add(xpo),
                xc.finetune,
            );
        }
        xc.porta.dir = if xc.period < xc.porta.target { 1 } else { -1 };
    }

    /// `libxmp_process_fx`
    pub fn process_effect(&mut self, chn: usize, event: &Event, column: usize) {
        if self.song.read_event != ReadEvent::It {
            self.xc[chn].key_porta = self.xc[chn].key;
        }
        let (fxt, fxp) = if column == 0 {
            (event.fxt, event.fxp)
        } else {
            (event.f2t, event.f2p)
        };
        self.effect(chn, event, column, fxt, i32::from(fxp));
    }

    /// The `switch` of `libxmp_process_fx`. Where the C code jumps to another case, this
    /// calls itself.
    fn effect(&mut self, chn: usize, event: &Event, column: usize, fxt: u8, mut fxp: i32) {
        let quirks = self.song.quirk;
        let has = |q: u32| quirks & q != 0;
        let note = i32::from(event.note);
        let msn = |v: i32| (v >> 4) & 0x0f;
        let lsn = |v: i32| v & 0x0f;
        let xc = &mut self.xc[chn];

        match fxt {
            fx::ARPEGGIO => {
                if !has(quirk::ARPMEM) || fxp != 0 {
                    xc.arpeggio.val[0] = 0;
                    xc.arpeggio.val[1] = msn(fxp) as i8;
                    xc.arpeggio.val[2] = lsn(fxp) as i8;
                    xc.arpeggio.size = 3;
                }
            }
            fx::S3M_ARPEGGIO => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].arpeggio.memory);
                self.effect(chn, event, column, fx::ARPEGGIO, fxp);
            }
            fx::PORTA_UP | fx::PORTA_DN => {
                let up = fxt == fx::PORTA_UP;
                if !up && has(quirk::FT2BUGS) {
                    self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].freq.down_memory);
                } else {
                    self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].freq.memory);
                }
                if has(quirk::FINEFX) && (column == 0 || !has(quirk::ITVPOR)) {
                    match msn(fxp) {
                        0xf => {
                            let to = if up { fx::F_PORTA_UP } else { fx::F_PORTA_DN };
                            return self.effect(chn, event, column, to, lsn(fxp));
                        }
                        0xe => return self.extra_fine_porta(chn, up, lsn(fxp)),
                        _ => {}
                    }
                }
                if fxp != 0 {
                    let xc = &mut self.xc[chn];
                    xc.flags |= flag::PITCHBEND;
                    xc.freq.slide = if up { -fxp } else { fxp };
                    if has(quirk::UNISLD) {
                        xc.porta.memory = fxp;
                    }
                }
            }
            fx::TONEPORTA => {
                remember(&mut fxp, &mut xc.porta.memory);
                if has(quirk::ST3BUGS) && fxp != 0 {
                    xc.vol.memory = fxp;
                }
                if fxp != 0 {
                    if has(quirk::UNISLD) {
                        xc.freq.memory = fxp;
                    }
                    xc.porta.slide = xc.porta.slide.wrapping_add(fxp);
                }
                if has(quirk::IGSTPOR) && note == 0 && xc.porta.dir == 0 {
                    return;
                }
                if !self.song.is_valid_instrument(xc.ins) {
                    return;
                }
                self.start_toneporta(chn, note);
                self.xc[chn].flags |= flag::TONEPORTA;
            }
            fx::VIBRATO | fx::FINE_VIBRATO => {
                remember(&mut fxp, &mut xc.vibrato.memory);
                if has(quirk::ST3BUGS) && fxp != 0 {
                    xc.vol.memory = fxp;
                }
                xc.flags |= flag::VIBRATO;
                let depth = if fxt == fx::VIBRATO {
                    lsn(fxp) << 2
                } else {
                    lsn(fxp)
                };
                xc.vibrato.lfo.set_nonzero(depth, msn(fxp));
            }
            fx::TONE_VSLIDE => {
                let memory = if has(quirk::ST3BUGS) {
                    xc.vol.memory
                } else {
                    xc.porta.memory
                };
                xc.porta.slide = xc.porta.slide.wrapping_add(memory);
                if self.song.is_valid_instrument(xc.ins) {
                    self.start_toneporta(chn, note);
                    self.xc[chn].flags |= flag::TONEPORTA;
                    self.effect(chn, event, column, fx::VOLSLIDE, fxp);
                }
            }
            fx::VIBRA_VSLIDE => {
                xc.flags |= flag::VIBRATO;
                self.effect(chn, event, column, fx::VOLSLIDE, fxp);
            }
            fx::TREMOLO => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].tremolo.memory);
                let xc = &mut self.xc[chn];
                xc.flags |= flag::TREMOLO;
                xc.tremolo.lfo.set_nonzero(lsn(fxp), msn(fxp));
            }
            fx::SETPAN => {
                if !has(quirk::PROTRACK) {
                    xc.pan_effect(fxp);
                }
            }
            fx::OFFSET => {
                if has(quirk::FT2BUGS) {
                    if fxp == 0 {
                        fxp = xc.offset.memory;
                    }
                } else {
                    self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].offset.memory);
                }
                let xc = &mut self.xc[chn];
                xc.flags |= flag::OFFSET;
                if note != 0 {
                    xc.offset.val &= !0xffff;
                    xc.offset.val |= fxp << 8;
                    xc.offset.val2 = fxp << 8;
                }
                if event.ins != 0 {
                    xc.offset.val2 = fxp << 8;
                }
            }
            fx::VOLSLIDE => self.volume_slide(chn, event, column, fxp),
            fx::VOLSLIDE_2 => {
                if fxp != 0 {
                    xc.flags |= flag::VOL_SLIDE_2;
                    let (h, l) = (msn(fxp), lsn(fxp));
                    xc.vol.slide2 = if h != 0 { h } else { -l };
                }
            }
            fx::JUMP => self.flow.pattern_jump(&self.song, fxp),
            fx::VOLSET => {
                xc.flags |= flag::NEW_VOL;
                xc.volume = fxp;
            }
            fx::BREAK => self
                .flow
                .pattern_break(&self.song, 10 * msn(fxp) + lsn(fxp)),
            fx::EXTENDED => {
                if has(quirk::ST3BUGS) {
                    remember(&mut fxp, &mut xc.vol.memory);
                }
                self.extended(chn, event, column, msn(fxp) as u8, lsn(fxp));
            }
            fx::SPEED => {
                let to = if fxp < 0x20 {
                    fx::S3M_SPEED
                } else {
                    fx::S3M_BPM
                };
                // Unlike Sxx, this has no effect memory
                if to == fx::S3M_SPEED {
                    self.set_speed(fxp);
                } else {
                    self.effect(chn, event, column, to, fxp);
                }
            }
            fx::FINETUNE => xc.finetune = fxp - 0x80,
            fx::F_VSLIDE_UP | fx::F_VSLIDE_DN => {
                // Both directions have the same memory
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].fine_vol.up_memory);
                self.fine_volume_slide(chn, if fxt == fx::F_VSLIDE_UP { fxp } else { -fxp });
            }
            fx::F_PORTA_UP | fx::F_PORTA_DN => {
                if fxp != 0 {
                    xc.flags |= flag::FINE_BEND;
                    let slide = f64::from(fxp);
                    xc.freq.fslide = if fxt == fx::F_PORTA_UP { -slide } else { slide };
                }
            }
            fx::PATT_DELAY => self.pattern_delay(fxp),
            fx::S3M_SPEED => {
                if has(quirk::ST3BUGS) {
                    remember(&mut fxp, &mut xc.vol.memory);
                }
                self.set_speed(fxp);
            }
            fx::S3M_BPM => {
                let lowest = (0.5 + self.song.time_factor * f64::from(MIN_BPM) / 10.0) as i32;
                self.bpm = fxp.max(lowest);
            }
            fx::IT_BPM => {
                if msn(fxp) <= 1 {
                    xc.flags |= flag::TEMPO_SLIDE;
                    if msn(fxp) == 1 {
                        xc.tempo_slide = lsn(fxp);
                    } else if lsn(fxp) != 0 {
                        xc.tempo_slide = -lsn(fxp);
                    }
                } else {
                    self.bpm = fxp.max(MIN_BPM);
                }
            }
            fx::IT_ROWDELAY => {
                if self.flow.rowdelay_set == 0 {
                    self.flow.rowdelay = fxp;
                    self.flow.rowdelay_set = ROWDELAY_ON | ROWDELAY_FIRST_FRAME;
                }
            }
            fx::VSLIDE_UP_2 | fx::VSLIDE_DN_2 => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].vol.memory2);
                let xc = &mut self.xc[chn];
                xc.flags |= flag::VOL_SLIDE_2;
                xc.vol.slide2 = if fxt == fx::VSLIDE_UP_2 { fxp } else { -fxp };
            }
            fx::F_VSLIDE_UP_2 | fx::F_VSLIDE_DN_2 => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].vol.memory2);
                let xc = &mut self.xc[chn];
                xc.flags |= flag::FINE_VOLS_2;
                xc.vol.fslide2 = if fxt == fx::F_VSLIDE_UP_2 { fxp } else { -fxp };
            }
            fx::IT_BREAK => self.flow.pattern_break(&self.song, fxp),
            fx::GLOBALVOL => self.gvol = fxp.min(self.song.gvolbase),
            fx::GVOL_SLIDE => {
                if fxp == 0 {
                    fxp = xc.gvol.memory;
                }
                if fxp != 0 {
                    xc.flags |= flag::GVOL_SLIDE;
                    xc.gvol.memory = fxp;
                    let (h, l) = (msn(fxp), lsn(fxp));
                    let fine = has(quirk::FINEFX);
                    (xc.gvol.slide, xc.gvol.fslide) = if fine && l == 0xf && h != 0 {
                        (0, h)
                    } else if fine && h == 0xf && l != 0 {
                        (0, -l)
                    } else {
                        (if h != 0 { h } else { -l }, 0)
                    };
                }
            }
            fx::KEYOFF => xc.keyoff = fxp + 1,
            fx::ENVPOS => {
                // Fast Tracker 2 moves the panning envelope only with a volume sustain
                let pan = !has(quirk::FT2BUGS)
                    || self
                        .song
                        .instrument(xc.ins)
                        .is_some_and(|i| i.aei.flg & ENVELOPE_SUS != 0);
                if pan {
                    xc.p_idx = fxp;
                }
                xc.v_idx = fxp;
                xc.f_idx = fxp;
            }
            fx::PANSLIDE => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].pan.memory);
                let xc = &mut self.xc[chn];
                xc.flags |= flag::PAN_SLIDE;
                xc.pan.slide = lsn(fxp) - msn(fxp);
            }
            fx::PANSL_NOMEM => {
                xc.flags |= flag::PAN_SLIDE;
                xc.pan.slide = lsn(fxp) - msn(fxp);
            }
            fx::IT_PANSLIDE => {
                xc.flags |= flag::PAN_SLIDE;
                if fxp != 0 {
                    (xc.pan.slide, xc.pan.fslide) = if msn(fxp) == 0xf {
                        (0, lsn(fxp))
                    } else if lsn(fxp) == 0xf {
                        (0, -msn(fxp))
                    } else {
                        (lsn(fxp) - msn(fxp), 0)
                    };
                }
            }
            fx::MULTI_RETRIG => {
                if has(quirk::ST3BUGS) {
                    remember(&mut fxp, &mut xc.vol.memory);
                }
                if fxp != 0 {
                    xc.retrig.val = lsn(fxp);
                    xc.retrig.kind = msn(fxp);
                }
                if note != 0 {
                    xc.retrig.count = xc.retrig.val + 1;
                }
                xc.retrig.limit = 0;
                xc.flags |= flag::RETRIG;
            }
            fx::TREMOR => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].tremor.memory);
                let ft2 = self.song.read_event == ReadEvent::Ft2;
                let xc = &mut self.xc[chn];
                xc.tremor.up = msn(fxp) as u8;
                xc.tremor.down = lsn(fxp) as u8;
                if !ft2 {
                    xc.tremor.up = xc.tremor.up.max(1);
                    xc.tremor.down = xc.tremor.down.max(1);
                }
                xc.flags |= flag::TREMOR;
            }
            fx::XF_PORTA => {
                let up = match msn(fxp) {
                    1 => true,
                    2 => false,
                    _ => return,
                };
                let mut param = lsn(fxp);
                if up {
                    self.effect_memory(chn, &mut param, |p, c| {
                        &mut p.xc[c].fine_porta.xf_up_memory
                    });
                } else {
                    self.effect_memory(chn, &mut param, |p, c| {
                        &mut p.xc[c].fine_porta.xf_down_memory
                    });
                }
                self.extra_fine_porta(chn, up, param);
            }
            fx::SURROUND => xc.pan.surround = fxp,
            fx::REVERSE => {
                if let Some(voice) = self.virt.voice(chn) {
                    voice.reverse(fxp != 0);
                }
            }
            fx::TRK_VOL => {
                if fxp <= self.song.volbase {
                    xc.mastervol = fxp;
                }
            }
            fx::TRK_VSLIDE => {
                if fxp == 0 {
                    fxp = xc.trackvol.memory;
                    if fxp == 0 {
                        return;
                    }
                }
                let (h, l) = (msn(fxp), lsn(fxp));
                if has(quirk::FINEFX) {
                    if h == 0xf && l != 0 {
                        xc.trackvol.memory = fxp;
                        return self.effect(chn, event, column, fx::TRK_FVSLIDE, fxp & 0x0f);
                    } else if l == 0xf && h != 0 {
                        xc.trackvol.memory = fxp;
                        return self.effect(chn, event, column, fx::TRK_FVSLIDE, fxp & 0xf0);
                    }
                }
                xc.flags |= flag::TRK_VSLIDE;
                if fxp != 0 {
                    xc.trackvol.memory = fxp;
                    xc.trackvol.slide = if has(quirk::VOLPDN) {
                        if l != 0 { -l } else { h }
                    } else if h != 0 {
                        h
                    } else {
                        -l
                    };
                }
            }
            fx::TRK_FVSLIDE => {
                xc.flags |= flag::TRK_FVSLIDE;
                if fxp != 0 {
                    xc.trackvol.fslide = msn(fxp) - lsn(fxp);
                }
            }
            fx::IT_INSTFUNC => self.instrument_function(chn, fxp),
            fx::FLT_CUTOFF => xc.filter.cutoff = fxp,
            fx::FLT_RESN => xc.filter.resonance = fxp,
            fx::MACRO_SET => xc.midi.active = lsn(fxp),
            fx::MACRO => {
                xc.flags |= flag::MIDI_MACRO;
                xc.midi.val = fxp as f32;
                xc.midi.slide = 0.0;
            }
            fx::MACROSMOOTH => {
                if self.speed != 0 && xc.midi.val < 128.0 {
                    xc.flags |= flag::MIDI_MACRO;
                    xc.midi.target = fxp as f32;
                    xc.midi.slide = (fxp as f32 - xc.midi.val) / self.speed as f32;
                }
            }
            fx::PANBRELLO => {
                xc.flags |= flag::PANBRELLO;
                xc.panbrello.lfo.set_nonzero(lsn(fxp) << 4, msn(fxp));
            }
            fx::PANBRELLO_WF => xc.panbrello.lfo.kind = fxp & 3,
            fx::HIOFFSET => {
                xc.offset.val &= 0xffff;
                xc.offset.val |= fxp << 16;
            }
            _ => {}
        }
    }

    /// The `EX_*` cases of `FX_EXTENDED`
    fn extended(&mut self, chn: usize, event: &Event, column: usize, kind: u8, mut fxp: i32) {
        let has = |p: &Player, q: u32| p.song.has_quirk(q);
        match kind {
            ex::F_PORTA_UP => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].fine_porta.up_memory);
                self.effect(chn, event, column, fx::F_PORTA_UP, fxp);
            }
            ex::F_PORTA_DN => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].fine_porta.down_memory);
                self.effect(chn, event, column, fx::F_PORTA_DN, fxp);
            }
            ex::GLISS => {
                let xc = &mut self.xc[chn];
                if fxp != 0 {
                    xc.note_flags |= note_flag::GLISSANDO;
                } else {
                    xc.note_flags &= !note_flag::GLISSANDO;
                }
            }
            ex::VIBRATO_WF => self.xc[chn].vibrato.lfo.kind = fxp & 3,
            ex::FINETUNE => {
                if !has(self, quirk::FT2BUGS) || event.note > 0 {
                    self.xc[chn].finetune = i32::from((fxp << 4) as i8);
                }
            }
            ex::PATTERN_LOOP => {
                let row = self.row;
                self.flow.pattern_loop(&self.song, chn, row, fxp);
            }
            ex::TREMOLO_WF => self.xc[chn].tremolo.lfo.kind = fxp & 3,
            // Also in a Protracker file, unlike `FX_SETPAN`
            ex::SETPAN => self.xc[chn].pan_effect(fxp << 4),
            ex::RETRIG => {
                let xc = &mut self.xc[chn];
                xc.flags |= flag::RETRIG;
                xc.retrig.val = fxp;
                xc.retrig.count = fxp + 1;
                xc.retrig.kind = 0;
                xc.retrig.limit = 0;
            }
            ex::F_VSLIDE_UP => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].fine_vol.up_memory);
                self.fine_volume_slide(chn, fxp);
            }
            ex::F_VSLIDE_DN => {
                self.effect_memory(chn, &mut fxp, |p, c| &mut p.xc[c].fine_vol.down_memory);
                self.fine_volume_slide(chn, -fxp);
            }
            ex::CUT => {
                let xc = &mut self.xc[chn];
                xc.flags |= flag::RETRIG;
                xc.note_flags |= note_flag::CUT;
                xc.retrig.val = fxp + 1;
                xc.retrig.count = xc.retrig.val;
                xc.retrig.kind = 0x10;
            }
            ex::PATT_DELAY => self.pattern_delay(fxp),
            // The LED filter of the Amiga, the delay of a note and the inverted loop do
            // nothing here
            _ => {}
        }
    }

    fn set_speed(&mut self, speed: i32) {
        if speed != 0 {
            self.speed = speed;
        }
    }

    fn pattern_delay(&mut self, delay: i32) {
        if self.song.read_event != ReadEvent::St3 || self.flow.delay == 0 {
            self.flow.delay = delay;
        }
    }

    fn fine_volume_slide(&mut self, chn: usize, slide: i32) {
        let xc = &mut self.xc[chn];
        xc.flags |= flag::FINE_VOLS;
        xc.vol.fslide = slide;
    }

    fn extra_fine_porta(&mut self, chn: usize, up: bool, param: i32) {
        let xc = &mut self.xc[chn];
        xc.flags |= flag::FINE_BEND;
        let slide = 0.25 * f64::from(param);
        xc.freq.fslide = if up { -slide } else { slide };
    }

    /// `fx_volslide`
    fn volume_slide(&mut self, chn: usize, event: &Event, column: usize, mut fxp: i32) {
        let fine = self.song.has_quirk(quirk::FINEFX);
        let down_first = self.song.has_quirk(quirk::VOLPDN);
        let xc = &mut self.xc[chn];
        if fine {
            let (h, l) = (fxp >> 4, fxp & 0x0f);
            if l == 0xf && h != 0 {
                xc.vol.memory = fxp;
                return self.fine_volume_slide(chn, h);
            } else if h == 0xf && l != 0 {
                xc.vol.memory = fxp;
                return self.fine_volume_slide(chn, -l);
            }
        }
        if fxp == 0 {
            fxp = xc.vol.memory;
            if fxp != 0 {
                return self.effect(chn, event, column, fx::VOLSLIDE, fxp);
            }
        }
        if fxp != 0 {
            xc.flags |= flag::VOL_SLIDE;
            xc.vol.memory = fxp;
            let (h, l) = (fxp >> 4, fxp & 0x0f);
            xc.vol.slide = if down_first {
                if l != 0 { -l } else { h }
            } else if h != 0 {
                h
            } else {
                -l
            };
        }
        if fine && (xc.vol.memory >> 4 == 0xf || xc.vol.memory & 0x0f == 0xf) {
            xc.flags |= flag::FINE_VOLS;
            xc.vol.fslide = xc.vol.slide;
        }
    }

    /// `FX_IT_INSTFUNC`
    fn instrument_function(&mut self, chn: usize, function: i32) {
        let song = &*self.song;
        match function {
            0 => self.virt.past_note(chn, action::CUT, &mut self.xc),
            1 => self.virt.past_note(chn, action::OFF, &mut self.xc),
            2 => self.virt.past_note(chn, action::FADE, &mut self.xc),
            3 => self.virt.set_nna(chn, NNA_CUT, song),
            4 => self.virt.set_nna(chn, NNA_CONT, song),
            5 => self.virt.set_nna(chn, NNA_OFF, song),
            6 => self.virt.set_nna(chn, NNA_FADE, song),
            7 => self.xc[chn].per_flags |= flag::VENV_PAUSE,
            8 => self.xc[chn].per_flags &= !flag::VENV_PAUSE,
            9 => self.xc[chn].per_flags |= flag::PENV_PAUSE,
            0xa => self.xc[chn].per_flags &= !flag::PENV_PAUSE,
            0xb => self.xc[chn].per_flags |= flag::FENV_PAUSE,
            0xc => self.xc[chn].per_flags &= !flag::FENV_PAUSE,
            _ => {}
        }
    }
}
