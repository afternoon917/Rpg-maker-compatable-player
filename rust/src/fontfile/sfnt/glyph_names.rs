//! Names of glyphs (`ttpost.c`), and the character map that is made of them for a font without a
//! useful one (`psmodule.c`)

use super::read::{u8_at, u16_at, u32_at};
use crate::fontfile::truetype::Table;
use skrifa::raw::ps::agl;
use skrifa::raw::tables::post::DEFAULT_GLYPH_NAMES as MACINTOSH_NAMES;

const NO_GLYPH: &str = ".notdef";

/// The table `post`
pub struct GlyphNames<'a> {
    kind: Kind<'a>,
    /// `maxp_num_glyphs`
    glyph_count: u32,
}

enum Kind<'a> {
    /// Format 1: the glyphs are those of the Macintosh, in the same order.
    Macintosh,
    /// Format 2: a number for each glyph, and names for the numbers from 258 up
    Listed {
        indices: &'a [u8],
        names: Vec<&'a [u8]>,
    },
    /// Format 2.5: how far each glyph is from its place in the order of the Macintosh
    Moved(&'a [u8]),
    /// All glyphs have the name `.notdef`.
    Unknown,
}

impl<'a> GlyphNames<'a> {
    /// `tt_face_load_post`. `None` if the font has no names (`FT_FACE_FLAG_GLYPH_NAMES`).
    pub fn read(post: &Table<'a>, glyph_count: u32) -> Option<Self> {
        let bytes = post.bytes;
        let format = u32_at(bytes, 0).filter(|_| bytes.len() >= 32)?;
        let kind = match format {
            0x10000 if glyph_count == 258 => Kind::Macintosh,
            0x10000 => Kind::Unknown,
            0x20000 => Self::listed(post, glyph_count).unwrap_or(Kind::Unknown),
            0x25000 => Self::moved(post, glyph_count).unwrap_or(Kind::Unknown),
            0x30000 => return None,
            // FreeType accepts the table but does not know its names.
            _ => Kind::Unknown,
        };
        Some(Self { kind, glyph_count })
    }

    /// `load_post_names`: how many glyphs the table knows
    fn count(post: &Table, glyph_count: u32) -> Option<usize> {
        let count = u16_at(post.bytes, 32).filter(|_| post.length >= 34)?;
        (count != 0 && u32::from(count) <= glyph_count).then_some(count.into())
    }

    /// `load_format_20`
    fn listed(post: &Table<'a>, glyph_count: u32) -> Option<Kind<'a>> {
        let rest = post.inside().get(34..)?;
        let count = Self::count(post, glyph_count)?;
        let (indices, texts) = rest.split_at_checked(2 * count)?;
        let highest = indices.chunks_exact(2).filter_map(|index| u16_at(index, 0));
        let count = usize::from(highest.max()?).saturating_sub(257);
        let mut names = Vec::with_capacity(count.min(texts.len()));
        let mut at = 0;
        while names.len() < count
            && let Some(length) = u8_at(texts, at)
        {
            let start = at + 1;
            at = start + usize::from(length);
            // The last name goes on until a 0 because no length follows that FreeType replaces.
            let is_last = names.len() + 1 == count;
            let end = if is_last {
                texts.len()
            } else {
                at.min(texts.len())
            };
            let name = texts.get(start..end).unwrap_or_default();
            let end = name.iter().position(|&letter| letter == 0);
            names.push(&name[..end.unwrap_or(name.len())]);
        }
        Some(Kind::Listed { indices, names })
    }

    /// `load_format_25`
    fn moved(post: &Table<'a>, glyph_count: u32) -> Option<Kind<'a>> {
        let count = Self::count(post, glyph_count).filter(|&count| count <= 258 + 128)?;
        post.inside().get(34..)?.get(..count).map(Kind::Moved)
    }

    /// `tt_face_get_ps_name`. `None` for a glyph that the font does not have.
    pub fn get(&self, glyph: u32) -> Option<&[u8]> {
        if glyph >= self.glyph_count {
            return None;
        }
        let glyph = glyph as usize;
        let known = |index: usize| MACINTOSH_NAMES.get(index).map(|name| name.as_bytes());
        let name = match &self.kind {
            Kind::Macintosh => known(glyph),
            Kind::Listed { indices, names } => match u16_at(indices, 2 * glyph) {
                Some(index @ 258..) => {
                    // Without its text the name is empty.
                    Some(
                        names
                            .get(usize::from(index) - 258)
                            .copied()
                            .unwrap_or_default(),
                    )
                }
                index => index.and_then(|index| known(index.into())),
            },
            Kind::Moved(moves) => moves.get(glyph).map(|&by| {
                let index = glyph.checked_add_signed(isize::from(by as i8));
                index.and_then(known).unwrap_or(NO_GLYPH.as_bytes())
            }),
            Kind::Unknown => None,
        };
        Some(name.unwrap_or(NO_GLYPH.as_bytes()))
    }
}

/// `VARIANT_BIT`: for a glyph like `a.small`, which is only used if there is no `a`
const VARIANT: u32 = 1 << 31;

/// Names that stand for a second character if no other glyph does
const EXTRA: [(&[u8], u32); 10] = [
    (b"Delta", 0x394),
    (b"Omega", 0x3a9),
    (b"fraction", 0x2215),
    (b"hyphen", 0xad),
    (b"macron", 0x2c9),
    (b"mu", 0x3bc),
    (b"periodcentered", 0x2219),
    (b"space", 0xa0),
    (b"Tcommaaccent", 0x21a),
    (b"tcommaaccent", 0x21b),
];

/// `PS_Unicodes`: characters with their glyphs, sorted
#[derive(Clone, Debug)]
pub struct NameMap(Vec<(u32, u32)>);

impl NameMap {
    /// `ps_unicodes_init`. `None` if no name stands for a character.
    pub fn new<'a>(names: impl Iterator<Item = Option<&'a [u8]>>) -> Option<Self> {
        let mut map = Vec::new();
        let mut extra = EXTRA.map(|_| None);
        let mut has_own_glyph = EXTRA.map(|_| false);
        for (glyph, name) in (0..).zip(names) {
            let Some(name) = name.filter(|name| !name.is_empty()) else {
                continue;
            };
            if let Some(index) = EXTRA.iter().position(|(extra, _)| *extra == name) {
                extra[index].get_or_insert(glyph);
            }
            let code = code_of(name);
            if code & !VARIANT != 0 {
                if let Some(index) = EXTRA.iter().position(|(_, extra)| *extra == code) {
                    has_own_glyph[index] = true;
                }
                map.push((code, glyph));
            }
        }
        for (index, (_, code)) in EXTRA.iter().enumerate() {
            if let Some(glyph) = extra[index].filter(|_| !has_own_glyph[index]) {
                map.push((*code, glyph));
            }
        }
        // Of several glyphs for the same character any can be found, depending on the sorting of
        // the C library. That of glibc keeps the order.
        map.sort_by_key(|&(code, _)| (code & !VARIANT, code));
        (!map.is_empty()).then_some(Self(map))
    }

    /// `ps_unicodes_char_index`: guesses how far away the character is.
    pub fn find(&self, code: u32) -> Option<u32> {
        let (mut min, mut max) = (0, self.0.len());
        let mut middle = max / 2;
        let mut variant = None;
        while min < max {
            let &(found, glyph) = self.0.get(middle)?;
            if found == code {
                return Some(glyph);
            }
            let base = found & !VARIANT;
            if base == code {
                variant = Some(glyph);
            }
            if base < code {
                min = middle + 1;
            } else {
                max = middle;
            }
            // A number without a sign: FreeType only guesses forwards.
            middle = middle.saturating_add(code.wrapping_sub(base) as usize);
            if !(min..max).contains(&middle) {
                middle = min + (max - min) / 2;
            }
        }
        variant
    }
}

/// `ps_unicode_value`: the character that a name stands for, or 0
fn code_of(name: &[u8]) -> u32 {
    let (base, variant) = match name.iter().position(|&letter| letter == b'.') {
        Some(dot) => (&name[..dot], VARIANT),
        None => (name, 0),
    };
    let digits = base.strip_prefix(b"uni").filter(|digits| digits.len() == 4);
    let digits = digits.or_else(|| {
        let digits = base.strip_prefix(b"u");
        digits.filter(|digits| (4..=6).contains(&digits.len()))
    });
    let is_digit = |digit: &u8| matches!(digit, b'0'..=b'9' | b'A'..=b'F');
    if let Some(digits) = digits.filter(|digits| digits.iter().all(is_digit)) {
        let digits = digits.iter().map(|&digit| char::from(digit).to_digit(16));
        return digits.flatten().fold(0, |code, digit| code << 4 | digit) | variant;
    }
    // The list has no name that looks like this, but the crate would read the first number.
    let is_sequence = base.strip_prefix(b"uni").and_then(|digits| digits.get(..4));
    if base.is_empty() || is_sequence.is_some_and(|digits| digits.iter().all(is_digit)) {
        return 0;
    }
    let code = std::str::from_utf8(base).ok().and_then(agl::name_to_char);
    code.map_or(0, u32::from) | variant
}
