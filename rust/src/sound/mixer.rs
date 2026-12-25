//! All music and sounds together: `src/audio_generic.cpp`.
//!
//! The system asks for samples in its own thread, see [`super::speaker`]. So nothing here opens
//! or decodes a whole file: that would let the sound stutter. The callers do it before, with
//! [`Sounding`].

use super::decoder::Decoder;
use super::resampler::Resampler;
use super::{Format, Kind};

/// Two, so that music that was just stopped does not stop its successor
const MUSIC_CHANNELS: usize = 2;
const SOUND_CHANNELS: usize = 31;
/// Channels of a sound that there is room for: the original plays more of them too fast.
const MOST_CHANNELS: usize = 4;

pub struct Mixer {
    /// Frames in a second
    rate: u32,
    /// Percent, from the settings of the player
    pub music_volume: i32,
    pub sound_volume: i32,
    music: [Channel; MUSIC_CHANNELS],
    sounds: [Channel; SOUND_CHANNELS],
    played_once: bool,
    sum: Vec<f32>,
    /// Samples of one channel. As in the original they stay until others take their place.
    samples: Vec<i16>,
}

struct Channel {
    voice: Option<Resampler>,
    is_paused: bool,
    /// The next call of [`Mixer::read`] takes the voice away.
    is_stopped: bool,
}

/// How to play a file
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sounding {
    /// Percent
    pub volume: i32,
    pub pitch: i32,
    /// 0 is left and 100 right.
    pub balance: i32,
}

impl Sounding {
    /// Music that begins again at its end, for a loudspeaker with this rate. It fades in for some
    /// milliseconds.
    ///
    /// This and [`Sounding::sound`] take too long to do it while the loudspeaker waits.
    pub fn music(self, decoder: Decoder, fade_in: i32, rate: u32) -> Option<Resampler> {
        let mut music = self.at_rate(decoder, rate)?;
        let decoder = music.decoder_mut();
        decoder.set_volume(0);
        decoder.fade(self.volume, fade_in);
        decoder.set_looping(true);
        decoder.set_balance(self.balance);
        Some(music)
    }

    pub fn sound(self, decoder: Decoder, rate: u32) -> Option<Resampler> {
        let mut sound = self.at_rate(decoder, rate)?;
        sound.decoder_mut().set_volume(self.volume);
        sound.decoder_mut().set_balance(self.balance);
        Some(sound)
    }

    fn at_rate(self, decoder: Decoder, rate: u32) -> Option<Resampler> {
        let mut voice = Resampler::new(decoder)?;
        voice.set_pitch(self.pitch);
        voice.set_rate(rate);
        Some(voice)
    }
}

impl Mixer {
    /// Gives `rate` stereo frames in a second.
    pub fn new(rate: u32) -> Self {
        let channel = || Channel {
            voice: None,
            is_paused: false,
            is_stopped: true,
        };
        Self {
            rate,
            music_volume: 100,
            sound_volume: 100,
            music: std::array::from_fn(|_| channel()),
            sounds: std::array::from_fn(|_| channel()),
            played_once: false,
            sum: Vec::new(),
            samples: Vec::new(),
        }
    }

    /// `BGM_Play` with what [`Sounding::music`] has made. `None` is a file that nobody can play;
    /// then the channel counts as playing without a sound. False if there is no free channel.
    pub fn play_music(&mut self, music: Option<Resampler>) -> bool {
        for channel in &mut self.music {
            channel.is_stopped = true;
            if channel.voice.is_none() {
                *channel = Channel::playing(music);
                self.played_once = false;
                return true;
            }
        }
        false
    }

    /// `BGM_Stop`
    pub fn stop_music(&mut self) {
        for channel in &mut self.music {
            channel.is_stopped = true;
            channel.voice = None;
        }
        self.played_once = false;
    }

    /// `BGM_Pause` and `BGM_Resume`
    pub fn pause_music(&mut self, is_paused: bool) {
        for channel in &mut self.music {
            if channel.voice.is_some() {
                channel.is_paused = is_paused;
            }
        }
    }

    /// `BGM_PlayedOnce`: its loop has begun again.
    pub fn has_music_played_once(&self) -> bool {
        self.played_once
    }

    /// `BGM_IsPlaying`
    pub fn is_music_playing(&self) -> bool {
        self.music.iter().any(|channel| !channel.is_stopped)
    }

    /// The music in both channels. Questions are about the last one, which comes first here.
    fn decoders(&self) -> impl Iterator<Item = &Decoder> {
        let voices = self.music.iter().rev();
        voices.filter_map(|channel| Some(channel.voice.as_ref()?.decoder()))
    }

    /// `BGM_GetTicks`. A damaged file can say that it is before its start.
    pub fn music_ticks(&self) -> i32 {
        let mut ticks = self.decoders().map(Decoder::ticks);
        ticks.find(|&ticks| ticks >= 0).unwrap_or(0)
    }

    /// `BGM_GetFormat`: the one of the file.
    pub fn music_format(&self) -> Option<Format> {
        self.decoders().next().map(Decoder::format)
    }

    /// `BGM_GetType`, here the first one
    pub fn music_kind(&self) -> Option<Kind> {
        let mut voices = self
            .music
            .iter()
            .filter_map(|channel| channel.voice.as_ref());
        voices.next().map(|voice| voice.decoder().kind())
    }

    /// `BGM_Fade` to silence, `BGM_Volume`, `BGM_Pitch`, `BGM_Balance`
    pub fn change_music(&mut self, mut change: impl FnMut(&mut Resampler)) {
        for channel in &mut self.music {
            if let Some(voice) = &mut channel.voice {
                change(voice);
            }
        }
    }

    /// `SE_Play` with what [`Sounding::sound`] has made. False if there is no free channel.
    pub fn play_sound(&mut self, sound: Option<Resampler>) -> bool {
        let mut channels = self.sounds.iter_mut();
        let Some(channel) = channels.find(|channel| channel.voice.is_none()) else {
            return false;
        };
        *channel = Channel::playing(sound);
        true
    }

    /// `SE_Stop`: from the next samples on.
    pub fn stop_sounds(&mut self) {
        for channel in &mut self.sounds {
            channel.is_stopped = true;
        }
    }

    /// Everything at once, also what is only stopped so far
    pub fn clear(&mut self) {
        self.stop_music();
        self.stop_sounds();
        for channel in &mut self.sounds {
            channel.voice = None;
        }
    }

    /// `Decode`: the next stereo frames for the loudspeaker.
    pub fn read(&mut self, output: &mut [i16]) {
        self.sum.clear();
        self.sum.resize(output.len(), 0.0);
        self.samples.resize(output.len() / 2 * MOST_CHANNELS, 0);
        // The largest volume that all channels could reach
        let mut total = 0.0;
        let mut is_silent = true;
        let music = self.music.iter_mut().map(|channel| (channel, true));
        let sounds = self.sounds.iter_mut().map(|channel| (channel, false));
        for (channel, is_music) in music.chain(sounds) {
            if channel.is_paused || channel.voice.is_none() {
                continue;
            }
            if channel.is_stopped {
                channel.voice = None;
                continue;
            }
            let volume = match is_music {
                true => self.music_volume,
                false => self.sound_volume,
            };
            let master = volume as f32 / 100.0;
            // Counts also if there is nothing more to read
            let Some(volume) = channel.volume(master) else {
                continue;
            };
            total += volume.0.max(volume.1);
            let played = channel.add_to(
                &mut self.sum,
                &mut self.samples,
                volume,
                is_music,
                self.rate,
            );
            let Some(has_looped) = played else {
                channel.voice = None;
                continue;
            };
            if is_music {
                self.played_once = has_looped;
            }
            is_silent = false;
        }
        if is_silent {
            output.fill(0);
            return;
        }
        for (output, &sum) in output.iter_mut().zip(&self.sum) {
            *output = limited(sum, total);
        }
    }
}

impl Channel {
    fn playing(voice: Option<Resampler>) -> Self {
        Self {
            voice,
            is_paused: false,
            is_stopped: false,
        }
    }

    /// Of the left and the right side
    fn volume(&self, master: f32) -> Option<(f32, f32)> {
        let volume = self.voice.as_ref()?.decoder().volume();
        Some((volume.left / 100.0 * master, volume.right / 100.0 * master))
    }

    /// Adds its samples. Returns whether its loop has begun again, or `None` if it is broken.
    fn add_to(
        &mut self,
        sum: &mut [f32],
        samples: &mut [i16],
        (left, right): (f32, f32),
        is_music: bool,
        rate: u32,
    ) -> Option<bool> {
        let voice = self.voice.as_mut()?;
        let frames = sum.len() / 2;
        if is_music {
            let milliseconds = frames as i64 * 1000 / i64::from(rate);
            voice.decoder_mut().update(milliseconds * 1000);
        }
        let channels = voice.channels();
        let samples = &mut samples[..channels.min(MOST_CHANNELS) * frames];
        let read = match voice.read(samples) {
            Ok(0) | Err(_) => return None,
            Ok(read) => read,
        };
        let has_looped = voice.decoder().loop_count() > 0;
        if !is_music && voice.is_finished() {
            self.voice = None;
        }
        let played = samples[..read].chunks_exact(channels);
        for (sum, played) in sum.chunks_exact_mut(2).zip(played) {
            sum[0] += scaled(left, played[0]);
            sum[1] += scaled(right, played[1]);
        }
        Some(has_looped)
    }
}

/// A sample with its volume
fn scaled(volume: f32, sample: i16) -> f32 {
    (f64::from(volume) * (f64::from(sample) / 32768.0)) as f32
}

/// The sum of all channels as a sample. The loud ones are pressed together if they could be too
/// loud for it.
fn limited(sum: f32, total: f32) -> i16 {
    const THRESHOLD: f32 = 0.8;
    if total <= 1.0 {
        return (f64::from(sum) * 32768.0) as i16;
    }
    let sign = if sum < 0.0 { -1.0 } else { 1.0 };
    let sample = (f64::from(sum) / sign) as f32;
    let pressed = if sample > THRESHOLD {
        let above = (1.0 - f64::from(THRESHOLD)) * f64::from(sample - THRESHOLD);
        f64::from(THRESHOLD) + above / f64::from(total - THRESHOLD)
    } else {
        f64::from(sample)
    };
    (sign * pressed * 32768.0) as i16
}
