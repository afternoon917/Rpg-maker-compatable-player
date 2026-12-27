//! Fonts from files: `FTFont` and `Font::CreateFtFont` of `src/font.cpp`, and
//! `Player::LoadFonts`, which chooses the fonts of a game. [`fontfile`](crate::fontfile) reads
//! the files.

use std::cell::{Cell, RefCell, RefMut};
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use super::font::{self, BuiltIn, HEIGHT, Ink, Style, system_color};
use super::game::Game;
use super::player_settings::PlayerSettings;
use crate::files::Stream;
use crate::fontfile::Pixels;
use crate::fontfile::face::{Face, Placed, Shaped};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::mask::AlphaMask;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

/// Pixels of a glyph. A larger one is not drawn: the original would need gigabytes for it.
const MAX_PIXELS: usize = 1 << 26;
/// Pixels of all glyphs that a font keeps
const KEPT_PIXELS: usize = 1 << 22;
/// Fonts that are kept without being in use, after the original has thrown them away
const KEPT_FONTS: usize = 4;
/// Fonts from which on there are too many, `cache_limit`
const TOO_MANY: usize = 4;
/// Frames that a font stays in the original when nothing uses it: 3 seconds
const KEEP_TIME: i32 = 180;
/// The same when there are too many: 50 ms
const KEEP_TIME_FULL: i32 = 3;

/// A font from a file
pub struct FileFont {
    /// Of a line, in pixels
    pub size: i32,
    face: RefCell<SizedFace>,
    /// `fallback_font`: what the file does not have. Only the fonts of a game have one, not those
    /// of text pictures.
    pub(super) fallback: Cell<Option<BuiltIn>>,
    error: ErrorNote,
}

/// `Output::Error` of a font: the original ends here. The fonts do not know the game, see
/// [`tell_error`].
type ErrorNote = Rc<RefCell<Option<String>>>;

/// The font in the size that was used last, with what is known about its glyphs
struct SizedFace {
    face: Face,
    size: i32,
    advances: HashMap<u32, Option<i32>>,
    glyphs: HashMap<u32, Option<Rc<Drawn>>>,
    /// In `glyphs`
    pixels: usize,
}

/// `GlyphRet`: the picture of a glyph
pub(super) struct Drawn {
    image: Image,
    width: i32,
    height: i32,
    pub advance: i32,
    offset: (i32, i32),
}

enum Image {
    Mask(AlphaMask),
    /// Emojis and the like, with a mask for texts of one color
    Colors(Bitmap, AlphaMask),
}

impl FileFont {
    fn open(file: &Arc<[u8]>, size: i32, error: ErrorNote) -> Option<Self> {
        Some(Self {
            size,
            face: RefCell::new(SizedFace {
                face: Face::open(file, size)?,
                size,
                advances: HashMap::new(),
                glyphs: HashMap::new(),
                pixels: 0,
            }),
            fallback: Cell::new(None),
            error,
        })
    }

    /// For a picture of the font outside of a game. `mincho` chooses the built-in font for what the
    /// file does not have.
    pub fn for_preview(file: Stream, size: i32, mincho: bool) -> Option<Rc<Self>> {
        let font = Self::open(&file.into_bytes().ok()?.into(), size, ErrorNote::default())?;
        font.fallback.set(Some(BuiltIn::new(None, mincho)));
        Some(Rc::new(font))
    }

    pub(super) fn fail(&self, message: fmt::Arguments) {
        let mut error = self.error.borrow_mut();
        error.get_or_insert_with(|| message.to_string());
    }

    pub(super) fn can_shape(&self) -> bool {
        self.face.borrow().face.can_shape()
    }

    /// `vShape`
    pub(super) fn shape(&self, text: &[u32], size: i32) -> Vec<Shaped> {
        let mut glyphs = self.at(size).face.shape(text);
        for glyph in glyphs.iter_mut().filter(|glyph| glyph.is_missing) {
            glyph.advance = self.width(glyph.code, size);
        }
        glyphs
    }

    /// `vApplyStyle`: the font in another size
    fn at(&self, size: i32) -> RefMut<'_, SizedFace> {
        let mut face = self.face.borrow_mut();
        if face.size != size {
            face.size = size;
            face.face.set_size(size);
            face.advances.clear();
            face.glyphs.clear();
            face.pixels = 0;
        }
        face
    }

    /// `vGetSize`: pixels that a character takes
    pub(super) fn width(&self, code: u32, size: i32) -> i32 {
        let mut face = self.at(size);
        let SizedFace { face, advances, .. } = &mut *face;
        let glyph = face.glyph_index(code);
        let advance = match glyph {
            0 => None,
            _ => *{ advances.entry(glyph) }.or_insert_with(|| {
                let advance = face.advance(glyph);
                if advance.is_none() && face.has_color() {
                    self.fail(format_args!("Broken color font for glyph {code:#x}"));
                }
                advance
            }),
        };
        advance.unwrap_or_else(|| self.fallback.get().map_or(0, |font| font.width(code)))
    }

    /// `FT_Get_Char_Index`
    pub(super) fn glyph_index(&self, code: u32, size: i32) -> u32 {
        self.at(size).face.glyph_index(code)
    }

    /// `vRenderShaped`. `None` for a damaged glyph.
    pub(super) fn glyph(&self, glyph: u32, size: i32) -> Option<Rc<Drawn>> {
        let mut face = self.at(size);
        if let Some(drawn) = face.glyphs.get(&glyph) {
            return drawn.clone();
        }
        let placed = face.face.render(glyph);
        if placed.is_none() && face.face.has_color() {
            self.fail(format_args!("Broken color font for glyph {glyph:#x}"));
        }
        let drawn = placed.and_then(Drawn::new).map(Rc::new);
        if face.pixels > KEPT_PIXELS {
            face.glyphs.clear();
            face.pixels = 0;
        }
        face.pixels += drawn
            .as_ref()
            .map_or(0, |drawn| drawn.width as usize * drawn.height as usize);
        face.glyphs.insert(glyph, drawn.clone());
        drawn
    }
}

impl Drawn {
    fn new(placed: Placed) -> Option<Self> {
        let Placed {
            glyph,
            advance,
            offset,
        } = placed;
        let (width, height) = (glyph.width, glyph.height);
        if width as usize * height as usize > MAX_PIXELS {
            return None;
        }
        let image = match glyph.pixels {
            Pixels::Mask(pixels) => {
                let mut mask = AlphaMask::new(width, height);
                mask.alpha_mut().copy_from_slice(&pixels);
                Image::Mask(mask)
            }
            Pixels::Color(pixels) => {
                let mut image = Bitmap::new(width, height, true)?;
                let pixels = pixels.as_chunks::<4>().0;
                for (to, from) in image.pixels_mut().iter_mut().zip(pixels) {
                    *to = u32::from_le_bytes(*from);
                }
                let mask = AlphaMask::from_bitmap(&image);
                Image::Colors(image, mask)
            }
        };
        Some(Self {
            image,
            width,
            height,
            advance,
            offset,
        })
    }

    /// `RenderImpl`. With a color of the system graphic there is a shadow one pixel to the right
    /// and below. False for a glyph without pixels, which then takes no place either. The error
    /// is a size that no image can have.
    ///
    /// Sic: a text in one color ignores the baseline, all glyphs begin at the top.
    pub fn draw(
        &self,
        dest: &mut Bitmap,
        (x, y): (i32, i32),
        ink: Ink,
        style: &Style,
    ) -> Result<bool, (i32, i32)> {
        let rect = Rect::new(x, y, self.width, self.height);
        let (system, color) = match ink {
            Ink::System(system, color) => (system, color),
            Ink::Color(color) => {
                let (Image::Mask(mask) | Image::Colors(_, mask)) = &self.image;
                dest.masked_fill(&rect, mask, (0, 0), color);
                return Ok(true);
            }
        };
        if self.width == 0 {
            return Ok(false);
        }
        let (left, top) = self.offset;
        let rect = Rect {
            x: x.wrapping_add(left),
            y: y.wrapping_sub(top),
            ..rect
        };
        // How far the glyph goes below the top of the line. The colors of the system graphic are
        // squares of 16 pixels, `draw_large` makes them larger
        let bottom = self.height.wrapping_sub(top);
        let large = (style.size.wrapping_mul(2), style.size);
        // Sic: an image without any width can have every height.
        if bottom > 16 && large.0 != 0 && (large.0 < 0 || large.1 < 0) {
            return Err(large);
        }
        let mask = match &self.image {
            Image::Mask(mask) => mask,
            Image::Colors(image, _) => {
                dest.blit(rect.x, rect.y, image, &image.rect(), Opacity::OPAQUE);
                return Ok(true);
            }
        };
        if bottom > 16 {
            self.draw_large(dest, &rect, mask, (system, color), style);
            return Ok(true);
        }
        let from = if color == system_color::SHADOW {
            font::SHADOW
        } else {
            if style.draw_shadow {
                let below = Rect {
                    x: rect.x.wrapping_add(1),
                    y: rect.y.wrapping_add(1),
                    ..rect
                };
                dest.masked_blit(&below, mask, (0, 0), system, font::SHADOW);
            }
            let (column, row) = font::color_place(color);
            (column, row.wrapping_sub(top))
        };
        if style.draw_gradient {
            // A little higher for a glyph that would leave its color at the bottom
            let from = (from.0, from.1.wrapping_sub((bottom - HEIGHT).max(0)));
            dest.masked_blit(&rect, mask, (0, 0), system, from);
        } else {
            self.draw_plain(dest, &rect, mask, system, from);
        }
        Ok(true)
    }

    /// `RenderImpl` for glyphs that do not fit into a color: the shadow and the color are made
    /// larger, side by side in one image.
    fn draw_large(
        &self,
        dest: &mut Bitmap,
        rect: &Rect,
        mask: &AlphaMask,
        (system, color): (&Bitmap, i32),
        style: &Style,
    ) {
        let size = style.size;
        let Some(mut large) = Bitmap::new(size.saturating_mul(2), size, false) else {
            return;
        };
        let mut enlarge = |x: i32, y: i32, to: i32| {
            let zoom = f64::from(size) / 16.0;
            let from = Rect::new(x, y, 16, 16);
            large.zoom_opacity_blit(
                (to, 0),
                (0, 0),
                system,
                &from,
                (zoom, zoom),
                Opacity::OPAQUE,
            );
        };
        let is_shadow = color == system_color::SHADOW;
        if !is_shadow && style.draw_shadow {
            enlarge(16, 32, 0);
        }
        enlarge(
            color % 10 * 16,
            (color / 10).wrapping_mul(16).wrapping_add(48),
            size,
        );
        let mut from = (0, 0);
        if !is_shadow {
            if style.draw_shadow {
                let below = Rect {
                    x: rect.x.wrapping_add(1),
                    y: rect.y.wrapping_add(1),
                    ..*rect
                };
                dest.masked_blit(&below, mask, (0, 0), &large, (0, 0));
            }
            from = (size, self.offset.1.wrapping_neg());
        }
        if style.draw_gradient {
            dest.masked_blit(rect, mask, (0, 0), &large, from);
        } else {
            // Sic: with the place in the large image
            self.draw_plain(dest, rect, mask, system, from);
        }
    }

    /// In the color of one pixel of the system graphic
    fn draw_plain(
        &self,
        dest: &mut Bitmap,
        rect: &Rect,
        mask: &AlphaMask,
        system: &Bitmap,
        from: (i32, i32),
    ) {
        let color = system.color_at(from.0, from.1);
        if let Some(image) = Bitmap::with_color(self.width, self.height, color) {
            dest.masked_blit(rect, mask, (0, 0), &image, (0, 0));
        }
    }
}

/// The opened fonts, and those that the game uses instead of the built-in ones
#[derive(Default)]
pub struct FontFiles {
    /// `default_gothic` and `default_mincho`
    chosen: [Option<Rc<FileFont>>; 2],
    /// `ft_cache`, the last one used at the end
    kept: Vec<Kept>,
    error: ErrorNote,
}

struct Kept {
    /// Path, size, bold and italic
    key: (String, i32, bool, bool),
    bytes: Arc<[u8]>,
    font: Rc<FileFont>,
    last_access: i32,
    /// The original has thrown it away.
    is_forgotten: bool,
}

impl FontFiles {
    /// `Font::Default`, `None` for the built-in one
    pub(super) fn chosen(&self, mincho: bool) -> Option<&Rc<FileFont>> {
        self.chosen[usize::from(mincho)].as_ref()
    }

    /// `Font::SetDefault`
    fn choose(&mut self, font: Option<Rc<FileFont>>, built_in: BuiltIn) {
        if let Some(font) = &font {
            font.fallback.set(Some(built_in));
        }
        self.chosen[usize::from(built_in.mincho)] = font;
    }

    /// The built-in fonts behind those that are in use, see [`BuiltIn::follow_language`]
    fn follow_language(&self, page: Option<u32>) {
        for font in self.kept.iter().map(|kept| &kept.font) {
            font.fallback.set(font.fallback.get().map(|mut built_in| {
                built_in.follow_language(page);
                built_in
            }));
        }
    }

    /// `FreeFontMemory`, before each font that is opened. A font that comes back later is a new one:
    /// it has no built-in font behind it, which only [`choose`](Self::choose) gives to one. Here a
    /// few stay, because they can be large, but without the built-in font.
    ///
    /// If there are too many, the original begins anywhere (`std::unordered_map`), and this with the
    /// one that was not used for the longest time.
    fn forget_unused(&mut self, now: i32) {
        let mut known = self.kept.iter().filter(|kept| !kept.is_forgotten).count();
        for kept in self.kept.iter_mut().filter(|kept| !kept.is_forgotten) {
            let keep_time = match known {
                TOO_MANY.. => KEEP_TIME_FULL,
                _ => KEEP_TIME,
            };
            let is_used = Rc::strong_count(&kept.font) > 1;
            if !is_used && now.wrapping_sub(kept.last_access) > keep_time {
                kept.font.fallback.set(None);
                kept.is_forgotten = true;
                known -= 1;
            }
        }
        let mut surplus = (self.kept.len() - known).saturating_sub(KEPT_FONTS);
        self.kept.retain(|kept| {
            let is_surplus = surplus > 0 && kept.is_forgotten;
            surplus -= usize::from(is_surplus);
            !is_surplus
        });
    }

    /// `Font::CreateFtFont`: opens a file that was found as `path`. The files do not contain bold
    /// or italic glyphs, so these only make another copy of the font. `now` is [`Game::time`].
    pub(super) fn open(
        &mut self,
        now: i32,
        (path, file): (String, Stream),
        size: i32,
        bold: bool,
        italic: bool,
    ) -> Option<Rc<FileFont>> {
        self.forget_unused(now);
        let key = (path, size, bold, italic);
        if let Some(at) = self.kept.iter().position(|kept| kept.key == key) {
            let kept = self.kept.remove(at);
            let font = kept.font.clone();
            self.kept.push(Kept {
                last_access: now,
                is_forgotten: false,
                ..kept
            });
            return Some(font);
        }
        let same_file = self.kept.iter().find(|kept| kept.key.0 == key.0);
        let bytes = match same_file {
            Some(kept) => kept.bytes.clone(),
            None => file.into_bytes().ok()?.into(),
        };
        let font = Rc::new(FileFont::open(&bytes, size, self.error.clone())?);
        self.kept.push(Kept {
            key,
            bytes,
            font: font.clone(),
            last_access: now,
            is_forgotten: false,
        });
        Some(font)
    }
}

/// Ends the game after the frame if a glyph could not be measured or drawn. True if so.
pub fn tell_error(game: &mut Game) -> bool {
    let error = game.env.fonts.files.borrow().error.take();
    if let Some(message) = &error {
        game.error(format_args!("{message}"));
    }
    error.is_some()
}

/// `Font::ResetDefault`: the fonts of the settings
pub fn reset(game: &mut Game) {
    let PlayerSettings {
        font1,
        font1_size,
        font2,
        font2_size,
        ..
    } = &game.player_settings;
    let mut files = game.env.fonts.files.borrow_mut();
    files.follow_language(game.env.code_page());
    let of_settings = [(font1, *font1_size, false), (font2, *font2_size, true)];
    for (path, size, mincho) in of_settings {
        let mut font = None;
        if !path.is_empty() {
            let (top, name) = game.audio.soundfonts.storages.locate(path);
            let file = top.open_exact(&name).ok();
            let file = file.map(|file| (path.clone(), file));
            font = file.and_then(|file| files.open(game.time, file, size, false, false));
        }
        files.choose(font, BuiltIn::new(game.env.code_page(), mincho));
    }
}

/// `Player::LoadFonts`: those in the folder of the game are better than those of the settings.
pub fn load(game: &mut Game) {
    reset(game);
    let mut files = game.env.fonts.files.borrow_mut();
    for (name, mincho) in [("Font", false), ("Font2", true)] {
        let Ok(file) = game.files.open_font_with_name(name) else {
            continue;
        };
        if let Some(font) = files.open(game.time, file, HEIGHT, false, false) {
            files.choose(Some(font), BuiltIn::new(game.env.code_page(), mincho));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font with one glyph
    const SMALL: &str = "STARTFONT 2.1\nFONT small\nSIZE 12 75 75\nFONTBOUNDINGBOX 8 12 0 0\n\
        STARTPROPERTIES 2\nFONT_ASCENT 12\nFONT_DESCENT 0\nENDPROPERTIES\nCHARS 1\n\
        STARTCHAR A\nENCODING 65\nSWIDTH 500 0\nDWIDTH 8 0\nBBX 8 2 0 0\nBITMAP\nFF\n81\n\
        ENDCHAR\nENDFONT\n";

    fn open(files: &mut FontFiles, now: i32, size: i32) -> Rc<FileFont> {
        let file = Stream::Memory(std::io::Cursor::new(SMALL.into()));
        let font = files.open(now, ("small.bdf".into(), file), size, false, false);
        font.expect("a font")
    }

    /// Text pictures with many fonts can disappear at the same time.
    #[test]
    fn only_a_few_unused_fonts_are_kept() {
        let mut files = FontFiles::default();
        let used: Vec<_> = (1..=20).map(|size| open(&mut files, 0, size)).collect();
        assert_eq!(files.kept.len(), 20);
        let last = used[19].clone();
        drop(used);
        open(&mut files, KEEP_TIME_FULL, 29);
        assert_eq!(files.kept.len(), 21);
        let new = open(&mut files, KEEP_TIME_FULL + 1, 30);
        let sizes: Vec<_> = files.kept.iter().map(|kept| kept.key.1).collect();
        // Those that were used last, and the one that is still in use
        assert_eq!(sizes, [15, 16, 17, 18, 19, 20, 29, 30]);
        assert!(Rc::ptr_eq(&last, &open(&mut files, 1000, 20)));
        assert!(Rc::ptr_eq(&new, &open(&mut files, 1000, 30)));
    }

    /// The font of the game before the player chose a language with the built-in ones
    #[test]
    fn an_unused_font_loses_the_one_behind_it() {
        let mut files = FontFiles::default();
        let font = open(&mut files, 0, 12);
        let built_in = BuiltIn::new(None, false);
        files.choose(Some(font), built_in);
        let width = |files: &mut FontFiles, now| open(files, now, 12).width('b' as u32, 12);
        assert_eq!(width(&mut files, 1000), 6);
        files.choose(None, built_in);
        assert_eq!(width(&mut files, 1000 + KEEP_TIME), 6);
        assert_eq!(width(&mut files, 1001 + 2 * KEEP_TIME), 0);
    }

    #[test]
    fn a_file_that_is_too_large_is_no_font() {
        let path = std::env::temp_dir().join(format!("large_font_{}", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(1 << 40).unwrap();
        let file = Stream::File(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
        let font = FontFiles::default().open(0, ("large".into(), file), 12, false, false);
        std::fs::remove_file(&path).unwrap();
        assert!(font.is_none());
    }
}
