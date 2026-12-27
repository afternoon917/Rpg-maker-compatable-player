//! What the font is like as a whole: `sfnt_load_face`, and the checks after it in
//! `tt_face_init` and `cff_face_init`

use super::bitmaps::{BitmapTables, Kind, Strike};
use super::cff::{Cff, Programs};
use super::cmap::{CharacterMaps, Encoding};
use super::color::{self, Layers};
use super::directory::Directory;
use super::glyph_names::{GlyphNames, NameMap};
use super::names;
use super::read::{u16_at, u32_at};
use crate::fontfile::truetype::{FaceMetrics, Os2, Table, Tables, TrueType, bearing_and_advance};

/// `head` and `bhed`
const HEADER_SIZE: usize = 54;

/// `hhea`
const WIDTHS_HEADER_SIZE: usize = 36;

/// A table of zeros for fonts of the kind `true` without `hhea`, which FreeType accepts
const NO_WIDTHS: Table = Table {
    bytes: &[0; WIDTHS_HEADER_SIZE],
    length: WIDTHS_HEADER_SIZE,
};

/// `TT_Face`
pub struct Face {
    pub directory: Directory,
    pub units_per_em: u16,
    pub family: String,
    pub metrics: FaceMetrics,
    /// `FT_IS_SCALABLE`
    pub is_scalable: bool,
    /// `FT_HAS_SBIX`: bitmaps, and outlines that are only used for some metrics
    pub is_apple: bool,
    /// `sbit_table_type`
    pub bitmaps: Option<Kind>,
    /// Glyphs made of layers with colors
    pub layers: Option<Layers>,
    /// Where the list of pictures is in `SVG `
    drawings: Option<usize>,
    /// `available_sizes`
    pub strikes: Vec<Strike>,
    /// `num_glyphs`
    pub glyph_count: u32,
    /// `axisCount` of a variable font
    pub variation_axes: Option<u16>,
    /// `usWinAscent` and `usWinDescent`, or the same of `hhea` if both are 0. The program uses
    /// them to choose the size.
    pub windows_height: Option<(i32, i32)>,
}

/// The glyphs of a font
pub enum Shapes {
    /// Only bitmaps
    None,
    TrueType(Box<TrueType>),
    /// `CFF ` or `CFF2`
    PostScript(Programs),
}

impl Face {
    /// `FT_New_Memory_Face`. `None` if FreeType refuses the font.
    pub fn open(file: &[u8], index: u32) -> Option<(Self, Shapes, CharacterMaps, u32)> {
        let (directory, face_count) = Directory::open(file, index)?;
        let is_postscript = &directory.format == b"OTTO";
        if !is_postscript && !directory.is_true_type() {
            return None;
        }
        let find = |tag| directory.find(file, tag);
        let has = |tag| !find(tag).is_missing();

        let has_glyphs = [b"glyf", b"CFF ", b"CFF2"]
            .iter()
            .any(|tag| directory.has(tag));
        let has_apple_bitmaps = has(b"sbix");
        let mut head = find(b"head");
        // An old font of Apple that has only bitmaps, with another name for the same table
        let is_old = !has_glyphs && find(b"bhed").bytes.len() >= HEADER_SIZE;
        if is_old && !has_apple_bitmaps {
            head = find(b"bhed");
        } else if head.bytes.len() < HEADER_SIZE {
            return None;
        }
        let mut hhea = find(b"hhea");
        let mut has_outlines = has_glyphs && !has(b"CBLC") && !has(b"CBDT");
        if is_old {
            hhea = NO_WIDTHS;
        } else if hhea.is_missing() && &directory.format == b"true" {
            has_outlines = false;
            hhea = NO_WIDTHS;
        } else if hhea.bytes.len() < WIDTHS_HEADER_SIZE || !has(b"hmtx") {
            return None;
        }
        let vhea = find(b"vhea");
        if !is_old && !vhea.is_missing() && vhea.bytes.len() < WIDTHS_HEADER_SIZE {
            return None;
        }

        let os2 = if is_old {
            Table::default()
        } else {
            find(b"OS/2")
        };
        let metrics = FaceMetrics::read(&head, &hhea, &os2)?;
        let os2 = Os2::read(&os2);
        let units_per_em = metrics.units_per_em;
        let glyph_count = u16_at(find(b"maxp").bytes, 4).map_or(0, u32::from);
        let (bitmaps, strikes) = match BitmapTables::find(file, &directory) {
            Some((tables, count)) => {
                let strikes = tables.strikes(count, units_per_em, &hhea);
                (Some(tables.kind), strikes)
            }
            None => (None, Vec::new()),
        };
        let is_apple = has_outlines && has_apple_bitmaps;
        let is_scalable = (has_outlines && !is_apple) || strikes.is_empty();

        let field = |at| i32::from(u16_at(hhea.bytes, at).unwrap_or(0) as i16);
        let windows_height = os2.as_ref().map(|os2| {
            let heights = (i32::from(os2.win_ascent), i32::from(os2.win_descent));
            if heights == (0, 0) {
                (field(4), -field(6))
            } else {
                heights
            }
        });
        let is_wws = os2.is_some_and(|os2| os2.selection & 256 != 0);
        let variation_axes = variation_axes(find(b"fvar").inside());
        let [colr, cpal, svg] = [b"COLR", b"CPAL", b"SVG "].map(|tag| find(tag).inside());
        let mut face = Self {
            units_per_em,
            family: names::family_name(&find(b"name"), is_wws),
            metrics,
            is_scalable,
            is_apple,
            bitmaps,
            layers: Layers::read(colr, cpal, variation_axes.is_some()),
            drawings: color::drawings(svg),
            strikes,
            glyph_count,
            variation_axes,
            windows_height,
            directory,
        };

        let mut maps = CharacterMaps::read(face.directory.find(file, b"cmap").inside());
        if !maps.has(Encoding::Unicode)
            && !maps.has(Encoding::Symbol)
            && let Some(names) = face.glyph_names(file)
            && let Some(names) = NameMap::new((0..glyph_count).map(|glyph| names.get(glyph)))
        {
            maps.add_names(names);
        }
        let shapes = if is_postscript {
            face.open_postscript(file, &mut maps)?
        } else {
            face.open_true_type(file)?
        };
        Some((face, shapes, maps, face_count))
    }

    fn glyph_names<'a>(&self, file: &'a [u8]) -> Option<GlyphNames<'a>> {
        GlyphNames::read(&self.directory.find(file, b"post"), self.glyph_count)
    }

    /// The rest of `tt_face_init`
    fn open_true_type(&mut self, file: &[u8]) -> Option<Shapes> {
        if !self.is_scalable && !self.is_apple {
            return Some(Shapes::None);
        }
        let tables = self.tables(file);
        let shapes = TrueType::open(&tables)?;
        let has_no_shapes = !self.strikes.is_empty() && self.has_single_notdef(&shapes, file);
        self.glyph_count = shapes.glyph_count();
        if has_no_shapes {
            self.is_scalable = false;
            if !self.is_apple {
                return Some(Shapes::None);
            }
        }
        Some(Shapes::TrueType(Box::new(shapes)))
    }

    /// `tt_check_single_notdef`: some fonts with bitmaps have one outline that nobody needs.
    fn has_single_notdef(&self, shapes: &TrueType, file: &[u8]) -> bool {
        let tables = self.tables(file);
        let mut glyphs = 0..shapes.location_count();
        let first = glyphs.find(|&glyph| shapes.has_outline(&tables, glyph));
        let is_only = !glyphs.any(|glyph| shapes.has_outline(&tables, glyph));
        let has_no_name = |glyph| {
            let names = self.glyph_names(file);
            let name = names.as_ref().and_then(|names| names.get(glyph));
            name.is_some_and(|name| name.starts_with(b".notdef"))
        };
        is_only && first.is_some_and(|glyph| glyph == 0 || has_no_name(glyph))
    }

    /// The rest of `cff_face_init`
    fn open_postscript(&mut self, file: &[u8], maps: &mut CharacterMaps) -> Option<Shapes> {
        let is_cff2 = !self.directory.find(file, b"CFF2").is_missing();
        let table = self.directory.find(file, Self::postscript_tag(is_cff2));
        let cff = Cff::read(&table, is_cff2).filter(|_| !table.is_missing())?;
        self.glyph_count = cff.glyph_count;
        if !maps.has_unicode_platform()
            && let Some(names) = cff.name_map()
        {
            maps.add_names(names);
        }
        let programs = cff.programs.clone();
        maps.add_codes(cff.into_codes());
        Some(Shapes::PostScript(programs))
    }

    pub fn postscript_tag(is_cff2: bool) -> &'static [u8; 4] {
        if is_cff2 { b"CFF2" } else { b"CFF " }
    }

    /// `FT_HAS_COLOR`
    pub fn has_color(&self) -> bool {
        let has_bitmaps = matches!(self.bitmaps, Some(Kind::Color | Kind::Apple));
        has_bitmaps || self.layers.is_some() || self.drawings.is_some()
    }

    /// If the font has a picture in the format SVG for the glyph
    pub fn has_drawing(&self, file: &[u8], glyph: u32) -> bool {
        self.drawings.is_some_and(|start| {
            let svg = self.directory.find(file, b"SVG ");
            color::has_drawing(svg.inside(), start, glyph)
        })
    }

    pub fn tables<'a>(&self, file: &'a [u8]) -> Tables<'a> {
        let find = |tag| self.directory.find(file, tag);
        let hhea = find(b"hhea");
        Tables {
            head: find(b"head"),
            maxp: find(b"maxp"),
            hhea: if hhea.is_missing() { NO_WIDTHS } else { hhea },
            hmtx: find(b"hmtx"),
            vhea: find(b"vhea"),
            vmtx: find(b"vmtx"),
            os2: find(b"OS/2"),
            post: find(b"post"),
            glyf: find(b"glyf"),
            loca: find(b"loca"),
            loca_space: self.directory.space_of_loca(file),
            cvt: find(b"cvt "),
            fpgm: find(b"fpgm"),
            prep: find(b"prep"),
            hdmx: find(b"hdmx"),
            variation_axes: self.variation_axes,
        }
    }

    /// `tt_face_get_metrics`: the bearing on the left and the advance, in font units
    pub fn widths(&self, file: &[u8], glyph: u32) -> (i16, u16) {
        let count = self.width_count(file);
        bearing_and_advance(&self.directory.find(file, b"hmtx"), count, glyph as usize)
    }

    /// `number_Of_HMetrics`
    pub fn width_count(&self, file: &[u8]) -> usize {
        let hhea = self.directory.find(file, b"hhea");
        u16_at(hhea.bytes, 34).unwrap_or(0).into()
    }
}

/// The check of `fvar` in `sfnt_init_face`
fn variation_axes(fvar: &[u8]) -> Option<u16> {
    let field = |at| u16_at(fvar, at).map(usize::from);
    let (start, axes, axis_size) = (field(4)?, field(8)?, field(10)?);
    let (instances, instance_size) = (field(12)?, field(14)?);
    let is_good = fvar.len() >= 20
        && u32_at(fvar, 0)? == 0x10000
        && axis_size == 20
        && (1..=0x3ffe).contains(&axes)
        && (instance_size == 4 + 4 * axes || instance_size == 6 + 4 * axes)
        && instances <= 0x7eff
        && start + axis_size * axes + instance_size * instances <= fvar.len();
    is_good.then_some(axes as u16)
}
