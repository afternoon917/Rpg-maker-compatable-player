//! What FreeType 2.15 and HarfBuzz 15.2 give for the same fonts was written down with a small C
//! program. A glyph is written like in `hb-shape`: `glyph=cluster+advance@x,y`.

pub mod make;

use super::*;
use crate::fontfile::Outline;
use make::*;

/// The font of [`make::font`] as FreeType sees it. It has no hints, so only the advances are
/// rounded to whole pixels.
struct Boxes {
    glyphs: &'static [make::Glyph],
    pixels: i32,
}

impl Boxes {
    fn scale(&self, units: i16) -> i32 {
        let product = i32::from(units) * self.pixels;
        // `FT_MulFix`
        (product.abs() + 8) / 16 * product.signum()
    }

    fn glyph(&self, index: u32) -> make::Glyph {
        let glyph = (index as usize).checked_sub(1);
        let glyph = glyph.and_then(|at| self.glyphs.get(at).copied());
        glyph.unwrap_or((0, 1000, [100, 0, 900, 700]))
    }
}

impl Face for Boxes {
    fn is_symbol(&self) -> bool {
        self.glyphs[0].0 == 0xF020
    }

    fn glyph_index(&self, code: u32) -> u32 {
        let at = self.glyphs.iter().position(|glyph| glyph.0 == code);
        at.map_or(0, |at| at as u32 + 1)
    }

    fn variant_index(&self, _: u32, _: u32) -> u32 {
        0
    }

    fn set_size(&mut self, width: i32, height: i32) -> bool {
        assert_eq!((width, height), (self.pixels * 64, self.pixels * 64));
        true
    }

    fn last_strike(&self) -> Option<(i32, i32)> {
        None
    }

    fn advance(&self, glyph: u32) -> i32 {
        (self.scale(self.glyph(glyph).1) + 32) & !63
    }

    fn metrics(&self, glyph: u32) -> Option<Metrics> {
        let corners = self.glyph(glyph).2;
        let [left, bottom, right, top] = corners.map(|units| self.scale(units));
        Some(Metrics::around(&Outline {
            points: vec![(left, bottom), (left, top), (right, top), (right, bottom)],
            ..Outline::default()
        }))
    }
}

fn open(glyphs: &'static [make::Glyph], more: &[Table], pixels: i32) -> (Shaper, Boxes) {
    let mut face = Boxes { glyphs, pixels };
    let mut shaper = Shaper::new(Arc::new(font(glyphs, more)), 0);
    set_pixels(&mut shaper, &mut face, pixels);
    (shaper, face)
}

fn set_pixels(shaper: &mut Shaper, face: &mut Boxes, pixels: i32) {
    face.pixels = pixels;
    // `FT_DivFix`
    let scale = pixels * 64 * 65536 / 1024;
    shaper.set_size(face, 1024, scale, scale);
}

fn write(glyphs: &[ShapedGlyph]) -> String {
    let glyphs = glyphs.iter().map(|glyph| {
        let ShapedGlyph {
            glyph,
            cluster,
            advance,
            offset,
        } = glyph;
        assert_eq!(advance.1, 0);
        let mut text = format!("{glyph}={cluster}+{}", advance.0);
        if *offset != (0, 0) {
            text += &format!("@{},{}", offset.0, offset.1);
        }
        text
    });
    glyphs.collect::<Vec<_>>().join(" ")
}

fn shape(shaper: &mut Shaper, face: &Boxes, text: &str) -> String {
    let text: Vec<u32> = text.chars().map(u32::from).collect();
    write(&shaper.shape(face, &text))
}

fn check(glyphs: &'static [make::Glyph], more: &[Table], cases: &[(i32, &str, &str)]) {
    for (pixels, text, expected) in cases {
        let (mut shaper, face) = open(glyphs, more, *pixels);
        let result = shape(&mut shaper, &face, text);
        assert_eq!(result, *expected, "{text:?} with {pixels} pixels");
    }
}

#[test]
fn letters_have_whole_pixels() {
    let cases = [
        (
            16,
            "fie AV",
            "5=0+320 6=1+256 4=2+512 1=3+256 2=4+704 3=5+704",
        ),
        (
            13,
            "fie AV",
            "5=0+256 6=1+192 4=2+384 1=3+192 2=4+576 3=5+576",
        ),
        (16, "", ""),
    ];
    check(LATIN, &[], &cases);
}

#[test]
fn letters_are_joined_and_moved() {
    check(
        LATIN,
        &[ligature()],
        &[(
            16,
            "fie f i",
            "7=0+576 4=2+512 1=3+256 5=4+320 1=5+256 6=6+256",
        )],
    );
    let cases = [
        (16, "AVA V", "2=0+604 3=1+704 2=2+704 1=3+256 3=4+704"),
        (13, "AVA V", "2=0+495 3=1+576 2=2+576 1=3+192 3=4+576"),
    ];
    check(LATIN, &[pair()], &cases);
    let cases = [
        (16, "AVA V", "2=0+659 3=1+659@-45,0 2=2+704 1=3+256 3=4+704"),
        (13, "AVA V", "2=0+539 3=1+540@-36,0 2=2+576 1=3+192 3=4+576"),
    ];
    check(LATIN, &[kern()], &cases);
}

#[test]
fn accents_find_their_place() {
    let text = "e\u{301}V\u{301}";
    let cases = [
        (16, text, "4=0+512 8=0+0@-32,64 3=2+704 8=2+0@-128,320"),
        (13, text, "4=0+384 8=0+0@-32,52 3=2+576 8=2+0@-128,244"),
        (16, "\u{301}e", "8=0+0 4=1+512"),
    ];
    check(LATIN, &[], &cases);
    check(LATIN, &[kern()], &cases[1..2]);
    // With `GPOS` the font is trusted, also if it says nothing about accents
    check(
        LATIN,
        &[pair()],
        &[(16, text, "4=0+512 8=0+0 3=2+704 8=2+0")],
    );
}

#[test]
fn missing_spaces_are_parts_of_the_em() {
    let text = "\u{2000} \u{2004}\u{2005}\u{2006}\u{2009}\u{200A}\u{205F}";
    let expected = "1=0+416 1=1+192 1=2+277 1=3+208 1=4+139 1=5+166 1=6+52 1=7+184";
    check(LATIN, &[], &[(13, text, expected)]);
}

#[test]
fn characters_without_a_picture() {
    let text = "\n\0A\u{200D}\u{200B}\u{FE0F}\u{7F}e\u{378}";
    let expected = "0=0+1024 0=1+1024 2=2+704 1=2+0 1=4+0 1=4+0 0=6+1024 4=7+512 0=8+1024";
    check(LATIN, &[], &[(16, text, expected)]);
    let (mut shaper, face) = open(LATIN, &[], 16);
    let invalid = shaper.shape(&face, &[0xD800, u('A'), 0x110000, u32::MAX]);
    assert_eq!(write(&invalid), "0=0+1024 2=1+704 0=2+1024 0=3+1024");
}

#[test]
fn right_to_left() {
    let cases = [
        (
            16,
            "\u{628}\u{628}\u{628} \u{628}\u{644}\u{627}\u{651}",
            "9=6+0@288,64 7=6+256 6=5+576 4=4+320 1=3+256 3=2+960 5=1+320 4=0+320",
        ),
        (11, "\u{628}\u{651}\u{628}", "3=2+640 9=0+0@192,-74 4=0+192"),
    ];
    check(ARABIC, &[], &cases);
}

#[test]
fn letters_of_asia() {
    let cases = [
        (16, "\u{1100}\u{1161}\u{AC00}", "3=0+1024 3=2+1024"),
        (
            16,
            "\u{304B}\u{3099}\u{3099}\u{304C}",
            "5=0+1024 6=0+0@-352,0 5=3+1024",
        ),
        (16, "\u{915}\u{93F}\u{93F}", "8=0+256 8=0+256 7=0+768"),
    ];
    check(ASIAN, &[], &cases);
}

#[test]
fn symbols_are_also_at_their_low_codes() {
    check(
        SYMBOLS,
        &[],
        &[(16, "A \u{F041}B", "2=0+832 1=1+256 2=2+832 0=3+1024")],
    );
}

#[test]
fn table_of_apple() {
    // `GSUB` is not used then
    let cases = [
        (16, "AeV", "3=0+704 4=1+512 3=2+704"),
        (16, "fiA", "5=0+320 6=1+256 3=2+704"),
    ];
    check(LATIN, &[mort(40, 28), ligature()], &cases);
    // A chain or a part that is longer than the table
    for lengths in [(41, 28), (40, 29)] {
        let more = [mort(lengths.0, lengths.1), ligature()];
        check(LATIN, &more, &[(16, "fiA", "7=0+576 2=2+704")]);
    }
}

/// harfrust compares the addresses of two constants here, and they are only the same with
/// `codegen-units = 1`. See `Cargo.toml`.
#[test]
fn harfrust_is_built_in_one_piece() {
    check(LATIN, &[mort(40, 28)], &[(16, "\u{7AC}", "9=0+0")]);
}

#[test]
fn a_new_size_changes_the_same_shaper() {
    let (mut shaper, mut face) = open(LATIN, &[pair()], 16);
    for (pixels, expected) in [
        (16, "2=0+604 3=1+704"),
        (13, "2=0+495 3=1+576"),
        (16, "2=0+604 3=1+704"),
    ] {
        set_pixels(&mut shaper, &mut face, pixels);
        for _ in 0..2 {
            assert_eq!(shape(&mut shaper, &face, "AV"), expected);
        }
    }
}

/// A font with pictures of one size, like Noto Color Emoji
struct Pictures;

impl Face for Pictures {
    fn is_symbol(&self) -> bool {
        false
    }

    fn glyph_index(&self, _: u32) -> u32 {
        7
    }

    fn variant_index(&self, _: u32, _: u32) -> u32 {
        0
    }

    fn set_size(&mut self, width: i32, height: i32) -> bool {
        (width, height) == (6976, 6976)
    }

    fn last_strike(&self) -> Option<(i32, i32)> {
        Some((6976, 6976))
    }

    fn advance(&self, _: u32) -> i32 {
        8704
    }

    fn metrics(&self, _: u32) -> Option<Metrics> {
        None
    }
}

#[test]
fn pictures_keep_their_size() {
    let mut shaper = Shaper::new(Arc::new(font(LATIN, &[])), 0);
    // FreeType has 0 units for such a font
    shaper.set_size(&mut Pictures, 0, 223232, 223232);
    let glyphs = shaper.shape(&Pictures, &[0x1F42F]);
    assert_eq!(write(&glyphs), "7=0+8704");
}

#[test]
fn collections() {
    let single = font(LATIN, &[ligature()]);
    let mut file = b"ttcf\0\x01\0\0\0\0\0\x02\0\0\0\0\0\0\0\x14".to_vec();
    file.extend(&single);
    // The places of the tables count from the start of the file
    let tables = usize::from(single[5]);
    for record in file[32..].chunks_exact_mut(16).take(tables) {
        let at = u32::from_be_bytes(*record[8..].first_chunk().unwrap()) + 20;
        record[8..12].copy_from_slice(&at.to_be_bytes());
    }
    for (index, expected) in [
        (0, "5=0+320 6=1+256"),
        (1, "7=0+576"),
        (2, "5=0+320 6=1+256"),
    ] {
        let mut face = Boxes {
            glyphs: LATIN,
            pixels: 16,
        };
        let mut shaper = Shaper::new(Arc::new(file.clone()), index);
        set_pixels(&mut shaper, &mut face, 16);
        assert_eq!(shape(&mut shaper, &face, "fi"), expected);
    }
}

/// A table goes on up to the end of the file at most, whatever its length is.
#[test]
fn a_table_can_be_too_long() {
    let mut file = font(LATIN, &[ligature()]);
    let mut records = file[12..].chunks_exact_mut(16);
    let record = records.find(|record| record.starts_with(b"GSUB")).unwrap();
    record[12..].fill(0xFF);
    let mut face = Boxes {
        glyphs: LATIN,
        pixels: 16,
    };
    let mut shaper = Shaper::new(Arc::new(file), 0);
    set_pixels(&mut shaper, &mut face, 16);
    assert_eq!(shape(&mut shaper, &face, "fi"), "7=0+576");
}

#[test]
fn damaged_files_do_no_harm() {
    let more = [ligature(), pair(), kern(), mort(40, 28)];
    let mut whole = [font(LATIN, &more), font(ARABIC, &more[1..3])];
    let mut random = 1u64;
    let mut next = |limit: usize| {
        random = random
            .wrapping_mul(0x5851_F42D_4C95_7F2D)
            .wrapping_add(0x1405_7B7E_F767_814F);
        (random >> 33) as usize % limit
    };
    for round in 0..3000 {
        let mut file = whole[round % 2].clone();
        for _ in 0..=next(6) {
            let at = next(file.len());
            file[at] = [0, 1, 0x7F, 0xFF, next(256) as u8][next(5)];
        }
        if next(8) == 0 {
            file.truncate(next(file.len()));
        }
        let mut face = Boxes {
            glyphs: [LATIN, ARABIC][round % 2],
            pixels: 16,
        };
        let mut shaper = Shaper::new(Arc::new(file), 0);
        set_pixels(&mut shaper, &mut face, 16);
        for text in [
            "fie\u{301} AV\u{2009}",
            "\u{628}\u{644}\u{627}\u{651}",
            "\u{5D0}\u{5B7}",
        ] {
            shape(&mut shaper, &face, text);
        }
    }
    whole[0].clear();
    let mut shaper = Shaper::new(Arc::new(whole[0].clone()), 0);
    let mut face = Boxes {
        glyphs: LATIN,
        pixels: 16,
    };
    set_pixels(&mut shaper, &mut face, 16);
    assert_eq!(shape(&mut shaper, &face, "A"), "2=0+704");
}
