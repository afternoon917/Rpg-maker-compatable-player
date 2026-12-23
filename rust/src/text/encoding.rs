use std::char::REPLACEMENT_CHARACTER;
use std::fmt;
use std::sync::OnceLock;

use Base::{High, Whatwg};

use super::strings::{atoi, read_utf8};

/// Encoding of the texts in a game's files.
///
/// The conversion gives the same results as the ICU converters that liblcf uses. The
/// tables come from `encoding_rs`, with a few changes where they differ.
#[derive(Clone, Copy, Debug)]
pub struct Encoding(Kind);

#[derive(Clone, Copy, Debug)]
enum Kind {
    /// liblcf does not convert these texts. The original skips invalid bytes when it
    /// shows them; a `String` cannot hold them, so they are left out here already.
    Utf8,
    /// `65001` in an INI file: liblcf converts UTF-8 to UTF-8 with replacement characters.
    CheckedUtf8,
    Bytes,
    Page(&'static Page),
}

impl Encoding {
    /// For texts whose encoding is not known yet: every byte is the character with its
    /// number, so none is lost.
    pub const BYTES: Self = Self(Kind::Bytes);

    /// `name` is a Windows code page such as `1252` or `932`, or a name such as `UTF-8`
    /// or one that liblcf itself uses, such as `windows-949-2000`.
    ///
    /// `None` for an empty name too: liblcf does not convert the texts then, but the
    /// player takes it for an encoding that has to be detected.
    pub fn for_name(name: &str) -> Option<Self> {
        // Like ICU, compare only letters and digits, without case
        let plain = |name: &str| {
            let name = name.replace(|c: char| !c.is_ascii_alphanumeric(), "");
            name.to_ascii_lowercase()
        };
        if name == "65001" || plain(name) == "utf8" {
            return Some(Self(Kind::Utf8));
        }
        let key = match atoi(name.as_bytes()) {
            number @ 1.. => plain(&encoding_name(number)),
            _ => plain(name),
        };
        if key == "windows65001" {
            return Some(Self(Kind::CheckedUtf8));
        }
        PAGES
            .iter()
            .find(|page| {
                key == format!("windows{}", page.number)
                    || page.names.iter().any(|&name| key == plain(name))
            })
            .map(|page| Self(Kind::Page(page)))
    }

    /// Whether this is UTF-8 in either form.
    pub fn is_utf8(&self) -> bool {
        matches!(self.0, Kind::Utf8 | Kind::CheckedUtf8)
    }

    /// Text of `bytes`. An invalid sequence becomes a replacement character: U+FFFD, or
    /// U+001A for a single byte in 932. In UTF-8 it is left out, see [`read_utf8`].
    pub fn decode(&self, bytes: &[u8]) -> String {
        match self.0 {
            Kind::Utf8 => read_utf8(bytes),
            Kind::CheckedUtf8 => String::from_utf8_lossy(bytes).into_owned(),
            Kind::Bytes => bytes.iter().copied().map(char::from).collect(),
            Kind::Page(page) => page.decode(bytes),
        }
    }

    /// Number of the Windows code page, `None` for UTF-8.
    pub fn code_page(&self) -> Option<u32> {
        match self.0 {
            Kind::Page(page) => Some(page.number),
            _ => None,
        }
    }

    /// `text` as bytes. The code page's own replacement stands for characters it lacks;
    /// those that are invisible anyway are left out.
    pub fn encode(&self, text: &str) -> Vec<u8> {
        match self.0 {
            Kind::Utf8 | Kind::CheckedUtf8 => text.as_bytes().to_owned(),
            Kind::Bytes => {
                let byte = |character| u8::try_from(character).unwrap_or(b'?');
                text.chars().map(byte).collect()
            }
            Kind::Page(page) => page.encode(text),
        }
    }
}

/// The name that liblcf gives to a Windows code page, empty for 0.
pub fn encoding_name(code_page: i32) -> String {
    match code_page {
        0 => String::new(),
        932 => "ibm-943_P15A-2003".to_owned(),
        949 => "windows-949-2000".to_owned(),
        other => format!("windows-{other}"),
    }
}

/// A Windows code page. A code is one byte or, for the pages with two byte characters,
/// first byte * 256 + second byte.
struct Page {
    number: u32,
    /// Further names that liblcf uses for it
    names: &'static [&'static str],
    base: Base,
    /// What ICU has instead of the characters in `base`
    changes: &'static [Change],
    /// Written for characters that the page lacks
    substitute: &'static [u8],
    tables: OnceLock<Tables>,
}

enum Base {
    Whatwg(&'static encoding_rs::Encoding),
    /// The characters 0x80 to 0xff
    High(&'static str),
}

/// The codes from the first to the second, both included, stand for consecutive
/// characters or, without a character, for nothing.
type Change = (u16, u16, Option<u16>);

/// Marks codes without a character and characters without a code. It is no character.
const NONE: u16 = 0xffff;

struct Tables {
    /// Character of each code
    characters: Vec<u16>,
    /// Code of each character up to U+FFFF
    codes: Vec<u16>,
}

impl fmt::Debug for Page {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.number.fmt(f)
    }
}

const fn page(
    number: u32,
    names: &'static [&'static str],
    base: Base,
    changes: &'static [Change],
    substitute: &'static [u8],
) -> Page {
    Page {
        number,
        names,
        base,
        changes,
        substitute,
        tables: OnceLock::new(),
    }
}

/// The control characters 0x1a, 0x1c and 0x7f are exchanged in IBM's tables.
const IBM_1A: Change = (0x1a, 0x1a, Some(0x1c));
const IBM_1C: Change = (0x1c, 0x1c, Some(0x7f));
const IBM_7F: Change = (0x7f, 0x7f, Some(0x1a));

static PAGES: [Page; 18] = [
    page(437, &[], High(HIGH_437), &[IBM_1A, IBM_1C, IBM_7F], b"\x7f"),
    page(
        874,
        &[],
        Whatwg(encoding_rs::WINDOWS_874),
        &[(0xdb, 0xde, Some(0xf8c1)), (0xfc, 0xff, Some(0xf8c5))],
        b"?",
    ),
    page(
        932,
        &["ibm-943_P15A-2003"],
        Whatwg(encoding_rs::SHIFT_JIS),
        &[IBM_1A, IBM_1C, IBM_7F, (0x80, 0x80, None)],
        b"\xfc\xfc",
    ),
    page(
        936,
        &["windows-936-2000"],
        Whatwg(encoding_rs::GBK),
        &[
            (0xff, 0xff, Some(0xf8f5)),
            (0xa2e3, 0xa2e3, Some(0xe76c)),
            (0xa3a0, 0xa3a0, Some(0xe5e5)),
            (0xa6d9, 0xa6df, Some(0xe78d)),
            (0xa6ec, 0xa6ed, Some(0xe794)),
            (0xa6f3, 0xa6f3, Some(0xe796)),
            (0xa8bc, 0xa8bc, Some(0xe7c7)),
            (0xa8bf, 0xa8bf, Some(0xe7c8)),
            (0xa989, 0xa995, Some(0xe7e7)),
            (0xfe50, 0xfea0, Some(0xe815)),
        ],
        b"?",
    ),
    page(
        949,
        &["windows-949-2000"],
        Whatwg(encoding_rs::EUC_KR),
        &[
            (0x80, 0x80, Some(0x80)),
            (0xff, 0xff, Some(0xf8f7)),
            // Areas for characters of the user
            (0xc9a1, 0xc9fe, Some(0xe000)),
            (0xfea1, 0xfefe, Some(0xe05e)),
        ],
        b"?",
    ),
    page(
        950,
        &["Big5"],
        Whatwg(encoding_rs::BIG5),
        &[
            (0x80, 0x80, Some(0x80)),
            (0xff, 0xff, Some(0xf8f8)),
            // Areas for characters of the user, where the WHATWG has those of Hong Kong
            (0x8140, 0x8dfe, Some(0xeeb8)),
            (0x8e40, 0xa0fe, Some(0xe311)),
            (0xc6a1, 0xc8fe, Some(0xf6b1)),
            (0xfa40, 0xfefe, Some(0xe000)),
            (0xa3c0, 0xa3e0, None),
            (0xf9fe, 0xf9fe, Some(0x2593)),
        ],
        b"?",
    ),
    page(
        1250,
        &["ibm-5346_P100-1998"],
        Whatwg(encoding_rs::WINDOWS_1250),
        &[],
        b"\x1a",
    ),
    page(
        1251,
        &["ibm-5347_P100-1998"],
        Whatwg(encoding_rs::WINDOWS_1251),
        &[],
        b"\x1a",
    ),
    page(
        1252,
        &["ibm-5348_P100-1997"],
        Whatwg(encoding_rs::WINDOWS_1252),
        &[],
        b"\x1a",
    ),
    page(
        1253,
        &["ibm-5349_P100-1998"],
        Whatwg(encoding_rs::WINDOWS_1253),
        &[
            (0xaa, 0xaa, Some(0xaa)),
            (0xd2, 0xd2, None),
            (0xff, 0xff, None),
        ],
        b"\x1a",
    ),
    page(1254, &[], Whatwg(encoding_rs::WINDOWS_1254), &[], b"\x1a"),
    page(
        1255,
        &["ibm-9447_P100-2002"],
        Whatwg(encoding_rs::WINDOWS_1255),
        &[
            (0xca, 0xca, None),
            (0xd9, 0xdf, None),
            (0xfb, 0xfc, None),
            (0xff, 0xff, None),
        ],
        b"\x1a",
    ),
    page(
        1256,
        &["ibm-9448_X100-2005"],
        Whatwg(encoding_rs::WINDOWS_1256),
        &[],
        b"\x1a",
    ),
    page(
        1257,
        &[],
        Whatwg(encoding_rs::WINDOWS_1257),
        &[(0xa1, 0xa1, None), (0xa5, 0xa5, None)],
        b"\x1a",
    ),
    page(1258, &[], Whatwg(encoding_rs::WINDOWS_1258), &[], b"\x1a"),
    // Only the detection finds these
    page(
        20866,
        &["KOI8-R"],
        Whatwg(encoding_rs::KOI8_R),
        &[],
        b"\x1a",
    ),
    page(
        28598,
        &["ISO-8859-8-I"],
        Whatwg(encoding_rs::ISO_8859_8),
        &[],
        b"\x1a",
    ),
    page(
        28599,
        &["ISO-8859-9"],
        Whatwg(encoding_rs::WINDOWS_1254),
        &[(0x80, 0x9f, Some(0x80))],
        b"\x1a",
    ),
];

/// 437 is used for names in ZIP files.
const HIGH_437: &str = "\
    ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒ\
    áíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐\
    └┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀\
    αßΓπΣσμτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";

impl Page {
    fn is_first(&self, byte: u8) -> bool {
        match self.number {
            932 => matches!(byte, 0x81..=0x9f | 0xe0..=0xfc),
            936 | 949 | 950 => matches!(byte, 0x81..=0xfe),
            _ => false,
        }
    }

    /// Whether the byte can be the second one, even if no character has this code.
    fn is_second(&self, byte: u8) -> bool {
        let last = if self.number == 932 { 0xfc } else { 0xfe };
        byte != 0x7f && (0x40..=last).contains(&byte)
    }

    fn decode(&self, bytes: &[u8]) -> String {
        let characters = &self.tables().characters;
        // ICU has a second replacement for single bytes in 932
        let bad_byte = if self.number == 932 {
            '\u{1a}'
        } else {
            REPLACEMENT_CHARACTER
        };
        let mut text = String::with_capacity(bytes.len());
        let mut rest = bytes.iter().copied().peekable();
        while let Some(first) = rest.next() {
            let second = rest.next_if(|&byte| self.is_first(first) && self.is_second(byte));
            let (code, bad) = match second {
                Some(second) => (u16::from_be_bytes([first, second]), REPLACEMENT_CHARACTER),
                None => (u16::from(first), bad_byte),
            };
            text.push(match characters[usize::from(code)] {
                NONE => bad,
                character => char::from_u32(character.into()).unwrap_or(bad),
            });
        }
        text
    }

    fn encode(&self, text: &str) -> Vec<u8> {
        let codes = &self.tables().codes;
        let mut bytes = Vec::with_capacity(text.len());
        for character in text.chars() {
            match codes.get(character as usize) {
                None | Some(&NONE) if is_ignorable(character) => {}
                None | Some(&NONE) => bytes.extend(self.substitute),
                Some(&code) if code < 0x100 => bytes.push(code as u8),
                Some(&code) => bytes.extend(code.to_be_bytes()),
            }
        }
        bytes
    }

    fn tables(&self) -> &Tables {
        self.tables.get_or_init(|| self.build_tables())
    }

    fn build_tables(&self) -> Tables {
        let singles = (0..0x100).filter(|&code| !self.is_first(code as u8));
        let pairs = (0x8000..=0xffff).filter(|&code: &u16| {
            let [first, second] = code.to_be_bytes();
            self.is_first(first) && self.is_second(second)
        });
        let valid: Vec<u16> = singles.chain(pairs).collect();

        let mut characters = vec![NONE; 0x1_0000];
        for &code in &valid {
            characters[usize::from(code)] = self.base.character(code).unwrap_or(NONE);
        }
        for &(first, last, character) in self.changes {
            let mut next = character;
            for code in first..=last {
                let [high, low] = code.to_be_bytes();
                // The areas in 950 do not use these second bytes
                let unused = self.number == 950 && high != 0 && (0x80..=0xa0).contains(&low);
                if unused || (high != 0 && !self.is_second(low)) {
                    continue;
                }
                characters[usize::from(code)] = next.unwrap_or(NONE);
                next = next.map(|character| character + 1);
            }
        }

        let mut codes = vec![NONE; 0x1_0000];
        for &code in &valid {
            let character = characters[usize::from(code)];
            if character == NONE {
                continue;
            }
            let slot = &mut codes[usize::from(character)];
            // For characters with two codes ICU and the WHATWG chose the same one
            if *slot == NONE || self.base.code(character) == Some(code) {
                *slot = code;
            }
        }
        if self.number == 932 {
            // ICU writes this private character as the numero sign U+2116
            codes[0xf86f] = 0x8782;
        }
        Tables { characters, codes }
    }
}

impl Base {
    fn character(&self, code: u16) -> Option<u16> {
        let bytes = code.to_be_bytes();
        let bytes = if bytes[0] == 0 { &bytes[1..] } else { &bytes };
        let character = match self {
            Whatwg(table) => {
                let text = table.decode_without_bom_handling_and_without_replacement(bytes)?;
                let mut characters = text.chars();
                characters.next().filter(|_| characters.next().is_none())?
            }
            High(_) if code < 0x80 => bytes[0].into(),
            High(high) => high.chars().nth(usize::from(code) - 0x80)?,
        };
        u16::try_from(u32::from(character)).ok()
    }

    fn code(&self, character: u16) -> Option<u16> {
        let Whatwg(table) = self else {
            return None;
        };
        let character = char::from_u32(character.into())?;
        match table.encode(character.encode_utf8(&mut [0; 4])) {
            (_, _, true) => None,
            (bytes, _, false) => Some(bytes.iter().fold(0, |code, &b| code << 8 | u16::from(b))),
        }
    }
}

/// Characters that ICU leaves out when the code page lacks them
/// (`IS_DEFAULT_IGNORABLE_CODE_POINT`).
fn is_ignorable(character: char) -> bool {
    matches!(
        u32::from(character),
        0xad | 0x34f
            | 0x61c
            | 0x115f..=0x1160
            | 0x17b4..=0x17b5
            | 0x180b..=0x180f
            | 0x200b..=0x200f
            | 0x202a..=0x202e
            | 0x2060..=0x206f
            | 0x3164
            | 0xfe00..=0xfe0f
            | 0xfeff
            | 0xffa0
            | 0xfff0..=0xfff8
            | 0x1bca0..=0x1bca3
            | 0x1d173..=0x1d17a
            | 0xe0000..=0xe0fff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Encoding {
        Encoding::for_name(name).unwrap()
    }

    #[test]
    fn names() {
        assert_eq!(named("949").decode(&[0xb0, 0xa1]), "가");
        assert_eq!(named(&encoding_name(949)).encode("가"), [0xb0, 0xa1]);
        assert_eq!(named(&encoding_name(932)).encode("カ"), [0x83, 0x4a]);
        assert_eq!(named("Windows-1252").decode(b"\x80"), "€");
        assert_eq!(encoding_name(0), "");
        for unknown in ["", "0", "1", "-932", "auto", "---", "99999999999"] {
            assert!(Encoding::for_name(unknown).is_none(), "{unknown}");
        }
    }

    #[test]
    fn utf8() {
        assert_eq!(named("UTF-8").decode(b"\xea\xb0\x80\xff"), "가");
        assert_eq!(
            named("windows-65001").decode(b"\xea\xb0\x80\xff"),
            "가\u{fffd}"
        );
        assert_eq!(named("utf8").encode("가"), "가".as_bytes());
    }

    #[test]
    fn bytes_are_kept() {
        let bytes: Vec<u8> = (0..=0xff).collect();
        assert_eq!(
            Encoding::BYTES.encode(&Encoding::BYTES.decode(&bytes)),
            bytes
        );
        assert!(!Encoding::BYTES.is_utf8());
    }

    #[test]
    fn backslash_stays_a_backslash() {
        for name in ["932", "949"] {
            assert_eq!(named(name).decode(b"\\~"), "\\~");
            assert_eq!(named(name).encode("\\~"), b"\\~");
        }
        // Second byte 0x5c
        assert_eq!(named("932").decode(b"\x83\x5c"), "ソ");
    }

    #[test]
    fn damaged_bytes() {
        // A first byte without a second one, then a pair without a character
        assert_eq!(
            named("949").decode(b"\xb0 \xc9\x41a\xb0"),
            "\u{fffd} \u{fffd}a\u{fffd}"
        );
        assert_eq!(
            named("932").decode(b"\x83 \x85\x40a\x83"),
            "\u{1a} \u{fffd}a\u{1a}"
        );
    }

    #[test]
    fn missing_characters() {
        assert_eq!(named("949").encode("a😀\u{200b}b"), b"a?b");
        assert_eq!(named("932").encode("a😀\u{feff}b"), b"a\xfc\xfcb");
        assert_eq!(named("1252").encode("가"), b"\x1a");
    }

    #[test]
    fn user_areas() {
        assert_eq!(named("949").decode(b"\xc9\xa1\xfe\xfe"), "\u{e000}\u{e0bb}");
        assert_eq!(named("949").encode("\u{e0bb}"), b"\xfe\xfe");
        assert_eq!(named("950").encode("\u{e311}"), b"\x8e\x40");
    }
}
