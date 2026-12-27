//! `src/virtual.c`: the channels of the player and the voices of the mixer. With new note
//! actions there are more channels than the module has: a note that goes on sounds in one behind
//! them.

use super::format::{DCT_INST, DCT_NOTE, DCT_SMP, Song, quirk};
use super::mixer::Voice;
use super::player::ChannelData;

pub const FREE: i32 = -1;
/// `SMIX_NUMVOC`
const VOICES: usize = 128;

/// `VIRT_ACTION_*`: the new note actions
pub mod action {
    pub const CUT: i32 = 0;
    pub const OFF: i32 = 2;
    pub const FADE: i32 = 3;
    /// `VIRT_ACTIVE`: a channel of the module
    pub const ACTIVE: i32 = 0x100;
}

#[derive(Clone, Copy)]
struct VirtChannel {
    count: i32,
    map: i32,
}

/// What `libxmp_virt_setpatch` gets
#[derive(Clone, Copy, Default)]
pub struct Patch {
    pub ins: i32,
    pub smp: i32,
    pub note: i32,
    pub key: i32,
    pub nna: i32,
    pub dct: i32,
    pub dca: i32,
}

pub struct Virt {
    /// The channels of the module
    pub num_tracks: usize,
    channels: Vec<VirtChannel>,
    pub voices: Vec<Voice>,
    pub muted: [bool; 64],
}

impl Virt {
    /// `libxmp_virt_on`
    pub fn new(tracks: usize, song: &Song, muted: [bool; 64]) -> Self {
        let channels = if song.has_quirk(quirk::VIRTUAL) {
            tracks + VOICES
        } else {
            tracks
        };
        let voices = if song.has_quirk(quirk::VIRTUAL) {
            VOICES
        } else {
            tracks.min(VOICES)
        };
        Self {
            num_tracks: tracks,
            channels: vec![
                VirtChannel {
                    count: 0,
                    map: FREE
                };
                channels
            ],
            voices: vec![Voice::free(); voices],
            muted,
        }
    }

    pub fn len(&self) -> usize {
        self.channels.len()
    }

    /// `libxmp_virt_reset`
    pub fn reset(&mut self) {
        for voice in &mut self.voices {
            voice.reset();
        }
        self.channels.fill(VirtChannel {
            count: 0,
            map: FREE,
        });
    }

    fn slot(&mut self, chn: i32) -> Option<&mut VirtChannel> {
        self.channels.get_mut(usize::try_from(chn).ok()?)
    }

    /// The voice of a channel: `map_virt_channel`
    pub fn map(&self, chn: usize) -> Option<usize> {
        let voice = usize::try_from(self.channels.get(chn)?.map).ok()?;
        (voice < self.voices.len()).then_some(voice)
    }

    pub fn voice(&mut self, chn: usize) -> Option<&mut Voice> {
        let voice = self.map(chn)?;
        self.voices.get_mut(voice)
    }

    /// `libxmp_virt_getroot`
    pub fn root(&self, chn: usize) -> i32 {
        self.map(chn).map_or(-1, |voice| self.voices[voice].root)
    }

    /// `libxmp_virt_resetvoice`
    pub fn reset_voice(&mut self, voice: usize, mute: bool) {
        let Some(vi) = self.voices.get_mut(voice) else {
            return;
        };
        if mute {
            vi.set_volume(0);
        }
        let (root, chn) = (vi.root, vi.chn);
        vi.reset();
        if let Some(channel) = self.slot(root) {
            channel.count -= 1;
        }
        if let Some(channel) = self.slot(chn) {
            channel.map = FREE;
        }
    }

    /// `free_voice`: the quietest voice of a note that was left behind
    fn free_voice(&mut self) -> Option<usize> {
        let mut found = None;
        let mut volume = i32::MAX;
        for (i, voice) in self.voices.iter().enumerate() {
            if voice.chn >= self.num_tracks as i32 && voice.vol < volume {
                found = Some(i);
                volume = voice.vol;
            }
        }
        let voice = found?;
        let (root, chn) = (self.voices[voice].root, self.voices[voice].chn);
        if let Some(channel) = self.slot(chn) {
            channel.map = FREE;
        }
        if let Some(channel) = self.slot(root) {
            channel.count -= 1;
        }
        Some(voice)
    }

    fn alloc_voice(&mut self, chn: usize) -> Option<usize> {
        let voice = match self.voices.iter().position(|v| v.chn == FREE) {
            Some(voice) => voice,
            None => self.free_voice()?,
        };
        let channel = self.channels.get_mut(chn)?;
        channel.count += 1;
        channel.map = voice as i32;
        self.voices[voice].chn = chn as i32;
        self.voices[voice].root = chn as i32;
        Some(voice)
    }

    /// `libxmp_virt_resetchannel`
    pub fn reset_channel(&mut self, chn: usize) {
        if let Some(voice) = self.map(chn) {
            self.reset_voice(voice, true);
        }
    }

    /// `libxmp_virt_setvol`
    pub fn set_volume(&mut self, chn: usize, mut volume: i32) {
        let Some(voice) = self.map(chn) else {
            return;
        };
        let root = self.voices[voice].root;
        let muted = usize::try_from(root)
            .ok()
            .and_then(|root| self.muted.get(root));
        if muted == Some(&true) {
            volume = 0;
        }
        self.voices[voice].set_volume(volume);
        if volume == 0 && chn >= self.num_tracks {
            self.reset_voice(voice, true);
        }
    }

    /// `libxmp_virt_setnna`
    pub fn set_nna(&mut self, chn: usize, nna: i32, song: &Song) {
        if song.has_quirk(quirk::VIRTUAL)
            && let Some(voice) = self.voice(chn)
        {
            voice.act = nna;
        }
    }

    /// `check_dct`: what a new note does with an old one of the same channel and instrument
    fn check_duplicate(&mut self, i: usize, chn: usize, patch: &Patch) {
        let current = self.channels[chn].map;
        let voice = &mut self.voices[i];
        if voice.root != chn as i32 || voice.ins != patch.ins {
            return;
        }
        if patch.nna == action::CUT {
            self.reset_voice(i, true);
            return;
        }
        voice.act = patch.nna;
        let is_duplicate = match patch.dct {
            DCT_INST => true,
            DCT_SMP => voice.smp == patch.smp,
            DCT_NOTE => voice.key == patch.key,
            _ => false,
        };
        if !is_duplicate {
            return;
        }
        // `XMP_INST_DCA_FADE`
        if patch.nna == action::OFF && patch.dca == 3 {
            voice.act = action::OFF;
        } else if patch.dca != 0 {
            if i as i32 != current || voice.act != 0 {
                voice.act = patch.dca;
            }
        } else {
            self.reset_voice(i, true);
        }
    }

    /// `libxmp_virt_setpatch`: a note starts. Returns the channel where the old one went if
    /// it goes on, else `chn`.
    pub fn set_patch(
        &mut self,
        chn: usize,
        mut patch: Patch,
        song: &Song,
        xc: &mut [ChannelData],
    ) -> Option<usize> {
        if chn >= self.channels.len() {
            return None;
        }
        if patch.ins < 0 {
            patch.smp = -1;
        }
        if patch.dct != 0 {
            for i in 0..self.voices.len() {
                self.check_duplicate(i, chn, &patch);
            }
        }
        let mut chn = chn;
        let current = usize::try_from(self.channels[chn].map).ok();
        let voice = match current.filter(|&v| v < self.voices.len()) {
            Some(old) if self.voices[old].act != 0 => {
                let new = self.alloc_voice(chn)?;
                // The first free channel behind those of the module, or the last one
                let tracks = self.num_tracks;
                let mut to = tracks;
                while to < self.channels.len() {
                    to += 1;
                    if self.channels[to - 1].map <= FREE {
                        break;
                    }
                }
                chn = to.checked_sub(1)?;
                self.voices[old].chn = chn as i32;
                self.channels.get_mut(chn)?.map = old as i32;
                new
            }
            Some(old) => old,
            None => self.alloc_voice(chn)?,
        };
        if patch.smp < 0 {
            self.reset_voice(voice, true);
            return Some(chn);
        }
        let vi = self.voices.get_mut(voice)?;
        vi.set_patch(patch.smp, true, song, xc);
        vi.set_note(patch.note);
        vi.ins = patch.ins;
        vi.act = patch.nna;
        vi.key = patch.key;
        Some(chn)
    }

    /// `libxmp_virt_queuepatch`: a sample that starts when the loop of the one that sounds ends
    pub fn queue_patch(
        &mut self,
        chn: usize,
        ins: i32,
        mut smp: i32,
        note: i32,
        song: &Song,
        xc: &mut [ChannelData],
    ) {
        if chn >= self.channels.len() {
            return;
        }
        if ins < 0 {
            smp = -1;
        }
        let current = usize::try_from(self.channels[chn].map).ok();
        if let Some(voice) = current.and_then(|v| self.voices.get_mut(v)) {
            voice.queue_patch(smp);
            if ins >= 0 {
                voice.ins = ins;
            }
        } else if smp >= 0 {
            let patch = Patch {
                ins,
                smp,
                note,
                ..Default::default()
            };
            self.set_patch(chn, patch, song, xc);
        }
    }

    /// `libxmp_virt_cstat`: the state of a channel, `None` without a voice
    pub fn state(&self, chn: usize) -> Option<i32> {
        let voice = self.map(chn)?;
        Some(if chn < self.num_tracks {
            action::ACTIVE
        } else {
            self.voices[voice].act
        })
    }

    /// `libxmp_virt_pastnote`: acts on the notes that `chn` left behind
    pub fn past_note(&mut self, chn: usize, act: i32, xc: &mut [ChannelData]) {
        for c in self.num_tracks..self.channels.len() {
            let Some(voice) = self.map(c) else {
                continue;
            };
            if self.voices[voice].root != chn as i32 {
                continue;
            }
            match act {
                action::CUT => self.reset_voice(voice, true),
                action::OFF => {
                    if let Some(xc) = xc.get_mut(c) {
                        xc.release();
                    }
                }
                action::FADE => {
                    if let Some(xc) = xc.get_mut(c) {
                        xc.fade_out();
                    }
                }
                _ => {}
            }
        }
    }
}
