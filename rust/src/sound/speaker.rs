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
