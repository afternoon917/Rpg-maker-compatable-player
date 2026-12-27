//! Windows FNT fonts, alone or as resources of a FON file (a 16 or 32 bit program): the driver
//! `winfonts` of FreeType (`src/winfonts/winfnt.c`). A file from anywhere: nothing is trusted.

use std::sync::Arc;

use super::{Glyph, Pixels, Refused, SizeMetrics, StrikeSize, Strikes};

/// More entries of resource directories than this in one PE file: refused. FreeType would walk
/// through any number of them, for hours if the directories point at each other.
const MAX_PE_ENTRIES: u32 = 1 << 16;
/// More fonts than this in one PE file: refused. The player opens every one of them.
const MAX_PE_FACES: u32 = 4096;

/// `FNT_Face`: one font
#[derive(Debug)]
pub struct Fnt {
    data: Arc<[u8]>,
    /// The font inside `data`, `file_size` bytes: `fnt_frame`
    start: usize,
    len: usize,
    faces: u32,
    header: Header,
    family: String,
    sizes: [StrikeSize; 1],
}

/// The fields of `FT_WinFNT_HeaderRec` that are used
#[derive(Clone, Copy, Debug)]
struct Header {
    version: u16,
    file_size: u32,
    file_type: u16,
    point_size: u16,
    vertical_resolution: u16,
    ascent: u16,
    external_leading: u16,
    pixel_height: u16,
    max_width: u16,
    first_char: u8,
    last_char: u8,
    default_char: u8,
    face_name_offset: u32,
}

/// `FT_STREAM_SEEK` and `FT_FRAME_ENTER`: `len` bytes at `pos`, which must be inside the file
fn frame(data: &[u8], pos: u64, len: u64) -> Option<&[u8]> {
    let size = data.len() as u64;
    if pos >= size || size - pos < len {
        return None;
    }
    data.get(pos as usize..(pos + len) as usize)
}

// Readers of little-endian numbers; 0 behind the end, which the callers exclude
fn u16_at(data: &[u8], pos: usize) -> u16 {
    match data.get(pos..pos + 2) {
        Some(b) => u16::from_le_bytes([b[0], b[1]]),
        None => 0,
    }
}

fn u32_at(data: &[u8], pos: usize) -> u32 {
    u32::from(u16_at(data, pos)) | u32::from(u16_at(data, pos + 2)) << 16
}

fn byte_at(data: &[u8], pos: usize) -> u8 {
    data.get(pos).copied().unwrap_or(0)
}

/// `fnt_font_load`: the header of the font at `offset`, and its length
fn load_header(data: &[u8], offset: u64) -> Result<Header, Refused> {
    // Also version 2.0, whose header is shorter, needs the 148 bytes of version 3.0
    let h = frame(data, offset, 148).ok_or(Refused::UnknownFormat)?;
    let header = Header {
        version: u16_at(h, 0),
        file_size: u32_at(h, 2),
        file_type: u16_at(h, 66),
        point_size: u16_at(h, 68),
        vertical_resolution: u16_at(h, 70),
        ascent: u16_at(h, 74),
        external_leading: u16_at(h, 78),
        pixel_height: u16_at(h, 88),
        max_width: u16_at(h, 93),
        first_char: byte_at(h, 95),
        last_char: byte_at(h, 96),
        default_char: byte_at(h, 97),
        face_name_offset: u32_at(h, 105),
    };
    let min_size = match header.version {
        0x200 => 118,
        0x300 => 148,
        _ => return Err(Refused::UnknownFormat),
    };
    // Vector fonts are not handled
    if header.file_size < min_size || header.file_type & 1 != 0 {
        return Err(Refused::UnknownFormat);
    }
    frame(data, offset, u64::from(header.file_size)).ok_or(Refused::Broken)?;
    Ok(header)
}

/// What `fnt_face_get_dll_font` finds: where the font is, and `num_faces`
struct Found {
    offset: u64,
    header: Header,
    faces: u32,
}

/// The resources of a New Executable
fn find_in_ne(data: &[u8], lfanew: u64, index: u32) -> Result<Found, Refused> {
    let ne = frame(data, lfanew, 40).ok_or(Refused::Broken)?;
    let table_offset = u16_at(ne, 36);
    let names_offset = u16_at(ne, 38);
    let table_start = lfanew + u64::from(table_offset);
    // A negative length becomes a huge one
    let table_len = (i64::from(names_offset) - i64::from(table_offset)) as u64;
    let table = frame(data, table_start, table_len).ok_or(Refused::Broken)?;

    // `FT_GET_USHORT_LE`: 0 and no step at the end of the frame
    let mut cursor = 0usize;
    let get = |cursor: &mut usize| {
        if *cursor + 1 < table.len() {
            let value = u16_at(table, *cursor);
            *cursor += 2;
            value
        } else {
            0
        }
    };

    let size_shift = get(&mut cursor);
    if size_shift > 16 {
        return Err(Refused::Broken);
    }
    let (count, fonts_at) = loop {
        let type_id = get(&mut cursor);
        if type_id == 0 {
            return Err(Refused::Broken);
        }
        let count = get(&mut cursor);
        if type_id == 0x8008 {
            break (count, table_start + cursor as u64 + 4);
        }
        cursor = cursor.saturating_add(4 + usize::from(count) * 12);
    };
    if count == 0 || u64::from(count) * 118 > data.len() as u64 || index >= u32::from(count) {
        return Err(Refused::Broken);
    }
    let entry = frame(data, fonts_at + u64::from(index) * 12, 12).ok_or(Refused::Broken)?;
    let offset = u64::from(u16_at(entry, 0)) << size_shift;
    let header = load_header(data, offset)?;
    Ok(Found {
        offset,
        header,
        faces: u32::from(count),
    })
}

/// A directory of resources: how many entries it has
fn pe_directory(data: &[u8], pos: u64) -> Result<u32, Refused> {
    let dir = frame(data, pos, 16).ok_or(Refused::Broken)?;
    let count = u32::from(u16_at(dir, 12)) + u32::from(u16_at(dir, 14));
    if count > 0xFFFF {
        return Err(Refused::Broken);
    }
    Ok(count)
}

/// The resources of a Portable Executable: a tree of types, names and languages
fn find_in_pe(data: &[u8], lfanew: u64, index: u32) -> Result<Found, Refused> {
    let pe = frame(data, lfanew, 248).ok_or(Refused::Broken)?;
    let sections = u16_at(pe, 6);
    if u32_at(pe, 0) != 0x4550
        || u16_at(pe, 4) != 0x14C
        || u16_at(pe, 20) != 0xE0
        || u16_at(pe, 24) != 0x10B
    {
        return Err(Refused::Broken);
    }
    let resources_at = u32_at(pe, 136);

    let mut section = None;
    for i in 0..u64::from(sections) {
        let s = frame(data, lfanew + 248 + i * 40, 40).ok_or(Refused::Broken)?;
        if u32_at(s, 12) == resources_at {
            section = Some((u32_at(s, 12), u32_at(s, 20)));
            break;
        }
    }
    let (virtual_address, raw) = section.ok_or(Refused::Broken)?;
    let raw = u64::from(raw);

    let mut budget = MAX_PE_ENTRIES;
    // An entry of the directory at `dir`: name and offset
    let mut entry = |dir: u64, i: u32| {
        budget = budget.checked_sub(1).ok_or(Refused::Broken)?;
        let e = frame(data, dir + 16 + u64::from(i) * 8, 8).ok_or(Refused::Broken)?;
        Ok((u32_at(e, 0), u32_at(e, 4)))
    };
    let subdirectory = |offset: u32| match offset & 0x8000_0000 {
        0 => Err(Refused::Broken),
        _ => Ok(raw + u64::from(offset & 0x7FFF_FFFF)),
    };

    let mut faces = 0;
    let mut found = None;
    for i in 0..pe_directory(data, raw)? {
        let (type_name, offset) = entry(raw, i)?;
        let names = subdirectory(offset)?;
        for j in 0..pe_directory(data, names)? {
            let (_, offset) = entry(names, j)?;
            let languages = subdirectory(offset)?;
            for k in 0..pe_directory(data, languages)? {
                let (_, offset) = entry(languages, k)?;
                // `RT_FONT`
                if type_name != 8 {
                    continue;
                }
                let e = frame(data, raw + u64::from(offset), 16).ok_or(Refused::Broken)?;
                if faces == index {
                    let offset = raw
                        .wrapping_add(u64::from(u32_at(e, 0)))
                        .wrapping_sub(u64::from(virtual_address));
                    let header = load_header(data, offset)?;
                    found = Some((offset, header));
                }
                faces += 1;
                if faces > MAX_PE_FACES {
                    return Err(Refused::Broken);
                }
            }
        }
    }
    let (offset, header) = found.ok_or(Refused::Broken)?;
    Ok(Found {
        offset,
        header,
        faces,
    })
}

/// `FNT_Face_Init`: face number `index` of the file
pub fn open(data: &Arc<[u8]>, index: u32) -> Result<Fnt, Refused> {
    let index = index & 0xFFFF;
    let found = if data.len() >= 64 && u16_at(data, 0) == 0x5A4D {
        // The header says 32 bits, FreeType keeps 16 of them
        let lfanew = u64::from(u16_at(data, 60));
        let magic = frame(data, lfanew, 40).map(|h| u16_at(h, 0));
        match magic {
            Some(0x454E) => find_in_ne(data, lfanew, index)?,
            Some(0x4550) => find_in_pe(data, lfanew, index)?,
            _ => return Err(Refused::Broken),
        }
    } else {
        // Not a program: a single font
        let header = load_header(data, 0)?;
        if index > 0 {
            return Err(Refused::Broken);
        }
        Found {
            offset: 0,
            header,
            faces: 1,
        }
    };

    let header = found.header;
    if header.pixel_height == 0 || header.last_char < header.first_char {
        return Err(Refused::Broken);
    }
    if header.face_name_offset >= header.file_size {
        return Err(Refused::Broken);
    }
    // `load_header` has seen that the whole font is inside the file
    let start = found.offset as usize;
    let len = header.file_size as usize;
    let font = data.get(start..start + len).ok_or(Refused::Broken)?;
    let name = font.get(header.face_name_offset as usize..).unwrap_or(&[]);
    let name = name.split(|&b| b == 0).next().unwrap_or(&[]);

    Ok(Fnt {
        data: Arc::clone(data),
        start,
        len,
        faces: found.faces,
        header,
        family: String::from_utf8_lossy(name).into_owned(),
        sizes: [strike_size(&header)],
    })
}

/// The entry of `available_sizes`
fn strike_size(header: &Header) -> StrikeSize {
    let height = header.pixel_height.wrapping_add(header.external_leading) as i16;
    // `FT_Open_Face` takes negative heights as positive ones, and gives up on -32768
    if height == i16::MIN {
        return StrikeSize::default();
    }
    let size = i64::from(header.point_size) << 6;
    let resolution = match header.vertical_resolution {
        0 => 72,
        r => i64::from(r),
    };
    let y_ppem = ((size * resolution + 36) / 72 + 32) & !63;
    // A nominal size above the height of the pictures is taken for wrong
    let y_ppem = y_ppem.min(i64::from(header.pixel_height) << 6);
    StrikeSize {
        height: i32::from(height).abs(),
        y_ppem: y_ppem as i32,
    }
}

impl Strikes for Fnt {
    fn format(&self) -> &'static str {
        "Windows FNT"
    }

    fn faces(&self) -> u32 {
        self.faces
    }

    fn family_name(&self) -> &str {
        &self.family
    }

    fn sizes(&self) -> &[StrikeSize] {
        &self.sizes
    }

    /// `FNT_Size_Select`
    fn select(&mut self, size: usize) -> Option<SizeMetrics> {
        let h = &self.header;
        (size == 0).then(|| SizeMetrics {
            ascender: i32::from(h.ascent) * 64,
            descender: -(i32::from(h.pixel_height) - i32::from(h.ascent)) * 64,
            height: self.sizes[0].height * 64,
            max_advance: i32::from(h.max_width) * 64,
        })
    }

    /// `fnt_cmap_char_index`: the only character map, of the codes of the font's charset
    fn glyph_index(&self, code: u32) -> u32 {
        let first = u32::from(self.header.first_char);
        let count = u32::from(self.header.last_char) - first + 1;
        let code = code.wrapping_sub(first);
        if code < count { code + 1 } else { 0 }
    }

    /// `FNT_Load_Glyph`
    fn glyph(&self, index: u32) -> Option<Glyph> {
        let h = &self.header;
        if index > u32::from(h.last_char - h.first_char) + 1 {
            return None;
        }
        // Glyph 0 stands for the default character
        let index = match index {
            0 => u32::from(h.default_char),
            i => i - 1,
        };
        let font = self.data.get(self.start..self.start + self.len)?;
        let new_format = h.version == 0x300;
        let (table, entry_len, tail) = if new_format { (148, 6, 4) } else { (118, 4, 2) };
        let entry = table + entry_len * index as usize;
        // `file_size` is at least `table`, so this does not go below zero
        if entry >= self.len - 2 - tail {
            return None;
        }
        let width = usize::from(u16_at(font, entry));
        let offset = if new_format {
            u32_at(font, entry + 2) as usize
        } else {
            usize::from(u16_at(font, entry + 2))
        };
        if offset >= self.len {
            return None;
        }
        let rows = usize::from(h.pixel_height);
        let pitch = (width + 7) >> 3;
        // The picture is stored in columns of 8 pixels
        let columns = font.get(offset..offset.checked_add(pitch * rows)?)?;
        if pitch == 0 {
            return None;
        }
        let mut mask = vec![0; width * rows];
        for (y, row) in mask.chunks_exact_mut(width).enumerate() {
            for (x, pixels) in row.chunks_mut(8).enumerate() {
                let bits = columns[x * rows + y];
                for (bit, pixel) in pixels.iter_mut().enumerate() {
                    *pixel = 0u8.wrapping_sub((bits >> (7 - bit)) & 1);
                }
            }
        }
        Some(Glyph {
            width: width as i32,
            height: rows as i32,
            pixels: Pixels::Mask(mask),
            left: 0,
            top: i32::from(h.ascent),
            advance: (width as i32 * 64, 0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font with 'A' (2 pixels wide), 'B' (9) and 'C' (0), 3 rows, named "RM2000"
    fn font(version: u16) -> Vec<u8> {
        let (header_len, entry_len) = if version == 0x200 { (118, 4) } else { (148, 6) };
        // The pictures: columns of 8 pixels, the last one is not a character
        let pictures: [(u16, &[u8]); 4] = [
            (2, &[0x80, 0x40, 0xC0]),
            (9, &[0xFF, 0x01, 0xAA, 0x80, 0x00, 0x80]),
            (0, &[]),
            (8, &[0, 0, 0]),
        ];
        let mut table = Vec::new();
        let mut data = Vec::new();
        for (width, picture) in pictures {
            let offset = (header_len + 4 * entry_len + data.len()) as u32;
            table.extend(width.to_le_bytes());
            table.extend(&offset.to_le_bytes()[..entry_len - 2]);
            data.extend_from_slice(picture);
        }
        let name_at = header_len + table.len() + data.len();
        let mut f = vec![0; header_len];
        let mut put = |at: usize, bytes: &[u8]| f[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &version.to_le_bytes());
        put(2, &(name_at as u32 + 7).to_le_bytes());
        put(68, &[8, 0, 96, 0]); // point size, vertical resolution
        put(74, &[2, 0]); // ascent
        put(78, &[1, 0]); // external leading
        put(88, &[3, 0]); // pixel height
        put(93, &[9, 0]); // max width
        put(95, b"AC\x01"); // first, last and default character
        put(105, &(name_at as u32).to_le_bytes());
        f.extend(table);
        f.extend(data);
        f.extend(b"RM2000\0");
        // The header of version 2.0 is shorter, but 148 bytes have to be there
        f.resize(f.len().max(148), 0);
        f
    }

    /// The two fonts as resources of a 16 bit program
    fn ne() -> Vec<u8> {
        let mut file = vec![0; 1024];
        let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, b"MZ");
        put(60, &[64]);
        put(64, b"NE");
        put(64 + 36, &[64, 0, 64 + 36, 0]); // resource table and the names behind it
        put(128, &[4, 0, 0x08, 0x80, 2, 0]); // shift, `RT_FONT`, count
        put(128 + 10, &[16, 0, 16, 0]);
        put(128 + 22, &[32, 0, 16, 0]);
        put(256, &font(0x200));
        put(512, &font(0x300));
        file
    }

    /// The two fonts as resources of a 32 bit program
    fn pe() -> Vec<u8> {
        let mut file = vec![0; 2048];
        let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, b"MZ");
        put(60, &[64]);
        put(64, b"PE\0\0\x4C\x01\x01\x00");
        put(64 + 20, &[0xE0, 0, 0, 0, 0x0B, 0x01]);
        put(64 + 136, &0x1000u32.to_le_bytes()); // the resources
        put(312 + 12, &0x1000u32.to_le_bytes()); // the section: address, and place in the file
        put(312 + 20, &512u32.to_le_bytes());
        let sub = |at: u32| (0x8000_0000 | at).to_le_bytes();
        // Type 8, two names with one language each
        put(512 + 14, &[1, 0, 8, 0, 0, 0]);
        put(512 + 20, &sub(32));
        put(512 + 32 + 14, &[2, 0, 1, 0, 0, 0]);
        put(512 + 52, &sub(64));
        put(512 + 56, &[2, 0, 0, 0]);
        put(512 + 60, &sub(96));
        put(512 + 64 + 14, &[1, 0]);
        put(512 + 84, &128u32.to_le_bytes());
        put(512 + 96 + 14, &[1, 0]);
        put(512 + 116, &144u32.to_le_bytes());
        put(512 + 128, &(0x1000u32 + 256).to_le_bytes());
        put(512 + 144, &(0x1000u32 + 512).to_le_bytes());
        put(512 + 256, &font(0x200));
        put(512 + 512, &font(0x300));
        file
    }

    fn mask(glyph: &Glyph) -> String {
        let Pixels::Mask(mask) = &glyph.pixels else {
            panic!("not a mask")
        };
        mask.iter()
            .map(|&p| if p == 255 { '#' } else { '.' })
            .collect()
    }

    fn check(font: &mut Fnt) {
        assert_eq!(font.family_name(), "RM2000");
        assert_eq!(
            font.sizes(),
            [StrikeSize {
                height: 4,
                y_ppem: 192
            }]
        );
        assert_eq!(
            font.select(0),
            Some(SizeMetrics {
                ascender: 128,
                descender: -64,
                height: 256,
                max_advance: 576
            })
        );
        assert_eq!(font.select(1), None);
        let codes = [64, 65, 66, 67, 68].map(|c| font.glyph_index(c));
        assert_eq!(codes, [0, 1, 2, 3, 0]);

        let a = font.glyph(1).unwrap();
        assert_eq!((a.width, a.height, a.left, a.top), (2, 3, 0, 2));
        assert_eq!(a.advance, (128, 0));
        assert_eq!(mask(&a), "#..###");
        let b = font.glyph(2).unwrap();
        assert_eq!(mask(&b), "#########.......#.#.#.#.#.#");
        // No width: no picture
        assert_eq!(font.glyph(3), None);
        // Glyph 0 is the default character, 'B'
        assert_eq!(font.glyph(0), Some(b));
        assert_eq!(font.glyph(5), None);
    }

    #[test]
    fn single_fonts_of_both_versions() {
        for version in [0x200, 0x300] {
            let data: Arc<[u8]> = font(version).into();
            let mut font = open(&data, 0).unwrap();
            assert_eq!(font.faces(), 1);
            check(&mut font);
            assert_eq!(open(&data, 1).unwrap_err(), Refused::Broken);
        }
    }

    #[test]
    fn resources_of_programs() {
        for file in [ne(), pe()] {
            let data: Arc<[u8]> = file.into();
            for index in 0..2 {
                let mut font = open(&data, index).unwrap();
                assert_eq!(font.faces(), 2);
                check(&mut font);
            }
            assert_eq!(open(&data, 2).unwrap_err(), Refused::Broken);
        }
    }

    #[test]
    fn other_files_are_refused() {
        let refusal = |data: Vec<u8>| open(&data.into(), 0).unwrap_err();
        assert_eq!(refusal(Vec::new()), Refused::UnknownFormat);
        assert_eq!(
            refusal(b"STARTFONT 2.1\n".repeat(20)),
            Refused::UnknownFormat
        );
        // A vector font
        let mut file = font(0x300);
        file[66] = 1;
        assert_eq!(refusal(file), Refused::UnknownFormat);
        // Cut off
        let mut file = font(0x300);
        file.truncate(148);
        assert_eq!(refusal(file), Refused::Broken);
        // A program for 64 bit processors
        let mut file = pe();
        file[64 + 4] = 0x64;
        file[64 + 5] = 0x86;
        assert_eq!(refusal(file), Refused::Broken);
        // Directories that point at each other
        let mut file = pe();
        file[512 + 52..512 + 56].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        assert!(open(&file.into(), 0).is_err());
    }
}
