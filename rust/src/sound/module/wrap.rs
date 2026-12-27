//! `init_sample_wraparound` of `src/mixer.c`: while a voice with a loop is painted, the values
//! around the loop are those that come next, so that the interpolation can read them.

use super::format::{GUARD, Pcm, SAMPLE_LOOP, SAMPLE_STEREO, Song};
use super::mixer::{Mixer, Voice};

/// What was there before, to put it back
pub struct Wraparound {
    sample: Option<usize>,
    start: usize,
    end: usize,
    /// Values before the start and behind the end that were changed
    before: usize,
    after: usize,
    saved_before: [i16; 2],
    saved_after: [i16; 4],
}

impl Wraparound {
    pub fn new(song: &mut Song, voice: &Voice) -> Self {
        let mut saved = Self {
            sample: None,
            start: 0,
            end: 0,
            before: 0,
            after: 0,
            saved_before: [0; 2],
            saved_after: [0; 4],
        };
        let Some(number) = usize::try_from(voice.smp).ok() else {
            return saved;
        };
        let Some(sample) = song.samples.get_mut(number) else {
            return saved;
        };
        if sample.flg & SAMPLE_LOOP == 0 {
            return saved;
        }
        let channels = if sample.flg & SAMPLE_STEREO != 0 {
            2
        } else {
            1
        };
        let (start, end, first, bidir) = Mixer::voice_loop(voice);
        let index = |frame: i32| usize::try_from(frame).ok().map(|f| f * channels + GUARD);
        let (Some(start), Some(end)) = (index(start), index(end)) else {
            return saved;
        };
        let (before, after) = (channels, 2 * channels);
        let len = match &sample.data {
            Pcm::None => return saved,
            Pcm::Narrow(data) => data.len(),
            Pcm::Wide(data) => data.len(),
        };
        // Loops are inside of their samples
        if start > end || end + after > len {
            return saved;
        }
        saved.sample = Some(number);
        saved.start = start;
        saved.end = end;
        saved.before = before;
        saved.after = after;
        match &mut sample.data {
            Pcm::None => {}
            Pcm::Narrow(data) => {
                for i in 0..before {
                    saved.saved_before[i] = i16::from(data[start - before + i]);
                }
                for i in 0..after {
                    saved.saved_after[i] = i16::from(data[end + i]);
                }
                saved.fill(data, first, bidir);
            }
            Pcm::Wide(data) => {
                saved.saved_before[..before].copy_from_slice(&data[start - before..start]);
                saved.saved_after[..after].copy_from_slice(&data[end..end + after]);
                saved.fill(data, first, bidir);
            }
        }
        saved
    }

    fn fill<T: Copy>(&self, data: &mut [T], first: bool, bidir: bool) {
        let (start, end) = (self.start, self.end);
        if !first {
            for i in 0..self.before {
                let back = self.before - i;
                let from = if bidir { start + back - 1 } else { end - back };
                data[start - back] = data[from];
            }
        }
        for i in 0..self.after {
            let from = if bidir { end - 1 - i } else { start + i };
            data[end + i] = data[from];
        }
    }

    /// `reset_sample_wraparound`
    pub fn restore(&mut self, song: &mut Song) {
        let Some(sample) = self.sample.take().and_then(|n| song.samples.get_mut(n)) else {
            return;
        };
        let (start, end) = (self.start, self.end);
        match &mut sample.data {
            Pcm::None => {}
            Pcm::Narrow(data) => {
                for i in 0..self.before {
                    data[start - self.before + i] = self.saved_before[i] as i8;
                }
                for i in 0..self.after {
                    data[end + i] = self.saved_after[i] as i8;
                }
            }
            Pcm::Wide(data) => {
                data[start - self.before..start].copy_from_slice(&self.saved_before[..self.before]);
                data[end..end + self.after].copy_from_slice(&self.saved_after[..self.after]);
            }
        }
    }
}
