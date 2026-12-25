//! Music and sounds of a game: what `Audio()` is in the original, and which decoders it uses.
//!
//! With a [`Speaker`] they are heard. Without one this is `EmptyAudio` of `src/audio.cpp`, which
//! still answers how long a piece has played. What to play and when is in
//! [`system`](super::system).

use std::collections::HashSet;
use std::sync::Arc;

use super::env::FPS;
use super::output;
use super::player_settings::AudioSettings;
use crate::files::{GameFiles, Storages, Stream};
use crate::sound::cache::{self, Sound, SoundCache};
use crate::sound::decoder::Decoder;
use crate::sound::midi::Synth;
use crate::sound::midi::fm::FmSynth;
use crate::sound::midi::soundfont::{SoundFont, SoundFontSynth};
use crate::sound::mixer::{Mixer, Sounding};
use crate::sound::resampler::Resampler;
use crate::sound::speaker::Speaker;
use crate::sound::{Format, Kind};

/// `FAKE_FREQUENCY`
const SILENT_RATE: i32 = 44100;

#[derive(Default)]
pub struct Audio {
    speaker: Option<Speaker>,
    /// Without a speaker: `Game::frames` when the music started
    silent_start: Option<i32>,
    sounds: SoundCache,
    /// Without a speaker: sounds that can be played
    silent_sounds: HashSet<String>,
    pub soundfonts: SoundFonts,
}

impl Audio {
    /// From now on the game is heard, as loud as the settings say.
    pub fn connect(&mut self, speaker: Speaker, settings: &AudioSettings) {
        speaker.mixer().clear();
        self.speaker = Some(speaker);
        self.apply(settings);
    }

    /// What the settings change at once. The rest is read for the next file.
    pub fn apply(&mut self, settings: &AudioSettings) {
        self.change(|mixer| {
            mixer.music_volume = settings.music_volume;
            mixer.sound_volume = settings.sound_volume;
        });
    }

    pub fn speaker(&self) -> Option<&Speaker> {
        self.speaker.as_ref()
    }

    /// Does nothing without a speaker.
    fn change(&self, change: impl FnOnce(&mut Mixer)) {
        if let Some(speaker) = &self.speaker {
            change(&mut speaker.mixer());
        }
    }

    /// `BGM_Play`: a file with its name for messages, `None` if it could not be opened. `now` is
    /// `Game::frames`.
    pub fn play_music(
        &mut self,
        file: Option<(String, Stream)>,
        (how, fade_in): (Sounding, i32),
        now: i32,
        (settings, files): (&AudioSettings, &GameFiles),
    ) {
        let Some(speaker) = &self.speaker else {
            self.silent_start = Some(now);
            return;
        };
        let Some((name, file)) = file else {
            output::warning(format_args!("Couldn't play BGM : File not readable"));
            return;
        };
        // This takes too long to do it while the speaker waits
        let decoder = Decoder::open(file, || self.soundfonts.synth(settings, files));
        let music = decoder.and_then(|decoder| how.music(decoder, fade_in, speaker.rate()));
        let is_supported = music.is_some();
        if speaker.mixer().play_music(music) && !is_supported {
            output::warning(format_args!(
                "Couldn't play BGM {name}. Format not supported"
            ));
        }
    }

    /// `BGM_Stop`
    pub fn stop_music(&mut self) {
        self.silent_start = None;
        self.change(Mixer::stop_music);
    }

    /// `BGM_Pause` and `BGM_Resume`, while the program is in the background
    pub fn pause_music(&self, is_paused: bool) {
        self.change(|mixer| mixer.pause_music(is_paused));
    }

    /// `BGM_Fade`, `BGM_Volume`, `BGM_Pitch` and `BGM_Balance`
    pub fn change_music(&self, change: impl FnMut(&mut Resampler)) {
        self.change(|mixer| mixer.change_music(change));
    }

    /// `BGM_IsPlaying`: never without a speaker.
    pub fn is_music_playing(&self) -> bool {
        let speaker = self.speaker.as_ref();
        speaker.is_some_and(|speaker| speaker.mixer().is_music_playing())
    }

    /// `BGM_PlayedOnce`: without a speaker after 5 seconds.
    pub fn has_music_played_once(&self, now: i32) -> bool {
        match &self.speaker {
            Some(speaker) => speaker.mixer().has_music_played_once(),
            None => self.silent_ticks(now) > SILENT_RATE * 5,
        }
    }

    /// `BGM_GetTicks`: the position in the unit of the file
    pub fn music_ticks(&self, now: i32) -> i32 {
        match &self.speaker {
            Some(speaker) => speaker.mixer().music_ticks(),
            None => self.silent_ticks(now),
        }
    }

    fn silent_ticks(&self, now: i32) -> i32 {
        let Some(start) = self.silent_start else {
            return 0;
        };
        let frames = i64::from(now.wrapping_sub(start).wrapping_add(1));
        (frames * i64::from(SILENT_RATE) / i64::from(FPS)) as i32
    }

    /// `BGM_GetFormat`
    pub fn music_format(&self) -> Option<Format> {
        match &self.speaker {
            Some(speaker) => speaker.mixer().music_format(),
            None => Some(Format {
                rate: SILENT_RATE as u32,
                channels: 1,
            }),
        }
    }

    /// `BGM_GetType`
    pub fn music_kind(&self) -> Option<Kind> {
        self.speaker.as_ref()?.mixer().music_kind()
    }

    /// Plays a sound whose file was read not long ago. False if there is no such one. `now` is
    /// `Game::time`.
    pub fn play_known_sound(&mut self, name: &str, how: Sounding, now: i32) -> bool {
        if self.speaker.is_none() {
            return self.silent_sounds.contains(name);
        }
        let sound = self.sounds.get(name, now);
        sound.is_some_and(|sound| {
            self.start_sound(name, sound, how);
            true
        })
    }

    /// `AudioSeCache::Create` and `SE_Play`. False if nobody can play the file. `now` is
    /// `Game::time`.
    pub fn play_sound(
        &mut self,
        (name, file): (&str, Stream),
        how: Sounding,
        now: i32,
        (settings, files): (&AudioSettings, &GameFiles),
    ) -> bool {
        let decoder = Decoder::open(file, || self.soundfonts.synth(settings, files));
        let Some(decoder) = decoder else {
            return false;
        };
        if self.speaker.is_some() {
            let sound = self.sounds.insert(name, decoder, now);
            self.start_sound(name, sound, how);
        } else {
            self.silent_sounds.insert(name.to_owned());
        }
        true
    }

    /// `SE_Play`
    fn start_sound(&self, name: &str, sound: Arc<Sound>, how: Sounding) {
        let Some(speaker) = &self.speaker else {
            return;
        };
        let voice = how.sound(cache::decoder(sound), speaker.rate());
        if !speaker.mixer().play_sound(voice) {
            output::debug(format_args!(
                "Couldn't play {name} SE. No free channel available"
            ));
        }
    }

    /// `SE_Stop`
    pub fn stop_sounds(&self) {
        self.change(Mixer::stop_sounds);
    }

    /// `AudioSeCache::Clear`
    pub fn forget_sounds(&mut self) {
        self.sounds = SoundCache::default();
        self.silent_sounds.clear();
    }
}

/// Chooses who plays MIDI files: `src/audio_midi.cpp` and the first half of
/// `src/decoder_fluidsynth.cpp`. The original can also use WildMidi with GUS patches (M6).
#[derive(Default)]
pub struct SoundFonts {
    /// For the path in the settings, which can be in any of them
    pub storages: Storages,
    font: Font,
}

/// The soundfont is read when it is needed for the first time, and then kept for the game.
#[derive(Default)]
enum Font {
    #[default]
    Unknown,
    /// With its path
    Loaded(Arc<SoundFont>, String),
    Missing,
}

/// Name of a soundfont that a game can have in its folder
const FONT_OF_GAME: &str = "easyrpg.soundfont";

impl SoundFonts {
    /// `MidiDecoder::Create`: the soundfont, or else the built-in synthesizer.
    fn synth(&mut self, settings: &AudioSettings, files: &GameFiles) -> Box<dyn Synth> {
        if settings.fluidsynth
            && let Some(font) = self.font(settings, files)
        {
            return Box::new(SoundFontSynth::new(font));
        }
        Box::new(FmSynth::new())
    }

    fn font(&mut self, settings: &AudioSettings, files: &GameFiles) -> Option<Arc<SoundFont>> {
        if let Font::Unknown = self.font {
            self.font = self.load(settings, files);
            if let Font::Missing = self.font {
                output::debug(format_args!("Fluidsynth: {}", self.font.status()));
            }
        }
        match &self.font {
            Font::Loaded(font, _) => Some(font.clone()),
            Font::Unknown | Font::Missing => None,
        }
    }

    /// `load_default_sf`. A file of the game comes before one elsewhere.
    fn load(&self, settings: &AudioSettings, files: &GameFiles) -> Font {
        let paths = [settings.soundfont.as_str(), FONT_OF_GAME];
        for path in paths.into_iter().filter(|path| !path.is_empty()) {
            let file = files.folder().open_exact(path).or_else(|_| {
                let (top, path) = self.storages.locate(path);
                top.open_exact(&path)
            });
            if let Some(font) = file.ok().and_then(SoundFont::read) {
                return Font::Loaded(Arc::new(font), path.to_owned());
            }
        }
        Font::Missing
    }

    /// `CheckFluidsynth`, for the settings: whether there is a soundfont, and a text about it.
    pub fn check(&mut self, settings: &AudioSettings, files: &GameFiles) -> (bool, String) {
        let is_working = self.font(settings, files).is_some();
        (is_working, self.font.status())
    }
}

impl Font {
    fn status(&self) -> String {
        match self {
            Font::Unknown => String::new(),
            Font::Loaded(_, path) => format!("Using soundfont {path}"),
            Font::Missing => "Could not load soundfont.".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::super::testing;
    use super::*;

    const HOW: Sounding = Sounding {
        volume: 100,
        pitch: 100,
        balance: 50,
    };

    #[test]
    fn without_a_speaker_only_the_time_goes_on() {
        let game = testing::game(Vec::new());
        let settings = (&game.player_settings.audio, &game.files);
        let mut audio = Audio::default();
        assert_eq!(audio.music_ticks(7), 0);
        audio.play_music(None, (HOW, 0), 10, settings);
        assert_eq!(audio.music_ticks(10), SILENT_RATE / 60);
        assert!(!audio.is_music_playing());
        assert!(!audio.has_music_played_once(309));
        assert!(audio.has_music_played_once(310));
        audio.stop_music();
        assert!(!audio.has_music_played_once(310));

        let file = || Stream::Memory(Cursor::new(b"fLaC and more".to_vec()));
        assert!(!audio.play_sound(("a", file()), HOW, 0, settings));
        assert!(!audio.play_known_sound("a", HOW, 0));
    }

    #[test]
    fn with_a_speaker() {
        let game = testing::game(Vec::new());
        let settings = (&game.player_settings.audio, &game.files);
        let file = |bytes: &[u8]| Stream::Memory(Cursor::new(bytes.to_vec()));
        let wave = testing::wave(22050, 2, 9000);
        let speaker = Speaker::new(44100);
        let mut audio = Audio::default();
        audio.connect(speaker.clone(), settings.0);
        audio.play_music(Some(("a".into(), file(&wave))), (HOW, 0), 0, settings);
        assert!(audio.is_music_playing());
        output::take_messages();
        let unknown = Some(("b.flac".into(), file(b"fLaC and more")));
        audio.play_music(unknown, (HOW, 0), 0, settings);
        let messages = output::take_messages();
        let text = "Couldn't play BGM b.flac. Format not supported";
        assert!(messages.len() == 1 && messages[0].text == text);

        assert!(audio.play_sound(("a", file(&wave)), HOW, 0, settings));
        assert!(audio.play_known_sound("a", HOW, 0));
        audio.forget_sounds();
        assert!(!audio.play_known_sound("a", HOW, 0));

        // The next game begins without the music of the last one
        audio.play_music(Some(("a".into(), file(&wave))), (HOW, 0), 0, settings);
        let mut next = Audio::default();
        next.connect(speaker, settings.0);
        assert!(!next.is_music_playing());
    }
}
