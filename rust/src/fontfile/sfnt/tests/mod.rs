//! What FreeType 2.15 gives for the same fonts was written down with a small C program.

mod make;

use super::*;
use crate::fontfile::truetype;
use make::{DROP, RARE, SQUARE};
use shape::Face as _;

fn open(file: Vec<u8>) -> Font {
    Font::open(Arc::new(file), 0).expect("font")
}

const TRUE_TYPE: [u8; 4] = [0, 1, 0, 0];

/// The place and the advance, then the rows of the picture: `#` for black, or the four numbers
/// of each pixel in hexadecimal
fn describe(glyph: &Glyph) -> Vec<String> {
    let mut lines = vec![format!("{} {} {}", glyph.left, glyph.top, glyph.advance.0)];
    let width = glyph.width.max(1) as usize;
    match &glyph.pixels {
        Pixels::Mask(pixels) => lines.extend(pixels.chunks(width).map(|row| {
            let mut row = row.iter();
            row.by_ref()
                .map(|&pixel| if pixel == 0 { '.' } else { '#' })
                .collect()
        })),
        Pixels::Color(pixels) => lines.extend(pixels.chunks(4 * width).map(|row| {
            let pixels = row.chunks(4).map(|pixel| {
                let digits = pixel.iter().map(|value| format!("{value:02x}"));
                digits.collect::<String>()
            });
            pixels.collect::<Vec<_>>().join(" ")
        })),
    }
    lines
}

fn picture(font: &Font, code: u32) -> Vec<String> {
    describe(&font.glyph(font.glyph_index(code)).expect("glyph"))
}

#[test]
fn the_tables_say_what_the_font_is_like() {
    let mut font = open(make::font(&TRUE_TYPE, &make::letters()));
    assert_eq!((font.face_count(), font.glyph_count()), (1, 3));
    assert_eq!(font.family_name(), "Test ?");
    assert_eq!(font.units_per_em(), 1000);
    assert!(font.is_scalable() && !font.has_color());
    assert_eq!(font.sizes().len(), 0);
    assert_eq!(font.windows_height(), Some((900, 250)));
    let metrics = SizeMetrics {
        ascender: 768,
        descender: -128,
        height: 896,
        max_advance: 896,
    };
    assert_eq!(font.set_pixel_size(13), Some(metrics));
    assert_eq!(font.scales().1, 54526);
    assert!(font.set_size(13 * 64, 0));
    assert_eq!(font.size_metrics(), metrics);
}

#[test]
fn the_best_map_of_characters_is_used() {
    let mut font = open(make::font(&TRUE_TYPE, &make::letters()));
    let characters = [SQUARE, DROP, RARE, 0x43];
    let glyphs = characters.map(|code| font.glyph_index(code));
    assert_eq!(glyphs, [1, 2, 2, 0]);
    let variants = characters.map(|code| font.variant_index(code, 0xfe0f));
    assert_eq!(variants, [1, 1, 0, 0]);
    assert_eq!(font.variant_index(SQUARE, 0xfe0e), 0);
    assert!(!font.is_symbol());
    font.choose_map_for_shaping();
    assert_eq!(font.glyph_index(RARE), 2);
}

#[test]
fn outlines_become_black_and_white_pictures() {
    let mut font = open(make::font(&TRUE_TYPE, &make::letters()));
    font.set_pixel_size(12);
    assert_eq!(picture(&font, SQUARE), SQUARE_12);
    assert_eq!(picture(&font, DROP), DROP_12);
    assert_eq!(font.advance(1), 384);
    let metrics = Metrics {
        bearing_x: 64,
        bearing_y: 576,
        width: 512,
        height: 576,
    };
    assert_eq!(font.metrics(1), Some(metrics));
    assert_eq!(font.glyph(3), Err(Failure::Missing));
    assert_eq!((font.advance(3), font.metrics(3)), (0, None));
}

#[test]
fn postscript_outlines_have_hints_and_names() {
    let mut font = open(make::font(b"OTTO", &make::postscript(["A", "uni0042"])));
    assert_eq!([SQUARE, DROP].map(|code| font.glyph_index(code)), [1, 2]);
    font.set_pixel_size(12);
    assert_eq!(picture(&font, SQUARE), POSTSCRIPT_SQUARE_12);
    assert_eq!(picture(&font, DROP), POSTSCRIPT_DROP_12);
    // Without names that are characters only the encoding of the font itself is left.
    let font = open(make::font(b"OTTO", &make::postscript(["left", "right"])));
    assert_eq!([SQUARE, DROP].map(|code| font.glyph_index(code)), [0, 0]);
}

#[test]
fn bitmaps_come_before_outlines() {
    let mut tables = make::letters();
    tables.extend(make::bitmaps(false));
    let mut font = open(make::font(&TRUE_TYPE, &tables));
    let size = StrikeSize {
        height: 9,
        y_ppem: 576,
    };
    assert_eq!(font.sizes().collect::<Vec<_>>(), [size]);
    assert_eq!(font.last_strike(), Some((576, 576)));
    font.set_pixel_size(9);
    assert_eq!(picture(&font, SQUARE), SQUARE_9);
    assert_eq!(picture(&font, DROP), DROP_9);
    font.set_pixel_size(12);
    assert_eq!(picture(&font, SQUARE), SQUARE_12);

    // Without outlines there are no other sizes.
    let unneeded = [b"glyf", b"loca", b"EBLC", b"EBDT"];
    tables.retain(|(tag, _)| !unneeded.contains(tag));
    tables.extend(make::bitmaps(true));
    let mut font = open(make::font(&TRUE_TYPE, &tables));
    assert!(!font.is_scalable());
    assert_eq!(font.set_pixel_size(12), None);
    let metrics = SizeMetrics {
        ascender: 448,
        descender: -128,
        height: 576,
        max_advance: 576,
    };
    assert_eq!(font.select(0), Some(metrics));
    assert_eq!(picture(&font, DROP), DROP_9);
}

#[test]
fn bitmaps_can_have_colors() {
    let mut tables = make::letters();
    tables.extend(make::color_bitmaps());
    let mut font = open(make::font(&TRUE_TYPE, &tables));
    assert!(font.has_color());
    assert!(font.set_pixel_size(20).is_some());
    assert_eq!(picture(&font, SQUARE), COLOR_SQUARE_20);
    assert_eq!(picture(&font, DROP), COLOR_DROP_20);
    // A glyph without a bitmap is empty, not missing.
    assert_eq!(font.glyph(0), Ok(Glyph::empty(640)));
}

#[test]
fn layers_have_colors() {
    let mut tables = make::letters();
    tables.extend(make::colors());
    let mut font = open(make::font(&TRUE_TYPE, &tables));
    assert!(font.has_color());
    font.set_pixel_size(8);
    assert_eq!(picture(&font, DROP), LAYERS_8);
    // A glyph without layers is black and white.
    font.set_pixel_size(12);
    assert_eq!(picture(&font, SQUARE), SQUARE_12);
}

#[test]
fn collections_and_packed_files_are_read() {
    let mut second = make::letters();
    second.extend(make::colors());
    let file = make::collection(&[make::letters(), second]);
    let file: FileBytes = Arc::new(file);
    let fonts = [0, 1, 2].map(|face| Font::open(file.clone(), face));
    let about = |font: &Font| (font.face_count(), font.has_color());
    let about = fonts.each_ref().map(|font| font.as_ref().map(about));
    assert_eq!(about, [Some((2, false)), Some((2, true)), None]);

    let file = make::woff(&TRUE_TYPE, &make::letters());
    let mut font = open(file.clone());
    font.set_pixel_size(12);
    assert_eq!(picture(&font, DROP), DROP_12);
    // `file` is unpacked, so that a second font does not have to do it again.
    let mut font = Font::open(font.file().clone(), 0).expect("font");
    font.set_pixel_size(12);
    assert_eq!(picture(&font, SQUARE), SQUARE_12);
    let shorter = file[..file.len() - 4].to_vec();
    assert!(Font::open(Arc::new(shorter), 0).is_none());
    assert!(Font::open(Arc::new(b"wOF2 and more".to_vec()), 0).is_none());
}

/// Every byte that is changed, and every length: no panic, and no endless loop.
#[test]
fn damaged_files_do_no_harm() {
    let mut color = make::letters();
    color.extend(make::colors());
    let mut bitmaps = make::letters();
    bitmaps.extend(make::color_bitmaps());
    let files = [
        make::font(&TRUE_TYPE, &color),
        make::font(&TRUE_TYPE, &bitmaps),
        make::font(b"OTTO", &make::postscript(["A", "space"])),
        make::woff(&TRUE_TYPE, &make::letters()),
    ];
    let mut opened = 0;
    let mut try_font = |file: Vec<u8>| {
        let Some(mut font) = Font::open(Arc::new(file), 0) else {
            return;
        };
        opened += 1;
        for size in [9, 20] {
            font.set_pixel_size(size);
            for code in [SQUARE, DROP, RARE] {
                let glyph = font.glyph_index(code);
                font.variant_index(code, 0xfe0f);
                _ = (font.glyph(glyph), font.advance(glyph), font.metrics(glyph));
            }
        }
    };
    for file in files {
        for at in (0..file.len()).step_by(3) {
            try_font(file[..at].to_vec());
            let mut file = file.clone();
            file[at] = file[at].wrapping_add(if at % 2 == 0 { 1 } else { 0x80 });
            try_font(file);
        }
        // Numbers with 32 bits, whose sums and products have more
        for at in (0..file.len() - 4).step_by(2) {
            for number in [0x4000_0000_u32, 0x7fff_ffff, 0xffff_fffc] {
                let mut file = file.clone();
                file[at..at + 4].copy_from_slice(&number.to_be_bytes());
                try_font(file);
            }
        }
    }
    assert!(opened > 1000, "{opened}");
}

/// The start of all pictures and that of one are added.
#[test]
fn bitmaps_behind_the_end_are_missing() {
    let mut tables = make::letters();
    let [mut places, data] = make::bitmaps(false);
    let start = places.1.len() - 16;
    assert_eq!(places.1[start..start + 4], [0, 0, 0, 4]);
    places.1[start..start + 4].copy_from_slice(&[0xff, 0xff, 0xff, 0xfc]);
    tables.extend([places, data]);
    // Not even the widths help then.
    tables.retain(|(tag, _)| ![b"glyf", b"loca"].contains(tag));
    let mut font = open(make::font(&TRUE_TYPE, &tables));
    font.select(0).expect("size");
    assert_eq!(font.glyph(font.glyph_index(DROP)), Err(Failure::Missing));
}

/// The start and the size of the regions do not fit into 32 bits.
#[test]
fn regions_behind_the_end_are_a_mistake() {
    let is_good = |regions, sizes| {
        let bytes = &make::cff2(regions, sizes)[..];
        let length = bytes.len();
        cff::Cff::read(&truetype::Table { bytes, length }, true).is_some()
    };
    assert!(is_good(8, [1, 2]));
    assert!(!is_good(8, [1, 3]));
    assert!(!is_good(0xffff_ffeb, [0, 0]));
    assert!(!is_good(8, [54161, 39650]));
}

/// Layers that are far from each other would need gigabytes. Without them the outline counts.
#[test]
fn layers_can_be_too_far_away() {
    let mut tables = make::distant();
    tables.extend(make::colors());
    let mut font = open(make::font(&TRUE_TYPE, &tables));
    font.set_pixel_size(1000);
    let glyph = font.glyph(font.glyph_index(DROP)).expect("glyph");
    assert!(matches!(glyph.pixels, Pixels::Mask(_)));
    assert!((9..12).contains(&glyph.width), "{}", glyph.width);
}

const SQUARE_12: [&str; 9] = [
    "1 8 384", "...####", "..#####", ".######", ".######", ".######", "#######", "#######",
    "#######",
];
const DROP_12: [&str; 11] = [
    "2 9 448", "..#...", "..#...", "..##..", ".####.", ".####.", ".####.", ".#####", "######",
    "#####.", "####..",
];
const POSTSCRIPT_SQUARE_12: [&str; 10] = [
    "1 9 384", "#######", "#.....#", "#.....#", "#.....#", "#.....#", "#.....#", "#.....#",
    "#.....#", "#######",
];
const POSTSCRIPT_DROP_12: [&str; 10] = [
    "0 9 448",
    ".........",
    "...##....",
    "..####...",
    "..#####..",
    ".######..",
    "########.",
    "########.",
    "########.",
    "..#####..",
];
const SQUARE_9: [&str; 6] = ["1 5 448", "#####", "#...#", "#...#", "#...#", "#####"];
const DROP_9: [&str; 7] = [
    "0 7 704",
    "....##....",
    "...####...",
    "..######..",
    ".########.",
    "##########",
    ".########.",
];
const COLOR_SQUARE_20: [&str; 3] = [
    "1 2 1408",
    "0000ffff 4e1f0464 00000000",
    "0000ffff 4e1f0464 00000000",
];
const COLOR_DROP_20: [&str; 3] = [
    "1 2 1408",
    "00008080 ff0000ff 00ff00ff",
    "00000000 00008080 00ff00ff",
];
const LAYERS_8: [&str; 8] = [
    "0 6 320",
    "00000000 00000000 3d09004f 2004163f 00003d3d 00002b2b",
    "00000000 00000101 771120b8 a01819e6 02007e81 00004c4c",
    "00000000 00003939 a91913eb c81e00ff 500c4cb3 00004c4c",
    "00000000 1202647b c81e00ff c81e00ff ac1911ed 00004b4c",
    "00000a0a 440a54ab c81e00ff c81e00ff c81e00ff 17034361",
    "00001616 761134cb c81e00ff c81e00ff 84132bd4 00004c4c",
    "00000000 3d09004f 510c0068 500c0067 0a01000e 00000000",
];
