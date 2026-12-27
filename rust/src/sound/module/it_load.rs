//! `src/loaders/it_load.c`: Impulse Tracker IT files.

use super::effects::fx;
use super::format::{
    CHANNEL_MUTE, CHANNEL_SURROUND, DCT_NOTE, DCT_OFF, ENVELOPE_CARRY, ENVELOPE_FLT, ENVELOPE_LOOP,
    ENVELOPE_ON, ENVELOPE_SLOOP, ENVELOPE_SUS, Envelope, Event, Instrument, KEY_CUT, KEY_FADE,
    KEY_OFF, MAX_SAMPLE_SIZE, PeriodType, ReadEvent, SAMPLE_16BIT, SAMPLE_LOOP, SAMPLE_LOOP_BIDIR,
    SAMPLE_SLOOP, SAMPLE_SLOOP_BIDIR, SAMPLE_STEREO, Sample, Song, SubInstrument, flow_mode, quirk,
};
use super::hio::{Input, byte, le16, le32};
use super::itsex;
use super::midi::Midi;
use super::sample::{self, Budget, Source, Stored};

pub fn load(song: &mut Song, file: &mut Input, budget: &mut Budget) -> Option<()> {
    if file.read32b() != u32::from_be_bytes(*b"IMPM") {
        return None;
    }
    // The name of the song and two bytes of highlighting
    file.read_all(&mut [0; 26]);
    file.read8();
    file.read8();
    let orders = i32::from(file.read16l());
    let mut instruments = i32::from(file.read16l());
    let samples = i32::from(file.read16l());
    let patterns = i32::from(file.read16l());
    let _created_with = file.read16l();
    let compatible_with = file.read16l();
    let flags = file.read16l();
    let special = file.read16l();
    let global_volume = file.read8();
    let mix_volume = file.read8();
    let speed = file.read8();
    let tempo = file.read8();
    file.read8();
    file.read8();
    if global_volume > 0x80 {
        return None;
    }
    let _message_length = file.read16l();
    file.read32l();
    file.read32l();
    let mut pans = [0; 64];
    let mut volumes = [0; 64];
    file.read_all(&mut pans);
    file.read_all(&mut volumes);
    if file.take_error() {
        return None;
    }
    if instruments > 255 || samples > 255 || patterns > 255 {
        return None;
    }

    song.spd = i32::from(speed);
    song.bpm = i32::from(tempo);
    let sample_mode = flags & 0x04 == 0;
    if flags & 0x08 != 0 {
        song.period_type = PeriodType::Linear;
    }
    for (i, channel) in song.xxc.iter_mut().enumerate() {
        let pan = i32::from(pans[i] & 0x7f);
        if pan == 100 {
            channel.flg |= CHANNEL_SURROUND;
        }
        if pans[i] & 0x80 != 0 {
            channel.flg |= CHANNEL_MUTE;
        }
        channel.pan = if flags & 1 != 0 {
            ((pan * 0x80) >> 5).min(0xff)
        } else {
            0x80
        };
        channel.vol = i32::from(volumes[i]);
    }
    let listed = orders.min(256);
    file.read(&mut song.xxo[..listed as usize]);
    if orders > 256 {
        file.skip(i64::from(orders - 256));
    }
    song.len = listed;
    let new_effects = flags & 0x10 == 0;

    let read_offsets =
        |file: &mut Input, count: i32| -> Vec<u32> { (0..count).map(|_| file.read32l()).collect() };
    let instrument_at = read_offsets(file, instruments);
    let sample_at = read_offsets(file, samples);
    let mut pattern_at = read_offsets(file, patterns);

    // The history of edits
    if special & 0x02 != 0 {
        let skip = i64::from(file.read16l()) * 8;
        if file.take_error() {
            return None;
        }
        if skip != 0 {
            file.skip(skip);
        }
    }
    if flags & 0x80 != 0 || special & 0x08 != 0 {
        song.midi = Some(load_midi(file)?);
    }

    song.c4rate = 8363;
    song.flow_mode = flow_mode::IT_210;
    if sample_mode {
        instruments = samples;
    }
    song.init_instruments(instruments, samples)?;

    if !sample_mode {
        for (i, &at) in instrument_at.iter().enumerate() {
            file.seek(i64::from(at));
            let instrument = song.instruments.get_mut(i)?;
            if compatible_with >= 0x200 {
                load_new_instrument(instrument, file)?;
            } else {
                load_old_instrument(instrument, file)?;
            }
        }
    }

    let mut buffer = vec![0; 65536];
    for (i, &at) in sample_at.iter().enumerate() {
        file.seek(i64::from(at));
        load_sample(song, i, sample_mode, &mut buffer, file, budget)?;
    }
    // Errors of samples that are cut off do not count
    file.take_error();

    // The number of channels is what the patterns use
    let mut highest = 0;
    for offset in &mut pattern_at {
        if *offset == 0 {
            continue;
        }
        file.seek(i64::from(*offset));
        let length = usize::from(file.read16l());
        let rows = file.read16l();
        file.read16l();
        file.read16l();
        if rows > 1024 {
            *offset = 0;
            continue;
        }
        if file.read(&mut buffer[..length]) < length {
            return None;
        }
        scan_channels(&buffer[..length], rows, &mut highest);
    }

    song.chn = highest + 1;
    song.init_patterns(patterns, patterns * song.chn as i32)?;
    for (i, &offset) in pattern_at.iter().enumerate() {
        let i = i as i32;
        song.alloc_pattern(i, 64)?;
        if offset == 0 {
            song.alloc_tracks_in_pattern(i)?;
            continue;
        }
        file.seek(i64::from(offset));
        load_pattern(song, i, new_effects, &mut buffer, file)?;
    }

    song.quirk |= quirk::IT | quirk::ARPMEM | quirk::INSVOL;
    song.quirk |= if flags & 0x20 != 0 {
        quirk::PRENV
    } else {
        quirk::UNISLD
    };
    if new_effects {
        song.quirk |= quirk::VIBHALF | quirk::VIBINV;
    } else {
        song.quirk &= !quirk::VIBALL;
        song.quirk |= quirk::ITOLDFX;
    }
    if sample_mode {
        song.quirk &= !(quirk::VIRTUAL | quirk::RSTCHN);
    }
    song.gvolbase = 0x80;
    song.gvol = i32::from(global_volume);
    song.mvolbase = 48;
    song.mvol = i32::from(mix_volume);
    song.read_event = ReadEvent::It;
    Some(())
}

/// The sample of each key, as `load_old_it_instrument` and the new one collect them: each sample
/// that is named becomes a sub instrument.
struct Keys {
    /// The sub instrument of each sample
    number: [u8; 255],
    samples: Vec<i32>,
}

impl Keys {
    fn new() -> Self {
        Self {
            number: [0xff; 255],
            samples: Vec::new(),
        }
    }

    /// Sets the entry of a key; `sample` is its number from 1, or 0 for none
    fn set(&mut self, instrument: &mut Instrument, keys: &[u8], key: usize, sample: u8) {
        let sample = usize::from(sample - 1);
        if self.number[sample] == 0xff {
            self.number[sample] = self.samples.len() as u8;
            self.samples.push(sample as i32);
        }
        instrument.map[key].ins = self.number[sample];
        instrument.map[key].xpo = keys[key * 2].wrapping_sub(key as u8) as i8;
    }
}

fn load_old_instrument(instrument: &mut Instrument, file: &mut Input) -> Option<()> {
    let mut head = [0; 64];
    if file.read(&mut head) != head.len() || head[..4] != *b"IMPI" {
        return None;
    }
    let mut keys = [0; 240];
    let mut points = [0; 200];
    let mut nodes = [0; 50];
    for part in [&mut keys[..], &mut points[..], &mut nodes[..]] {
        if file.read(part) != part.len() {
            return None;
        }
    }
    let flags = head[17];
    instrument.rls = i32::from(le16(&head, 24)) << 7;

    let envelope = &mut instrument.aei;
    let kinds = [
        (1, ENVELOPE_ON),
        (2, ENVELOPE_LOOP),
        (4, ENVELOPE_SUS | ENVELOPE_SLOOP),
        (8, ENVELOPE_SUS | ENVELOPE_CARRY),
    ];
    envelope.flg = 0;
    for (bit, flag) in kinds {
        if flags & bit != 0 {
            envelope.flg |= flag;
        }
    }
    envelope.lps = i32::from(head[18]);
    envelope.lpe = i32::from(head[19]);
    envelope.sus = i32::from(head[20]);
    envelope.sue = i32::from(head[21]);
    let count = (0..25).find(|&k| nodes[k * 2] == 0xff)?;
    envelope.npt = count as i32;
    for (value, &node) in envelope.data.iter_mut().zip(&nodes[..count * 2]) {
        *value = i16::from(node);
    }

    let mut used = Keys::new();
    // Key 120 keeps the sample 0
    for key in 0..120 {
        let sample = keys[key * 2 + 1];
        if sample != 0 {
            used.set(instrument, &keys, key, sample);
        }
    }
    instrument.nsm = used.samples.len() as i32;
    instrument.vol = 0x40;
    let (nna, dct) = (head[26], if head[27] != 0 { DCT_NOTE } else { DCT_OFF });
    instrument.sub = used
        .samples
        .iter()
        .map(|&sid| SubInstrument {
            sid,
            nna: i32::from(nna),
            dct,
            pan: -1,
            ..Default::default()
        })
        .collect();
    Some(())
}

/// `read_envelope`: also the flags of the file and the number of points
fn read_envelope(file: &mut Input) -> Option<(Envelope, u8, i32)> {
    let mut data = [0; 82];
    if file.read(&mut data) != data.len() {
        return None;
    }
    let flags = data[0];
    let count = i32::from(data[1].min(25));
    let mut envelope = Envelope::empty();
    let kinds = [
        (1, ENVELOPE_ON),
        (2, ENVELOPE_LOOP),
        (4, ENVELOPE_SUS | ENVELOPE_SLOOP),
        (8, ENVELOPE_CARRY),
    ];
    for (bit, flag) in kinds {
        if flags & bit != 0 {
            envelope.flg |= flag;
        }
    }
    envelope.npt = count;
    envelope.lps = i32::from(data[2]);
    envelope.lpe = i32::from(data[3]);
    envelope.sus = i32::from(data[4]);
    envelope.sue = i32::from(data[5]);
    if count > 0 {
        for i in 0..count as usize {
            envelope.data[i * 2] = le16(&data, 7 + i * 3) as i16;
            envelope.data[i * 2 + 1] = i16::from(byte(&data, 6 + i * 3) as i8);
        }
    } else {
        envelope.flg &= !ENVELOPE_ON;
    }
    Some((envelope, flags, count))
}

fn load_new_instrument(instrument: &mut Instrument, file: &mut Input) -> Option<()> {
    let mut head = [0; 64];
    if file.read(&mut head) != head.len() || head[..4] != *b"IMPI" {
        return None;
    }
    let mut keys = [0; 240];
    if file.read(&mut keys) != keys.len() {
        return None;
    }
    instrument.rls = i32::from(le16(&head, 20)) << 6;

    instrument.aei = read_envelope(file)?.0;
    instrument.pei = read_envelope(file)?.0;
    let (pitch, flags, count) = read_envelope(file)?;
    instrument.fei = pitch;
    let values = |envelope: &mut Envelope, points: i32, change: fn(i16) -> i16| {
        for i in 0..points.clamp(0, 25) as usize {
            envelope.data[i * 2 + 1] = change(envelope.data[i * 2 + 1]);
        }
    };
    if instrument.pei.flg & ENVELOPE_ON != 0 {
        let points = instrument.pei.npt;
        values(&mut instrument.pei, points, |y| y.wrapping_add(32));
    }
    if flags & 0x80 != 0 {
        instrument.fei.flg |= ENVELOPE_FLT;
        values(&mut instrument.fei, count, |y| {
            y.wrapping_add(32).wrapping_mul(4)
        });
    } else {
        // A pitch envelope is 50 times as fine
        values(&mut instrument.fei, count, |y| y.wrapping_mul(50));
    }

    let mut used = Keys::new();
    for key in 0..120 {
        let sample = keys[key * 2 + 1];
        if sample == 0 {
            instrument.map[key].ins = 0xff;
        } else {
            used.set(instrument, &keys, key, sample);
        }
    }
    instrument.nsm = used.samples.len() as i32;
    instrument.vol = i32::from(head[24].min(128)) >> 1;
    let dca = [0, 2, 3, 3]
        .get(usize::from(head[19]))
        .copied()
        .unwrap_or(0);
    let default_pan = head[25];
    instrument.sub = used
        .samples
        .iter()
        .map(|&sid| SubInstrument {
            sid,
            nna: i32::from(head[17]),
            dct: i32::from(head[18]),
            dca,
            pan: if default_pan & 0x80 != 0 {
                -1
            } else {
                i32::from(default_pan) * 4
            },
            ifc: i32::from(head[58]),
            ifr: i32::from(head[59]),
            rvv: i32::from(le16(&head, 26)),
            ..Default::default()
        })
        .collect();
    Some(())
}

/// `force_sample_length`
fn force_length(sample: &mut Sample, len: i32) {
    sample.len = len;
    sample.lpe = sample.lpe.min(len);
    if sample.lps >= len {
        sample.flg &= !SAMPLE_LOOP;
    }
    sample.sue = sample.sue.min(len);
    if sample.sus >= len {
        sample.flg &= !(SAMPLE_SLOOP | SAMPLE_SLOOP_BIDIR);
    }
}

/// `load_it_sample`
fn load_sample(
    song: &mut Song,
    i: usize,
    sample_mode: bool,
    buffer: &mut [u8],
    file: &mut Input,
    budget: &mut Budget,
) -> Option<()> {
    if sample_mode {
        song.instruments.get_mut(i)?.sub = vec![SubInstrument::default()];
    }
    let mut head = [0; 80];
    if file.read(&mut head) != head.len() {
        return None;
    }
    // Some files have samples without the mark; they stay empty
    if head[..4] != *b"IMPS" {
        return Some(());
    }
    let (gvl, flags, vol, convert) = (head[17], head[18], head[19], head[46]);
    let default_pan = head[47];
    let c5spd = le32(&head, 60);
    let sample_at = le32(&head, 72);
    let (vis, vid, vir, vit) = (head[76], head[77], head[78], head[79]);

    let sample = song.samples.get_mut(i)?;
    let kinds = [
        (0x02, SAMPLE_16BIT),
        (0x04, SAMPLE_STEREO),
        (0x10, SAMPLE_LOOP),
        (0x40, SAMPLE_LOOP_BIDIR),
        (0x20, SAMPLE_SLOOP),
        (0x80, SAMPLE_SLOOP_BIDIR),
    ];
    for (bit, flag) in kinds {
        if flags & bit != 0 {
            sample.flg |= flag;
        }
    }
    sample.len = le32(&head, 48) as i32;
    sample.lps = le32(&head, 52) as i32;
    sample.lpe = le32(&head, 56) as i32;
    if flags & 0x20 != 0 {
        sample.sus = le32(&head, 64) as i32;
        sample.sue = le32(&head, 68) as i32;
    }
    let len = sample.len;
    if sample_mode {
        let instrument = song.instruments.get_mut(i)?;
        instrument.vol = 64;
        instrument.nsm = i32::from(len != 0);
        *instrument.sub.first_mut()? = SubInstrument {
            vol: i32::from(vol),
            pan: -1,
            sid: i as i32,
            ..Default::default()
        };
    }

    // The sample says how its instruments are tuned
    let (xpo, fin) = Song::c2spd_to_note(c5spd as i32);
    for instrument in &mut song.instruments {
        let used = instrument.nsm.max(0) as usize;
        for sub in instrument.sub.iter_mut().take(used) {
            if sub.sid != i as i32 {
                continue;
            }
            sub.vol = i32::from(vol);
            sub.gvl = i32::from(gvl.min(64));
            sub.vra = i32::from(vis);
            sub.vde = i32::from(vid) << 1;
            sub.vwf = i32::from(vit);
            sub.vsw = i32::from(0xff - vir) >> 1;
            sub.xpo = xpo;
            sub.fin = fin;
            if default_pan & 0x80 != 0 {
                sub.pan = i32::from(default_pan & 0x7f) * 4;
            } else if sample_mode {
                sub.pan = -1;
            }
        }
    }

    let sample = song.samples.get_mut(i)?;
    if flags & 0x01 == 0 || sample.len <= 1 {
        return Some(());
    }
    if sample.len > MAX_SAMPLE_SIZE {
        return None;
    }
    file.seek(i64::from(sample_at));
    if sample.lpe > sample.len || sample.lps >= sample.lpe {
        sample.flg &= !SAMPLE_LOOP;
    }
    let stored = Stored {
        delta: false,
        unsigned: convert & 1 == 0,
    };
    if flags & 0x08 == 0 {
        return sample::load(Source::File(file), stored, sample, budget);
    }

    // Packed: at least one bit for each value
    let stereo = flags & 0x04 != 0;
    let wide = flags & 0x02 != 0;
    let values = i64::from(sample.len) << u32::from(stereo);
    let left = file.size() - i64::from(sample_at);
    if left <= 0 {
        return Some(());
    }
    if left < values >> 3 {
        force_length(sample, (left << 3) as i32);
    }
    let channel = (sample.len.max(0) as usize) << u32::from(wide);
    let size = channel << u32::from(stereo);
    if size > budget.0 {
        return None;
    }
    let mut unpacked = Vec::new();
    unpacked.try_reserve_exact(size).ok()?;
    unpacked.resize(size, 0);
    for part in unpacked.chunks_mut(channel.max(1)) {
        // What is damaged stays silent
        let _ = if wide {
            itsex::decompress16(file, part, buffer, convert & 4 != 0)
        } else {
            itsex::decompress8(file, part, buffer, convert & 4 != 0)
        };
    }
    sample::load(Source::Buffer(&unpacked), stored, sample, budget)
}

/// Looks for the highest channel of a packed pattern
fn scan_channels(data: &[u8], rows: u16, highest: &mut usize) {
    // The bytes of the values that are in the event itself
    const LENGTHS: [usize; 16] = [0, 1, 1, 2, 1, 2, 2, 3, 2, 3, 3, 4, 3, 4, 4, 5];
    let mut mask = [0u8; 64];
    let mut row = 0;
    let mut at = 0;
    while row < rows && at < data.len() {
        let what = data[at];
        at += 1;
        if what == 0 {
            row += 1;
            continue;
        }
        let channel = usize::from((what - 1) & 63);
        *highest = (*highest).max(channel);
        if what & 0x80 != 0 {
            let Some(&next) = data.get(at) else {
                break;
            };
            at += 1;
            mask[channel] = next & 0x0f;
        }
        at += LENGTHS[usize::from(mask[channel] & 0x0f)];
    }
}

/// `load_it_pattern`
fn load_pattern(
    song: &mut Song,
    number: i32,
    new_effects: bool,
    buffer: &mut [u8],
    file: &mut Input,
) -> Option<()> {
    let length = usize::from(file.read16l());
    let rows = i32::from(file.read16l());
    song.patterns.get_mut(number as usize)?.as_mut()?.rows = rows;
    song.alloc_tracks_in_pattern(number)?;
    file.read16l();
    file.read16l();
    if file.read(&mut buffer[..length]) < length {
        return None;
    }
    let mut data = buffer[..length].iter().copied().peekable();
    let mut mask = [0u8; 64];
    let mut last = [Event::default(); 64];
    let mut last_parameter = [0u8; 64];
    let mut ignored = Event::default();
    let mut row = 0;
    while row < rows {
        let Some(what) = data.next() else {
            break;
        };
        if what == 0 {
            row += 1;
            continue;
        }
        let c = usize::from((what - 1) & 63);
        if what & 0x80 != 0 {
            let Some(next) = data.next() else {
                break;
            };
            mask[c] = next;
        }
        let event = if c >= song.chn {
            &mut ignored
        } else {
            song.event_mut(number, c, row)?
        };
        // A value that is cut off ends the pattern
        if mask[c] & 0x01 != 0 {
            let Some(note) = data.next() else {
                break;
            };
            event.note = match note {
                0xff => KEY_OFF,
                0xfe => KEY_CUT,
                120.. => KEY_FADE,
                note => note + 1,
            };
            last[c].note = event.note;
        }
        if mask[c] & 0x02 != 0 {
            let Some(ins) = data.next() else {
                break;
            };
            event.ins = ins;
            last[c].ins = ins;
        }
        if mask[c] & 0x04 != 0 {
            let Some(vol) = data.next() else {
                break;
            };
            event.vol = vol;
            last[c].vol = vol;
            translate_volume(event);
        }
        if mask[c] & 0x08 != 0 {
            let (Some(effect), Some(_)) = (data.next(), data.peek()) else {
                break;
            };
            let parameter = data.next().unwrap_or(0);
            if effect < 32 {
                event.fxt = effect;
                event.fxp = parameter;
                translate(event, &mut last_parameter[c], new_effects);
                last[c].fxt = event.fxt;
                last[c].fxp = event.fxp;
            }
        }
        if mask[c] & 0x10 != 0 {
            event.note = last[c].note;
        }
        if mask[c] & 0x20 != 0 {
            event.ins = last[c].ins;
        }
        if mask[c] & 0x40 != 0 {
            event.vol = last[c].vol;
            translate_volume(event);
        }
        if mask[c] & 0x80 != 0 {
            event.fxt = last[c].fxt;
            event.fxp = last[c].fxp;
        }
    }
    Some(())
}

/// `xlat_volfx`: the volume column
fn translate_volume(event: &mut Event) {
    let b = event.vol;
    event.vol = 0;
    let column = match b {
        0..=64 => {
            event.vol = b + 1;
            None
        }
        65..=74 => Some((fx::F_VSLIDE_UP_2, b - 65)),
        75..=84 => Some((fx::F_VSLIDE_DN_2, b - 75)),
        85..=94 => Some((fx::VSLIDE_UP_2, b - 85)),
        95..=104 => Some((fx::VSLIDE_DN_2, b - 95)),
        105..=114 => Some((fx::PORTA_DN, (b - 105) << 2)),
        115..=124 => Some((fx::PORTA_UP, (b - 115) << 2)),
        128..=191 => Some((fx::SETPAN, (b - 128) << 2)),
        192 => Some((fx::SETPAN, 0xff)),
        193..=202 => {
            const SPEEDS: [u8; 10] = [0x00, 0x01, 0x04, 0x08, 0x10, 0x20, 0x40, 0x60, 0x80, 0xff];
            Some((fx::TONEPORTA, SPEEDS[usize::from(b - 193)]))
        }
        203..=212 => Some((fx::VIBRATO, b - 203)),
        _ => None,
    };
    if let Some((f2t, f2p)) = column {
        event.f2t = f2t;
        event.f2p = f2p;
    }
}

/// `xlat_fx`: from the letters of Impulse Tracker to the effects of the player
fn translate(event: &mut Event, last_parameter: &mut u8, new_effects: bool) {
    const EXTENDED: u8 = 0xfe;
    const NONE: u8 = 0xff;
    const EFFECTS: [u8; 32] = [
        NONE,
        fx::S3M_SPEED,
        fx::JUMP,
        fx::IT_BREAK,
        fx::VOLSLIDE,
        fx::PORTA_DN,
        fx::PORTA_UP,
        fx::TONEPORTA,
        fx::VIBRATO,
        fx::TREMOR,
        fx::S3M_ARPEGGIO,
        fx::VIBRA_VSLIDE,
        fx::TONE_VSLIDE,
        fx::TRK_VOL,
        fx::TRK_VSLIDE,
        fx::OFFSET,
        fx::IT_PANSLIDE,
        fx::MULTI_RETRIG,
        fx::TREMOLO,
        EXTENDED,
        fx::IT_BPM,
        fx::FINE_VIBRATO,
        fx::GLOBALVOL,
        fx::GVOL_SLIDE,
        fx::SETPAN,
        fx::PANBRELLO,
        fx::MACRO,
        NONE,
        fx::MACROSMOOTH,
        NONE,
        NONE,
        NONE,
    ];
    let effect = EFFECTS.get(usize::from(event.fxt)).copied().unwrap_or(NONE);
    event.fxt = effect;
    let none = |event: &mut Event| {
        event.fxt = 0;
        event.fxp = 0;
    };
    match effect {
        EXTENDED => {
            event.fxt = fx::EXTENDED;
            if event.fxp == 0 {
                event.fxp = *last_parameter;
            } else {
                *last_parameter = event.fxp;
            }
            let (high, low) = (event.fxp >> 4, event.fxp & 0x0f);
            let mut to = |fxt, fxp| {
                event.fxt = fxt;
                event.fxp = fxp;
            };
            match high {
                0x1 => to(fx::EXTENDED, 0x30 | low),
                0x3 => to(fx::EXTENDED, 0x40 | low),
                0x4 => to(fx::EXTENDED, 0x70 | low),
                0x5 if low <= 3 => to(fx::PANBRELLO_WF, low),
                0x6 => to(fx::EXTENDED, 0xe0 | low),
                0x7 => to(fx::IT_INSTFUNC, low),
                0x8 => to(fx::SETPAN, low << 4),
                0x9 if low <= 1 => to(fx::SURROUND, low),
                0x9 if low >= 0xe => to(fx::REVERSE, low - 0xe),
                0x9 => {}
                0xa => to(fx::HIOFFSET, low),
                0xb => to(fx::EXTENDED, 0x60 | low),
                // A cut or delay of 0 frames becomes one of 1
                0xc | 0xd => to(fx::EXTENDED, high << 4 | low.max(1)),
                0xe => to(fx::IT_ROWDELAY, low),
                0xf => to(fx::MACRO_SET, low),
                _ => to(0, 0),
            }
        }
        fx::TREMOR if !new_effects && event.fxp != 0 => {
            event.fxp =
                (((u32::from(event.fxp >> 4) + 1) << 4) | u32::from((event.fxp & 0x0f) + 1)) as u8;
        }
        fx::GLOBALVOL if event.fxp > 0x80 => none(event),
        NONE => none(event),
        _ => {}
    }
}

/// `load_it_midi_config`
fn load_midi(file: &mut Input) -> Option<Box<Midi>> {
    // The global macros are not used
    file.skip(9 * 32);
    let mut midi = Box::new(Midi {
        param: [[0; 32]; 16],
        fixed: [[0; 32]; 128],
    });
    for text in midi.param.iter_mut().chain(midi.fixed.iter_mut()) {
        if file.read(text) < 32 {
            return None;
        }
        text[31] = 0;
    }
    Some(midi)
}
