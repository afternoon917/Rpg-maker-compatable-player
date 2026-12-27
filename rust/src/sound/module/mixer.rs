//! `src/mixer.c`: makes the samples of one frame of the player from its voices.

use super::format::{
    Pcm, ReadEvent, SAMPLE_16BIT, SAMPLE_LOOP, SAMPLE_LOOP_BIDIR, SAMPLE_SLOOP, SAMPLE_SLOOP_BIDIR,
    SAMPLE_STEREO, Sample, Song, quirk,
};
use super::paint::{self, Run};
use super::period;
use super::player::{ChannelData, note_flag};
use super::virt::{FREE, Virt};
use super::wrap::Wraparound;

pub const RATE: i32 = 44100;
/// Frames that the longest tick can have: `total_size / 2`
const MOST_FRAMES: i32 = 24585 / 2;
const C4_PERIOD: f64 = 428.0;
pub const PAN_SURROUND: i32 = 0x8000;

/// `VOICE_*` and `SAMPLE_*` flags of a voice
mod flag {
    pub const RELEASE: u32 = 1 << 0;
    pub const ANTICLICK: u32 = 1 << 1;
    pub const LOOPING: u32 = 1 << 2;
    pub const REVERSE: u32 = 1 << 3;
    pub const BIDIR: u32 = 1 << 4;
    pub const QUEUED: u32 = 1 << 5;
    pub const PAUSED: u32 = 1 << 6;
}

/// The memory of the resonant filter of a voice
#[derive(Clone, Copy, Default)]
pub struct Filter {
    pub r1: i32,
    pub r2: i32,
    pub l1: i32,
    pub l2: i32,
    pub a0: i32,
    pub b0: i32,
    pub b1: i32,
    pub cutoff: i32,
    pub resonance: i32,
}

/// `struct mixer_voice`
#[derive(Clone, Default)]
pub struct Voice {
    pub chn: i32,
    pub root: i32,
    pub pan: i32,
    pub vol: i32,
    period: f64,
    pos: f64,
    pub ins: i32,
    pub smp: i32,
    start: i32,
    end: i32,
    pub act: i32,
    pub key: i32,
    old_vl: i32,
    old_vr: i32,
    /// The last sample that it added to the sum, which fades away when it stops
    sleft: i32,
    sright: i32,
    flags: u32,
    /// It has a sample: `sptr`, and `FLAG_ACTIVE`
    patched: bool,
    active: bool,
    queued: i32,
    pub filter: Filter,
}

impl Voice {
    pub fn free() -> Self {
        Self {
            chn: FREE,
            root: FREE,
            ..Default::default()
        }
    }

    /// `do_virt_resetvoice`: only what is left to fade away stays
    pub fn reset(&mut self) {
        *self = Self {
            sleft: self.sleft,
            sright: self.sright,
            flags: self.flags & flag::ANTICLICK,
            ..Self::free()
        };
    }

    fn anticlick(&mut self) {
        self.flags |= flag::ANTICLICK;
        self.old_vl = 0;
        self.old_vr = 0;
    }

    /// `libxmp_mixer_setvol`
    pub fn set_volume(&mut self, volume: i32) {
        if volume == 0 {
            self.anticlick();
        }
        self.vol = volume;
    }

    /// `libxmp_mixer_setnote`
    pub fn set_note(&mut self, note: i32) {
        self.period = period::note_to_period_mix(note.min(149), 0);
        self.anticlick();
    }

    pub fn set_period(&mut self, period: f64) {
        self.period = period;
    }

    fn has_sustain_loop(&self, sample: &Sample) -> bool {
        sample.flg & SAMPLE_SLOOP != 0 && self.flags & flag::RELEASE == 0
    }

    fn has_loop(&self, sample: &Sample) -> bool {
        sample.flg & SAMPLE_LOOP != 0 || self.has_sustain_loop(sample)
    }

    /// `adjust_voice_end`
    fn adjust_end(&mut self, sample: &Sample) {
        self.flags &= !flag::BIDIR;
        if self.has_sustain_loop(sample) {
            self.start = sample.sus;
            self.end = sample.sue;
            if sample.flg & SAMPLE_SLOOP_BIDIR != 0 {
                self.flags |= flag::BIDIR;
            }
        } else if sample.flg & SAMPLE_LOOP != 0 {
            self.start = sample.lps;
            self.end = sample.lpe;
            if sample.flg & SAMPLE_LOOP_BIDIR != 0 {
                self.flags |= flag::BIDIR;
            }
        } else {
            self.start = 0;
            self.end = sample.len;
        }
    }

    /// `loop_reposition`. True if this was the first end of the sample.
    fn reposition(&mut self, sample: &Sample, bidir_adjust: i32) -> bool {
        let is_first = self.flags & flag::LOOPING == 0;
        self.flags |= flag::LOOPING;
        if is_first {
            self.adjust_end(sample);
        }
        if self.flags & flag::BIDIR == 0 {
            let len = f64::from(self.end.wrapping_sub(self.start));
            if self.flags & flag::REVERSE == 0 {
                self.pos -= len;
            } else {
                self.pos += len;
            }
        } else {
            self.flags ^= flag::REVERSE;
            self.pos = if self.flags & flag::REVERSE != 0 {
                f64::from(self.end.wrapping_mul(2) - bidir_adjust) - self.pos
            } else {
                f64::from(self.start.wrapping_mul(2)) - self.pos
            };
        }
        if self.pos > f64::from(sample.len) + 1.0 {
            self.pos = f64::from(sample.len) + 1.0;
        }
        is_first
    }

    /// `hotswap_sample`
    fn swap_sample(&mut self, smp: i32, song: &Song, xc: &mut [ChannelData]) {
        let (vol, pan) = (self.vol, self.pan);
        self.set_patch(smp, false, song, xc);
        self.flags |= flag::LOOPING;
        self.vol = vol;
        self.pan = pan;
    }

    /// `libxmp_mixer_setpatch`
    pub fn set_patch(&mut self, smp: i32, anticlick: bool, song: &Song, xc: &mut [ChannelData]) {
        self.smp = smp;
        self.vol = 0;
        self.pan = 0;
        self.flags &= !(flag::LOOPING | flag::QUEUED | flag::PAUSED | flag::REVERSE | flag::BIDIR);
        if let Some(xc) = usize::try_from(self.chn).ok().and_then(|c| xc.get_mut(c)) {
            xc.note_flags &= !note_flag::SAMPLE_END;
        }
        self.patched = true;
        self.active = true;
        self.set_position(0.0, anticlick, song, xc);
    }

    /// `libxmp_mixer_queuepatch`
    pub fn queue_patch(&mut self, smp: i32) {
        if smp != self.smp || self.flags & flag::PAUSED != 0 {
            self.queued = smp;
            self.flags |= flag::QUEUED;
        }
    }

    /// `libxmp_mixer_voicepos`
    pub fn set_position(&mut self, pos: f64, anticlick: bool, song: &Song, xc: &mut [ChannelData]) {
        if self.flags & flag::QUEUED != 0 {
            self.flags &= !flag::QUEUED;
            if self.queued < 0 {
                self.flags |= flag::PAUSED;
            } else if self.smp != self.queued {
                self.swap_sample(self.queued, song, xc);
            }
            self.flags |= flag::LOOPING;
        }
        let Some(sample) = song.sample(self.smp) else {
            return;
        };
        self.pos = pos;
        self.adjust_end(sample);
        if self.pos >= f64::from(self.end) {
            self.pos = f64::from(self.end);
            if self.flags & flag::REVERSE == 0 && self.has_loop(sample) {
                let bidir_adjust = i32::from(song.read_event == ReadEvent::It);
                self.reposition(sample, bidir_adjust);
            }
        } else if self.flags & flag::REVERSE != 0 && self.pos <= 0.1 {
            self.pos = f64::from(self.end);
        }
        if anticlick {
            self.anticlick();
        }
    }

    /// `libxmp_mixer_release`: the key is up, or down again
    pub fn release(&mut self, release: bool, song: &Song) {
        if !release {
            self.flags &= !flag::RELEASE;
            return;
        }
        if self.flags & flag::RELEASE == 0
            && let Some(sample) = song.sample(self.smp)
            && self.has_sustain_loop(sample)
            && sample.flg & SAMPLE_LOOP_BIDIR == 0
        {
            self.flags &= !flag::REVERSE;
        }
        self.flags |= flag::RELEASE;
    }

    /// `libxmp_mixer_reverse`
    pub fn reverse(&mut self, reverse: bool) {
        if !self.active {
            return;
        }
        if reverse {
            self.flags |= flag::REVERSE;
        } else {
            self.flags &= !flag::REVERSE;
        }
    }

    pub fn is_reversed(&self) -> bool {
        self.flags & flag::REVERSE != 0
    }

    /// `do_anticlick`: lets the last sample of a voice that stopped fade away in `out`, which
    /// is stereo and has at most `count` frames
    fn fade(&mut self, out: &mut [i32], count: i32, ticksize: i32) {
        let (left, right) = (self.sleft, self.sright);
        self.sleft = 0;
        self.sright = 0;
        if left == 0 && right == 0 {
            return;
        }
        let count = count.min(ticksize >> 3);
        if count <= 0 {
            return;
        }
        let step = (1 << 24) / count;
        let mut level = step * count;
        for frame in out.chunks_exact_mut(2) {
            level -= step;
            if level <= 0 {
                break;
            }
            let root = (level >> 8) as u32;
            let square = i64::from(root.wrapping_mul(root));
            frame[0] = frame[0].wrapping_add((square.wrapping_mul(i64::from(left)) >> 32) as i32);
            frame[1] = frame[1].wrapping_add((square.wrapping_mul(i64::from(right)) >> 32) as i32);
        }
    }
}

/// `struct mixer_data`
pub struct Mixer {
    /// Frames of the current tick
    ticksize: i32,
    sum: Vec<i32>,
    /// The samples of the current tick, stereo
    out: Vec<i16>,
}

impl Mixer {
    pub fn new() -> Self {
        let size = MOST_FRAMES as usize * 2;
        Self {
            ticksize: 0,
            sum: vec![0; size],
            out: vec![0; size],
        }
    }

    pub fn frame(&self) -> &[i16] {
        &self.out[..self.ticksize as usize * 2]
    }

    /// `libxmp_mixer_prepare`
    fn prepare(&mut self, song: &Song, bpm: i32) {
        let calc = f64::from(RATE) * song.time_factor * song.rrate / f64::from(bpm) / 1000.0;
        self.ticksize = if bpm <= 0 || calc > f64::from(i32::MAX) {
            MOST_FRAMES
        } else {
            (calc as i32).clamp(8, MOST_FRAMES)
        };
        self.sum[..self.ticksize as usize * 2].fill(0);
    }

    /// `libxmp_mixer_softmixer`
    pub fn render(&mut self, song: &mut Song, virt: &mut Virt, xc: &mut [ChannelData], bpm: i32) {
        let bidir_adjust = i32::from(song.read_event == ReadEvent::It);
        self.prepare(song, bpm);
        let ticksize = self.ticksize;
        let len = ticksize as usize * 2;

        for voc in 0..virt.voices.len() {
            let voice = &mut virt.voices[voc];
            if voice.flags & flag::ANTICLICK != 0 {
                voice.fade(&mut self.sum[..len], ticksize, ticksize);
                voice.flags &= !flag::ANTICLICK;
            }
            if voice.chn < 0 {
                continue;
            }
            if voice.period < 1.0 {
                virt.reset_voice(voc, true);
                continue;
            }
            if voice.pos < 0.0 {
                voice.pos = 0.0;
            }
            let mut volume = voice.vol;
            if song.mvolbase > 0 && song.mvol != song.mvolbase {
                volume = volume.wrapping_mul(song.mvol) / song.mvolbase;
            }
            let (mut vol_l, mut vol_r) = if voice.pan == PAN_SURROUND {
                (volume.wrapping_mul(0x80), volume.wrapping_mul(-0x80))
            } else {
                (
                    volume.wrapping_mul(0x80 - voice.pan),
                    volume.wrapping_mul(0x80 + voice.pan),
                )
            };

            let paused = voice.flags & flag::PAUSED != 0;
            if paused {
                if voice.flags & flag::QUEUED == 0 || voice.queued < 0 {
                    voice.flags &= !flag::QUEUED;
                    continue;
                }
                voice.swap_sample(voice.queued, song, xc);
            }
            let Some(sample) = song.sample(voice.smp) else {
                continue;
            };
            voice.adjust_end(sample);
            if paused {
                voice.pos = f64::from(voice.start);
            }
            let step = C4_PERIOD * f64::from(sample.c5spd as i32) / f64::from(RATE) / voice.period;
            if !(0.001..=f64::from(i16::MAX)).contains(&step) {
                continue;
            }

            let mut wrapped = Wraparound::new(song, voice);
            let mut rampsize = ticksize >> 3;
            let delta_l = vol_l.wrapping_sub(voice.old_vl) / rampsize;
            let delta_r = vol_r.wrapping_sub(voice.old_vr) / rampsize;
            let mut at = 0;
            let mut size = ticksize;
            let mut empty_tries = ticksize;
            while size > 0 {
                let voice = &mut virt.voices[voc];
                let Some(sample) = song.sample(voice.smp) else {
                    break;
                };
                let reverse = voice.flags & flag::REVERSE != 0;
                let rest = if reverse {
                    voice.pos - f64::from(voice.start)
                } else {
                    f64::from(voice.end) - voice.pos
                };
                let samples = if rest <= 0.0 {
                    empty_tries -= 1;
                    if empty_tries <= 0 {
                        break;
                    }
                    0
                } else {
                    (rest / step).ceil().min(f64::from(size)) as i32
                };
                let direction = if reverse { -step } else { step };

                if voice.vol != 0
                    && samples > 0
                    && voice.patched
                    && !matches!(sample.data, Pcm::None)
                {
                    let ramp = if rampsize > samples {
                        rampsize -= samples;
                        0
                    } else {
                        let ramp = samples - rampsize;
                        rampsize = 0;
                        ramp
                    };
                    let frames = samples as usize;
                    let end = at + frames * 2;
                    let Some(out) = self.sum.get_mut(at..end) else {
                        break;
                    };
                    let before = [out[frames * 2 - 2], out[frames * 2 - 1]];
                    let filtered = song.has_quirk(quirk::FILTER)
                        && !(voice.filter.cutoff >= 0xfe && voice.filter.resonance == 0);
                    let run = Run {
                        pos: voice.pos,
                        step: (direction * f64::from(1 << 16)) as i32,
                        ramp: if delta_l == 0 && delta_r == 0 {
                            frames
                        } else {
                            ramp as usize
                        },
                        volume: [vol_l >> 8, vol_r >> 8],
                        old: [voice.old_vl, voice.old_vr],
                        delta: [delta_l, delta_r],
                    };
                    let stereo = sample.flg & SAMPLE_STEREO != 0;
                    let wide = sample.flg & SAMPLE_16BIT != 0;
                    paint::paint(
                        &sample.data,
                        wide,
                        stereo,
                        &run,
                        filtered,
                        &mut voice.filter,
                        out,
                    );
                    at = end;
                    voice.old_vl = voice.old_vl.wrapping_add(samples.wrapping_mul(delta_l));
                    voice.old_vr = voice.old_vr.wrapping_add(samples.wrapping_mul(delta_r));
                    voice.sleft = self.sum[end - 2].wrapping_sub(before[0]);
                    voice.sright = self.sum[end - 1].wrapping_sub(before[1]);
                }

                voice.pos += direction * f64::from(samples);
                size -= samples;

                if !voice.has_loop(sample) && voice.flags & flag::QUEUED == 0 {
                    if size > 0 {
                        voice.fade(&mut self.sum[at.min(len)..len], size, ticksize);
                        end_sample(song, virt, voc, xc);
                        vol_l = 0;
                        vol_r = 0;
                    }
                    break;
                }
                let at_end = if voice.flags & flag::REVERSE != 0 {
                    voice.pos <= f64::from(voice.start)
                } else {
                    voice.pos >= f64::from(voice.end)
                };
                if size > 0 || at_end {
                    if voice.flags & flag::QUEUED != 0 {
                        voice.fade(&mut self.sum[at.min(len)..len], size, ticksize);
                        let queued_loops = song
                            .sample(voice.queued)
                            .is_some_and(|s| s.flg & SAMPLE_LOOP != 0);
                        if voice.queued < 0 || (!voice.has_loop(sample) && !queued_loops) {
                            // A one-shot replaces a one-shot: the voice waits
                            voice.flags &= !flag::QUEUED;
                            voice.flags |= flag::PAUSED;
                            end_sample(song, virt, voc, xc);
                            vol_l = 0;
                            vol_r = 0;
                            break;
                        }
                        wrapped.restore(song);
                        voice.swap_sample(voice.queued, song, xc);
                        if let Some(sample) = song.sample(voice.smp) {
                            voice.adjust_end(sample);
                        }
                        wrapped = Wraparound::new(song, voice);
                        voice.pos = f64::from(voice.start);
                        continue;
                    }
                    if voice.reposition(sample, bidir_adjust) {
                        wrapped.restore(song);
                        wrapped = Wraparound::new(song, voice);
                    }
                }
            }

            wrapped.restore(song);
            let voice = &mut virt.voices[voc];
            voice.old_vl = vol_l;
            voice.old_vr = vol_r;
        }

        // `downmix_int_16bit` with the amplification 1
        for (out, &sum) in self.out[..len].iter_mut().zip(&self.sum) {
            *out = (sum >> 11).clamp(-32768, 32767) as i16;
        }
    }

    /// The range of a voice, for the wraparound
    pub fn voice_loop(voice: &Voice) -> (i32, i32, bool, bool) {
        (
            voice.start,
            voice.end,
            voice.flags & flag::LOOPING == 0,
            voice.flags & flag::BIDIR != 0,
        )
    }
}

/// `set_sample_end(ctx, voc, 1)`
fn end_sample(song: &Song, virt: &mut Virt, voc: usize, xc: &mut [ChannelData]) {
    let Some(voice) = virt.voices.get_mut(voc) else {
        return;
    };
    if let Some(xc) = usize::try_from(voice.chn).ok().and_then(|c| xc.get_mut(c)) {
        xc.note_flags |= note_flag::SAMPLE_END;
    }
    voice.active = false;
    if song.has_quirk(quirk::RSTCHN) {
        virt.reset_voice(voc, false);
    }
}
