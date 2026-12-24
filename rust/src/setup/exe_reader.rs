//! What `RPG_RT.exe` says about the engine, and the extra font and logos in it:
//! `src/exe_reader.cpp`.

use std::cell::Cell;
use std::fmt;

use crate::engine::constants::ConstantOverrides;
use crate::engine::env::engine_type::{ENGLISH, MAJOR_UPDATED, NONE, RPG2K, RPG2K3};
use crate::text::atoi;

/// Checksums of the logos that come with the RPG Makers and their translations. Only others
/// are shown.
const KNOWN_LOGOS: [u32; 36] = [
    0xdf3d86a7, 0x2ece66f9, 0x2fe0de56, 0x25c4618f, 0x91b2635a, 0x6a88587e, 0x4beedd9a, 0x1c7f224b,
    0x5ae12b1c, 0x3d1cb5f1, 0x04a7f11a, 0x9307807f, 0x652529ec, 0x5e73987b, 0x2e8271cb, 0x4e3f7560,
    0x59ab3986, 0xd333b2dd, 0x476138cb, 0x29efaf6a, 0xfeb8f6b2, 0x265855ad, 0xa8be4ed3, 0xc75ccc6d,
    0xcea40e5f, 0xc9b2e174, 0x1a1ed6dd, 0xad73ccf5, 0x4ad55e84, 0x8afe1239, 0x089fb7d8, 0x544ffca8,
    0x4fbc0849, 0x7420f415, 0x806b6877, 0xc5e846a7,
];

/// Marks the offset of a name or of a further table.
const IS_OFFSET: u32 = 0x8000_0000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MachineType {
    #[default]
    Unknown,
    X86,
    Amd64,
}

/// `FileInfo`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileInfo {
    pub version: u64,
    pub logos: u32,
    /// Empty without a resource of the version
    pub version_str: String,
    pub code_size: u32,
    pub cherry_size: u32,
    pub geep_size: u32,
    pub machine_type: MachineType,
    pub is_easyrpg_player: bool,
    pub maniac_patch_version: i32,
    code_offset: u32,
}

pub struct ExeReader<'a> {
    data: &'a [u8],
    /// Nothing more can be read after an attempt behind the end: the stream of the original
    /// stays in its error until `clear`.
    failed: Cell<bool>,
    /// 0 if there are none
    resources: u32,
    resources_rva: u32,
    /// Without what the resources say
    sections: FileInfo,
}

impl<'a> ExeReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        let mut exe = Self {
            data,
            failed: Cell::new(false),
            resources: 0,
            resources_rva: 0,
            sections: FileInfo::default(),
        };
        exe.read_sections();
        exe
    }

    fn u8(&self, at: u32) -> u8 {
        if self.failed.get() {
            return 0;
        }
        let byte = self.data.get(at as usize);
        self.failed.set(byte.is_none());
        byte.copied().unwrap_or(0)
    }

    fn u16(&self, at: u32) -> u16 {
        u16::from_le_bytes([self.u8(at), self.u8(at.wrapping_add(1))])
    }

    fn u32(&self, at: u32) -> u32 {
        let low = u32::from(self.u16(at));
        low | u32::from(self.u16(at.wrapping_add(2))) << 16
    }

    fn clear(&self) {
        self.failed.set(false);
    }

    /// `size` bytes; less if the file ends before, then nothing more can be read.
    fn bytes(&self, at: u32, size: u32) -> &'a [u8] {
        if self.failed.get() {
            return &[];
        }
        let rest = self.data.get(at as usize..).unwrap_or_default();
        let found = rest.get(..size as usize);
        self.failed.set(found.is_none());
        found.unwrap_or(rest)
    }

    /// The constructor: finds the sections with code and with resources.
    fn read_sections(&mut self) {
        let header = self.u32(0x3C);
        let machine_type = match self.u16(header.wrapping_add(4)) {
            0x14c => MachineType::X86,
            0x8664 => MachineType::Amd64,
            _ => return,
        };
        // The largest known program has 11 sections
        let count = self.u16(header.wrapping_add(6)).min(11);
        let optional_header = header.wrapping_add(0x18);
        let directories = match self.u16(optional_header) {
            0x10b => 0x60,
            0x20b => 0x70,
            _ => return,
        };
        self.sections.machine_type = machine_type;
        let size = self.u16(header.wrapping_add(0x14));
        let mut section = optional_header.wrapping_add(size.into());
        self.resources_rva = self.u32(optional_header.wrapping_add(directories + 16));
        if self.resources_rva == 0 {
            // An encrypted program
            return;
        }
        for _ in 0..count {
            let field = |exe: &Self, offset| exe.u32(section.wrapping_add(offset));
            let name = field(self, 0);
            // Some files have a wrong size in memory
            let size = field(self, 0x08).max(field(self, 0x10));
            match &name.to_le_bytes() {
                b"CODE" => {
                    self.sections.code_size = size;
                    self.sections.code_offset = field(self, 0x14);
                }
                b"CHER" => self.sections.cherry_size = size,
                b"GEEP" => self.sections.geep_size = size,
                _ => {}
            }
            // In a damaged file it matters that these are read last
            let (rva, offset) = (field(self, 0x0C), field(self, 0x14));
            let is_here = rva <= self.resources_rva && rva.wrapping_add(size) > self.resources_rva;
            if self.resources == 0 && is_here {
                self.resources = offset.wrapping_add(self.resources_rva - rva);
            }
            section = section.wrapping_add(0x28);
        }
    }

    /// `exe_reader_roffset`: from the value of a table to a place in the file
    fn place(&self, offset: u32) -> u32 {
        self.resources.wrapping_add(offset ^ IS_OFFSET)
    }

    /// The table of resources of a type (`ResOffsetByType`), 0 if there is none
    fn resources_of_type(&self, wanted: u32) -> u32 {
        if self.resources == 0 {
            return 0;
        }
        self.entries(self.resources)
            .find(|&(id, _)| id == wanted)
            .map_or(0, |(_, value)| self.place(self.u32(value)))
    }

    /// The entries of a table: id or name, and where the value is
    fn entries(&self, table: u32) -> impl Iterator<Item = (u32, u32)> {
        let named = u32::from(self.u16(table.wrapping_add(0x0C)));
        let count = named + u32::from(self.u16(table.wrapping_add(0x0E)));
        (0..count).map(move |index| {
            let entry = table.wrapping_add(0x10 + 8 * index);
            (self.u32(entry), entry.wrapping_add(4))
        })
    }

    /// Where the content of a resource is in the file, and its size
    fn content(&self, mut value: u32) -> (u32, u32) {
        if value & IS_OFFSET != 0 {
            // The first language
            let language = self.u32(self.place(value).wrapping_add(0x14));
            value = self.resources.wrapping_add(language);
        }
        let rva = self.u32(value);
        let offset = rva
            .wrapping_sub(self.resources_rva)
            .wrapping_add(self.resources);
        (offset, self.u32(value.wrapping_add(4)))
    }

    /// `ResNameCheck`
    fn is_name(&self, at: u32, name: &str) -> bool {
        usize::from(self.u16(at)) == name.len()
            && (1..)
                .zip(name.bytes())
                .all(|(index, letter)| self.u16(at.wrapping_add(2 * index)) == letter.into())
    }

    /// The table with the logos. It must be the only one with a name.
    fn logo_table(&self) -> Option<u32> {
        if self.resources == 0 || self.u16(self.resources.wrapping_add(0x0C)) != 1 {
            return None;
        }
        let entry = self.resources.wrapping_add(0x10);
        let is_xyz = self.is_name(self.place(self.u32(entry)), "XYZ");
        is_xyz.then(|| self.place(self.u32(entry.wrapping_add(4))))
    }

    /// `GetExFont` and `ExtractExFont`: the extra font as a BMP file.
    pub fn exfont(&self) -> Option<Vec<u8>> {
        /// `RT_BITMAP`
        const BITMAP: u32 = 2;
        /// A `BITMAPFILEHEADER`
        const HEADER: u32 = 14;

        self.clear();
        let table = self.resources_of_type(BITMAP);
        if table == 0 {
            return None;
        }
        let (_, value) = self
            .entries(table)
            .find(|&(name, _)| name & IS_OFFSET != 0 && self.is_name(self.place(name), "EXFONT"))?;
        let (offset, size) = self.content(self.u32(value));
        let content = self.bytes(offset, size);
        if content.len() != size as usize {
            return None;
        }

        // Resources lack the header of the file, which needs the start of the pixels
        let field = |at, length| {
            let bytes = content.get(at..at + length);
            let mut value = [0; 4];
            if let Some(bytes) = bytes {
                value[..length].copy_from_slice(bytes);
            }
            u32::from_le_bytes(value)
        };
        let header = field(0, 4);
        let (depth, colors) = if header == 12 {
            let depth = field(10, 2);
            (depth, 1_u32.checked_shl(depth).unwrap_or(0))
        } else {
            let colors = field(32, 4).min(256);
            (field(14, 2), if colors == 0 { 256 } else { colors })
        };
        if depth != 8 {
            return None;
        }
        let pixels = HEADER.wrapping_add(header).wrapping_add(colors * 4);
        let mut file = b"BM".to_vec();
        file.extend(size.wrapping_add(HEADER).to_le_bytes());
        file.extend(b"ExFn");
        file.extend(pixels.to_le_bytes());
        file.extend_from_slice(content);
        Some(file)
    }

    /// `GetLogos`: the pictures that the original shows after its own logo.
    pub fn logos(&self) -> Vec<&'a [u8]> {
        self.clear();
        let mut logos = Vec::new();
        let Some(table) = self.logo_table() else {
            return logos;
        };
        let count = self.u16(table.wrapping_add(0x0C)).min(9);
        // One more than there are, as in the original
        for index in 0..=count {
            let entry = table.wrapping_add(0x10 + 8 * u32::from(index));
            let name = self.u32(entry);
            if name & IS_OFFSET == 0 {
                continue;
            }
            let name = self.place(name);
            let expected = format!("LOGO{}", char::from(b'1' + index as u8));
            if !(self.is_name(name, &expected) || index == 0 && self.is_name(name, "LOGO")) {
                continue;
            }
            let (offset, size) = self.content(self.u32(entry.wrapping_add(4)));
            let logo = self.bytes(offset, size);
            if logo.len() < 8 || logo.len() != size as usize || !logo.starts_with(b"XYZ1") {
                return Vec::new();
            }
            let mut crc = flate2::Crc::new();
            crc.update(logo);
            if !KNOWN_LOGOS.contains(&crc.sum()) {
                logos.push(logo);
            }
        }
        logos
    }

    /// `GetFileInfo`
    pub fn file_info(&self) -> FileInfo {
        self.clear();
        let mut info = self.sections.clone();
        let logos = self.logo_table();
        info.logos = logos.map_or(0, |table| self.u16(table.wrapping_add(0x0C)).into());

        const VERSION: u32 = 16;
        let table = self.resources_of_type(VERSION);
        if table == 0 {
            return info;
        }
        let Some((_, value)) = self.entries(table).find(|&(id, _)| id == 1) else {
            return info;
        };
        let (offset, size) = self.content(self.u32(value));
        let resource = self.bytes(offset, size);
        // The structure is somewhere behind the header
        if let Some(at) = find(resource, &[0xBD, 0x04, 0xEF, 0xFE]) {
            let at = offset.wrapping_add(at as u32 + 16);
            let (high, low) = (self.u32(at), self.u32(at.wrapping_add(4)));
            info.version = u64::from(high) << 32 | u64::from(low);
            let part = |number: u32| (number >> 16, number & 0xFFFF);
            let ((a, b), (c, d)) = (part(high), part(low));
            info.version_str = format!("{a}.{b}.{c}.{d}");
        }
        let texts = find(resource, &utf16("StringFileInfo"));
        let texts = texts.map_or(&[][..], |at| &resource[at..]);
        if find(texts, &utf16("EasyRPGPlayer")).is_some() {
            info.is_easyrpg_player = true;
        } else if let Some(at) = find(texts, &utf16("Maniacs, v")) {
            // Six digits
            let version = texts[at + 20..].iter().take(12);
            let version: Vec<u8> = version.copied().filter(|&byte| byte != 0).collect();
            info.maniac_patch_version = atoi(&version);
        }
        info
    }

    /// `GetOverriddenGameConstants`: limits that known patches have changed in the program.
    pub fn overridden_game_constants(&self) -> ConstantOverrides {
        let has = |offset: u32, text: &str| {
            let at = self.sections.code_offset.wrapping_add(offset);
            (0..)
                .zip(text.bytes())
                .all(|(index, letter)| self.u8(at.wrapping_add(index)) == letter)
        };
        let mut constants = ConstantOverrides::default();
        // `XXX`: the patch has removed three checks
        let has_no_stat_limits = match self.sections.code_size {
            // 2000 1.62
            0x9CC00 => has(0x07DAA6, "XXX"),
            // 2003 1.0.8.0
            0xC8E00 => {
                // Italian translation
                if has(0x08EBE0, "NoTitolo") {
                    constants = ConstantOverrides {
                        min_var_limit: Some(-999_999_999),
                        max_var_limit: Some(999_999_999),
                        max_actor_hp: Some(99_999),
                        max_actor_sp: Some(9_999),
                        max_stat_base_value: Some(9_999),
                        max_damage_value: Some(99_999),
                        max_gold_value: Some(9_999_999),
                        ..constants
                    };
                }
                has(0x09D279, "XXX")
            }
            // 2003 1.0.9.1
            0xC9000 => has(0x09C5AD, "XXX"),
            _ => false,
        };
        if has_no_stat_limits {
            constants.max_actor_hp = Some(9_999_999);
            constants.max_actor_sp = Some(9_999_999);
            constants.max_stat_base_value = Some(999_999);
            constants.max_stat_battle_value = Some(999_999);
        }
        constants
    }
}

pub(super) fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn find(data: &[u8], wanted: &[u8]) -> Option<usize> {
    data.windows(wanted.len()).position(|part| part == wanted)
}

impl fmt::Display for FileInfo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let arch = match self.machine_type {
            MachineType::Unknown => "Unknown",
            MachineType::X86 => "x86",
            MachineType::Amd64 => "amd64",
        };
        write!(
            f,
            "version={} logos={} code={:#x} cherry={:#x} geep={:#x} arch={arch} mpversion={}, \
             easyrpg={}",
            self.version_str,
            self.logos,
            self.code_size,
            self.cherry_size,
            self.geep_size,
            self.maniac_patch_version,
            self.is_easyrpg_player
        )
    }
}

impl FileInfo {
    /// `GetEngineType`: bits of [`engine_type`](crate::engine::env::engine_type) and the
    /// version of the Maniac patch.
    pub fn engine_type(&self) -> (i32, i32) {
        let maniac = self.maniac_patch_version;
        if self.is_easyrpg_player || self.machine_type == MachineType::Unknown {
            return (NONE, maniac);
        }
        if self.version_str.is_empty() {
            let engine = match self.logos {
                // Only in the first versions
                3 => RPG2K,
                // VALUE! or 2003 before 1.0.2.1
                1 => match self.code_size {
                    0..=0xB0000 => RPG2K | MAJOR_UPDATED,
                    // 1.0.8.0 without its version, which exists
                    0xC7400.. => RPG2K3 | MAJOR_UPDATED,
                    _ => RPG2K3,
                },
                _ => NONE,
            };
            return (engine, maniac);
        }
        let part = |shift: u32| (self.version >> shift) as u8;
        let version = (part(48), part(32), part(16), part(0));
        let english_2003 = RPG2K3 | MAJOR_UPDATED | ENGLISH;
        match (self.logos, version) {
            // The new versions of the Maniac patch are an engine of their own
            (0, (1, 1, 2, 1)) if self.code_size == 0 && self.cherry_size == 0 => {
                (english_2003, if maniac == 0 { 1 } else { maniac })
            }
            (1, (1, 6, ..)) => (RPG2K | MAJOR_UPDATED | ENGLISH, maniac),
            (1, (1, 0, 0..5, _)) => (RPG2K3, maniac),
            (1, (1, 0, ..)) => (RPG2K3 | MAJOR_UPDATED, maniac),
            // The old versions are a changed 1.1.2.1
            (1, (1, 1, 2, 1)) if maniac == 0 => {
                let is_maniac = self.geep_size > 0 || self.cherry_size > 0x10000;
                (english_2003, i32::from(is_maniac))
            }
            (1, (1, 1, ..)) => (english_2003, maniac),
            _ => (NONE, maniac),
        }
    }
}
