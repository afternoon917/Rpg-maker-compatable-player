//! Music and sounds: when they start, stop and change, and all that is heard.

use super::interpreter::Numbers;
use super::*;
use crate::lcf::{Music, Sound};
use EventCommand as C;

/// A song of `notes` in two channels, 96 ticks each. `loop_from` is the note that it goes on
/// with after the last one.
fn midi(notes: &[u8], loop_from: Option<usize>) -> Vec<u8> {
    // A quarter note lasts 0.25 seconds
    let mut track = vec![0, 0xFF, 0x51, 3, 0x03, 0xD0, 0x90];
    track.extend([0, 0xC0, 11, 0, 0xC1, 48, 0, 0xB1, 7, 80, 0, 0xB1, 10, 30]);
    for (number, &note) in notes.iter().enumerate() {
        if loop_from == Some(number) {
            track.extend([0, 0xB0, 111, 0]);
        }
        track.extend([0, 0x90, note, 100, 0, 0x91, note - 12, 90]);
        track.extend([80, 0x80, note, 0, 16, 0x81, note - 12, 0]);
    }
    track.extend([0, 0xFF, 0x2F, 0]);
    let mut file = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk".to_vec();
    file.extend((track.len() as u32).to_be_bytes());
    file.extend(track);
    file
}

fn chunk(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let size = content.len() as u32;
    let padding = &[0][..content.len() % 2];
    [name, &size.to_le_bytes()[..], content, padding].concat()
}

/// A soundfont with one instrument for everything: a triangle wave of 100 samples that repeats
fn soundfont() -> Vec<u8> {
    let name = |name: &str| {
        let mut bytes = name.as_bytes().to_vec();
        bytes.resize(20, 0);
        bytes
    };
    let numbers = |numbers: &[u16]| -> Vec<u8> {
        let bytes = numbers.iter().flat_map(|number| number.to_le_bytes());
        bytes.collect()
    };
    let wave = (0..500).map(|index| (index % 100 - 50_i32).abs() * 1200 - 30_000);
    let mut samples: Vec<_> = wave
        .flat_map(|sample| (sample as i16).to_le_bytes())
        .collect();
    samples.extend([0; 92]);
    let info = [chunk(b"ifil", &[2, 0, 1, 0]), chunk(b"INAM", b"test")].concat();
    // Number and bank, first zone, six bytes for nothing
    let preset = |title, zone| [name(title), numbers(&[0, 0, zone, 0, 0, 0, 0, 0, 0])].concat();
    let header = {
        let places = [0_u32, 500, 100, 400, 44100];
        let places: Vec<_> = places
            .iter()
            .flat_map(|place| place.to_le_bytes())
            .collect();
        [name("wave"), places, vec![69, 0, 0, 0, 1, 0]].concat()
    };
    let (instrument, mode, sample) = (41, 54, 53);
    let lists = [
        chunk(b"phdr", &[preset("all", 0), preset("EOP", 1)].concat()),
        chunk(b"pbag", &numbers(&[0, 0, 1, 0])),
        chunk(b"pmod", &[0; 10]),
        chunk(b"pgen", &numbers(&[instrument, 0, 0, 0])),
        chunk(
            b"inst",
            &[name("all"), numbers(&[0]), name("EOI"), numbers(&[1])].concat(),
        ),
        chunk(b"ibag", &numbers(&[0, 0, 2, 0])),
        chunk(b"imod", &[0; 10]),
        chunk(b"igen", &numbers(&[mode, 1, sample, 0, 0, 0])),
        chunk(b"shdr", &[header, name("EOS"), vec![0; 26]].concat()),
    ];
    let content = [
        b"sfbk".to_vec(),
        chunk(b"LIST", &[&b"INFO"[..], &info].concat()),
        chunk(
            b"LIST",
            &[b"sdta".to_vec(), chunk(b"smpl", &samples)].concat(),
        ),
        chunk(b"LIST", &[b"pdta".to_vec(), lists.concat()].concat()),
    ];
    chunk(b"RIFF", &content.concat())
}

/// Files for the names in [`MUSIC`] and [`SOUNDS`]
fn files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("Music/long.wav", wave(22050, 2, 60000)),
        ("Music/short.wav", wave(44100, 1, 9000)),
        ("Music/song.mid", midi(&[60, 64, 67, 72, 71, 67], Some(2))),
        ("Music/once.mid", midi(&[72, 48, 50], None)),
        ("Music/junk.wav", b"RIFF and more".to_vec()),
        ("Music/linked.link", b"Music\\short.wav\r\n".to_vec()),
        ("Music/lost.link", b"Music/nothing.wav".to_vec()),
        ("Sound/click.wav", wave(11025, 1, 700)),
        ("Sound/bell.wav", wave(44100, 2, 30000)),
        ("Sound/tune.mid", midi(&[80, 84], None)),
        ("Sound/junk.wav", b"RIFF and more".to_vec()),
        ("Sound/flac.wav", b"fLaC and more".to_vec()),
        ("Sound/empty.wav", Vec::new()),
        ("Sound/linked.link", b"Sound\\click.wav".to_vec()),
        ("Sound/lost.link", b"Sound/nothing.wav".to_vec()),
        ("Sound/(file).wav", wave(8000, 1, 500)),
    ]
}

const MUSIC: [&str; 12] = [
    "long", "long", "short", "song", "song", "once", "linked", "lost", "junk", "none", "(OFF)", "",
];
const SOUNDS: [&str; 13] = [
    "click", "click", "bell", "bell", "tune", "linked", "lost", "junk", "flac", "empty", "(file)",
    "(OFF)", "none",
];

fn play_music(name: &str, how: [i32; 4]) -> EventCommand {
    text_command(C::PLAY_BGM, 0, name, &how)
}

fn play_sound(name: &str, how: [i32; 3]) -> EventCommand {
    text_command(C::PLAY_SOUND, 0, name, &how)
}

/// Variable 1 counts if the music has played once, variable 2 gets its position.
fn look_at_music() -> Vec<EventCommand> {
    vec![
        command(C::CONDITIONAL_BRANCH, &[9, 0, 0, 0, 0, 0]),
        count_in(1, 1),
        command(C::END_BRANCH, &[]),
        command(C::CONTROL_VARS, &[0, 2, 2, 0, 7, 8, 0]),
    ]
}

fn sound_case<'a>(name: &'a str, database: &'a Database, commands: Vec<EventCommand>) -> Case<'a> {
    let map = map_with(vec![
        event(1, 8, 3, EventPage::TRIGGER_AUTO_START, commands),
        event(2, 9, 3, EventPage::TRIGGER_PARALLEL, look_at_music()),
    ]);
    Case {
        sound: true,
        files: files(),
        ..Case::new(name, database, vec![map])
    }
}

/// One change after the other, each long enough to hear it.
#[test]
fn music_changes() {
    let normal = [0, 100, 100, 50];
    let mut commands = vec![
        play_music("long", normal),
        wait(3),
        // The same again only changes what differs
        play_music("long", [0, 60, 100, 50]),
        wait(3),
        play_music("LONG", [0, 60, 140, 20]),
        wait(3),
        play_music("long", [2000, 90, 50, 90]),
        wait(5),
        command(C::MEMORIZE_BGM, &[]),
        play_music("song", [500, 100, 100, 50]),
        wait(8),
        play_music("song", [0, 50, 200, 50]),
        wait(20),
        command(C::FADE_OUT_BGM, &[1000]),
        wait(5),
        // While it fades
        play_music("song", [0, 100, 80, 0]),
        wait(8),
        command(C::PLAY_MEMORIZED_BGM, &[]),
        wait(5),
        command(C::FADE_OUT_BGM, &[300]),
        wait(8),
        play_music("long", normal),
        wait(2),
        play_music("(OFF)", normal),
        wait(2),
    ];
    for name in ["short", "once", "linked", "lost", "junk", "none"] {
        commands.extend([play_music(name, normal), wait(9)]);
    }
    commands.push(command(C::ERASE_EVENT, &[]));
    let database = database();
    let game = compare_with_original(&Case {
        frames: 900,
        ..sound_case("music-changes", &database, commands)
    });
    assert!(game.variables.get(1) > 0);
}

/// A soundfont in the folder of the game plays the MIDI files.
#[test]
fn soundfont_of_a_game() {
    // One song only: the port begins every song with a new synthesizer, whose noise is another
    let commands = vec![
        play_music("song", [200, 100, 100, 50]),
        wait(20),
        play_music("song", [0, 70, 150, 10]),
        wait(30),
        command(C::FADE_OUT_BGM, &[2000]),
        wait(25),
        command(C::ERASE_EVENT, &[]),
    ];
    let database = database();
    let play = |name, config| {
        let mut case = sound_case(name, &database, commands.clone());
        case.files.push(("easyrpg.soundfont", soundfont()));
        let game = compare_with_original(&Case {
            frames: 500,
            config,
            ..case
        });
        assert!(game.variables.get(1) > 0);
        game
    };
    let mut game = play("soundfont", None);
    let settings = (&game.player_settings.audio, &game.files);
    let status = game.audio.soundfonts.check(settings.0, settings.1);
    assert_eq!(status, (true, "Using soundfont easyrpg.soundfont".into()));
    play("soundfont-off", Some("[Audio]\nFluidsynth=0\n"));
}

/// More of them at once than there are channels, and all kinds of values and files
#[test]
fn sounds_at_once() {
    let mut commands = Vec::new();
    for volume in 0..20 {
        for name in ["bell", "tune"] {
            commands.push(play_sound(name, [volume * 10, 50 + volume * 8, volume * 5]));
        }
    }
    commands.extend([wait(10), play_sound("(OFF)", [100, 100, 50]), wait(1)]);
    for name in SOUNDS {
        commands.extend([
            play_sound(name, [100, 100, 50]),
            wait(1),
            play_sound(name, [30, 200, 0]),
            wait(2),
        ]);
    }
    for how in [[-1, 100, 50], [101, 0, 50], [100, 10, 101], [100, 400, -1]] {
        commands.extend([play_sound("bell", how), wait(3)]);
    }
    commands.push(command(C::ERASE_EVENT, &[]));
    let database = database();
    compare_with_original(&Case {
        frames: 700,
        ..sound_case("sounds-at-once", &database, commands)
    });
}

/// The music of the inn: the night ends with it, but does not last longer than 10 seconds.
#[test]
fn nights_in_an_inn() {
    // The last one is longer than an inn waits
    let music = [
        ("once", 100),
        ("song", 100),
        ("short", 100),
        ("none", 100),
        ("(OFF)", 100),
        ("long", 20),
    ];
    for (number, (name, tempo)) in music.into_iter().enumerate() {
        let mut database = database();
        database.system.inn_music = Music {
            name: name.into(),
            fadein: 0,
            volume: 100,
            tempo,
            balance: 50,
        };
        database.system.decision_se = Sound {
            name: "click".into(),
            volume: 80,
            tempo: 100,
            balance: 50,
        };
        let commands = vec![
            play_music("long", [0, 100, 100, 50]),
            command(C::SHOW_INN, &[0, 0, 1]),
            command(C::STAY, &[]),
            count_in(1, 3),
            command(C::NO_STAY, &[]),
            count_in(1, 4),
            command(C::END_INN, &[]),
            command(C::WAIT, &[10]),
        ];
        let name = format!("inn-music-{number}");
        let game = compare_with_original(&Case {
            frames: 1000,
            keys: |frame| match frame % 20 {
                0 => vec![Button::Decision],
                _ => Vec::new(),
            },
            ..sound_case(&name, &database, commands)
        });
        assert!(game.variables.get(3) > 0);
    }
}

/// Any change at any time
#[test]
fn random_sounds() {
    let database = database();
    for seed in 1..=12 {
        let mut numbers = Numbers(seed);
        let n = &mut numbers;
        let mut commands = Vec::new();
        for _ in 0..60 {
            let volume = n.between(-5, 105);
            let tempo = n.one_of(&[0, 49, 50, 80, 100, 100, 100, 101, 150, 200, 201, 400]);
            let balance = n.one_of(&[-1, 0, 30, 50, 50, 50, 80, 100, 101]);
            commands.push(match n.below(10) {
                0..=3 => {
                    let name = MUSIC[n.below(MUSIC.len() as u32) as usize];
                    let fade_in = n.one_of(&[-1, 0, 0, 0, 100, 700, 3000]);
                    play_music(name, [fade_in, volume, tempo, balance])
                }
                4..=6 => {
                    let name = SOUNDS[n.below(SOUNDS.len() as u32) as usize];
                    play_sound(name, [volume, tempo, balance])
                }
                7 => command(C::FADE_OUT_BGM, &[n.one_of(&[-1, 0, 1, 200, 1500])]),
                8 => command(C::MEMORIZE_BGM, &[]),
                _ => command(C::PLAY_MEMORIZED_BGM, &[]),
            });
            commands.push(wait(n.one_of(&[0, 0, 1, 2, 4, 9])));
        }
        commands.push(command(C::ERASE_EVENT, &[]));
        compare_with_original(&Case {
            frames: 900,
            ..sound_case(&format!("random-sounds-{seed}"), &database, commands)
        });
    }
}
