//! `headless sound SCRIPT [--out FILE] [--rate N]`: plays sounds as a list of commands says,
//! without a game. The same commands and output as `reference/host/sound.cpp`.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::Arc;

use super::play::FIXED_TIME;
use super::{Failure, Outcome, fnv1a};
use crate::engine::output;
use crate::files::{Stream, View};
use crate::sound::cache::{self, SoundCache};
use crate::sound::decoder::Decoder;
use crate::sound::midi::Synth;
use crate::sound::midi::fm::FmSynth;
use crate::sound::midi::soundfont::{SoundFont, SoundFontSynth};
use crate::sound::mixer::{Mixer, Sounding};
use crate::sound::resampler::Resampler;

/// The settings of the player leave a volume as it is if the new one is out of range.
fn set_percent(setting: &mut i32, volume: i32) {
    if (0..=100).contains(&volume) {
        *setting = volume;
    }
}

/// In place of instruments: prints what the MIDI player sends
struct MessagePrinter;

impl Synth for MessagePrinter {
    fn message(&mut self, message: u32) {
        println!("M {message:06x}");
    }

    fn sysex(&mut self, message: &[u8]) {
        let bytes = message.iter().map(|byte| format!("{byte:02x}"));
        println!("X {}", bytes.collect::<String>());
    }

    fn read(&mut self, samples: &mut [i16]) {
        samples.fill(0);
    }
}

struct Commands {
    rate: u32,
    mixer: Mixer,
    sounds: SoundCache,
    soundfont: Option<Arc<SoundFont>>,
    /// The original has told whether it has a soundfont.
    has_told: bool,
    /// With a [`MessagePrinter`]
    midi: Option<Decoder>,
    fm: Option<FmSynth>,
    /// With the soundfont of the command `sf`
    sf: Option<SoundFontSynth>,
    decoder: Option<Decoder>,
    /// All samples
    raw: Option<BufWriter<File>>,
}

pub fn run(args: &[String]) -> Outcome {
    let usage = || Failure::Usage("usage: headless sound SCRIPT [--out FILE] [--rate N]".into());
    let (mut script, mut raw, mut rate) = (None, None, 44100);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => {
                let path = args.next().ok_or_else(usage)?;
                raw = Some(BufWriter::new(File::create(path)?));
            }
            "--rate" => {
                let rate_text = args.next().ok_or_else(usage)?;
                rate = rate_text.parse().map_err(|_| usage())?;
            }
            _ => script = Some(arg),
        }
    }
    let script = std::fs::read_to_string(script.ok_or_else(usage)?)?;
    output::set_callback(|level, message| println!("LOG {} {message}", level as i32));
    let mut commands = Commands {
        rate,
        mixer: Mixer::new(rate),
        sounds: SoundCache::default(),
        soundfont: None,
        has_told: false,
        midi: None,
        fm: None,
        sf: None,
        decoder: None,
        raw,
    };
    for line in script.lines() {
        if !line.is_empty() && !line.starts_with('#') {
            commands.run(line)?;
        }
    }
    if let Some(raw) = &mut commands.raw {
        raw.flush()?;
    }
    Ok(())
}

/// The words of a line, and its rest as the name of a file
struct Words<'a>(&'a str);

impl<'a> Words<'a> {
    fn next(&mut self) -> &'a str {
        let line = self.0.trim_start();
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        self.0 = rest;
        word
    }

    fn number(&mut self) -> i32 {
        self.next().parse().unwrap_or(0)
    }

    fn file(&mut self) -> &'a str {
        self.0.trim_start()
    }
}

fn open_file(path: &str) -> Option<Stream> {
    View::disk(None).open(path, &[]).ok()
}

impl Commands {
    fn run(&mut self, line: &str) -> Outcome {
        let mut words = Words(line);
        match words.next() {
            "reset" => {
                self.mixer = Mixer::new(self.rate);
                self.sounds = SoundCache::default();
                self.has_told = false;
            }
            "bgm" => {
                let (volume, pitch) = (words.number(), words.number());
                let (fade_in, balance) = (words.number(), words.number());
                let how = Sounding {
                    volume,
                    pitch,
                    balance,
                };
                self.play_music(words.file(), how, fade_in);
            }
            "stop" => self.mixer.stop_music(),
            "pause" => self.mixer.pause_music(true),
            "resume" => self.mixer.pause_music(false),
            "fade" => {
                let time = words.number();
                let fade = |music: &mut Resampler| music.decoder_mut().fade(0, time);
                self.mixer.change_music(fade);
            }
            "volume" => {
                let volume = words.number();
                let change = |music: &mut Resampler| music.decoder_mut().set_volume(volume);
                self.mixer.change_music(change);
            }
            "pitch" => {
                let pitch = words.number();
                self.mixer.change_music(|music| music.set_pitch(pitch));
            }
            "balance" => {
                let balance = words.number();
                let change = |music: &mut Resampler| music.decoder_mut().set_balance(balance);
                self.mixer.change_music(change);
            }
            "se" => {
                let how = Sounding {
                    volume: words.number(),
                    pitch: words.number(),
                    balance: words.number(),
                };
                self.play_sound(words.file(), how);
            }
            "se-stop" => self.mixer.stop_sounds(),
            "music-volume" => set_percent(&mut self.mixer.music_volume, words.number()),
            "sound-volume" => set_percent(&mut self.mixer.sound_volume, words.number()),
            "soundfont" => self.set_soundfont(words.file()),
            "decode" => {
                let (frames, count) = (words.number(), words.number());
                for _ in 0..count {
                    self.decode(frames as usize)?;
                }
            }
            "open" => {
                self.decoder = self.open(words.file());
                match &self.decoder {
                    Some(decoder) => {
                        let (kind, format) = (decoder.kind(), decoder.format());
                        println!("O {} {}/{}", kind.name(), format.rate, format.channels);
                    }
                    None => println!("O -"),
                }
            }
            "read" => {
                let (size, count) = (words.number(), words.number());
                for _ in 0..count {
                    self.read(size as usize)?;
                }
            }
            "rewind" => {
                if let Some(decoder) = &mut self.decoder {
                    decoder.rewind();
                }
            }
            "loop" => {
                if let Some(decoder) = &mut self.decoder {
                    decoder.set_looping(words.number() != 0);
                }
            }
            "midi" => {
                self.midi = None;
                let file = open_file(words.file());
                self.midi =
                    file.and_then(|file| Decoder::open(file, |_| Some(Box::new(MessagePrinter))));
                println!("O {}", i32::from(self.midi.is_some()));
                if let Some(midi) = &mut self.midi {
                    midi.set_looping(true);
                }
            }
            "midi-close" => self.midi = None,
            "fm" => self.fm = Some(FmSynth::new()),
            "sf" => {
                let font = open_file(words.file()).and_then(SoundFont::read);
                self.sf = font.map(|font| SoundFontSynth::new_checked(Arc::new(font)));
                println!("O {}", i32::from(self.sf.is_some()));
            }
            name => match (
                name.split_once('-'),
                &mut self.midi,
                &mut self.fm,
                &mut self.sf,
            ) {
                (Some(("midi", _)), Some(midi), ..) => run_midi(midi, name, words)?,
                (Some(("fm", name)), _, Some(fm), _) => {
                    run_synth(fm, 'F', name, words, &mut self.raw)?;
                }
                (Some(("sf", name)), .., Some(sf)) => {
                    run_synth(sf, 'S', name, words, &mut self.raw)?;
                }
                // After a file that could not be opened
                (Some(("midi" | "sf", _)), ..) => {}
                _ => return Err(Failure::Usage(format!("sound: bad command: {line}"))),
            },
        }
        Ok(())
    }

    /// `AudioDecoder::Create` and `Open`
    fn open(&mut self, path: &str) -> Option<Decoder> {
        let file = open_file(path)?;
        let (font, has_told) = (&self.soundfont, &mut self.has_told);
        let mut decoder = Decoder::open(file, |_| {
            Some(match font {
                Some(font) => Box::new(SoundFontSynth::new_checked(font.clone())),
                None => {
                    if !std::mem::replace(has_told, true) {
                        output::debug(format_args!("Fluidsynth: Could not load soundfont."));
                    }
                    Box::new(FmSynth::new())
                }
            })
        })?;
        decoder.seed(FIXED_TIME as u32);
        Some(decoder)
    }

    fn set_soundfont(&mut self, path: &str) {
        self.soundfont = open_file(path).and_then(SoundFont::read).map(Arc::new);
        // The original tells it only if it had one before
        self.has_told = self.soundfont.is_some();
    }

    fn play_music(&mut self, path: &str, how: Sounding, fade_in: i32) {
        if open_file(path).is_none() {
            // The original has no name for a file that is not there
            output::warning(format_args!("Couldn't play BGM : File not readable"));
            return;
        }
        let music = self.open(path);
        let music = music.and_then(|decoder| how.music(decoder, fade_in, self.rate));
        let is_fine = music.is_some();
        if self.mixer.play_music(music) && !is_fine {
            output::warning(format_args!(
                "Couldn't play BGM {path}. Format not supported"
            ));
        }
    }

    fn play_sound(&mut self, path: &str, how: Sounding) {
        let sound = match self.sounds.get(path, 0) {
            Some(sound) => sound,
            None => {
                let Some(decoder) = self.open(path) else {
                    println!("not supported");
                    return;
                };
                self.sounds.insert(path, decoder, 0)
            }
        };
        let voice = how.sound(cache::decoder(sound), self.rate);
        if !self.mixer.play_sound(voice) {
            output::debug(format_args!(
                "Couldn't play {path} SE. No free channel available"
            ));
        }
    }

    /// One buffer of the loudspeaker, and what the game can ask about the music then
    fn decode(&mut self, frames: usize) -> Outcome {
        let mut samples = vec![0; frames * 2];
        let mixer = &mut self.mixer;
        mixer.read(&mut samples);
        print!(
            "D {} ticks={} once={} playing={} type={}",
            hash(&samples),
            mixer.music_ticks(),
            i32::from(mixer.has_music_played_once()),
            i32::from(mixer.is_music_playing()),
            mixer.music_kind().map_or("", |kind| kind.name()),
        );
        match mixer.music_format() {
            Some(format) => println!(" format={}/{}", format.rate, format.channels),
            None => println!(),
        }
        write_raw(&mut self.raw, &samples)
    }

    fn read(&mut self, size: usize) -> Outcome {
        let Some(decoder) = &mut self.decoder else {
            return Ok(());
        };
        let mut samples = vec![0; size];
        let count = decoder.read(&mut samples).map_or(-1, |count| count as i64);
        println!(
            "R {} {count} ticks={} finished={} loops={}",
            hash(&samples),
            decoder.ticks(),
            i32::from(decoder.is_finished()),
            decoder.loop_count(),
        );
        write_raw(&mut self.raw, &samples)
    }
}

/// The MIDI player with its messages in place of the sound
fn run_midi(midi: &mut Decoder, name: &str, mut words: Words) -> Outcome {
    match name {
        "midi-volume" => midi.set_volume(words.number()),
        "midi-fade" => midi.fade(words.number(), words.number()),
        "midi-balance" => midi.set_balance(words.number()),
        "midi-pitch" => _ = midi.set_pitch(words.number()),
        "midi-decode" => {
            let (frames, count) = (words.number(), words.number());
            for _ in 0..count {
                midi.update(0);
                let mut samples = vec![0; frames as usize * 2];
                let written = midi.read(&mut samples).unwrap_or(0) / 2;
                let is_finished = i32::from(midi.is_finished());
                let (ticks, loops) = (midi.ticks(), midi.loop_count());
                println!("T {written} ticks={ticks} finished={is_finished} loops={loops}");
            }
        }
        _ => return Err(Failure::Usage(format!("sound: bad command: {name}"))),
    }
    Ok(())
}

/// A synthesizer alone. `letter` begins the lines that it prints.
fn run_synth(
    synth: &mut dyn Synth,
    letter: char,
    name: &str,
    mut words: Words,
    raw: &mut Option<BufWriter<File>>,
) -> Outcome {
    match name {
        "message" => synth.message(u32::from_str_radix(words.next(), 16).unwrap_or(0)),
        "sysex" => {
            let digits = words.file().as_bytes().chunks_exact(2);
            let bytes = digits.map(|digits| {
                let digits = std::str::from_utf8(digits).unwrap_or("");
                u8::from_str_radix(digits, 16).unwrap_or(0)
            });
            synth.sysex(&bytes.collect::<Vec<_>>());
        }
        "decode" => {
            let (frames, count) = (words.number(), words.number());
            for _ in 0..count {
                let mut samples = vec![0; frames as usize * 2];
                synth.read(&mut samples);
                println!("{letter} {}", hash(&samples));
                write_raw(raw, &samples)?;
            }
        }
        _ => return Err(Failure::Usage(format!("sound: bad command: {name}"))),
    }
    Ok(())
}

fn bytes(samples: &[i16]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

fn hash(samples: &[i16]) -> String {
    format!("{:016x}", fnv1a(&bytes(samples)))
}

fn write_raw(raw: &mut Option<BufWriter<File>>, samples: &[i16]) -> Outcome {
    if let Some(raw) = raw {
        raw.write_all(&bytes(samples))?;
    }
    Ok(())
}
