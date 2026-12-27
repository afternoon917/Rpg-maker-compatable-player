//! Makes small fonts with random programs, always the same ones for a number.

pub type Table = (&'static [u8; 4], Vec<u8>);

pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, limit: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 33) as i64 % limit
    }

    fn between(&mut self, first: i64, last: i64) -> i64 {
        first + self.below(last - first + 1)
    }
}

pub fn words(values: &[i64]) -> Vec<u8> {
    let bytes = values
        .iter()
        .flat_map(|value| (*value as u16).to_be_bytes());
    bytes.collect()
}

/// What an instruction needs: p a point, u part of a direction, z a zone, n any number, s a
/// small number, c an entry of `cvt`, f a function, r the numbers of 3 points after `SLOOP`
fn arguments(code: u8) -> Option<&'static str> {
    Some(match code {
        0x00..=0x05 | 0x0c..=0x0e | 0x18 | 0x19 | 0x24 | 0x30 | 0x31 => "",
        0x3d | 0x4b..=0x4e | 0x7a | 0x7c | 0x7d | 0xa0 => "",
        0x06..=0x09 | 0x27 | 0x49 | 0x4a | 0x81 | 0x82 | 0x86 | 0x87 => "pp",
        0x0a | 0x0b => "uu",
        0x0f => "ppppp",
        0x10..=0x12 | 0x29 | 0x2e | 0x2f | 0x46 | 0x47 | 0xc0..=0xdf => "p",
        0x13..=0x16 | 0x34..=0x37 => "z",
        0x1a | 0x1d..=0x21 | 0x56 | 0x57 | 0x5c | 0x64..=0x6f => "n",
        0x76 | 0x77 | 0x85 | 0x88 => "n",
        0x23 | 0x50..=0x55 | 0x5a | 0x5b | 0x60..=0x63 | 0x8b | 0x8c => "nn",
        0x25 | 0x26 => "nnns",
        0x2a => "sf",
        0x2b => "f",
        0x32 | 0x33 | 0x39 | 0x3c | 0x80 => "r",
        0x38 => "rn",
        0x3a | 0x3b | 0x48 => "pn",
        0x3e | 0x3f | 0xe0..=0xff => "pc",
        0x42 => "sn",
        0x43 | 0x5e | 0x5f | 0x8d => "s",
        0x44 | 0x70 => "cn",
        0x45 => "c",
        0x5d | 0x71 | 0x72 => "npnp2",
        0x73..=0x75 => "ncnc2",
        0x8a => "nnn",
        0x8e => "ss",
        _ => return None,
    })
}

/// A program with so many instructions, and `IF` around some of them
fn program(random: &mut Random, length: i64, has_functions: bool) -> Vec<u8> {
    let mut code = Vec::new();
    for _ in 0..length {
        let instruction = random.below(256) as u8;
        let Some(kinds) = arguments(instruction) else {
            continue;
        };
        if !has_functions && (kinds.contains('f') || instruction == 0xa0) {
            continue;
        }
        let is_optional = random.below(6) == 0;
        if is_optional {
            // PUSHB, IF
            code.extend([0xb0, random.below(2) as u8, 0x58]);
        }
        if kinds.contains('r') {
            // PUSHB, SLOOP
            code.extend([0xb0, 3, 0x17]);
        }
        let mut values = Vec::new();
        for kind in kinds.chars() {
            values.push(match kind {
                'p' | 'r' => random.below(13),
                'u' => random.between(-0x4000, 0x4000),
                'z' => random.below(2),
                's' => random.below(6),
                'c' => random.below(9),
                'f' => random.below(4),
                '2' => 2,
                _ => random.between(-400, 400),
            });
            if kind == 'r' {
                values.extend([random.below(13), random.below(13)]);
            }
        }
        if let Some(last) = values.len().checked_sub(1) {
            // PUSHW
            code.push(0xb8 + last as u8);
            code.extend(words(&values));
        }
        code.push(instruction);
        if is_optional {
            // ELSE, SVTCA, EIF
            code.extend([0x1b, 0x01, 0x59]);
        }
    }
    code
}

/// `points` are ways from the point before, a contour ends after each number in `ends`.
pub fn simple(ends: &[i64], points: &[(i64, i64)], program: &[u8]) -> Vec<u8> {
    let mut glyph = words(&[ends.len() as i64, 10, 20, 900, 800]);
    glyph.extend(words(ends));
    glyph.extend(words(&[program.len() as i64]));
    glyph.extend(program);
    glyph.extend((0..points.len()).map(|index| u8::from(index % 3 != 1)));
    let coordinates = points.iter().map(|point| point.0);
    let coordinates = coordinates.chain(points.iter().map(|point| point.1));
    glyph.extend(words(&coordinates.collect::<Vec<_>>()));
    glyph
}

/// Tables with 1000 units per em. The program for each size sets how thin lines are drawn.
pub fn tables(glyphs: &[Vec<u8>], fpgm: Vec<u8>, prep: Vec<u8>) -> Vec<Table> {
    let count = glyphs.len() as i64;
    let mut head = vec![0; 54];
    head[1] = 1;
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[51] = 1;
    let mut hhea = vec![0; 36];
    hhea[..12].copy_from_slice(&words(&[1, 0, 880, -120, 90, 1100]));
    hhea[34..].copy_from_slice(&words(&[count]));
    let mut maxp = words(&[1, 0, count]);
    maxp.extend(words(&[20, 4, 40, 8, 2, 8, 6, 8, 4, 40, 500, 3, 2]));
    let (mut loca, mut glyf) = (vec![0; 4], Vec::new());
    for glyph in glyphs {
        glyf.extend(glyph);
        glyf.resize(glyf.len().next_multiple_of(4), 0);
        loca.extend((glyf.len() as u32).to_be_bytes());
    }
    let hmtx = (0..count).flat_map(|glyph| [500 + 37 * glyph, 10 - glyph]);
    vec![
        (b"cvt ", words(&[-300, -30, 0, 41, 77, 120, 500, 730])),
        (b"fpgm", fpgm),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", words(&hmtx.collect::<Vec<_>>())),
        (b"loca", loca),
        (b"maxp", maxp),
        (b"prep", prep),
    ]
}

/// A font with five glyphs, two of them with parts
pub fn random_font(number: u64) -> Vec<Table> {
    let random = &mut Random(number);
    let mut fpgm = Vec::new();
    for function in 0..4 {
        // PUSHB, FDEF, ..., ENDF
        fpgm.extend([0xb0, function, 0x2c]);
        fpgm.extend(program(random, 4, false));
        fpgm.push(0x2d);
    }
    // The same with IDEF: makes a new instruction
    fpgm.extend([0xb0, 0xa0, 0x89]);
    fpgm.extend(program(random, 2, false));
    fpgm.push(0x2d);

    let (scan_control, scan_type) = (random.below(2) as u8 * 255, random.below(7) as u8);
    // PUSHB, SCANCTRL, SCANTYPE
    let mut prep = vec![0xb1, scan_type, scan_control, 0x85, 0x8d];
    prep.extend(program(random, 8, true));

    let mut glyphs = Vec::new();
    for _ in 0..3 {
        let mut way = || (random.between(-300, 400), random.between(-300, 400));
        let points: Vec<_> = (0..9).map(|_| way()).collect();
        let length = 30;
        glyphs.push(simple(&[4, 8], &points, &program(random, length, true)));
    }
    for _ in 0..2 {
        let mut glyph = words(&[-1, 0, 0, 900, 900]);
        // Offsets: rounded, with a scale, or two points of the parts
        for (flags, more) in [(0x23, vec![]), (0x2f, vec![0x2000]), (0x101, vec![])] {
            let glyph_index = random.below(3);
            let mut argument = || match flags & 2 {
                0 => random.below(9),
                _ => random.between(-200, 200),
            };
            glyph.extend(words(&[flags, glyph_index, argument(), argument()]));
            glyph.extend(words(&more));
        }
        let program = program(random, 20, true);
        glyph.extend(words(&[program.len() as i64]));
        glyph.extend(program);
        glyphs.push(glyph);
    }
    tables(&glyphs, fpgm, prep)
}
