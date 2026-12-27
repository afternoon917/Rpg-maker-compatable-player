//! `src/read_event.c`: what a new event of a row does. The four kinds of tracker differ in
//! many small things.

use super::effects::{ex, fx};
use super::format::{
    ENVELOPE_CARRY, ENVELOPE_LOOP, ENVELOPE_ON, ENVELOPE_SUS, Envelope, Event, KEY_CUT, KEY_FADE,
    KEY_OFF, KeyMap, NNA_CONT, NNA_CUT, ReadEvent, SubInstrument, quirk,
};
use super::period;
use super::player::{ChannelData, Player, TREMOR_SUPPRESS, flag, note_flag};
use super::virt::Patch;

/// Notes of Fast Tracker 2, counted from its lowest
const FT2_NOTE_BN1: i32 = 11;
const FT2_NOTE_C0: i32 = 12;
const FT2_NOTE_AS9: i32 = 130;

/// `IS_VALID_NOTE`
fn is_note(note: i32) -> bool {
    (0..121).contains(&note)
}

fn is_toneporta(event: &Event) -> bool {
    [event.fxt, event.f2t]
        .iter()
        .any(|&effect| effect == fx::TONEPORTA || effect == fx::TONE_VSLIDE)
}

/// `sustain_check`: the envelope waits at its sustain point
fn is_at_sustain(envelope: Option<&Envelope>, x: i32) -> bool {
    envelope.is_some_and(|e| {
        e.flg & ENVELOPE_ON != 0
            && e.flg & ENVELOPE_SUS != 0
            && e.flg & ENVELOPE_LOOP == 0
            && x == i32::from(e.value(e.sus.wrapping_shl(1)))
    })
}

impl ChannelData {
    /// `set_channel_volume`
    fn set_volume(&mut self, volume: i32) {
        if volume >= 0 {
            self.volume = volume;
            self.flags |= flag::NEW_VOL;
        }
    }

    /// `set_channel_pan`
    fn set_pan(&mut self, pan: i32) {
        if pan >= 0 {
            self.pan.val = pan;
            self.pan.surround = 0;
        }
    }
}

impl Player {
    /// `libxmp_read_event`
    pub fn read_event(&mut self, event: &Event, chn: usize) {
        if chn >= self.song.chn {
            return;
        }
        let xc = &mut self.xc[chn];
        if event.ins != 0 {
            xc.old_ins = i32::from(event.ins);
        }
        if xc.has_note_flag(note_flag::SAMPLE_END) {
            xc.note_flags |= note_flag::END;
        }
        match self.song.read_event {
            ReadEvent::Mod => self.read_mod(event, chn),
            ReadEvent::Ft2 => self.read_ft2(event, chn),
            ReadEvent::St3 => self.read_st3(event, chn),
            ReadEvent::It => self.read_it(event, chn),
        }
    }

    /// `get_subinstrument`
    fn sub_instrument(&self, ins: i32, key: i32) -> Option<SubInstrument> {
        if !self.song.is_valid_instrument(ins) {
            return None;
        }
        let instrument = self.song.instrument(ins)?;
        let number = if is_note(key) {
            let mapped = i32::from(instrument.map.get(key as usize)?.ins);
            if mapped == 0xff || mapped >= instrument.nsm {
                return None;
            }
            mapped
        } else {
            0
        };
        instrument.sub.get(number as usize).copied()
    }

    /// What the instrument says about a key
    fn key_map(&self, ins: i32, key: i32) -> KeyMap {
        let entry = self
            .song
            .instrument(ins)
            .and_then(|i| i.map.get(usize::try_from(key).ok()?));
        entry.copied().unwrap_or_default()
    }

    fn release_of(&self, ins: i32) -> i32 {
        self.song.instrument(ins).map_or(0, |i| i.rls)
    }

    /// `set_patch`: a sample starts, without new note actions
    fn start_sample(&mut self, chn: usize, ins: i32, smp: i32, note: i32) {
        let patch = Patch {
            ins,
            smp,
            note,
            ..Default::default()
        };
        self.virt.set_patch(chn, patch, &self.song, &mut self.xc);
    }

    fn set_position(&mut self, chn: usize, position: i32) {
        if let Some(voice) = self.virt.voice(chn) {
            voice.set_position(f64::from(position), true, &self.song, &mut self.xc);
        }
    }

    /// `reset_envelopes`
    fn reset_envelopes(&mut self, chn: usize) {
        let valid = self.song.is_valid_instrument(self.xc[chn].ins);
        let xc = &mut self.xc[chn];
        if valid {
            xc.note_flags &= !note_flag::ENV_END;
            xc.v_idx = -1;
            xc.p_idx = -1;
            xc.f_idx = -1;
        }
    }

    /// `reset_envelopes_carry`: envelopes that carry go on where they were
    fn reset_envelopes_carry(&mut self, chn: usize) {
        let xc = &mut self.xc[chn];
        if !self.song.is_valid_instrument(xc.ins) {
            return;
        }
        xc.note_flags &= !note_flag::ENV_END;
        let Some(instrument) = self.song.instrument(xc.ins) else {
            return;
        };
        if instrument.aei.flg & ENVELOPE_CARRY == 0 {
            xc.v_idx = -1;
        }
        if instrument.pei.flg & ENVELOPE_CARRY == 0 {
            xc.p_idx = -1;
        }
        if instrument.fei.flg & ENVELOPE_CARRY == 0 {
            xc.f_idx = -1;
        }
    }

    /// `set_effect_defaults`
    fn set_defaults(&mut self, chn: usize, note: i32, sub: Option<&SubInstrument>, porta: bool) {
        let xc = &mut self.xc[chn];
        if let Some(sub) = sub
            && note >= 0
        {
            if !self.song.has_quirk(quirk::PROTRACK) {
                xc.finetune = sub.fin;
            }
            xc.gvl = sub.gvl;
            if sub.ifc & 0x80 != 0 {
                xc.filter.cutoff = (sub.ifc - 0x80) * 2;
            }
            xc.filter.envelope = 0x100;
            if sub.ifr & 0x80 != 0 {
                xc.filter.resonance = (sub.ifr - 0x80) * 2;
            }
            xc.filter.can_disable = !porta;
            xc.insvib.lfo.depth = sub.vde;
            xc.insvib.lfo.rate = sub.vra.wrapping_add(2) >> 2;
            xc.insvib.lfo.kind = sub.vwf;
            xc.insvib.sweep = sub.vsw;
            xc.vibrato.lfo.phase = 0;
            xc.tremolo.lfo.phase = 0;
        }
        xc.delay = 0;
        xc.tremor.up = 0;
        xc.tremor.down = 0;
        xc.arpeggio.val[0] = 0;
        xc.arpeggio.count = 0;
        xc.arpeggio.size = 1;
        if porta {
            xc.porta.slide = 0;
        }
    }

    /// `set_period`
    fn set_period(&mut self, chn: usize, note: i32, sub: Option<&SubInstrument>, porta: bool) {
        let protrack = self.song.has_quirk(quirk::PROTRACK);
        if (sub.is_none() && !protrack) || note < 0 {
            return;
        }
        let xc = &mut self.xc[chn];
        let period = period::note_to_period(self.song.period_type, note, xc.finetune);
        if !protrack || (note > 0 && porta) {
            xc.porta.target = period;
        }
        if xc.period < 1.0 || !porta {
            xc.period = period;
        }
    }

    /// `set_period_ft2`
    fn set_period_ft2(
        &mut self,
        chn: usize,
        key: i32,
        note: i32,
        sub: Option<&SubInstrument>,
        porta: bool,
    ) {
        let kind = self.song.period_type;
        if is_note(key - 1) && porta {
            let mut n = key - 1;
            if let Some(sub) = sub {
                let map = self.key_map(self.xc[chn].ins, key - 1);
                n = n.wrapping_add(i32::from(map.xpo)).wrapping_add(sub.xpo);
            }
            let xc = &mut self.xc[chn];
            xc.porta.target = period::note_to_period(kind, n, xc.finetune);
        }
        let xc = &mut self.xc[chn];
        if sub.is_some() && note >= 0 && (xc.period < 1.0 || !porta) {
            xc.period = period::note_to_period(kind, note, xc.finetune);
        }
    }

    /// `read_event_mod`: Protracker
    fn read_mod(&mut self, e: &Event, chn: usize) {
        let protrack = self.song.has_quirk(quirk::PROTRACK);
        let porta = is_toneporta(e);
        let is_retrig = [(e.fxt, e.fxp), (e.f2t, e.f2p)]
            .iter()
            .any(|&(effect, p)| effect == fx::EXTENDED && p >> 4 == ex::RETRIG && p & 0x0f != 0);
        let mut note = -1;
        let mut sub = None;
        let mut invalid_ins = false;
        let mut swap = false;
        let xc = &mut self.xc[chn];
        xc.flags = 0;

        if is_note(i32::from(e.note) - 1) && !porta {
            xc.key = i32::from(e.note) - 1;
        }
        if e.ins != 0 {
            let ins = i32::from(e.ins) - 1;
            xc.flags |= flag::NEW_INS;
            xc.fadeout = 0x10000;
            xc.per_flags = 0;
            xc.offset.val = 0;
            xc.note_flags &= !(note_flag::RELEASE | note_flag::FADEOUT);
            let key = xc.key;
            if self.song.is_valid_instrument(ins) {
                sub = self.sub_instrument(ins, key);
                let release = self.release_of(ins);
                let xc = &mut self.xc[chn];
                if let Some(sub) = sub {
                    swap = true;
                    if protrack {
                        xc.finetune = sub.fin;
                        xc.ins = ins;
                    }
                    if e.note != KEY_OFF {
                        xc.set_volume(sub.vol);
                        xc.set_pan(sub.pan);
                    }
                }
                if !porta {
                    xc.ins = ins;
                    xc.ins_fade = release;
                }
            } else {
                invalid_ins = true;
                // Protracker changes to the empty sample at the end of the loop
                if !protrack || is_retrig {
                    self.virt.reset_channel(chn);
                } else {
                    self.virt
                        .queue_patch(chn, -1, -1, 0, &self.song, &mut self.xc);
                }
            }
        }

        if e.note != 0 {
            let xc = &mut self.xc[chn];
            xc.flags |= flag::NEW_NOTE;
            xc.per_flags &= !flag::VOL_SLIDE;
            if e.note == KEY_OFF {
                xc.release();
            } else if !porta && is_note(i32::from(e.note) - 1) {
                xc.note_flags &= !note_flag::END;
                let (ins, key) = (xc.ins, xc.key);
                sub = self.sub_instrument(ins, key);
                if let Some(sub) = sub {
                    let xpo = i32::from(self.key_map(ins, key).xpo);
                    note = key.wrapping_add(sub.xpo).wrapping_add(xpo);
                    let smp = if invalid_ins || !self.song.is_valid_sample(sub.sid) {
                        -1
                    } else {
                        sub.sid
                    };
                    if smp >= 0 {
                        self.start_sample(chn, ins, smp, note);
                        swap = false;
                        self.xc[chn].smp = smp;
                    }
                } else {
                    let xc = &mut self.xc[chn];
                    xc.flags = 0;
                    note = xc.key;
                }
            }
            if note >= 0 {
                let xc = &mut self.xc[chn];
                xc.note = note;
                xc.note_flags |= note_flag::SET;
            }
        }

        // Protracker: a new instrument without a note starts at the end of the loop
        if swap
            && let Some(sub) = sub
            && protrack
            && self.xc[chn].has_note_flag(note_flag::SET)
        {
            let smp = if self.song.is_valid_sample(sub.sid) {
                sub.sid
            } else {
                -1
            };
            let note = self.xc[chn].note;
            let ins = i32::from(e.ins) - 1;
            self.virt
                .queue_patch(chn, ins, smp, note, &self.song, &mut self.xc);
            self.xc[chn].smp = sub.sid;
        }

        let sub = self.sub_instrument(self.xc[chn].ins, self.xc[chn].key);
        self.set_defaults(chn, note, sub.as_ref(), porta);
        if e.ins != 0 && sub.is_some() {
            self.reset_envelopes(chn);
        }
        let xc = &mut self.xc[chn];
        xc.set_volume(i32::from(e.vol) - 1);
        if e.vol != 0 {
            xc.per_flags &= !flag::VOL_SLIDE;
        }
        self.process_effect(chn, e, 1);
        self.process_effect(chn, e, 0);
        self.set_period(chn, note, sub.as_ref(), porta);

        if sub.is_none() {
            return;
        }
        if note >= 0 && !invalid_ins {
            self.set_position(chn, self.xc[chn].offset.val);
        } else if swap && is_retrig && protrack {
            self.set_position(chn, 0);
        }
        let xc = &mut self.xc[chn];
        if xc.test(flag::OFFSET) {
            if protrack {
                xc.offset.val = xc.offset.val.wrapping_add(xc.offset.val2);
            }
            xc.flags &= !flag::OFFSET;
        }
    }

    /// `read_event_ft2`: Fast Tracker 2
    fn read_ft2(&mut self, e: &Event, chn: usize) {
        // A delay as long as the row or longer: nothing happens
        if self.frame >= self.speed {
            return;
        }
        let ft2_bugs = self.song.has_quirk(quirk::FT2BUGS);
        let mut ev = *e;
        let xc = &mut self.xc[chn];
        xc.flags = 0;
        let mut note = -1;
        let mut key = i32::from(ev.note);
        let mut porta = false;
        let mut is_delayed = false;

        if ev.fxt == fx::EXTENDED && ev.fxp >> 4 == ex::DELAY && ev.fxp & 0x0f != 0 {
            if key == 0 {
                key = if xc.key_memory != 0 {
                    xc.key_memory
                } else {
                    xc.key.wrapping_add(1)
                };
            }
            if ft2_bugs && key == i32::from(KEY_OFF) && ev.ins == 0 && ev.f2t == fx::SETPAN {
                ev.f2t = 0;
                ev.f2p = 0;
            }
            is_delayed = true;
        }
        if is_toneporta(&ev) {
            porta = true;
            // Two tone portamentos: the speed of the volume column counts
            if ft2_bugs
                && ev.fxt == fx::TONEPORTA
                && (ev.f2t == fx::TONEPORTA || ev.f2t == fx::TONE_VSLIDE)
            {
                ev.fxp = 0;
            }
        }
        // K00 is a key off
        if ev.fxt == fx::KEYOFF && ev.fxp == 0 {
            ev.fxt = 0;
            if !porta {
                key = i32::from(KEY_OFF);
            }
        }
        if ev.ins != 0 {
            xc.flags |= flag::NEW_INS;
            xc.per_flags = 0;
        }

        if is_note(key - 1) && !porta {
            let ins = if ev.ins != 0 {
                i32::from(ev.ins)
            } else {
                xc.old_ins
            };
            let mut smp = -1;
            let mut n = key - 1;
            xc.key_memory = key;
            let valid = self.song.is_valid_instrument(ins - 1);
            if valid && let Some(sub) = self.sub_instrument(ins - 1, key - 1) {
                n = n
                    .wrapping_add(i32::from(self.key_map(ins - 1, key - 1).xpo))
                    .wrapping_add(sub.xpo);
                smp = sub.sid;
            }
            let release = if valid {
                self.release_of(ins - 1)
            } else {
                0x80 << 1
            };
            let smp = if self.song.is_valid_sample(smp) {
                smp
            } else {
                -1
            };
            let xc = &mut self.xc[chn];
            if ev.ins != 0 {
                xc.ins_fade = release;
            }
            // Notes outside of the range do not count; the lowest one does not sound
            if (FT2_NOTE_BN1..=FT2_NOTE_AS9).contains(&n) {
                if n >= FT2_NOTE_C0 {
                    xc.note = n;
                }
                xc.key = key - 1;
                xc.ins = if valid { ins - 1 } else { -1 };
                xc.smp = smp;
            } else {
                key = 0;
            }
        }

        let sub = self.sub_instrument(self.xc[chn].ins, self.xc[chn].key);
        let xc = &mut self.xc[chn];
        if key != 0 {
            xc.flags |= flag::NEW_NOTE;
        }
        if is_note(key - 1) && !porta {
            xc.note_flags &= !note_flag::END;
            let (ins, smp, to) = (xc.ins, xc.smp, xc.note);
            self.start_sample(chn, ins, smp, to);
            note = to;
        }

        if key == i32::from(KEY_OFF) {
            let xc = &mut self.xc[chn];
            let envelope = self.song.instrument(xc.ins).map(|i| &i.aei);
            let envelope = envelope.filter(|_| self.song.is_valid_instrument(xc.ins));
            if envelope.is_some_and(|e| e.flg & ENVELOPE_ON != 0) {
                if is_at_sustain(envelope, xc.v_idx) {
                    xc.note_flags |= note_flag::SUSEXIT;
                } else {
                    xc.release();
                }
            } else {
                xc.set_volume(0);
            }
            xc.fade_out();
        }
        if (ev.ins != 0 && key != i32::from(KEY_OFF)) || is_delayed {
            let xc = &mut self.xc[chn];
            xc.fadeout = 0x10000;
            xc.note_flags &= !(note_flag::FADEOUT | note_flag::RELEASE | note_flag::SUSEXIT);
            if sub.is_some() {
                self.reset_envelopes(chn);
            }
            self.xc[chn].tremor.count = TREMOR_SUPPRESS;
        }

        self.set_defaults(chn, note, sub.as_ref(), porta);
        let xc = &mut self.xc[chn];
        if ev.ins != 0 {
            xc.set_volume(sub.map_or(0, |s| s.vol));
            xc.set_pan(sub.map_or(0x80, |s| s.pan));
        }
        xc.set_volume(i32::from(ev.vol) - 1);
        xc.offset.val = 0;
        self.process_effect(chn, &ev, 1);
        self.process_effect(chn, &ev, 0);
        self.set_period_ft2(chn, key, note, sub.as_ref(), porta);

        let xc = &mut self.xc[chn];
        if xc.test(flag::NEW_VOL) {
            xc.tremor.count |= TREMOR_SUPPRESS;
        }
        if note >= 0 {
            if ft2_bugs && xc.test(flag::OFFSET) {
                xc.offset.memory = (xc.offset.val & 0xff00) >> 8;
                let outside = !self.song.is_valid_sample(xc.smp)
                    || self
                        .song
                        .sample(xc.smp)
                        .is_some_and(|s| xc.offset.val >= s.len);
                if outside {
                    self.virt.reset_channel(chn);
                }
            }
            self.set_position(chn, self.xc[chn].offset.val);
        }
    }

    /// `read_event_st3`: Scream Tracker 3
    fn read_st3(&mut self, e: &Event, chn: usize) {
        let mut note = -1;
        let mut not_same_ins = false;
        let mut porta = is_toneporta(e);
        let ins = i32::from(e.ins) - 1;
        let has_voice = self.virt.map(chn).is_some();
        let xc = &mut self.xc[chn];
        xc.flags = 0;
        if !has_voice && xc.ins != ins {
            porta = false;
        }
        if is_note(i32::from(e.note) - 1) && !porta {
            xc.key = i32::from(e.note) - 1;
        }

        if e.ins != 0 {
            xc.flags |= flag::NEW_INS;
            xc.fadeout = 0x10000;
            xc.per_flags = 0;
            xc.offset.val = 0;
            xc.note_flags &= !(note_flag::RELEASE | note_flag::FADEOUT);
            if self.song.is_valid_instrument(ins) {
                if xc.ins != ins {
                    not_same_ins = true;
                    if !porta {
                        xc.ins = ins;
                        xc.ins_fade = self.song.instrument(ins).map_or(0, |i| i.rls);
                    }
                }
                let key = xc.key;
                let sub = self.sub_instrument(ins, key);
                if let Some(sub) = sub
                    && e.note != KEY_OFF
                {
                    let xc = &mut self.xc[chn];
                    xc.set_volume(sub.vol);
                    xc.set_pan(sub.pan);
                }
            } else {
                xc.flags = 0;
            }
        }

        if e.note != 0 {
            let xc = &mut self.xc[chn];
            xc.flags |= flag::NEW_NOTE;
            if e.note == KEY_OFF {
                xc.release();
            } else if porta {
                if not_same_ins {
                    xc.offset.val = 0;
                }
            } else if is_note(i32::from(e.note) - 1) {
                xc.note_flags &= !note_flag::END;
                let (ins, key) = (xc.ins, xc.key);
                if let Some(sub) = self.sub_instrument(ins, key) {
                    let xpo = i32::from(self.key_map(ins, key).xpo);
                    note = key.wrapping_add(sub.xpo).wrapping_add(xpo);
                    if self.song.is_valid_sample(sub.sid) {
                        self.start_sample(chn, ins, sub.sid, note);
                        self.xc[chn].smp = sub.sid;
                    }
                } else {
                    self.xc[chn].flags = 0;
                }
            }
        }

        let sub = self.sub_instrument(self.xc[chn].ins, self.xc[chn].key);
        self.set_defaults(chn, note, sub.as_ref(), porta);
        if e.ins != 0 && sub.is_some() {
            self.reset_envelopes(chn);
        }
        self.xc[chn].set_volume(i32::from(e.vol) - 1);
        self.process_effect(chn, e, 1);
        self.process_effect(chn, e, 0);
        self.set_period(chn, note, sub.as_ref(), porta);

        if sub.is_none() {
            return;
        }
        if note >= 0 {
            self.xc[chn].note = note;
            self.set_position(chn, self.xc[chn].offset.val);
        }
        let xc = &mut self.xc[chn];
        if self.song.has_quirk(quirk::ST3BUGS) && xc.test(flag::NEW_VOL) {
            xc.volume = xc.volume.wrapping_mul(self.gvol) / self.song.volbase.max(1);
        }
    }

    /// `check_invalid_sample`
    fn is_invalid_key(&self, ins: i32, key: i32) -> bool {
        if ins >= self.song.instruments.len() as i32 {
            return false;
        }
        let smp = i32::from(self.key_map(ins, key).ins);
        smp == 0xff || smp >= self.song.samples.len() as i32
    }

    /// `is_same_sid`
    fn is_same_sample(&self, chn: usize, ins: i32, key: i32) -> bool {
        let new = self.sub_instrument(ins, key);
        let old = self.sub_instrument(self.xc[chn].ins, self.xc[chn].key);
        matches!((new, old), (Some(new), Some(old)) if new.sid == old.sid)
    }

    /// `read_event_it`: Impulse Tracker
    fn read_it(&mut self, e: &Event, chn: usize) {
        let mut ev = *e;
        let xc = &mut self.xc[chn];
        if ev.ins != 0 {
            xc.delayed_ins = 0;
        } else if ev.note != 0 && xc.delayed_ins != 0 {
            ev.ins = xc.delayed_ins as u8;
            xc.delayed_ins = 0;
        }
        xc.flags = 0;
        let mut note = -1;
        let mut key = i32::from(ev.note);
        let mut not_same_ins = false;
        let mut not_same_smp = false;
        let mut invalid_ins = false;
        let mut porta = false;
        let mut is_release = false;
        let mut reset_env = false;
        let mut reset_susloop = false;
        let mut use_ins_vol = false;
        let mut candidate = xc.ins;
        let old_ins = xc.old_ins;
        let sample_mode = !self.song.has_quirk(quirk::VIRTUAL);
        let old_effects = self.song.has_quirk(quirk::ITOLDFX);
        let prenv = self.song.has_quirk(quirk::PRENV);
        let mut toneporta_offset = false;
        let count = self.song.instruments.len() as i32;
        let retrig_ins = old_effects
            && ev.note == KEY_OFF
            && self.song.is_valid_instrument(i32::from(ev.ins) - 1);

        // A note of an instrument that has no sample for it does nothing but choose it
        if ev.ins != 0 {
            if i32::from(ev.ins) <= count && is_note(i32::from(ev.note) - 1) {
                let ins = i32::from(ev.ins) - 1;
                if self.is_invalid_key(ins, i32::from(ev.note) - 1) {
                    candidate = ins;
                    ev = Event::default();
                }
            }
        } else if is_note(i32::from(ev.note) - 1) {
            let ins = old_ins - 1;
            if !self.song.is_valid_instrument(ins) {
                invalid_ins = true;
            } else if self.is_invalid_key(ins, i32::from(ev.note) - 1) {
                ev = Event::default();
            }
        }

        let xc = &mut self.xc[chn];
        if is_toneporta(&ev) {
            porta = true;
        }
        if xc.has_note_flag(note_flag::ENV_RELEASE | note_flag::FADEOUT) {
            is_release = true;
        }
        if xc.period <= 0.0 || xc.has_note_flag(note_flag::END) {
            porta = false;
        }
        if porta && ev.fxt == fx::OFFSET {
            toneporta_offset = true;
            if !prenv {
                xc.note_flags &= !note_flag::ENV_END;
            }
        }

        if ev.ins != 0 {
            let ins = i32::from(ev.ins) - 1;
            let mut set_new_ins = true;
            if is_release && key == 0 {
                if porta {
                    if prenv || self.xc[chn].has_note_flag(note_flag::SET) {
                        porta = false;
                        self.reset_envelopes_carry(chn);
                    }
                } else {
                    self.reset_envelopes_carry(chn);
                }
            }
            if porta && self.xc[chn].ins == ins && !prenv {
                if self.is_same_sample(chn, ins, key - 1) {
                    set_new_ins = !is_release;
                } else {
                    not_same_ins = true;
                    not_same_smp = true;
                }
            }
            let xc = &mut self.xc[chn];
            if set_new_ins {
                xc.flags |= flag::NEW_INS;
                reset_env = true;
            }
            use_ins_vol = true;
            xc.per_flags = 0;
            if self.song.is_valid_instrument(ins) {
                if key == 0 && !xc.has_note_flag(note_flag::KEY_CUT) {
                    if sample_mode && xc.has_note_flag(note_flag::END) {
                        self.set_position(chn, 0);
                    }
                    let xc = &mut self.xc[chn];
                    if xc.ins == ins {
                        xc.flags |= flag::NEW_INS;
                    } else {
                        key = xc.key.wrapping_add(1);
                    }
                    xc.note_flags &= !note_flag::SET;
                }
                if self.xc[chn].ins != ins && (!porta || !prenv) {
                    candidate = ins;
                    if !self.is_same_sample(chn, ins, key - 1) {
                        not_same_ins = true;
                        if porta && let Some(sub) = self.sub_instrument(ins, key) {
                            self.xc[chn].volume = sub.vol;
                            use_ins_vol = false;
                        }
                    }
                }
            } else {
                if sample_mode {
                    xc.volume = 0;
                }
                invalid_ins = true;
                xc.flags = 0;
                use_ins_vol = false;
            }
        }

        if key != 0 {
            let xc = &mut self.xc[chn];
            xc.flags |= flag::NEW_NOTE;
            xc.note_flags |= note_flag::SET;
            if key == i32::from(KEY_FADE) {
                xc.fade_out();
                reset_env = false;
                reset_susloop = false;
                use_ins_vol = false;
            } else if key == i32::from(KEY_CUT) {
                xc.note_flags |= note_flag::END | note_flag::CUT | note_flag::KEY_CUT;
                xc.period = 0.0;
                self.virt.reset_channel(chn);
            } else if key == i32::from(KEY_OFF) {
                let envelope = self.song.instrument(xc.ins).map(|i| &i.aei);
                let envelope = envelope.filter(|_| self.song.is_valid_instrument(xc.ins));
                if is_at_sustain(envelope, xc.v_idx) {
                    xc.note_flags |= note_flag::SUSEXIT;
                } else {
                    xc.release();
                }
                xc.flags |= flag::KEY_OFF;
                reset_env = false;
                reset_susloop = false;
                if ev.ins == 0 {
                    use_ins_vol = false;
                }
            } else if !invalid_ins {
                if !porta {
                    reset_env = true;
                    reset_susloop = true;
                } else if not_same_ins || xc.has_note_flag(note_flag::END) {
                    xc.flags |= flag::NEW_INS;
                    xc.note_flags &=
                        !(note_flag::ENV_RELEASE | note_flag::SUSEXIT | note_flag::FADEOUT);
                } else {
                    if is_note(key - 1) {
                        xc.key_porta = key - 1;
                    }
                    key = 0;
                }
            }
        }

        if is_note(key - 1) && !invalid_ins {
            let xc = &mut self.xc[chn];
            if xc.has_note_flag(note_flag::CUT) {
                use_ins_vol = true;
            }
            key -= 1;
            xc.key = key;
            xc.note_flags &= !note_flag::END;
            if let Some(sub) = self.sub_instrument(candidate, key) {
                let xpo = i32::from(self.key_map(candidate, key).xpo);
                self.xc[chn].delay = 0;
                note = key.wrapping_add(sub.xpo).wrapping_add(xpo);
                let smp = if self.song.is_valid_sample(sub.sid) {
                    sub.sid
                } else {
                    -1
                };
                let mut dct = sub.dct;
                if not_same_smp {
                    self.fix_period(chn, &sub);
                    self.virt.set_nna(chn, NNA_CUT, &self.song);
                    dct = 0;
                }
                let patch = Patch {
                    ins: candidate,
                    smp,
                    note,
                    key,
                    nna: sub.nna,
                    dct,
                    dca: sub.dca,
                };
                let to = self.virt.set_patch(chn, patch, &self.song, &mut self.xc);
                // Random volume and panning
                let volume_range = (sub.rvv & 0xff).min(100);
                let rvv = if volume_range != 0 {
                    self.rng.random(volume_range as u32 + 1) as i32
                } else {
                    0
                };
                self.xc[chn].rvv = rvv;
                let pan_range = ((sub.rvv & 0xff00) >> 8).min(64);
                let rpv = if pan_range != 0 {
                    self.rng.random(pan_range as u32 + 1) as i32 - pan_range / 2
                } else {
                    0
                };
                self.xc[chn].rpv = rpv;
                let Some(to) = to else {
                    return;
                };
                if to != chn && to < self.xc.len() {
                    self.xc[to] = self.xc[chn];
                    self.xc[to].flags = 0;
                }
                if smp >= 0 {
                    self.xc[chn].smp = smp;
                }
            } else {
                self.xc[chn].flags = 0;
                use_ins_vol = false;
            }
        }

        if (porta || retrig_ins) && prenv && ev.ins != 0 {
            self.reset_envelopes_carry(chn);
        }
        if self.song.is_valid_instrument(candidate) {
            if self.xc[chn].ins != candidate {
                self.reset_envelopes(chn);
            }
            let release = self.release_of(candidate);
            let xc = &mut self.xc[chn];
            xc.ins = candidate;
            xc.ins_fade = release;
        }

        if ev.ins != 0 && self.xc[chn].has_note_flag(note_flag::ENV_END) {
            // `check_fadeout`
            let xc = &mut self.xc[chn];
            let faded = self.song.instrument(candidate).is_none_or(|i| {
                i.aei.flg & ENVELOPE_ON == 0
                    || i.aei.flg & ENVELOPE_CARRY == 0
                    || xc.ins_fade == 0
                    || xc.fadeout <= xc.ins_fade
            });
            if !faded {
                reset_env = false;
            } else if self.song.is_valid_instrument(xc.ins) {
                xc.note_flags &= !note_flag::ENV_END;
                xc.v_idx = -1;
            }
        }
        let xc = &mut self.xc[chn];
        if reset_env {
            if ev.note != 0 {
                xc.note_flags &=
                    !(note_flag::ENV_RELEASE | note_flag::SUSEXIT | note_flag::FADEOUT);
            }
            xc.fadeout = 0x10000;
        }
        if reset_susloop && ev.note != 0 {
            xc.note_flags &= !note_flag::SAMPLE_RELEASE;
        }
        if retrig_ins && not_same_ins {
            xc.flags |= flag::NEW_INS;
            self.set_position(chn, 0);
            let xc = &mut self.xc[chn];
            xc.fadeout = 0x10000;
            xc.note_flags &= !(note_flag::RELEASE | note_flag::SUSEXIT | note_flag::FADEOUT);
        }

        let sub = self.sub_instrument(self.xc[chn].ins, self.xc[chn].key);
        self.set_defaults(chn, note, sub.as_ref(), porta);
        if let Some(sub) = sub
            && note >= 0
        {
            self.xc[chn].set_pan(sub.pan);
            if self.xc[chn].has_note_flag(note_flag::CUT) {
                self.reset_envelopes(chn);
            } else if !toneporta_offset || prenv {
                self.reset_envelopes_carry(chn);
            }
            self.xc[chn].note_flags &= !note_flag::CUT;
        }
        let xc = &mut self.xc[chn];
        if ev.vol != 0 && (!xc.has_note_flag(note_flag::CUT) || ev.ins != 0) {
            xc.set_volume(i32::from(ev.vol) - 1);
        }
        xc.offset.val &= !0xffff;
        self.process_effect(chn, &ev, 0);
        self.process_effect(chn, &ev, 1);
        self.set_period(chn, note, sub.as_ref(), porta);

        let Some(sub) = sub else {
            return;
        };
        let xc = &mut self.xc[chn];
        if note >= 0 {
            xc.note = note;
        }
        if note >= 0 || toneporta_offset {
            let inside = self.song.is_valid_sample(xc.smp)
                && self
                    .song
                    .sample(xc.smp)
                    .is_some_and(|s| xc.offset.val < s.len);
            let offset = if xc.test(flag::OFFSET) && (old_effects || inside) {
                xc.offset.val
            } else {
                0
            };
            self.set_position(chn, offset);
        }
        let xc = &mut self.xc[chn];
        if use_ins_vol && !xc.test(flag::NEW_VOL) {
            xc.volume = sub.vol;
        }
    }

    /// `fix_period`
    fn fix_period(&mut self, chn: usize, sub: &SubInstrument) {
        if sub.nna != NNA_CONT {
            return;
        }
        let xc = &self.xc[chn];
        let xpo = i32::from(self.key_map(xc.ins, xc.key_porta).xpo);
        let note = xc.key.wrapping_add(sub.xpo).wrapping_add(xpo);
        let period = period::note_to_period(self.song.period_type, note, xc.finetune);
        self.xc[chn].period = period;
    }
}
