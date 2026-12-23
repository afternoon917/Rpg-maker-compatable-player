//! Finds the encoding of a game that names none: `ReaderUtil::DetectEncodings` of liblcf with
//! the charset detector of ICU, which it uses.
//!
//! The trial of the candidates with the file names of the game is `setup::find_encoding`.
//!
//! Every detector of ICU gives a confidence from 0 to 100. Names, confidences and order are
//! those of ICU 74.2, for damaged texts too.

use std::cmp::Reverse;
use std::iter::Copied;
use std::slice::Iter;

use tables::*;

use super::Encoding;
use crate::lcf::Database;

mod tables;

/// The encodings that the texts of a database can have, the most likely one first. The
/// database was read with [`Encoding::BYTES`].
pub fn detect_database_encodings(db: &Database) -> Vec<&'static str> {
    detect_encodings(&database_text(db))
}

/// Names of encodings, the most likely one first (`DetectEncodings(std::string_view)`).
pub fn detect_encodings(text: &[u8]) -> Vec<&'static str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut text = text.to_vec();
    let matches = loop {
        let matches = detect_all(&text);
        if matches
            .first()
            .is_none_or(|&(_, confidence)| confidence > 70)
            || text.len() > 100
        {
            break matches;
        }
        // ICU is surer about longer texts
        text.extend_from_within(..);
    };
    matches
        .iter()
        .filter_map(|&(name, _)| encoding_of_game(name))
        .collect()
}

/// The encoding of Windows that belongs to a name of ICU, `None` when games never have it.
fn encoding_of_game(name: &'static str) -> Option<&'static str> {
    Some(match name {
        "Shift_JIS" => "ibm-943_P15A-2003",
        "EUC-KR" => "windows-949-2000",
        "GB18030" => "windows-936-2000",
        "ISO-8859-1" | "windows-1252" => "ibm-5348_P100-1997",
        "ISO-8859-2" | "windows-1250" => "ibm-5346_P100-1998",
        "ISO-8859-5" | "windows-1251" => "ibm-5347_P100-1998",
        "ISO-8859-6" | "windows-1256" => "ibm-9448_X100-2005",
        "ISO-8859-7" | "windows-1253" => "ibm-5349_P100-1998",
        "ISO-8859-8" | "windows-1255" => "ibm-9447_P100-2002",
        "UTF-16BE" | "UTF-16LE" => return None,
        // liblcf keeps the names of all others, also those that no converter has
        other => other,
    })
}

/// `ucsdet_detectAll`: names of ICU with their confidence, highest first.
pub fn detect_all(text: &[u8]) -> Vec<(&'static str, i32)> {
    // InputText::MungeInput: some detectors look at the start only
    let start = &text[..text.len().min(8192)];
    let has_controls = start.iter().any(|byte| matches!(byte, 0x80..=0x9f));
    // `windows` is the name of the encoding when it has characters in the place of controls
    let single = |windows, iso, languages: &[Ngrams], high| {
        let confidence =
            |ngrams: &Ngrams| ngram_confidence(start.iter().map(|&b| letter(b, high)), ngrams);
        let best = languages.iter().map(confidence).max();
        (if has_controls { windows } else { iso }, best.unwrap_or(0))
    };

    let mut matches = vec![
        ("UTF-8", utf_8(text)),
        ("UTF-16BE", utf_16(text, u16::from_be_bytes)),
        ("UTF-16LE", utf_16_le(text)),
        ("UTF-32BE", utf_32(text, u32::from_be_bytes)),
        ("UTF-32LE", utf_32(text, u32::from_le_bytes)),
        single("windows-1252", "ISO-8859-1", &NGRAMS_8859_1, HIGH_8859_1),
        single("windows-1250", "ISO-8859-2", &NGRAMS_8859_2, HIGH_8859_2),
        single("ISO-8859-5", "ISO-8859-5", &NGRAMS_8859_5, HIGH_8859_5),
        single("ISO-8859-6", "ISO-8859-6", &NGRAMS_8859_6, HIGH_8859_6),
        single("windows-1253", "ISO-8859-7", &NGRAMS_8859_7, HIGH_8859_7),
        single("windows-1255", "ISO-8859-8-I", &NGRAMS_8859_8I, HIGH_8859_8),
        single("windows-1255", "ISO-8859-8", &NGRAMS_8859_8, HIGH_8859_8),
        single("windows-1251", "windows-1251", &NGRAMS_1251, HIGH_1251),
        single("windows-1256", "windows-1256", &NGRAMS_1256, HIGH_1256),
        single("KOI8-R", "KOI8-R", &NGRAMS_KOI8_R, HIGH_KOI8_R),
        single("windows-1254", "ISO-8859-9", &NGRAMS_8859_9, HIGH_8859_9),
        ("Shift_JIS", multibyte(text, shift_jis, COMMON_SHIFT_JIS)),
        ("GB18030", multibyte(text, gb_18030, COMMON_GB18030)),
        ("EUC-JP", multibyte(text, euc, COMMON_EUC_JP)),
        ("EUC-KR", multibyte(text, euc, COMMON_EUC_KR)),
        ("Big5", multibyte(text, big5, COMMON_BIG5)),
        ("ISO-2022-JP", iso_2022(start, &ESCAPES_JP)),
        ("ISO-2022-KR", iso_2022(start, &ESCAPES_KR)),
        ("ISO-2022-CN", iso_2022(start, &ESCAPES_CN)),
        ("IBM424_rtl", ibm424(start, &NGRAMS_IBM424[0])),
        ("IBM424_ltr", ibm424(start, &NGRAMS_IBM424[1])),
        ("IBM420_rtl", ibm420(start, &NGRAMS_IBM420[0])),
        ("IBM420_ltr", ibm420(start, &NGRAMS_IBM420[1])),
    ];
    matches.retain(|&(_, confidence)| confidence > 0);
    // Equal ones stay in the order above, as in ICU
    matches.sort_by_key(|&(_, confidence)| Reverse(confidence));
    matches
}

/// The names of the pictures of the system and the usual words of the menus, as bytes. liblcf
/// leaves out the names of sounds by accident, and the other words because they are rubbish in
/// many games that were translated.
fn database_text(db: &Database) -> Vec<u8> {
    let system = &db.system;
    let terms = &db.terms;
    let texts = [
        &system.boat_name,
        &system.ship_name,
        &system.airship_name,
        &system.title_name,
        &system.gameover_name,
        &system.system_name,
        &system.system2_name,
        &system.battletest_background,
        &system.frame_name,
        &terms.menu_save,
        &terms.menu_quit,
        &terms.new_game,
        &terms.load_game,
        &terms.exit_game,
        &terms.status,
        &terms.row,
        &terms.order,
        &terms.wait_on,
        &terms.wait_off,
        &terms.level,
        &terms.health_points,
        &terms.spirit_points,
        &terms.normal_status,
        &terms.sp_cost,
        &terms.attack,
        &terms.defense,
        &terms.spirit,
        &terms.agility,
        &terms.weapon,
        &terms.shield,
        &terms.armor,
        &terms.helmet,
        &terms.accessory,
        &terms.save_game_message,
        &terms.load_game_message,
        &terms.exit_game_message,
        &terms.file,
        &terms.yes,
        &terms.no,
    ];
    let mut bytes = Vec::new();
    for text in texts {
        bytes.extend(Encoding::BYTES.encode(text));
        bytes.push(b' ');
    }
    bytes
}

// csrutf8.cpp

fn utf_8(text: &[u8]) -> i32 {
    let (mut valid, mut invalid) = (0, 0);
    let mut bytes = text.iter();
    while let Some(first) = bytes.next() {
        let mut following = match first {
            0x00..=0x7f => continue,
            0xc0..=0xdf => 1,
            0xe0..=0xef => 2,
            0xf0..=0xf7 => 3,
            _ => {
                invalid += 1;
                continue;
            }
        };
        // A sequence that is cut off at the end does not count
        for byte in bytes.by_ref() {
            if byte & 0xc0 != 0x80 {
                invalid += 1;
                break;
            }
            following -= 1;
            if following == 0 {
                valid += 1;
                break;
            }
        }
    }
    let has_mark = text.starts_with(b"\xef\xbb\xbf");
    if !has_mark && valid == 0 && invalid == 0 {
        // ASCII. More than the 10 that UTF-16 has for it
        return 15;
    }
    sequence_confidence(has_mark, valid, invalid)
}

/// The rule that UTF-8 and UTF-32 share.
fn sequence_confidence(has_mark: bool, valid: usize, invalid: usize) -> i32 {
    if invalid == 0 && (has_mark || valid > 3) {
        100
    } else if (has_mark && valid > invalid * 10) || (valid > 0 && invalid == 0) {
        80
    } else if valid > invalid * 10 {
        25
    } else {
        0
    }
}

// csrucode.cpp

fn utf_16(text: &[u8], unit: fn([u8; 2]) -> u16) -> i32 {
    let checked = &text[..text.len().min(30)];
    let mut confidence = 10;
    for (index, &bytes) in checked.as_chunks().0.iter().enumerate() {
        match unit(bytes) {
            0xfeff if index == 0 => return 100,
            0 => confidence -= 10,
            0x0a | 0x20..=0xff => confidence += 10,
            _ => {}
        }
        if confidence == 0 || confidence == 100 {
            break;
        }
    }
    if checked.len() < 4 && confidence < 100 {
        return 0;
    }
    confidence
}

fn utf_16_le(text: &[u8]) -> i32 {
    // The mark of UTF-32
    if text.starts_with(b"\xff\xfe\0\0") {
        return 0;
    }
    utf_16(text, u16::from_le_bytes)
}

fn utf_32(text: &[u8], unit: fn([u8; 4]) -> u32) -> i32 {
    let units = text.as_chunks().0.iter().map(|&bytes| unit(bytes));
    let has_mark = units.clone().next() == Some(0xfeff);
    let count = units.len();
    // The last character, U+10FFFF, is left out as in ICU
    let is_valid = |unit: &u32| matches!(unit, 0..0xd800 | 0xe000..0x10ffff);
    let valid = units.filter(is_valid).count();
    sequence_confidence(has_mark, valid, count - valid)
}

// csrsbcs.cpp

/// The small letter that a byte stands for, a space for anything else and 0 for what does not
/// separate words. `high` is for the bytes from 0x80.
fn letter(byte: u8, high: &High) -> u8 {
    match byte {
        b'A'..=b'Z' | b'a'..=b'z' => byte.to_ascii_lowercase(),
        b'\'' => 0,
        0x80.. => high[usize::from(byte - 0x80)],
        _ => b' ',
    }
}

/// Frequent sequences of three letters, sorted. A letter is a byte of the number.
type Ngrams = [u32; 64];

const fn ngrams(letters: &[u8; 3 * 64]) -> Ngrams {
    let mut numbers = [0; 64];
    let mut i = 0;
    while i < letters.len() {
        numbers[i / 3] = numbers[i / 3] << 8 | letters[i] as u32;
        i += 1;
    }
    numbers
}

/// `NGramParser::parse`: how many sequences of three letters are frequent ones.
fn ngram_confidence(letters: impl Iterator<Item = u8>, frequent: &Ngrams) -> i32 {
    let mut last = 0;
    let (mut count, mut hits) = (0, 0);
    let mut add = |letter| {
        last = (last << 8 | u32::from(letter)) & 0xff_ffff;
        count += 1;
        hits += i32::from(frequent.binary_search(&last).is_ok());
    };
    let mut after_space = false;
    for letter in letters.filter(|&letter| letter != 0) {
        if letter != b' ' || !after_space {
            add(letter);
        }
        after_space = letter == b' ';
    }
    add(b' ');
    let share = f64::from(hits) / f64::from(count);
    if share > 0.33 {
        98
    } else {
        (share * 300.0) as i32
    }
}

fn ibm424(text: &[u8], ngrams: &Ngrams) -> i32 {
    ngram_confidence(text.iter().map(|&byte| IBM424[usize::from(byte)]), ngrams)
}

/// `NGramParser_IBM420`: Lam with Alef can be one byte but counts as two letters.
fn ibm420(text: &[u8], ngrams: &Ngrams) -> i32 {
    let letters = text
        .iter()
        .take_while(|&&byte| byte != 0)
        .flat_map(|&byte| match byte {
            0xb2 | 0xb3 => [0xb1, 0x47],
            0xb4 | 0xb5 => [0xb1, 0x49],
            0xb8 | 0xb9 => [0xb1, 0x56],
            _ => [IBM420[usize::from(byte)], 0],
        });
    ngram_confidence(letters, ngrams)
}

// csrmbcs.cpp

type Bytes<'a> = Copied<Iter<'a, u8>>;
/// Takes the rest of the character that begins with a byte. `None`: it is broken.
type Character = fn(u8, &mut Bytes) -> Option<u32>;

fn join(code: u32, byte: u8) -> u32 {
    code << 8 | u32::from(byte)
}

fn multibyte(text: &[u8], character: Character, common: &[u16]) -> i32 {
    let (mut total, mut multibyte, mut frequent, mut bad) = (0, 0, 0, 0);
    let mut bytes = text.iter().copied();
    while let Some(first) = bytes.next() {
        total += 1;
        match character(first, &mut bytes) {
            Some(code @ 0x100..) => {
                multibyte += 1;
                // Longer codes are compared without their start
                frequent += i32::from(common.binary_search(&(code as u16)).is_ok());
            }
            Some(_) => {}
            None => bad += 1,
        }
        if bad >= 2 && bad * 5 >= multibyte {
            return 0;
        }
    }
    if multibyte <= 10 && bad == 0 {
        return if multibyte == 0 && total < 10 { 0 } else { 10 };
    }
    if multibyte < 20 * bad {
        return 0;
    }
    let scale = 90.0 / (f64::from(multibyte) / 4.0).ln();
    let confidence = (f64::from(frequent) + 1.0).ln() * scale + 10.0;
    (confidence as i32).min(100)
}

fn shift_jis(first: u8, bytes: &mut Bytes) -> Option<u32> {
    if matches!(first, 0x00..=0x7f | 0xa1..=0xdf) {
        return Some(first.into());
    }
    let second = bytes.next()?;
    matches!(second, 0x40..=0xfe).then(|| join(first.into(), second))
}

fn euc(first: u8, bytes: &mut Bytes) -> Option<u32> {
    let code = u32::from(first);
    if first <= 0x8d {
        return Some(code);
    }
    let second = bytes.next();
    let code = second.map_or(code, |second| join(code, second));
    match first {
        0x8e | 0xa1..=0xfe => second.is_some_and(|second| second >= 0xa1).then_some(code),
        0x8f => {
            let third = bytes.next().filter(|&third| third >= 0xa1)?;
            Some(join(code, third))
        }
        // Not used in any EUC, but not an error in ICU
        _ => Some(code),
    }
}

fn big5(first: u8, bytes: &mut Bytes) -> Option<u32> {
    if matches!(first, 0x00..=0x7f | 0xff) {
        return Some(first.into());
    }
    let second = bytes.next()?;
    matches!(second, 0x40..=0x7e | 0x80..=0xfe).then(|| join(first.into(), second))
}

fn gb_18030(first: u8, bytes: &mut Bytes) -> Option<u32> {
    let code = u32::from(first);
    if first <= 0x80 {
        return Some(code);
    }
    let second = bytes.next();
    let code = second.map_or(code, |second| join(code, second));
    if first == 0xff {
        // The same as in `euc`
        return Some(code);
    }
    match second? {
        0x40..=0xfe => Some(code),
        0x30..=0x39 => {
            let third = bytes.next().filter(|third| matches!(third, 0x81..=0xfe))?;
            let fourth = bytes
                .next()
                .filter(|fourth| matches!(fourth, 0x30..=0x39))?;
            Some(join(join(code, third), fourth))
        }
        _ => None,
    }
}

// csr2022.cpp

/// What follows after the byte 0x1b.
const ESCAPES_JP: [&[u8]; 12] = [
    b"$(C", b"$(D", b"$@", b"$A", b"$B", b"&@", b"(B", b"(H", b"(I", b"(J", b".A", b".F",
];
const ESCAPES_KR: [&[u8]; 1] = [b"$)C"];
const ESCAPES_CN: [&[u8]; 11] = [
    b"$)A", b"$)G", b"$*H", b"$)E", b"$+I", b"$+J", b"$+K", b"$+L", b"$+M", b"N", b"O",
];

fn iso_2022(text: &[u8], escapes: &[&[u8]]) -> i32 {
    let (mut hits, mut misses, mut shifts) = (0, 0, 0);
    let mut rest = text;
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        match byte {
            0x1b => match escapes
                .iter()
                .find_map(|&escape| after.strip_prefix(escape))
            {
                Some(after) => {
                    hits += 1;
                    rest = after;
                }
                None => misses += 1,
            },
            0x0e | 0x0f => shifts += 1,
            _ => {}
        }
    }
    if hits == 0 {
        return 0;
    }
    let quality = (100 * hits - 100 * misses) / (hits + misses);
    // Not sure with few of them
    (quality - (5 - hits - shifts).max(0) * 10).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    // What the original finds; reference/check_detect.py compares many more

    fn text(encoding: &str, text: &str) -> Vec<u8> {
        Encoding::for_name(encoding).unwrap().encode(text)
    }

    #[test]
    fn menus() {
        for (encoding, menu, expected) in [
            (
                "932",
                "セーブ ニューゲーム コンティニュー 攻撃力 はい いいえ",
                "ibm-943_P15A-2003 ibm-5348_P100-1997 ibm-5346_P100-1998 windows-1254 \
                 windows-936-2000 Big5",
            ),
            (
                "949",
                "저장하기 처음부터 이어하기 공격력 예 아니오",
                "windows-949-2000 KOI8-R ibm-5347_P100-1998 ibm-5348_P100-1997 IBM420_ltr \
                 windows-936-2000 EUC-JP Big5",
            ),
            (
                "936",
                "保存 新的游戏 读取进度 攻击力 是 否",
                "windows-936-2000 windows-949-2000 KOI8-R EUC-JP Big5 ibm-5347_P100-1998 \
                 IBM420_ltr",
            ),
            (
                "1251",
                "Сохранить Новая игра Загрузить Атака Да Нет",
                "ibm-5347_P100-1998 ibm-5349_P100-1998",
            ),
            (
                "1254",
                "Yeni Oyun Yükle Çıkış Saldırı Evet Hayır",
                "ISO-8859-9 ibm-5348_P100-1997 ibm-5346_P100-1998",
            ),
        ] {
            let found = detect_encodings(&text(encoding, menu));
            assert_eq!(found.join(" "), expected, "{menu}");
            let first = Encoding::for_name(found[0]).unwrap();
            assert_eq!(first.decode(&text(encoding, menu)), menu);
        }
        assert!(detect_encodings(b"").is_empty());
        assert!(detect_encodings(b"\xff").is_empty());
    }

    #[test]
    fn confidences() {
        assert_eq!(
            detect_all(&text("1252", "Spiel laden – Rüstung")),
            [
                ("windows-1252", 60),
                ("windows-1250", 30),
                ("windows-1254", 15),
                ("UTF-16BE", 10),
                ("UTF-16LE", 10),
            ]
        );
        assert_eq!(
            detect_all("저장".as_bytes()),
            [
                ("UTF-8", 80),
                ("UTF-16BE", 10),
                ("UTF-16LE", 10),
                ("Shift_JIS", 10),
                ("Big5", 10),
            ]
        );
    }

    #[test]
    fn texts_of_a_database() {
        let mut db = Database::default();
        db.system.title_name = Encoding::BYTES.decode("あいうえおか".as_bytes());
        assert_eq!(
            detect_database_encodings(&db),
            ["UTF-8", "ibm-943_P15A-2003", "windows-936-2000", "Big5"]
        );
    }
}
