//! Makes small font files.

use crate::fontfile::truetype::tests::make::{Table, simple, tables, words};
use flate2::{Compression, Crc, write::ZlibEncoder};
use std::io::Write;

pub const SQUARE: u32 = 0x41;
pub const DROP: u32 = 0x42;
/// A character that needs a map for all of Unicode
pub const RARE: u32 = 0x1f600;

fn longs(values: &[u32]) -> Vec<u8> {
    let bytes = values.iter().flat_map(|value| value.to_be_bytes());
    bytes.collect()
}

pub fn compressed(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).expect("memory");
    encoder.finish().expect("memory")
}

/// `start` is where the font begins in a collection.
fn directory(format: &[u8; 4], tables: &[Table], start: usize) -> Vec<u8> {
    let mut file = format.to_vec();
    file.extend(words(&[tables.len() as i64, 0, 0, 0]));
    let mut at = start + 12 + 16 * tables.len();
    for (tag, bytes) in tables {
        file.extend(*tag);
        file.extend(longs(&[0, at as u32, bytes.len() as u32]));
        at += bytes.len().next_multiple_of(4);
    }
    for (_, bytes) in tables {
        file.extend(bytes);
        file.resize(file.len().next_multiple_of(4), 0);
    }
    file
}

pub fn font(format: &[u8; 4], tables: &[Table]) -> Vec<u8> {
    directory(format, tables, 0)
}

pub fn collection(fonts: &[Vec<Table>]) -> Vec<u8> {
    let mut starts = Vec::new();
    let mut files = Vec::new();
    for tables in fonts {
        let start = 12 + 4 * fonts.len() + files.len();
        starts.push(start as u32);
        files.extend(directory(&[0, 1, 0, 0], tables, start));
    }
    let header = longs(&[0x10000, fonts.len() as u32]);
    [b"ttcf".to_vec(), header, longs(&starts), files].concat()
}

/// WOFF 1
pub fn woff(format: &[u8; 4], tables: &[Table]) -> Vec<u8> {
    let mut tables = tables.to_vec();
    tables.retain(|(_, bytes)| !bytes.is_empty());
    tables.sort_by_key(|(tag, _)| *tag);
    let count = tables.len();
    let (mut entries, mut data) = (Vec::new(), Vec::new());
    let mut unpacked = 12 + 16 * count;
    for (tag, bytes) in &tables {
        let packed = compressed(bytes);
        let packed = if packed.len() < bytes.len() {
            &packed
        } else {
            bytes
        };
        entries.extend(*tag);
        let start = 44 + 20 * count + data.len();
        let sizes = [start, packed.len(), bytes.len(), 0].map(|value| value as u32);
        entries.extend(longs(&sizes));
        data.extend(packed);
        data.resize(data.len().next_multiple_of(4), 0);
        unpacked += bytes.len().next_multiple_of(4);
    }
    let size = (44 + entries.len() + data.len()) as u32;
    let mut file = [b"wOFF", &format[..], &longs(&[size])].concat();
    file.extend(words(&[count as i64, 0]));
    file.extend(longs(&[unpacked as u32, 0x10000, 0, 0, 0, 0, 0]));
    [file, entries, data].concat()
}

fn name(family: &str) -> Vec<u8> {
    let text: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut table = words(&[0, 1, 18, 3, 1, 0x409, 1, text.len() as i64, 0]);
    table.extend(text);
    table
}

fn os2(ascent: i64, descent: i64) -> Vec<u8> {
    let mut table = vec![0; 78];
    table[74..].copy_from_slice(&words(&[ascent, descent]));
    table
}

/// Three maps: format 4 for the first characters, 12 for all, 14 for variants
fn cmap() -> Vec<u8> {
    let short = words(&[4, 32, 0, 4, 4, 1, 0, 0x42, -1, 0, 0x41, -1, -0x40, 1, 0, 0]);
    let mut long = words(&[12, 0]);
    long.extend(longs(&[16 + 24, 0, 2]));
    long.extend(longs(&[SQUARE, DROP, 1, RARE, RARE, 2]));
    // The selector U+FE0F: the usual glyph for the square, another for the drop
    let mut variants = words(&[14]);
    variants.extend(longs(&[38, 1]));
    variants.extend([0, 0xfe, 0x0f]);
    variants.extend(longs(&[21, 29]));
    variants.extend(longs(&[1, SQUARE << 8]));
    variants.extend(longs(&[1, DROP << 8]));
    variants.push(1);

    let mut table = words(&[0, 3]);
    let mut at = 4 + 3 * 8;
    for (platform, encoding, map) in [(0, 5, &variants), (3, 1, &short), (3, 10, &long)] {
        table.extend(words(&[platform, encoding]));
        table.extend(longs(&[at as u32]));
        at += map.len();
    }
    [table, variants, short, long].concat()
}

/// A square with one round corner, and a drop
pub fn letters() -> Vec<Table> {
    let square = [(100, 0), (0, 700), (600, 0), (0, -700)];
    let drop = [
        (350, 750),
        (300, -400),
        (0, -200),
        (-150, -200),
        (-150, 0),
        (-200, 0),
    ];
    with_glyphs([simple(&[3], &square, &[]), simple(&[5], &drop, &[])])
}

/// The same characters, but both are small squares far from each other.
pub fn distant() -> Vec<Table> {
    let square = |place| [(place, place), (0, 9), (9, 0), (0, -9)];
    let glyphs = [-32000, 32000].map(square);
    with_glyphs(glyphs.map(|square| simple(&[3], &square, &[])))
}

fn with_glyphs([square, drop]: [Vec<u8>; 2]) -> Vec<Table> {
    let mut tables = tables(&[Vec::new(), square, drop], Vec::new(), Vec::new());
    tables.push((b"name", name("Test Å")));
    tables.push((b"OS/2", os2(900, 250)));
    tables.push((b"cmap", cmap()));
    tables
}

/// Colors for the glyph of the drop: a red square, half transparent, with a blue drop on it
pub fn colors() -> [Table; 2] {
    let mut colr = words(&[0, 1]);
    colr.extend(longs(&[14, 20]));
    colr.extend(words(&[2, 2, 0, 2]));
    colr.extend(words(&[1, 0, 2, 1]));
    let mut cpal = words(&[0, 2, 1, 2]);
    cpal.extend(longs(&[14]));
    cpal.extend(words(&[0]));
    cpal.extend([0, 0, 255, 128, 200, 30, 0, 255]);
    [(b"COLR", colr), (b"CPAL", cpal)]
}

/// Bitmaps for the square and the drop at one size
fn strikes(format: i64, images: [Vec<u8>; 2], ppem: u8, depth: u8) -> [Vec<u8>; 2] {
    let mut data = longs(&[0x20000]);
    let mut starts = vec![0];
    for image in images {
        data.extend(image);
        starts.push(data.len() as u32 - 4);
    }
    let mut table = longs(&[0x20000, 1, 56, 28, 1, 0]);
    let line = [ppem - 2, -2i8 as u8, ppem, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    table.extend([line, line].concat());
    table.extend(words(&[1, 2]));
    table.extend([ppem, ppem, depth, 1]);
    table.extend(words(&[1, 2]));
    table.extend(longs(&[8]));
    table.extend(words(&[1, format]));
    table.extend(longs(&[4]));
    table.extend(longs(&starts));
    [table, data]
}

/// `EBLC` and `EBDT` for the size 9. If `is_dense`, the rows follow each other without a gap.
pub fn bitmaps(is_dense: bool) -> [Table; 2] {
    let square = [5, 5, 1, 5, 7, 0xf8, 0x88, 0x88, 0x88, 0xf8];
    let drop = [
        6, 10, 0, 7, 11, 0x0c, 0, 0x1e, 0, 0x3f, 0, 0x7f, 0x80, 0xff, 0xc0, 0x7f, 0x80,
    ];
    let images = [square.to_vec(), drop.to_vec()];
    let [places, data] = if is_dense {
        strikes(2, images.map(|image| dense(&image)), 9, 1)
    } else {
        strikes(1, images, 9, 1)
    };
    [(b"EBLC", places), (b"EBDT", data)]
}

fn dense(image: &[u8]) -> Vec<u8> {
    let (metrics, rows) = image.split_at(5);
    let width = usize::from(metrics[1]);
    let rows = rows.chunks(width.div_ceil(8));
    let bits = rows.flat_map(|row| (0..width).map(|x| row[x / 8] << (x % 8) >> 7));
    let bits: Vec<u8> = bits.collect();
    let bytes = bits.chunks(8).map(|bits| {
        let bits = bits.iter().enumerate();
        bits.fold(0, |byte, (place, bit)| byte | bit << (7 - place))
    });
    metrics.iter().copied().chain(bytes).collect()
}

/// A picture with 3 x 2 pixels in the format PNG. `kind` is what the header says after the size.
fn png(kind: [u8; 5], more: &[(&[u8; 4], &[u8])], lines: &[u8]) -> Vec<u8> {
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let header = [longs(&[3, 2]), kind.to_vec()].concat();
    let mut chunks = vec![(b"IHDR", header)];
    chunks.extend(more.iter().map(|(tag, bytes)| (*tag, bytes.to_vec())));
    chunks.extend([(b"IDAT", compressed(lines)), (b"IEND", Vec::new())]);
    for (tag, bytes) in chunks {
        let mut crc = Crc::new();
        crc.update(&[&tag[..], &bytes].concat());
        file.extend(longs(&[bytes.len() as u32]));
        file.extend([&tag[..], &bytes].concat());
        file.extend(longs(&[crc.sum()]));
    }
    file
}

/// `CBLC` and `CBDT` for the size 20
pub fn color_bitmaps() -> [Table; 2] {
    let row = [0, 255, 0, 0, 255, 9, 80, 200, 100, 1, 2, 3, 0];
    let colors = png([8, 6, 0, 0, 0], &[], &row.repeat(2));
    // Interlaced, with 4 bits for each pixel and colors that are partly transparent
    let palette = [10, 20, 30, 255, 0, 0, 0, 255, 0, 0, 0, 255];
    let more: [(&[u8; 4], &[u8]); 2] = [(b"PLTE", &palette), (b"tRNS", &[0, 128])];
    let lines = [0, 0x10, 0, 0x20, 0, 0x30, 0, 0x01, 0x20];
    let indices = png([4, 3, 0, 0, 1], &more, &lines);
    let images = [colors, indices].map(|png| {
        let metrics = vec![2, 3, 1, 2, 22];
        [metrics, longs(&[png.len() as u32]), png].concat()
    });
    let [mut places, mut data] = strikes(17, images, 20, 32);
    places[1] = 3;
    data[1] = 3;
    [(b"CBLC", places), (b"CBDT", data)]
}

/// A number in a program of a CFF font
fn number(value: i32) -> Vec<u8> {
    [vec![28], words(&[value.into()])].concat()
}

fn program(parts: &[(&[i32], u8)]) -> Vec<u8> {
    let mut program = Vec::new();
    for (numbers, operator) in parts {
        program.extend(numbers.iter().flat_map(|&value| number(value)));
        program.push(*operator);
    }
    program
}

fn index(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut index = words(&[entries.len() as i64]);
    if !entries.is_empty() {
        index.push(2);
        let mut at = 1;
        index.extend(words(&[at]));
        for entry in entries {
            at += entry.len() as i64;
            index.extend(words(&[at]));
        }
    }
    index.extend(entries.concat());
    index
}

/// The table `CFF `: `.notdef`, a square with stems and a drop with curves
fn cff(names: [&str; 2]) -> Vec<u8> {
    const HSTEM: u8 = 1;
    const VSTEM: u8 = 3;
    const RLINETO: u8 = 5;
    const HLINETO: u8 = 6;
    const RRCURVETO: u8 = 8;
    const ENDCHAR: u8 = 14;
    const RMOVETO: u8 = 21;
    let square = program(&[
        (&[0, 47, 606, 47], HSTEM),
        (&[95, 63, 480, 66], VSTEM),
        (&[95, 0], RMOVETO),
        (&[609, 700, -609], HLINETO),
        (&[63, -47], RMOVETO),
        (&[480, -606, -480], HLINETO),
        (&[], ENDCHAR),
    ]);
    let drop = program(&[
        (&[-12, 30, 700, 20], HSTEM),
        (&[350, 720], RMOVETO),
        (&[-300, -400], RLINETO),
        (&[-90, -200, 120, -132, 270, 0], RRCURVETO),
        (&[270, 0, 120, 132, -90, 200], RRCURVETO),
        (&[], ENDCHAR),
    ]);
    let glyphs = index(&[program(&[(&[], ENDCHAR)]), square, drop]);
    // BlueValues
    let private = program(&[(&[-12, 12, 700, 20], 6)]);
    let mut charset = vec![0];
    charset.extend(words(&[391, 392]));

    let mut table = vec![1, 0, 4, 2];
    table.extend(index(&[b"Test".to_vec()]));
    let rest = [
        index(&names.map(|name| name.as_bytes().to_vec())),
        index(&[]),
    ];
    let rest = rest.concat();
    // The operators with their numbers take 15 bytes, the index around them 7.
    let start = (table.len() + 7 + 15 + rest.len()) as i32;
    let after = start + charset.len() as i32;
    let end = after + glyphs.len() as i32;
    let top = program(&[
        (&[start], 15),
        (&[after], 17),
        (&[private.len() as i32, end], 18),
    ]);
    table.extend(index(&[top]));
    table.extend(rest);
    [table, charset, glyphs, private].concat()
}

/// `CFF2` with one empty glyph. `regions` is where the regions are after the start of the list,
/// `sizes` the numbers of axes and regions.
pub fn cff2(regions: u32, sizes: [i64; 2]) -> Vec<u8> {
    // Three operands with 32 bits: the glyphs, the parts and the list of regions
    let mut table = vec![2, 0, 5, 0, 19];
    table.extend([29, 0, 0, 0, 28, 17, 29, 0, 0, 0, 36, 12, 36]);
    table.extend([29, 0, 0, 0, 43, 24]);
    table.extend(longs(&[0]));
    table.extend([0, 0, 0, 1, 1, 1, 2, 14]);
    table.extend([0, 0, 0, 1, 1, 1, 1]);
    table.extend(words(&[24, 1]));
    table.extend(longs(&[regions]));
    table.extend(words(&[0]));
    table.extend(words(&sizes));
    table.extend([0; 12]);
    table
}

/// Like [`letters`], with PostScript outlines. The names of the glyphs stand for characters.
pub fn postscript(names: [&str; 2]) -> Vec<Table> {
    let mut tables = letters();
    let unneeded = [b"glyf", b"loca", b"fpgm", b"prep", b"cvt ", b"cmap"];
    tables.retain(|(tag, _)| !unneeded.contains(tag));
    tables.push((b"CFF ", cff(names)));
    tables
}
