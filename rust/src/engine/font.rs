//! Fonts and the drawing of single glyphs: `src/font.cpp`. Strings are drawn by
//! [`text_draw`](super::text_draw), fonts from files are in [`file_font`](super::file_font).
//!
//! The built-in fonts are bitmap fonts of 12 pixels, narrow glyphs are 6 wide and wide ones
//! 12. The tables in `font/` come from `tools/generate_fonts.py`.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use super::env::Env;
use super::file_font::{FileFont, FontFiles};
use super::output;
use crate::fontfile::face::Shaped;
use crate::gfx::bitmap::{Bitmap, Flags};
use crate::gfx::color::Color;
use crate::gfx::mask::AlphaMask;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;
use crate::lcf::SaveSystem;

/// `lcf::rpg::System::Font_mincho`
const MINCHO: i32 = 1;

/// Height of every built-in font and of the extra font
pub const HEIGHT: i32 = 12;
const FULL_WIDTH: i32 = 12;
const HALF_WIDTH: i32 = 6;

/// Every symbol of the extra font (`$A` in texts)
const EXFONT_WIDTH: i32 = 12;

/// The built-in extra font, 13 by 4 symbols of 12 by 12 pixels
pub static EXFONT_PNG: &[u8] = include_bytes!("font/exfont.png");
/// The pictures of the first scene (`generated/logo.h` and `logo2.h`), for `scene_logo`
pub static LOGO_PNG: &[u8] = include_bytes!("font/logo.png");
pub static LOGO2_PNG: &[u8] = include_bytes!("font/logo2.png");

/// Colors of the system graphic with a meaning (`Font::SystemColor`)
pub mod system_color {
    pub const SHADOW: i32 = -1;
    pub const DEFAULT: i32 = 0;
    pub const DISABLED: i32 = 3;
    pub const CRITICAL: i32 = 4;
    pub const KNOCKOUT: i32 = 5;
    pub const HEAL: i32 = 9;
}

/// Where the color of all shadows is in a system graphic
pub(super) const SHADOW: (i32, i32) = (16, 32);

/// Where a color begins for a glyph of 12 pixels. Colors are squares of 16 pixels, ten in a row,
/// from y = 48. The glyph takes the lower part of its square.
pub(super) fn color_place(color: i32) -> (i32, i32) {
    let row = (color / 10).wrapping_mul(16);
    ((color % 10) * 16 + 2, row.wrapping_add(48 + 16 - HEIGHT))
}

/// One unit of a text: a character, or a symbol of the extra font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    /// The code point, or what [`exfont_glyph`](super::text_draw::exfont_glyph) returns
    pub glyph: u32,
    pub is_exfont: bool,
}

/// What a glyph is drawn with
#[derive(Clone, Copy)]
pub enum Ink<'a> {
    /// The system graphic and the number of one of its colors, with a shadow
    System(&'a Bitmap, i32),
    Color(Color),
}

/// `Style`, only for text pictures of patches. Bold and italic glyphs would have to come from
/// another file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// Height of a line in pixels. The glyphs of the built-in fonts have only one size.
    pub size: i32,
    pub draw_shadow: bool,
    /// Else a text has the first color of its square in the system graphic.
    pub draw_gradient: bool,
    /// Pixels after each glyph
    pub letter_spacing: i32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            size: HEIGHT,
            draw_shadow: true,
            draw_gradient: true,
            letter_spacing: 0,
        }
    }
}

/// What the fonts of a game share.
pub struct FontAssets {
    /// The file `ExFont` of the game or the one in its `RPG_RT.exe`; empty for none
    custom_exfont: Vec<u8>,
    sheet: OnceCell<Sheet>,
    /// Where a glyph of a built-in font is put before it is drawn
    mask: RefCell<AlphaMask>,
    pub(super) files: RefCell<FontFiles>,
}

/// The picture of the extra font and its alpha channel
struct Sheet {
    image: Bitmap,
    mask: AlphaMask,
}

impl Default for FontAssets {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl FontAssets {
    pub fn new(custom_exfont: Vec<u8>) -> Self {
        Self {
            custom_exfont,
            sheet: OnceCell::new(),
            mask: RefCell::new(AlphaMask::new(FULL_WIDTH, HEIGHT)),
            files: RefCell::default(),
        }
    }

    /// `Cache::Exfont`: the sheet of the extra font, read at its first use.
    pub fn exfont(&self) -> &Bitmap {
        &self.sheet().image
    }

    fn sheet(&self) -> &Sheet {
        self.sheet.get_or_init(|| {
            let read = |bytes| Bitmap::from_file(bytes, "", true, Flags::default());
            // A damaged file of the game leaves the built-in one
            let custom = &self.custom_exfont;
            let custom = (!custom.is_empty() && is_picture(custom)).then(|| read(custom));
            let image = custom.flatten().or_else(|| read(EXFONT_PNG));
            let image = image.unwrap_or_else(|| Bitmap::new(0, 0, true).expect("no pixels"));
            let mask = AlphaMask::from_bitmap(&image);
            Sheet { image, mask }
        })
    }
}

/// Whether `bytes` begin like a picture. The original has another warning for files of
/// the game that do not than for pictures in memory such as this one.
pub(super) fn is_picture(bytes: &[u8]) -> bool {
    let is_picture = matches!(
        bytes,
        [b'X', b'Y', b'Z', b'1', _, ..] | [b'B', b'M', _, ..] | [_, b'P', b'N', b'G', _, ..]
    );
    if !is_picture {
        let magic = bytes.first_chunk().copied().map_or(0, u32::from_le_bytes);
        output::warning(format_args!("Unsupported image (Magic: {magic:02X})"));
    }
    is_picture
}

/// The glyphs of one source, in the form that `tools/generate_fonts.py` describes.
#[derive(Clone, Copy)]
struct GlyphSet(&'static [u8]);

const RMG2000: GlyphSet = GlyphSet(include_bytes!("font/rmg2000.bin"));
const TTYP0: GlyphSet = GlyphSet(include_bytes!("font/ttyp0.bin"));
const SHINONOME_GOTHIC: GlyphSet = GlyphSet(include_bytes!("font/shinonome_gothic.bin"));
const SHINONOME_MINCHO: GlyphSet = GlyphSet(include_bytes!("font/shinonome_mincho.bin"));
const WQY: GlyphSet = GlyphSet(include_bytes!("font/wqy.bin"));
const BAEKMUK: GlyphSet = GlyphSet(include_bytes!("font/baekmuk.bin"));

/// Bytes of the picture of a glyph: 12 rows of 12 bits
const PICTURE: usize = 18;

#[derive(Clone, Copy)]
struct Glyph {
    wide: bool,
    picture: &'static [u8; PICTURE],
}

/// `BITMAPFONT_REPLACEMENT_GLYPH`, for what no font has
const REPLACEMENT: Glyph = Glyph {
    wide: true,
    picture: &pack([
        96, 240, 504, 924, 1902, 3967, 4031, 1982, 1020, 440, 240, 96,
    ]),
};

const fn pack(rows: [u16; 12]) -> [u8; PICTURE] {
    let mut picture = [0; PICTURE];
    let mut i = 0;
    while i < 6 {
        let pair = rows[2 * i] as u32 | (rows[2 * i + 1] as u32) << 12;
        picture[3 * i] = pair as u8;
        picture[3 * i + 1] = (pair >> 8) as u8;
        picture[3 * i + 2] = (pair >> 16) as u8;
        i += 1;
    }
    picture
}

impl Glyph {
    /// The rows from top to bottom, the lowest bit on the left
    fn rows(self) -> [u16; 12] {
        let mut rows = [0; 12];
        for (rows, bytes) in rows
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(self.picture.as_chunks::<3>().0)
        {
            let pair = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]);
            *rows = [(pair & 0xfff) as u16, (pair >> 12) as u16];
        }
        rows
    }

    fn width(self) -> i32 {
        if self.wide { FULL_WIDTH } else { HALF_WIDTH }
    }
}

impl GlyphSet {
    /// `find_glyph`
    fn find(self, code: u32) -> Option<Glyph> {
        let (count, data) = self.0.split_first_chunk::<2>()?;
        let count = usize::from(u16::from_le_bytes(*count));
        let (ranges, pictures) = data.split_at_checked(count * 6)?;
        let ranges = ranges.as_chunks::<6>().0;
        let number =
            |range: &[u8; 6], at| u32::from(u16::from_le_bytes([range[at], range[at + 1]]));
        let at = ranges.partition_point(|range| number(range, 0) <= code);
        let range = ranges.get(at.checked_sub(1)?)?;
        let offset = code - number(range, 0);
        let length = number(range, 2);
        if offset > length & 0x7fff {
            return None;
        }
        let index = (number(range, 4) + offset) as usize;
        let picture = pictures.get(index * PICTURE..)?.first_chunk()?;
        Some(Glyph {
            wide: length & 0x8000 != 0,
            picture,
        })
    }
}

/// `Utils::IsControlCharacter`
pub(super) fn is_control_character(code: u32) -> bool {
    matches!(code, 0..=0x1f | 0x7f)
}

/// One of the four built-in fonts: which sets it asks for a glyph, and in which order.
#[derive(Clone, Copy, Default)]
pub struct BuiltIn {
    cjk: bool,
    cp936: bool,
    pub(super) mincho: bool,
}

/// A font with its style. Cheap to clone.
#[derive(Clone, Default)]
pub struct Font {
    built_in: BuiltIn,
    /// Comes before the built-in font.
    file: Option<Rc<FileFont>>,
    /// Whether `$[1,2]` in a text is a symbol of the extra font too, as with the Maniac patch.
    pub has_numbered_symbols: bool,
    style: Style,
    assets: Rc<FontAssets>,
}

impl Font {
    /// `DefaultBitmapFont`, with the built-in extra font.
    pub fn new(code_page: Option<u32>, mincho: bool) -> Self {
        Self {
            built_in: BuiltIn::new(code_page, mincho),
            ..Self::default()
        }
    }

    /// `ApplyStyle`, also for the extra font
    pub fn with_style(self, style: Style) -> Self {
        Self { style, ..self }
    }

    /// The same font with the extra font of a game.
    pub fn with_assets(self, assets: Rc<FontAssets>) -> Self {
        Self { assets, ..self }
    }

    /// For a font that stays in use when the language changes, see [`BuiltIn::follow_language`].
    pub fn follow_language(&mut self, env: &Env) {
        self.built_in.follow_language(env.code_page());
    }

    /// `CreateFtFont`: the font from a file, with the same extra font
    pub fn with_file(self, file: Rc<FileFont>) -> Self {
        let size = file.size;
        Self {
            file: Some(file),
            style: Style { size, ..self.style },
            ..self
        }
    }

    /// `Font::Default`: the font that the system graphic of the game asks for.
    pub fn current(env: &Env, system: &SaveSystem) -> Self {
        let font = Self::built_in(env, system);
        let file = env
            .fonts
            .files
            .borrow()
            .chosen(font.built_in.mincho)
            .cloned();
        match file {
            Some(file) => font.with_file(file),
            None => font,
        }
    }

    /// `Font::DefaultBitmapFont`: the same without the files of the game
    pub fn built_in(env: &Env, system: &SaveSystem) -> Self {
        // `Game_System::GetFontId`
        let font_id = if system.graphics_name.is_empty() {
            env.db.system.font_id
        } else {
            system.font_id
        };
        Self {
            has_numbered_symbols: env.is_patch_maniac(),
            ..Self::new(env.code_page(), font_id == MINCHO).with_assets(env.fonts.clone())
        }
    }

    /// `Font::GetSize`: a line break has a height only.
    pub fn size(&self, unit: Unit) -> Rect {
        let width = match unit.glyph {
            _ if unit.is_exfont => return Rect::new(0, 0, self.advance(EXFONT_WIDTH), HEIGHT),
            0x0a => return Rect::new(0, 0, 0, self.style.size),
            code if is_control_character(code) => return Rect::default(),
            code => match &self.file {
                Some(file) => file.width(code, self.style.size),
                None => self.built_in.width(code),
            },
        };
        Rect::new(0, 0, self.advance(width), self.style.size)
    }

    fn advance(&self, width: i32) -> i32 {
        width.wrapping_add(self.style.letter_spacing)
    }

    /// `CanShape`: whether texts have to go through [`Font::shape`].
    pub fn can_shape(&self) -> bool {
        self.file.as_ref().is_some_and(|file| file.can_shape())
    }

    /// `Shape`: the glyphs of a text without control characters and symbols, from left to right.
    pub fn shape(&self, text: &[u32]) -> Vec<Shaped> {
        let file = self.file.as_ref();
        file.map_or(Vec::new(), |file| file.shape(text, self.style.size))
    }

    /// `Font::GetSize` of a shaped glyph
    pub fn shaped_size(&self, glyph: &Shaped) -> Rect {
        Rect::new(0, 0, self.advance(glyph.advance), self.style.size)
    }

    /// `Font::Render` of a shaped glyph
    pub fn render_shaped(
        &self,
        dest: &mut Bitmap,
        at: (i32, i32),
        glyph: &Shaped,
        ink: Ink,
    ) -> i32 {
        if glyph.is_missing {
            let unit = Unit {
                glyph: glyph.code,
                is_exfont: false,
            };
            return self.render(dest, at, unit, ink);
        }
        match self.render_file(dest, at, glyph.code, ink) {
            Some(_) => self.advance(glyph.advance),
            None => 0,
        }
    }

    /// `Font::Render`: draws one glyph. Returns how far the next one is to the right.
    pub fn render(&self, dest: &mut Bitmap, at: (i32, i32), unit: Unit, ink: Ink) -> i32 {
        if unit.is_exfont {
            self.render_exfont(dest, at, unit.glyph, ink);
            return self.advance(EXFONT_WIDTH);
        }
        if is_control_character(unit.glyph) {
            return 0;
        }
        let Some(file) = &self.file else {
            return self.render_built_in(dest, at, self.built_in.glyph(unit.glyph), ink);
        };
        let width = match file.glyph_index(unit.glyph, self.style.size) {
            0 => self.render_fallback(file, dest, at, unit.glyph, ink),
            glyph => self.render_file(dest, at, glyph, ink),
        };
        width.map_or(0, |width| self.advance(width))
    }

    /// `vRenderShaped`: draws glyph number `glyph` of the file. Returns how much place it takes
    /// without the style, `None` if nothing was drawn.
    fn render_file(&self, dest: &mut Bitmap, at: (i32, i32), glyph: u32, ink: Ink) -> Option<i32> {
        let file = self.file.as_ref()?;
        match file.glyph(glyph, self.style.size) {
            Some(drawn) => {
                let is_drawn = drawn.draw(dest, at, ink, &self.style);
                let is_drawn = is_drawn.unwrap_or_else(|(width, height)| {
                    file.fail(format_args!("Couldn't create {width}x{height} image."));
                    false
                });
                is_drawn.then_some(drawn.advance)
            }
            // Sic: the number of the glyph is taken for a character
            None => self.render_fallback(file, dest, at, glyph, ink),
        }
    }

    fn render_fallback(
        &self,
        file: &FileFont,
        dest: &mut Bitmap,
        at: (i32, i32),
        code: u32,
        ink: Ink,
    ) -> Option<i32> {
        let glyph = file.fallback.get()?.glyph(code);
        self.render_built_in(dest, at, glyph, ink);
        Some(glyph.width())
    }

    fn render_built_in(&self, dest: &mut Bitmap, at: (i32, i32), glyph: Glyph, ink: Ink) -> i32 {
        let mut mask = self.assets.mask.borrow_mut();
        let pixels = mask.alpha_mut().as_chunks_mut::<12>().0;
        for (pixels, row) in pixels.iter_mut().zip(glyph.rows()) {
            for (x, pixel) in pixels.iter_mut().enumerate() {
                *pixel = if row >> x & 1 != 0 { 255 } else { 0 };
            }
        }
        self.blend(dest, at, &mask, (0, 0), ink);
        self.advance(glyph.width())
    }

    /// `Font::exfont->Render`. `code` is from [`exfont_glyph`](super::text_draw::exfont_glyph).
    fn render_exfont(&self, dest: &mut Bitmap, at: (i32, i32), code: u32, ink: Ink) {
        let sheet = self.assets.sheet();
        let Some(symbol) = symbol_in(&sheet.image, code) else {
            return;
        };
        if matches!(ink, Ink::System(..)) && has_color(&sheet.image, &symbol) {
            // Its own colors and no shadow, an extension of the original
            dest.blit(at.0, at.1, &sheet.image, &symbol, Opacity::OPAQUE);
        } else {
            self.blend(dest, at, &sheet.mask, (symbol.x, symbol.y), ink);
        }
    }

    /// `Font::RenderImpl` for glyphs of at most 12 pixels. With a system graphic there is a
    /// shadow one pixel to the right and below.
    fn blend(
        &self,
        dest: &mut Bitmap,
        (x, y): (i32, i32),
        mask: &AlphaMask,
        mask_pos: (i32, i32),
        ink: Ink,
    ) {
        let rect = Rect::new(x, y, FULL_WIDTH, HEIGHT);
        let (system, color) = match ink {
            Ink::System(system, color) => (system, color),
            Ink::Color(color) => {
                dest.masked_fill(&rect, mask, mask_pos, color);
                return;
            }
        };
        let color_pos = if color == system_color::SHADOW {
            SHADOW
        } else {
            if self.style.draw_shadow {
                let shadow = Rect::new(x.wrapping_add(1), y.wrapping_add(1), FULL_WIDTH, HEIGHT);
                dest.masked_blit(&shadow, mask, mask_pos, system, SHADOW);
            }
            color_place(color)
        };
        if self.style.draw_gradient {
            dest.masked_blit(&rect, mask, mask_pos, system, color_pos);
            return;
        }
        let color = system.color_at(color_pos.0, color_pos.1);
        if let Some(image) = Bitmap::with_color(FULL_WIDTH, HEIGHT, color) {
            dest.masked_blit(&rect, mask, mask_pos, &image, (0, 0));
        }
    }
}

impl BuiltIn {
    /// `page`: see [`Env::code_page`]. The original compares the names of the encoding, this the
    /// code page that they stand for.
    pub fn new(page: Option<u32>, mincho: bool) -> Self {
        Self {
            cjk: matches!(page, Some(932 | 936 | 949 | 950)),
            cp936: page == Some(936),
            mincho,
        }
    }

    /// Another language while the font is in use. Sic: only the preference for WQY follows it, the
    /// original asks for that at every glyph.
    pub(super) fn follow_language(&mut self, page: Option<u32>) {
        self.cp936 = page == Some(936);
    }

    /// Pixels that a character takes: 6 or 12
    pub fn width(self, code: u32) -> i32 {
        self.glyph(code).width()
    }

    fn glyph(self, code: u32) -> Glyph {
        // Japanese games get the Shinonome fonts, others begin with narrow ones.
        let found = match (self.cjk, self.mincho) {
            (true, false) => return self.gothic(code),
            (true, true) => return self.mincho(code),
            (false, false) => TTYP0.find(code),
            (false, true) => RMG2000.find(code).or_else(|| TTYP0.find(code)),
        };
        found.unwrap_or_else(|| {
            if self.mincho {
                self.mincho(code)
            } else {
                self.gothic(code)
            }
        })
    }

    /// `find_mincho_glyph`
    fn mincho(self, code: u32) -> Glyph {
        self.preferred(code)
            .or_else(|| SHINONOME_MINCHO.find(code))
            .unwrap_or_else(|| self.gothic(code))
    }

    /// `find_gothic_glyph`, `find_baekmuk_glyph` and `find_fallback_glyph`
    fn gothic(self, code: u32) -> Glyph {
        self.preferred(code)
            .or_else(|| SHINONOME_GOTHIC.find(code))
            .or_else(|| BAEKMUK.find(code))
            .or_else(|| WQY.find(code))
            .unwrap_or(REPLACEMENT)
    }

    /// Simplified Chinese takes WQY before the Japanese fonts.
    fn preferred(self, code: u32) -> Option<Glyph> {
        if self.cp936 { WQY.find(code) } else { None }
    }
}

/// Where the symbol of `code` is in the sheet, `None` if the sheet is too small for it.
fn symbol_in(sheet: &Bitmap, code: u32) -> Option<Rect> {
    let column = (code & 0xff) as i32;
    let row = (code >> 8 & 0xff) as i32;
    let rect = Rect::new(column * EXFONT_WIDTH, row * HEIGHT, EXFONT_WIDTH, HEIGHT);
    (rect.right() <= sheet.width() && rect.bottom() <= sheet.height()).then_some(rect)
}

/// Whether a symbol is not only black and white. As the original this only looks at the
/// lowest byte of the pixels, the blue one.
fn has_color(sheet: &Bitmap, symbol: &Rect) -> bool {
    let width = sheet.width() as usize;
    let rows = sheet.pixels().chunks_exact(width.max(1));
    rows.skip(symbol.y as usize)
        .take(symbol.height as usize)
        .flat_map(|row| &row[symbol.x as usize..symbol.right() as usize])
        .any(|&pixel| !matches!(pixel & 0xff, 0 | 0xff))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected values are FNV-1a hashes over the widths that the original's
    /// `Font::GetSize` gives for the code points up to U+FFFF. Above, every font has
    /// the replacement glyph.
    #[test]
    fn widths_of_all_characters_are_those_of_the_original() {
        let hash = |page: Option<u32>, mincho| {
            let font = BuiltIn::new(page, mincho);
            // Control characters take no place
            let width = |code| {
                if is_control_character(code) {
                    0
                } else {
                    font.width(code)
                }
            };
            assert!((0x1_0000..=0x10_ffff).all(|code| font.width(code) == 12));
            (0..=0xffff).fold(0xcbf2_9ce4_8422_2325_u64, |hash, code| {
                (hash ^ width(code) as u64).wrapping_mul(0x100_0000_01b3)
            })
        };
        for (pages, expected) in [
            (&[Some(1252), None][..], 0x3acc_481f_8c4b_3453),
            (&[932, 936, 949, 950].map(Some)[..], 0x3584_b9e5_4975_51f1),
        ] {
            for &page in pages {
                // Gothic and mincho differ in the pictures only.
                assert_eq!(hash(page, false), expected, "gothic {page:?}");
                assert_eq!(hash(page, true), expected, "mincho {page:?}");
            }
        }
    }
}
