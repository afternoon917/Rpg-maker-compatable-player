//! Music and sounds. Until M4 there is only the audio without sound: `EmptyAudio` of
//! `src/audio.cpp`, which still answers how long a piece has played.

use super::env::FPS;

/// `FAKE_FREQUENCY`
pub const FREQUENCY: i32 = 44100;

#[derive(Default)]
pub struct Audio {
    /// `Game::frames` when the music started
    pub start_tick: i32,
    pub playing: bool,
}

impl Audio {
    /// `BGM_Play`
    pub fn bgm_play(&mut self, frames: i32) {
        self.start_tick = frames;
        self.playing = true;
    }

    pub fn bgm_stop(&mut self) {
        self.playing = false;
    }

    /// `BGM_IsPlaying`: never without sound.
    pub fn is_bgm_playing(&self) -> bool {
        false
    }

    /// `BGM_PlayedOnce`: after 5 seconds.
    pub fn bgm_played_once(&self, frames: i32) -> bool {
        self.bgm_ticks(frames) > FREQUENCY * 5
    }

    /// `BGM_GetTicks` for `Game::frames`
    pub fn bgm_ticks(&self, frames: i32) -> i32 {
        if !self.playing {
            return 0;
        }
        let played = i64::from(frames.wrapping_sub(self.start_tick).wrapping_add(1));
        (played * i64::from(FREQUENCY) / i64::from(FPS)) as i32
    }
}
