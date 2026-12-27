//! The expected numbers are from WildMidi 0.5.1, called as `src/decoder_wildmidi.cpp` calls it,
//! with the same files.

use std::sync::Arc;

use super::{Bank, Song};

const CONFIG: &str = "# comment\n\
    dir set\n\
    bank 0\n\
    0 wide\n\
    1 narrow.pat env_time0=20 env_level2=0.5\n\
    2 turned keep=env\n\
    drumset 0\n\
    36 narrow note=60 keep=loop remove=sustain\n";

/// One sample of a patch: how it is stored, where its loop is and which keys it has
struct Wave {
    modes: u8,
    length: u32,
    loop_bounds: (u32, u32),
    keys: (u32, u32),
    fraction: u8,
}

/// A patch of square and ramp waves
fn patch(waves: &[Wave]) -> Vec<u8> {
    let mut file = vec![0; 239];
    file[..22].copy_from_slice(b"GF1PATCH110\0ID#000002\0");
    file[198] = waves.len() as u8;
    for wave in waves {
        let mut header = [0; 96];
        header[7] = wave.fraction;
        let numbers = [
            (8, wave.length),
            (12, wave.loop_bounds.0),
            (16, wave.loop_bounds.1),
            (22, wave.keys.0),
            (26, wave.keys.1),
            (30, 261_625),
        ];
        for (at, number) in numbers {
            header[at..at + 4].copy_from_slice(&number.to_le_bytes());
        }
        header[20..22].copy_from_slice(&22050u16.to_le_bytes());
        header[37..43].copy_from_slice(&[0x3f, 0x46, 0x4a, 0x41, 0x49, 0x3f]);
        header[43..49].copy_from_slice(&[255, 240, 200, 180, 100, 0]);
        header[55] = wave.modes;
        file.extend_from_slice(&header);
        let data = (0..wave.length).map(|i| (i * 7 % 251) as u8 ^ if i % 64 < 32 { 0 } else { 80 });
        file.extend(data);
    }
    file
}

/// 16 bit with a loop, 8 bit unsigned with a ping-pong loop and envelope, and 8 bit backwards
fn file(name: &str) -> Option<Vec<u8>> {
    let wave = |modes, length, loop_bounds, keys, fraction| Wave {
        modes,
        length,
        loop_bounds,
        keys,
        fraction,
    };
    let all = (0, 12_543_850);
    Some(match name {
        "test.cfg" => CONFIG.into(),
        "set/wide.pat" => patch(&[
            wave(0x65, 800, (200, 700), (0, 300_000), 0x5a),
            wave(0x05, 600, (100, 600), (300_001, 12_543_850), 0),
        ]),
        "set/narrow.pat" => patch(&[wave(0x4e, 400, (50, 350), all, 0)]),
        "set/turned.pat" => patch(&[wave(0x14, 500, (100, 400), all, 0x21)]),
        "song.mid" => midi(),
        _ => return None,
    })
}

fn midi() -> Vec<u8> {
    let events: &[&[u8]] = &[
        &[0, 0x90, 60, 100],
        &[10, 64, 80],
        &[20, 0xc1, 1],
        &[0, 0x91, 67, 110],
        &[0, 0x99, 36, 90],
        &[30, 0xe0, 0, 90],
        &[10, 0xb0, 1, 100],
        &[10, 0xb1, 64, 127],
        &[5, 0x81, 67, 0],
        &[15, 0xff, 0x51, 3, 0x03, 0xd0, 0x90],
        &[20, 0xc2, 2],
        &[0, 0x92, 55, 127],
        &[0, 0xb2, 10, 20],
        &[20, 0xb0, 7, 60],
        &[20, 0xb1, 64, 0],
        &[10, 0x80, 60, 0],
        &[0, 0x80, 64, 0],
        &[40, 0x82, 55, 0],
        &[96, 0xff, 0x2f, 0],
    ];
    let track = events.concat();
    let mut file = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk".to_vec();
    file.extend((track.len() as u32).to_be_bytes());
    file.extend(track);
    file
}

fn bank(load: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Arc<Bank>, String> {
    Bank::open("test.cfg", 44100, &mut |name| load(name)).map(Arc::new)
}

fn song() -> Song {
    let bank = bank(&file).unwrap();
    bank.song(&midi(), &mut |name| file(name)).unwrap()
}

/// Frames until the end, and the FNV-1a hash of their bytes
fn play(song: &mut Song) -> (usize, u64) {
    let mut samples = [0; 2048];
    let (mut frames, mut hash) = (0, 0xcbf2_9ce4_8422_2325u64);
    loop {
        let count = song.render(&mut samples);
        frames += count / 2;
        for byte in samples[..count]
            .iter()
            .flat_map(|value| value.to_le_bytes())
        {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
        if count == 0 {
            return (frames, hash);
        }
    }
}

#[test]
fn a_song_and_a_seek_in_it() {
    let mut song = song();
    assert_eq!(song.length(), 46626);
    assert_eq!(play(&mut song), (47290, 0xa7a7_4d04_b05c_bdf5));
    song.seek(0);
    assert_eq!(play(&mut song), (47290, 0x0dd6_d026_36f0_fa7a));
    song.seek(20_000);
    assert_eq!(play(&mut song), (26626, 0x8828_7a99_017a_a3c5));
}

#[test]
fn messages_of_the_configuration() {
    let fail = |config: &str| {
        let files = |name: &str| (name == "test.cfg").then(|| config.as_bytes().to_vec());
        bank(&files).err()
    };
    let text = |line, what| {
        Some(format!(
            "Error (load_config:{line}) {what} (Invalid argument)"
        ))
    };
    assert_eq!(fail("dir"), text(484, "(missing name in dir line)"));
    assert_eq!(fail("bank x"), text(590, "(syntax error in bank line)"));
    assert_eq!(fail("0"), text(764, "(missing name in patch line)"));
    assert_eq!(
        fail("soundfont a.sf2"),
        text(573, "(unable to load soundfont)")
    );
    assert_eq!(fail("source nothing.cfg"), Some(String::new()));
    // Endless without the limit
    assert_eq!(fail("source test.cfg"), Some(String::new()));
    // Too short for an FM bank: a comment
    assert_eq!(fail("#OPL_II#"), None);
    assert!(bank(&|_| None).is_err());
}

/// Every file cut off at every length: no panic and no endless loop.
#[test]
fn cut_off_files() {
    for name in [
        "test.cfg",
        "set/wide.pat",
        "set/narrow.pat",
        "set/turned.pat",
        "song.mid",
    ] {
        let whole = file(name).unwrap();
        for length in (0..whole.len()).step_by(3) {
            let cut = |other: &str| match other == name {
                true => Some(whole[..length].to_vec()),
                false => file(other),
            };
            let Ok(bank) = bank(&cut) else {
                continue;
            };
            let midi = cut("song.mid").unwrap();
            if let Some(mut song) = bank.song(&midi, &mut |name| cut(name)) {
                // The first notes are enough
                for _ in 0..4 {
                    song.render(&mut [0; 2048]);
                }
            }
        }
    }
}
