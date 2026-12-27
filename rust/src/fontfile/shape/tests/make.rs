//! Makes small fonts. Each glyph is a box, and 1024 units are an em, so at 16 pixels one unit is
//! 1/64 pixel.

/// The first code of the glyph, its advance and its box: left, bottom, right, top
pub type Glyph = (u32, i16, [i16; 4]);

pub type Table = (&'static [u8; 4], Vec<u8>);

/// Latin letters, spaces, an accent and a mark without a letter of its own
pub const LATIN: &[Glyph] = &[
    (0x20, 256, [0, 0, 1, 1]),
    (u('A'), 700, [10, 0, 690, 720]),
    (u('V'), 680, [0, 0, 680, 720]),
    (u('e'), 500, [40, -10, 460, 480]),
    (u('f'), 300, [20, 0, 340, 740]),
    (u('i'), 240, [70, 0, 170, 700]),
    (0xFB01, 560, [20, 0, 500, 740]),
    (0x301, 0, [-300, 560, -140, 700]),
    (0x7AC, 400, [100, 500, 300, 600]),
];

/// Two letters with their forms, and a ligature
pub const ARABIC: &[Glyph] = &[
    (0x20, 256, [0, 0, 1, 1]),
    (0x628, 900, [40, -200, 860, 300]),
    (0xFE90, 950, [40, -200, 950, 300]),
    (0xFE91, 300, [0, -200, 260, 300]),
    (0xFE92, 320, [0, -200, 320, 300]),
    (0x644, 600, [40, -200, 560, 700]),
    (0x627, 250, [80, 0, 170, 700]),
    (0xFEFB, 580, [40, 0, 540, 700]),
    (0x651, 0, [-260, 720, -40, 860]),
];

/// Letters that are put together or change their places
pub const ASIAN: &[Glyph] = &[
    (0x1100, 1024, [60, 300, 500, 800]),
    (0x1161, 1024, [600, 0, 800, 820]),
    (0xAC00, 1024, [60, 0, 900, 820]),
    (0x304B, 1024, [80, 0, 940, 800]),
    (0x304C, 1024, [80, 0, 980, 800]),
    (0x3099, 1024, [-300, 600, -40, 800]),
    (0x915, 760, [20, 0, 760, 700]),
    (0x93F, 280, [20, 0, 300, 900]),
    (0x25CC, 700, [60, 0, 640, 560]),
];

/// A font for symbols has its glyphs from U+F020 on
pub const SYMBOLS: &[Glyph] = &[
    (0xF020, 256, [0, 0, 1, 1]),
    (0xF041, 800, [50, 0, 750, 700]),
];

pub const fn u(letter: char) -> u32 {
    letter as u32
}

pub fn words(values: &[i32]) -> Vec<u8> {
    let bytes = values
        .iter()
        .flat_map(|&value| (value as u16).to_be_bytes());
    bytes.collect()
}

/// A file with the glyphs, numbered from 1 on, and with more tables
pub fn font(glyphs: &[Glyph], more: &[Table]) -> Vec<u8> {
    let count = glyphs.len() as i32;
    let is_symbol = glyphs.iter().all(|glyph| glyph.0 >> 8 == 0xF0);

    let (mut glyf, mut loca) = (Vec::new(), words(&[0]));
    let mut hmtx = Vec::new();
    // `.notdef` comes first
    for (_, advance, corners) in [(0, 1000, [100, 0, 900, 700])].iter().chain(glyphs) {
        let [left, bottom, right, top] = corners.map(i32::from);
        glyf.extend(words(&[1, left, bottom, right, top, 3, 0]));
        // Four points on the curve, with the way from one to the next
        glyf.extend([1; 4]);
        glyf.extend(words(&[left, 0, right - left, 0]));
        glyf.extend(words(&[bottom, top - bottom, 0, bottom - top]));
        loca.extend(words(&[glyf.len() as i32 / 2]));
        hmtx.extend(words(&[(*advance).into(), left]));
    }

    // `cmap` with one entry for each character, format 4 for symbols and 12 for the rest
    let encoding = if is_symbol { 0 } else { 10 };
    let mut cmap = words(&[0, 1, 3, encoding, 0, 12]);
    let mut codes: Vec<_> = glyphs.iter().map(|glyph| glyph.0).zip(1..).collect();
    codes.sort_unstable();
    if is_symbol {
        let segments = count + 1;
        cmap.extend(words(&[4, 16 + 8 * segments, 0, 2 * segments, 0, 0, 0]));
        let all = |last: i32, value: &dyn Fn(&(u32, i32)) -> i32| {
            let mut values: Vec<_> = codes.iter().map(value).collect();
            values.push(last);
            words(&values)
        };
        cmap.extend(all(0xFFFF, &|code| code.0 as i32));
        cmap.extend(words(&[0]));
        cmap.extend(all(0xFFFF, &|code| code.0 as i32));
        cmap.extend(all(1, &|code| code.1 - code.0 as i32));
        cmap.extend(all(0, &|_| 0));
    } else {
        cmap.extend(words(&[12, 0, 0, 16 + 12 * count, 0, 0, 0, count]));
        for (code, glyph) in &codes {
            let numbers = [*code, *code, *glyph as u32];
            cmap.extend(numbers.iter().flat_map(|number| number.to_be_bytes()));
        }
    }

    let mut os2 = words(&[4, 500, 400, 5]);
    os2.resize(96, 0);
    let mut put = |at: usize, value| os2[at..at + 2].copy_from_slice(&words(&[value]));
    // `fsSelection`, then `sTypoAscender` to `usWinDescent`
    put(62, 0x40);
    for (at, value) in [(68, 824), (70, -200), (74, 824), (76, 200)] {
        put(at, value);
    }

    let mut head = words(&[1, 0, 1, 0, 0, 0, 0x5F0F, 0x3CF5, 0, 1024]);
    head.resize(54, 0);
    let mut hhea = words(&[1, 0, 824, -200, 0, 1100]);
    hhea.resize(34, 0);
    hhea.extend(words(&[count + 1]));
    let mut maxp = words(&[1, 0, count + 1, 4, 1]);
    maxp.resize(32, 0);
    let mut post = words(&[3, 0]);
    post.resize(32, 0);

    let mut tables: Vec<Table> = more.to_vec();
    tables.extend([
        (b"OS/2", os2),
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
        (b"post", post),
    ]);
    file(tables)
}

fn file(mut tables: Vec<Table>) -> Vec<u8> {
    tables.sort_unstable();
    let count = tables.len() as i32;
    let mut file = words(&[1, 0, count, 0, 0, 0]);
    let mut at = 12 + 16 * tables.len();
    for (tag, bytes) in &tables {
        file.extend(*tag);
        for number in [0, at, bytes.len()] {
            file.extend((number as u32).to_be_bytes());
        }
        at += bytes.len().next_multiple_of(4);
    }
    for (_, bytes) in &tables {
        file.extend(bytes);
        file.resize(file.len().next_multiple_of(4), 0);
    }
    file
}

/// `GSUB` or `GPOS` with one feature for all scripts and one lookup
fn layout(feature: &[u8; 4], kind: i32, subtable: &[i32]) -> Vec<u8> {
    let mut table = words(&[1, 0, 10, 30, 44, 1]);
    table.extend(b"DFLT");
    table.extend(words(&[8, 4, 0, 0, 0xFFFF, 1, 0]));
    table.extend(words(&[1]));
    table.extend(feature);
    table.extend(words(&[8, 0, 1, 0]));
    table.extend(words(&[1, 4, kind, 0, 1, 8]));
    table.extend(words(subtable));
    table
}

/// `f` and `i` become one glyph
pub fn ligature() -> Table {
    let subtable = [1, 8, 1, 14, 1, 1, 5, 1, 4, 7, 2, 6];
    (b"GSUB", layout(b"liga", 4, &subtable))
}

/// `V` after `A` moves to the left
pub fn pair() -> Table {
    let subtable = [1, 12, 4, 0, 1, 18, 1, 1, 2, 1, 3, -100];
    (b"GPOS", layout(b"kern", 2, &subtable))
}

/// The same in the old way
pub fn kern() -> Table {
    (b"kern", words(&[0, 1, 0, 20, 1, 1, 6, 0, 0, 2, 3, -90]))
}

/// Apple's way: `A` becomes `V`. Chains and parts have the lengths that are given.
pub fn mort(chain: i32, part: i32) -> Table {
    let mut table = words(&[1, 0, 0, 1, 0, 1, 0, chain, 0, 1]);
    // For all directions, without contexts
    table.extend(words(&[part, 0x2004, 0, 1]));
    table.extend(words(&[6, 4, 1, 4, 0, 0, 2, 3, -1, -1]));
    (b"mort", table)
}
