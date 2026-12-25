//! Sounds that were played already, ready to play again: `src/audio_secache.cpp`.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::decoder::{Decoder, Source};
use super::{Broken, Format, Kind};
use crate::engine::env::FPS;

/// Bytes of samples
const LIMIT: usize = 3 * 1024 * 1024;
/// Frames of the game that a sound stays without being played
const LIFETIME: i32 = 3 * FPS;

/// All samples of a file, without a change of rate or pitch
#[derive(Debug)]
pub struct Sound {
    format: Format,
    samples: Vec<i16>,
}

impl Sound {
    fn size(&self) -> usize {
        size_of_val(self.samples.as_slice())
    }
}

#[derive(Debug, Default)]
pub struct SoundCache {
    /// With the frame in which they were played last
    sounds: BTreeMap<String, (Arc<Sound>, i32)>,
    /// Of all sounds
    size: usize,
}

impl SoundCache {
    /// `GetCachedSe`. `now` counts the frames of the game.
    pub fn get(&mut self, name: &str, now: i32) -> Option<Arc<Sound>> {
        let (sound, last) = self.sounds.get_mut(name)?;
        *last = now;
        Some(sound.clone())
    }

    /// Reads a whole file and keeps it: `CreateSeDecoder`.
    pub fn insert(&mut self, name: &str, mut decoder: Decoder, now: i32) -> Arc<Sound> {
        let sound = Arc::new(Sound {
            format: decoder.format(),
            samples: decoder.read_all(),
        });
        self.size += sound.size();
        let replaced = self.sounds.insert(name.to_owned(), (sound.clone(), now));
        self.size -= replaced.map_or(0, |(old, _)| old.size());
        self.free(now);
        sound
    }

    /// `FreeCacheMemory`
    fn free(&mut self, now: i32) {
        self.sounds.retain(|_, (sound, last)| {
            let is_playing = Arc::strong_count(sound) > 1;
            let is_new = now.wrapping_sub(*last) < LIFETIME;
            if is_playing || self.size <= LIMIT && is_new {
                return true;
            }
            self.size -= sound.size();
            false
        });
    }
}

/// `AudioSeDecoder`
struct Playing {
    sound: Arc<Sound>,
    position: usize,
}

/// Plays a sound of the cache.
pub fn decoder(sound: Arc<Sound>) -> Decoder {
    let source = Playing { sound, position: 0 };
    Decoder::of_source(Kind::Wav, Box::new(source))
}

impl Source for Playing {
    fn format(&self) -> Format {
        self.sound.format
    }

    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        let rest = &self.sound.samples[self.position..];
        let count = rest.len().min(samples.len());
        samples[..count].copy_from_slice(&rest[..count]);
        self.position += count;
        Ok(count)
    }

    /// Never: sounds have no loop.
    fn rewind(&mut self) {
        self.position = 0;
    }

    fn is_finished(&self) -> bool {
        self.position >= self.sound.samples.len()
    }

    fn ticks(&self) -> i32 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(cache: &mut SoundCache, name: &str, count: usize, now: i32) -> Arc<Sound> {
        let format = Format {
            rate: 8000,
            channels: 1,
        };
        let samples = vec![1; count];
        let sound = Arc::new(Sound { format, samples });
        cache.insert(name, decoder(sound), now)
    }

    #[test]
    fn old_sounds_make_room() {
        let mut cache = SoundCache::default();
        assert_eq!(put(&mut cache, "a", 10_000, 0).samples.len(), 10_000);
        let playing = put(&mut cache, "b", 10_000, 0);
        put(&mut cache, "c", 10, 100);
        assert!(cache.get("a", 100).is_some(), "it is not old");
        put(&mut cache, "d", 10, 200);
        assert!(cache.get("c", 200).is_some());
        assert!(cache.get("b", 200).is_some(), "it is still playing");
        drop(playing);
        put(&mut cache, "e", LIMIT / 2, 200);
        // The new one is larger than the cache, with the silence at its end
        assert_eq!(cache.sounds.keys().collect::<Vec<_>>(), ["e"]);
        assert_eq!(cache.size, LIMIT + 2 * 4096);
    }
}
