//! What FreeType 2.15 gives for the same fonts was written down with a small C program.

pub mod make;

use super::*;
use make::{random_font, simple, tables, words};

/// The tables as they would be in a file
fn borrow(tables: &[make::Table]) -> Tables<'_> {
    let find = |tag: &[u8; 4]| {
        let table = tables.iter().find(|table| table.0 == tag);
        let bytes = table.map_or(&[][..], |table| &table.1);
        Table {
            bytes,
            length: bytes.len(),
        }
    };
    Tables {
        head: find(b"head"),
        maxp: find(b"maxp"),
        hhea: find(b"hhea"),
        hmtx: find(b"hmtx"),
        glyf: find(b"glyf"),
        loca: find(b"loca"),
        loca_space: find(b"loca").length,
        cvt: find(b"cvt "),
        fpgm: find(b"fpgm"),
        prep: find(b"prep"),
        hdmx: find(b"hdmx"),
        post: find(b"post"),
        ..Tables::default()
    }
}

fn load(tables: &[make::Table], size: u32, glyph: u32) -> Option<Glyph> {
    let tables = borrow(tables);
    let mut font = TrueType::open(&tables)?;
    font.set_size(PixelSize::Any(size));
    font.load(&tables, glyph)
}

/// FNV-1a
struct Hash(u64);

impl Hash {
    fn add(&mut self, value: i64) {
        for byte in value.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }

    fn add_glyph(&mut self, glyph: Option<&Glyph>) {
        let Some(glyph) = glyph else {
            return self.add(-1);
        };
        let outline = &glyph.outline;
        self.add(glyph.advance.into());
        self.add(outline.drop_out.map_or(3, i64::from));
        for ((x, y), kind) in outline.points.iter().zip(&outline.kinds) {
            self.add(i64::from(*x));
            self.add(i64::from(*y));
            self.add((*kind == PointKind::On).into());
        }
        for end in &outline.ends {
            self.add((*end).into());
        }
        for (contour, mode) in &glyph.modes {
            self.add((*contour).into());
            self.add((*mode).into());
        }
    }
}

#[test]
fn random_programs_give_the_outlines_of_freetype() {
    let hashes = (0..8).map(|group| {
        let mut hash = Hash(0xcbf2_9ce4_8422_2325);
        for number in group * 50..(group + 1) * 50 {
            let tables = random_font(number);
            let tables = borrow(&tables);
            let mut font = TrueType::open(&tables).expect("font");
            let sizes = [9, 12, 17, 40].map(PixelSize::Any);
            for size in sizes.into_iter().chain([PixelSize::Strike(14, 11)]) {
                font.set_size(size);
                for glyph in 0..5 {
                    hash.add_glyph(font.load(&tables, glyph).as_ref());
                }
            }
        }
        hash.0
    });
    let expected = [
        0x60b3_317e_500b_494e,
        0x067c_d697_cc5a_d5c3,
        0x67e6_438b_9b47_c80f,
        0x4ee2_aa13_a582_cebf,
        0x2d1d_5e3d_4e0b_f839,
        0xa8e0_cebb_f006_4749,
        0x25f7_f1ce_7525_8d60,
        0xfcc7_e496_4c24_fa3c,
    ];
    assert_eq!(hashes.collect::<Vec<u64>>(), expected);
}

/// The letter L, its second point is off the curve
const LETTER: [(i64, i64); 6] = [(100, 0), (0, 700), (90, 0), (0, -650), (300, 0), (0, -50)];

/// Puts the left edge, the top and both lines of the letter on whole pixels.
const PROGRAM: [u8; 23] = [
    0x00, // SVTCA y
    0xb1, 0, 2, 0x3f, // PUSHB, MIAP
    0xb1, 1, 7, 0x3f, // PUSHB, MIAP
    0xb1, 4, 0, 0x10, 0xcc, 0x30, // PUSHB, SRP0, MDRP, IUP
    0x01, // SVTCA x
    0xb1, 2, 0, 0x2f, 0xcc, 0x31, // PUSHB, MDAP, MDRP, IUP
    0x4f, // DEBUG, an error, but the glyph is finished
];

/// SCANCTRL, SCANTYPE: thin lines are drawn at all sizes
const PREP: [u8; 5] = [0xb1, 5, 255, 0x85, 0x8d];

fn letters(fpgm: &[u8], prep: &[u8]) -> Vec<make::Table> {
    let glyphs = [simple(&[5], &LETTER, &[]), simple(&[5], &LETTER, &PROGRAM)];
    tables(&glyphs, fpgm.to_vec(), prep.to_vec())
}

#[test]
fn a_program_moves_points_to_pixels() {
    let tables = letters(&[], &PREP);
    let plain = load(&tables, 12, 0).expect("glyph");
    let points = [
        (77, 0),
        (77, 538),
        (146, 538),
        (146, 38),
        (376, 38),
        (376, 0),
    ];
    assert_eq!(plain.outline.points, points);
    assert_eq!((plain.advance, plain.modes), (384, vec![]));

    let glyph = load(&tables, 12, 1).expect("glyph");
    let points = [
        (64, 0),
        (64, 576),
        (128, 576),
        (128, 64),
        (358, 64),
        (358, 0),
    ];
    assert_eq!(glyph.outline.points, points);
    let is_on = |kind: &PointKind| *kind == PointKind::On;
    let kinds: Vec<_> = glyph.outline.kinds.iter().map(is_on).collect();
    assert_eq!(kinds, [true, false, true, true, false, true]);
    assert_eq!(glyph.outline.ends, [5]);
    assert_eq!(glyph.outline.drop_out, Some(5));
    assert_eq!(glyph.modes, [(0, 5)]);
}

#[test]
fn the_font_can_turn_programs_off() {
    // PUSHB, INSTCTRL
    let glyph = load(&letters(&[], &[0xb1, 1, 1, 0x8e]), 12, 1).expect("glyph");
    let points = [
        (76, 0),
        (76, 538),
        (145, 538),
        (145, 38),
        (375, 38),
        (375, 0),
    ];
    assert_eq!(glyph.outline.points, points);
    assert_eq!(glyph.outline.drop_out, None);
}

/// `INSTCTRL` 2 also takes back what `INSTCTRL` 1 said, but only after the first glyph.
#[test]
fn only_the_first_glyph_is_without_its_program() {
    // SVTCA x, PUSHB, SHPIX: moves the right edge
    let program = [0x01, 0xb1, 7, 100, 0x38];
    let prep = [0xb1, 1, 1, 0x8e, 0xb1, 2, 2, 0x8e];
    let glyphs = [simple(&[5], &LETTER, &program)];
    let tables = make::tables(&glyphs, vec![], prep.to_vec());
    let tables = borrow(&tables);
    let mut font = TrueType::open(&tables).expect("font");
    for _ in 0..2 {
        font.set_size(PixelSize::Any(12));
        assert_eq!(font.advance(&tables, 0), Some(384));
        assert_eq!(font.advance(&tables, 0), Some(512));
        let glyph = font.load(&tables, 0).expect("glyph");
        assert_eq!(glyph.advance, 512);
    }
}

#[test]
fn an_error_in_a_program_of_the_font_stops_all_glyphs() {
    assert!(load(&letters(&[0x4f], &PREP), 12, 0).is_none());
    assert!(load(&letters(&[], &[0x4f]), 12, 0).is_none());
}

#[test]
fn widths_for_one_size_are_used_only_for_it() {
    let mut tables = letters(&[], &PREP);
    let mut widths = words(&[0, 1, 0, 4]);
    widths.extend([12, 9, 7, 9]);
    tables.push((b"hdmx", widths));
    let advance = |size, glyph| load(&tables, size, glyph).map(|glyph| glyph.advance);
    assert_eq!([advance(12, 0), advance(12, 1)], [Some(448), Some(576)]);
    assert_eq!([advance(13, 0), advance(13, 1)], [Some(448), Some(448)]);
}

#[test]
fn programs_and_parts_without_end_are_stopped() {
    // PUSHW, JMPR: back to the start
    let jump = [0xb8, 0xff, 0xfd, 0x1c];
    assert!(load(&letters(&jump, &[]), 12, 0).is_none());
    let endless = tables(&[simple(&[5], &LETTER, &jump)], vec![], vec![]);
    assert!(load(&endless, 12, 0).is_some());

    // Each glyph is made of the one before, 40 times.
    let mut glyphs = vec![simple(&[5], &LETTER, &[])];
    for glyph in 0..60 {
        let mut parts = words(&[-1, 0, 0, 0, 0]);
        parts.extend(words(&[0x22, glyph, 0]).repeat(39));
        parts.extend(words(&[0x02, glyph, 0]));
        glyphs.push(parts);
    }
    assert!(load(&tables(&glyphs, vec![], vec![]), 12, 60).is_none());
}

#[test]
fn damaged_tables_do_no_harm() {
    let random = &mut make::Random(5);
    for number in 0..2000 {
        let mut tables = random_font(number);
        for _ in 0..3 {
            let table = random.below(tables.len() as i64) as usize;
            let bytes = &mut tables[table].1;
            let index = random.below(bytes.len() as i64) as usize;
            if random.below(8) == 0 {
                bytes.truncate(index.max(1));
            } else {
                bytes[index] = random.below(256) as u8;
            }
        }
        for glyph in 0..6 {
            load(&tables, 12, glyph);
        }
    }
}
