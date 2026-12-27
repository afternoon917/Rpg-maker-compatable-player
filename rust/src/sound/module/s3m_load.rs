//! `src/loaders/s3m_load.c`: Scream Tracker 3 S3M files.

use super::effects::fx;
use super::format::{
    Event, KEY_OFF, MAX_SAMPLE_SIZE, PeriodType, ReadEvent, SAMPLE_16BIT, SAMPLE_LOOP,
    SAMPLE_STEREO, Song, SubInstrument, flow_mode, quirk,
};
use super::hio::{Input, byte, le16, le32};
use super::sample::{self, Budget, Source, Stored};

/// Where a pattern or an instrument starts: a number of 16 bytes
fn paragraph(number: u32) -> i64 {
    i64::from(number) * 16
}

pub fn load(song: &mut Song, file: &mut Input, budget: &mut Budget) -> Option<()> {
    let mut header = [0; 96];
    if file.read(&mut header) != header.len() {
        return None;
    }
    let orders = le16(&header, 32);
    let instruments = le16(&header, 34);
    let patterns = le16(&header, 36);
    let flags = le16(&header, 38);
    let version = le16(&header, 40);
    let ffi = le16(&header, 42);
    if ffi != 1 && ffi != 2 {
        return None;
    }
    if orders > 255 || instruments > 255 || patterns > 255 || header[44..48] != *b"SCRM" {
        return None;
    }
    if flags & 0x10 != 0 {
        song.period_type = PeriodType::ModRange;
    }
    if flags & 0x40 != 0 {
        song.quirk |= quirk::VSALL;
    }
    song.spd = i32::from(header[49]);
    song.bpm = i32::from(header[50]);

    let master = i32::from(header[51]);
    song.mvolbase = 48;
    let stereo;
    if ffi == 1 {
        song.mvol = (((master & 0xf) + 1) * 0x10).clamp(0x10, 0x7f);
        stereo = master & 0x10 != 0;
    } else if master == 0x02 || master == 0x12 {
        song.mvol = 0x20;
        stereo = master & 0x10 != 0;
    } else {
        stereo = master & 0x80 != 0;
        song.mvol = match master & 0x7f {
            0 => 48,
            volume => volume.max(16),
        };
    }
    if !stereo {
        song.mvol = song.mvol * 8 / 11;
    }

    song.chn = 0;
    for i in 0..32 {
        let setting = header[64 + i];
        if setting == 0xff {
            continue;
        }
        song.chn = i + 1;
        let kind = setting & 0x1f;
        song.xxc[i].pan = match kind {
            0..8 if stereo => 0x30,
            8..16 if stereo => 0xc0,
            _ => 0x80,
        };
    }

    song.len = i32::from(orders);
    let len = usize::from(orders);
    if file.read(&mut song.xxo[..len]) != len {
        return None;
    }
    // The number of patterns in the header is not trusted
    let highest = song.xxo[..len].iter().filter(|&&o| o < 0xfe).max();
    let pat = highest
        .map_or(0, |&o| i32::from(o) + 1)
        .min(i32::from(patterns));
    if pat == 0 {
        return None;
    }

    let ins = i32::from(instruments);
    let mut instrument_at = [0; 255];
    for at in instrument_at.iter_mut().take(usize::from(instruments)) {
        *at = u32::from(file.read16l());
    }
    let mut pattern_at = [0; 255];
    for at in pattern_at.iter_mut().take(usize::from(patterns)) {
        *at = u32::from(file.read16l());
    }
    if header[53] == 0xfc {
        for i in 0..32 {
            let pan = file.read8();
            if pan & 0x20 != 0 {
                song.xxc[i].pan = i32::from(pan << 4);
            }
        }
    }

    song.c4rate = 8363;
    song.flow_mode = flow_mode::ST3_321;
    if version == 0x1300 {
        song.quirk |= quirk::VSALL;
    }
    song.quirk |= quirk::ST3BUGS;

    song.init_patterns(pat, pat * song.chn as i32)?;
    let mut ignored = Event::default();
    for i in 0..pat {
        song.alloc_pattern_tracks(i, 64)?;
        if pattern_at[i as usize] == 0 {
            continue;
        }
        file.seek(paragraph(pattern_at[i as usize]));
        load_pattern(song, i, &mut ignored, file)?;
    }

    song.init_instruments(ins, ins)?;
    for (i, &at) in instrument_at
        .iter()
        .enumerate()
        .take(usize::from(instruments))
    {
        file.seek(paragraph(at));
        let mut head = [0; 80];
        if file.read(&mut head) != head.len() {
            return None;
        }
        if head[0] >= 2 {
            return None;
        }
        let segment = u32::from(le16(&head, 14)) + (u32::from(head[13]) << 16);
        let length = le32(&head, 16);
        if length > MAX_SAMPLE_SIZE as u32 {
            return None;
        }
        if head[0] == 1 && head[76..80] != *b"SCRS" {
            return None;
        }
        let kind = head[31];
        let sample = &mut song.samples[i];
        sample.len = length as i32;
        sample.lps = le32(&head, 20) as i32;
        sample.lpe = le32(&head, 24) as i32;
        sample.flg = 0;
        for (bit, flag) in [(1, SAMPLE_LOOP), (2, SAMPLE_STEREO), (4, SAMPLE_16BIT)] {
            if kind & bit != 0 {
                sample.flg |= flag;
            }
        }
        let (xpo, fin) = Song::c2spd_to_note(i32::from(le16(&head, 32)));
        song.instruments[i].nsm = i32::from(length > 0);
        song.instruments[i].sub = vec![SubInstrument {
            vol: i32::from(head[28]),
            pan: -1,
            sid: i as i32,
            xpo,
            fin,
            ..Default::default()
        }];
        // Packed samples (4) are not unpacked
        let stored = Stored {
            delta: false,
            unsigned: ffi != 1 && byte(&head, 30) != 4,
        };
        file.seek(paragraph(segment));
        sample::load(Source::File(file), stored, sample, budget)?;
    }

    song.quirk |= quirk::ST3 | quirk::ARPMEM;
    song.read_event = ReadEvent::St3;
    Some(())
}

/// The events of one packed pattern. `ignored` takes those of channels that do not exist.
fn load_pattern(song: &mut Song, number: i32, ignored: &mut Event, file: &mut Input) -> Option<()> {
    let mut left = i32::from(file.read16l()) - 2;
    let mut row = 0;
    while left >= 0 && row < 64 {
        let what = file.read8();
        if file.take_error() {
            return None;
        }
        if what == 0 {
            row += 1;
            continue;
        }
        let channel = usize::from(what & 0x1f);
        let event = if channel >= song.chn {
            &mut *ignored
        } else {
            song.event_mut(number, channel, row)?
        };
        if what & 0x20 != 0 {
            event.note = match file.read8() {
                255 => 0,
                254 => KEY_OFF,
                note => (13 + 12 * u32::from(note >> 4) + u32::from(note & 0x0f)) as u8,
            };
            event.ins = file.read8();
            left -= 2;
        }
        if what & 0x40 != 0 {
            event.vol = file.read8().wrapping_add(1);
            left -= 1;
        }
        if what & 0x80 != 0 {
            event.fxt = file.read8();
            event.fxp = file.read8();
            translate(event);
            left -= 2;
        }
    }
    Some(())
}

/// `xlat_fx`: from the letters of Scream Tracker to the effects of the player
fn translate(event: &mut Event) {
    const EXTENDED: u8 = 0xfe;
    const NONE: u8 = 0xff;
    const EFFECTS: [u8; 27] = [
        NONE,
        fx::S3M_SPEED,
        fx::JUMP,
        fx::BREAK,
        fx::VOLSLIDE,
        fx::PORTA_DN,
        fx::PORTA_UP,
        fx::TONEPORTA,
        fx::VIBRATO,
        fx::TREMOR,
        fx::S3M_ARPEGGIO,
        fx::VIBRA_VSLIDE,
        fx::TONE_VSLIDE,
        NONE,
        NONE,
        fx::OFFSET,
        NONE,
        fx::MULTI_RETRIG,
        fx::TREMOLO,
        EXTENDED,
        fx::S3M_BPM,
        fx::FINE_VIBRATO,
        fx::GLOBALVOL,
        NONE,
        fx::SETPAN,
        NONE,
        NONE,
    ];
    let Some(&effect) = EFFECTS.get(usize::from(event.fxt)) else {
        event.fxt = 0;
        event.fxp = 0;
        return;
    };
    let low = event.fxp & 0x0f;
    event.fxt = effect;
    let none = |event: &mut Event| {
        event.fxt = 0;
        event.fxp = 0;
    };
    match effect {
        fx::S3M_BPM if event.fxp < 0x20 => none(event),
        EXTENDED => {
            event.fxt = fx::EXTENDED;
            match event.fxp >> 4 {
                0x1 => event.fxp = 0x30 | low,
                0x2 => event.fxp = 0x50 | (low.wrapping_sub(8) & 0x0f),
                0x3 => event.fxp = 0x40 | low,
                0x4 => event.fxp = 0x70 | low,
                0x5 | 0x6 | 0x7 | 0x9 | 0xa => none(event),
                0x8 => {
                    event.fxt = fx::SETPAN;
                    event.fxp = low << 4;
                }
                0xb => event.fxp = 0x60 | low,
                0xc if low == 0 => none(event),
                _ => {}
            }
        }
        fx::SETPAN => {
            if event.fxp == 0xa4 {
                event.fxt = fx::SURROUND;
                event.fxp = 1;
            } else {
                event.fxp = event.fxp.saturating_mul(2);
            }
        }
        NONE => none(event),
        _ => {}
    }
}
