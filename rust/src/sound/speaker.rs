//! The mixer as the game and the thread of the system share it.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::mixer::Mixer;
use crate::app::panic;

#[derive(Clone)]
pub struct Speaker {
    rate: u32,
    mixer: Arc<Mutex<Mixer>>,
}

impl Speaker {
    /// For a loudspeaker that plays `rate` stereo frames in a second
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            mixer: Arc::new(Mutex::new(Mixer::new(rate))),
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// The other thread waits until this is dropped. After a few milliseconds the sound stops.
    pub fn mixer(&self) -> MutexGuard<'_, Mixer> {
        self.mixer.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Fills `samples` with the next stereo frames. A mistake of a decoder ends all sounds and
    /// is in the log, but does not end the program.
    pub fn play(&self, samples: &mut [i16]) {
        let result = panic::catch(|| {
            self.mixer().read(samples);
            Ok(())
        });
        if result.is_err() {
            samples.fill(0);
            self.mixer().clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::decoder::{Decoder, Source};
    use super::super::mixer::Sounding;
    use super::super::{Broken, Format, Kind};
    use super::*;

    /// A decoder with a mistake
    struct Mistake;

    impl Source for Mistake {
        fn format(&self) -> Format {
            Format {
                rate: 44100,
                channels: 2,
            }
        }

        fn read(&mut self, _: &mut [i16]) -> Result<usize, Broken> {
            panic!("a mistake")
        }

        fn rewind(&mut self) {}

        fn is_finished(&self) -> bool {
            false
        }

        fn ticks(&self) -> i32 {
            0
        }
    }

    #[test]
    fn a_mistake_ends_the_sounds() {
        let speaker = Speaker::new(44100);
        let how = Sounding {
            volume: 100,
            pitch: 100,
            balance: 50,
        };
        let decoder = Decoder::of_source(Kind::Wav, Box::new(Mistake));
        let music = how.music(decoder, 0, speaker.rate());
        assert!(speaker.mixer().play_music(music));
        let mut samples = [1; 100];
        speaker.play(&mut samples);
        assert_eq!(samples, [0; 100]);
        assert!(!speaker.mixer().is_music_playing());
    }
}
