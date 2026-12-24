//! Music and sounds. Until M4 there is only the audio without sound: `EmptyAudio` of
//! `src/audio.cpp`, which still answers how long a piece has played.

use std::collections::HashSet;
use std::io::Read;

use super::env::FPS;

/// `FAKE_FREQUENCY`
pub const FREQUENCY: i32 = 44100;

#[derive(Default)]
pub struct Audio {
    /// `Game::frames` when the music started
    pub start_tick: i32,
    pub playing: bool,
    /// Names of sounds whose files were looked at and are fine: what is left of `AudioSeCache`
    pub sounds: HashSet<String>,
}

/// Whether a file looks like one that `AudioDecoder::Create` has a decoder for. The decoders
/// come with M4; they will also notice damaged files, and tracker modules (`.mod`, `.xm`).
pub fn is_sound(file: impl Read) -> bool {
    // So far the search for the first frame of an MP3 file goes
    const START: u64 = 1024;
    let mut start = Vec::new();
    if file.take(START).read_to_end(&mut start).is_err() || start.len() < 4 {
        return false;
    }
    let magics: [&[u8]; 6] = [b"MThd", b"OggS", b"RIFF", b"FORM", b"fLaC", b"ID3"];
    let is_mp3 = |bytes: &[u8]| bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0;
    magics.iter().any(|magic| start.starts_with(magic)) || start.windows(2).any(is_mp3)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_that_are_sounds() {
        for sound in [&b"RIFF\0\0\0\0WAVE"[..], b"ID3\x03", b"\0\0\xff\xfb\x90"] {
            assert!(is_sound(sound));
        }
        let wma = b"\x30\x26\xb2\x75\x8e\x66\xcf\x11";
        for other in [&b""[..], b"ID3", b"[execute]\nname=\xff ", wma] {
            assert!(!is_sound(other));
        }
    }
}
