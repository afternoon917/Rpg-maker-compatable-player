//! Images of the game: `src/cache.cpp`.
//!
//! Everything that draws gets its images here, also when it only wants the size. An image that
//! is missing or damaged is replaced, with a warning that the player sees on the screen; so
//! each question has to come at the same moment as in the original.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::{Rc, Weak};

use crate::engine::game::Game;
use crate::engine::{dynrpg, output};
use crate::files::path;
use crate::gfx::bitmap::{Bitmap, Flags};
use crate::gfx::color::{Color, Tone};
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

/// `CACHE_DEFAULT_BITMAP`: the name of the replacement itself
pub const DEFAULT_BITMAP: &str = "\x01";

/// The system graphic for games without one (`default_graphics.h`)
pub static SYSTEM_PNG: &[u8] = include_bytes!("../font/system.png");

/// Microseconds of one frame
const FRAME_TIME: u64 = 16_666;
/// How long an image stays that nothing uses, in microseconds
const KEEP_TIME: u64 = 3_000_000;
/// The same when there are too many
const KEEP_TIME_FULL: u64 = 50_000;
/// Bytes from which on there are too many
const LIMIT: usize = 10 << 20;

/// Folder of an image and what the original expects of it (`Material` and `Spec`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Material {
    Backdrop,
    Battle,
    Charset,
    Chipset,
    Faceset,
    GameOver,
    Monster,
    Panorama,
    Picture,
    System,
    Title,
    System2,
    Battle2,
    BattleCharset,
    BattleWeapon,
    Frame,
    /// Of a plugin of the DynRPG patch, anywhere in the folder of the game
    DynRpgAsset,
}

struct Spec {
    folder: &'static str,
    /// The first color of the palette is transparent
    transparent: bool,
    min: (i32, i32),
    max: (i32, i32),
    /// Another size is noted
    check_size: bool,
    /// Else a missing image is empty, and nobody is told
    warn_missing: bool,
}

const fn spec(
    folder: &'static str,
    transparent: bool,
    min: (i32, i32),
    max: (i32, i32),
    check_size: bool,
    warn_missing: bool,
) -> Spec {
    Spec {
        folder,
        transparent,
        min,
        max,
        check_size,
        warn_missing,
    }
}

impl Material {
    #[rustfmt::skip]
    fn spec(self) -> Spec {
        match self {
            Self::Backdrop => spec("Backdrop", false, (320, 160), (320, 240), true, true),
            Self::Battle => spec("Battle", true, (96, 96), (480, 480), true, true),
            Self::Charset => spec("CharSet", true, (288, 256), (288, 256), true, true),
            Self::Chipset => spec("ChipSet", true, (480, 256), (480, 256), true, true),
            Self::Faceset => spec("FaceSet", true, (192, 192), (192, 192), true, true),
            Self::GameOver => spec("GameOver", false, (320, 240), (320, 240), true, true),
            Self::Monster => spec("Monster", true, (16, 16), (320, 160), false, false),
            Self::Panorama => spec("Panorama", false, (80, 80), (640, 480), false, true),
            Self::Picture => spec("Picture", true, (1, 1), (640, 480), false, true),
            Self::System => spec("System", true, (160, 80), (160, 80), true, true),
            Self::Title => spec("Title", false, (320, 240), (320, 240), true, true),
            Self::System2 => spec("System2", true, (80, 96), (80, 96), true, true),
            Self::Battle2 => spec("Battle2", true, (640, 640), (640, 640), true, true),
            Self::BattleCharset => spec("BattleCharSet", true, (144, 384), (144, 384), true, false),
            Self::BattleWeapon => spec("BattleWeapon", true, (192, 512), (192, 512), true, false),
            Self::Frame => spec("Frame", true, (320, 240), (320, 240), true, true),
            Self::DynRpgAsset => spec("", true, (1, 1), (640, 480), false, true),
        }
    }

    /// `LoadDummyBitmap`: a chessboard, or the built-in system graphic.
    fn replacement(self) -> Option<Bitmap> {
        if self == Self::System {
            let flags = Flags {
                system: true,
                read_only: true,
                ..Default::default()
            };
            return Bitmap::from_file(SYSTEM_PNG, "", true, flags);
        }
        if self == Self::DynRpgAsset {
            return Bitmap::new(1, 1, true);
        }
        const SQUARE: i32 = 16;
        const COLORS: [Color; 2] = [
            Color::new(255, 255, 255, 255),
            Color::new(128, 128, 128, 255),
        ];
        let (width, height) = self.spec().max;
        let mut bitmap = Bitmap::new(width, height, false)?;
        for x in 0..width / SQUARE {
            for y in 0..height / SQUARE {
                let square = Rect::new(x * SQUARE, y * SQUARE, SQUARE, SQUARE);
                bitmap.fill_rect(&square, COLORS[(x + y) as usize % 2]);
            }
        }
        Some(bitmap)
    }
}

/// How an image was loaded. The same file is kept once for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Kind {
    material: Material,
    transparent: bool,
    keep_system_background: bool,
}

struct Item {
    bitmap: Rc<Bitmap>,
    last_access: u64,
}

/// What an image with the effects of a sprite was made of
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct EffectKey {
    /// The ID of the image, or its address if it has none
    id: String,
    transparent: bool,
    rect: [i32; 4],
    flip: (bool, bool),
    tone: [i32; 4],
    blend: u32,
}

/// The images of a game, `game.images`. Drawing only has `&Game`, so the lists are in a
/// `RefCell`; it is never borrowed while other code runs.
pub struct Cache {
    lists: RefCell<Lists>,
    /// Stands for the system graphic of a game without one (`SysBlack`)
    black: Rc<Bitmap>,
    /// `system_name` and `system2_name`, empty for none
    system_name: String,
    system2_name: String,
    /// Time of the frame in microseconds
    time: u64,
    /// Paths of all files that [`Cache::request`] knows
    requested: BTreeSet<String>,
}

#[derive(Default)]
struct Lists {
    /// The order decides what is freed first when there are too many. That of the original
    /// depends on its library; here it only has to be the same in every run.
    images: BTreeMap<Kind, BTreeMap<String, Item>>,
    /// Bytes of all `images`
    size: usize,
    /// By chipset and number of the tile
    tiles: HashMap<(String, i32), Weak<Bitmap>>,
    effects: HashMap<EffectKey, Weak<Bitmap>>,
}

impl Default for Cache {
    fn default() -> Self {
        let black = Bitmap::needed(160, 80, false);
        Self {
            lists: RefCell::default(),
            black: Rc::new(black),
            system_name: String::new(),
            system2_name: String::new(),
            time: 0,
            requested: BTreeSet::new(),
        }
    }
}

impl Cache {
    /// Called once in each frame.
    pub fn next_frame(&mut self) {
        self.time += FRAME_TIME;
    }

    pub fn set_system_name(&mut self, name: String) {
        self.system_name = name;
    }

    pub fn set_system2_name(&mut self, name: String) {
        self.system2_name = name;
    }

    /// `Clear`: files can have changed.
    pub fn clear(&mut self) {
        self.lists = RefCell::default();
    }

    /// `Invalidate`: files in this folder can have changed. The original compares the beginning
    /// of its keys, `folder:name:...`, and does not subtract the bytes of what it forgets.
    pub fn invalidate(&mut self, section: &str) {
        for (kind, images) in &mut self.lists.get_mut().images {
            let folder = kind.material.spec().folder;
            if folder.starts_with(section) {
                images.clear();
            } else if let Some(name) =
                { section.strip_prefix(folder) }.and_then(|section| section.strip_prefix(':'))
            {
                images.retain(|other, _| !format!("{other}:").starts_with(name));
            }
        }
    }

    /// `AsyncHandler::RequestFile`: whether this file was asked for before. The files are here
    /// at once, but an event still waits for a frame after the first request for something that
    /// a text picture needs.
    pub fn request(&mut self, folder: &str, name: &str) -> bool {
        !self.requested.insert(path::join(folder, name))
    }

    /// `AsyncHandler::ClearRequests`
    pub fn forget_requests(&mut self) {
        self.requested.clear();
    }

    /// `ClearAll`
    pub fn clear_all(&mut self) {
        self.clear();
        self.system_name.clear();
        self.system2_name.clear();
    }

    /// `SysBlack`
    pub fn black(&self) -> Rc<Bitmap> {
        self.black.clone()
    }

    fn find(&self, kind: Kind, name: &str) -> Option<Rc<Bitmap>> {
        let mut lists = self.lists.borrow_mut();
        let item = lists.images.get_mut(&kind)?.get_mut(name)?;
        item.last_access = self.time;
        Some(item.bitmap.clone())
    }

    fn add(&self, kind: Kind, name: &str, bitmap: Rc<Bitmap>) {
        let mut lists = self.lists.borrow_mut();
        lists.size += bytes_of(&bitmap);
        let item = Item {
            bitmap,
            last_access: self.time,
        };
        let images = lists.images.entry(kind).or_default();
        images.insert(name.to_owned(), item);
    }

    /// `FreeBitmapMemory`, before each file that is read. A picture that is missing gets its
    /// warning again after it was forgotten here.
    fn free_unused(&self) {
        let mut lists = self.lists.borrow_mut();
        let Lists { images, size, .. } = &mut *lists;
        for items in images.values_mut() {
            items.retain(|_, item| {
                let keep_time = if *size > LIMIT {
                    KEEP_TIME_FULL
                } else {
                    KEEP_TIME
                };
                let is_used = Rc::strong_count(&item.bitmap) > 1;
                let keep = is_used || self.time - item.last_access <= keep_time;
                if !keep {
                    *size -= bytes_of(&item.bitmap);
                }
                keep
            });
        }
    }
}

/// `GetSize`
fn bytes_of(bitmap: &Bitmap) -> usize {
    std::mem::size_of_val(bitmap.pixels())
}

/// `LoadBitmap`
fn load(
    game: &Game,
    material: Material,
    name: &str,
    transparent: bool,
    flags: Flags,
) -> Rc<Bitmap> {
    let cache = &game.images;
    let kind = Kind {
        material,
        transparent,
        keep_system_background: flags.keep_system_background,
    };
    let bitmap = cache.find(kind, name).unwrap_or_else(|| {
        let bitmap = match name {
            DEFAULT_BITMAP => None,
            _ => read(game, material, name, transparent, flags),
        };
        // Only a size of 0 has no image, and there is none here
        let bitmap = bitmap.or_else(|| material.replacement());
        let bitmap = bitmap.map_or_else(|| cache.black(), Rc::new);
        cache.add(kind, name, bitmap.clone());
        bitmap
    });
    check_size(game, material, name, &bitmap);
    bitmap
}

/// Reads an image from its file. `None` if it has to be replaced.
fn read(
    game: &Game,
    material: Material,
    name: &str,
    transparent: bool,
    flags: Flags,
) -> Option<Bitmap> {
    let spec = material.spec();
    let folder = spec.folder;
    let file = game.files.open_image_with_name(folder, name);
    game.images.free_unused();
    let Ok((id, file)) = file else {
        let message = format_args!("Image not found: {folder}/{name}");
        if spec.warn_missing {
            output::warning(message);
            return None;
        }
        output::debug(message);
        return Bitmap::new(spec.min.0, spec.min.1, true);
    };
    let bytes = file.into_bytes().unwrap_or_default();
    let flags = Flags {
        chipset: material == Material::Chipset,
        system: material == Material::System,
        read_only: true,
        ..flags
    };
    let Some(bitmap) = Bitmap::from_file(&bytes, &id, transparent, flags) else {
        output::warning(format_args!("Invalid image: {folder}/{name}"));
        return None;
    };
    // A translation allows them for all images, not only for its own
    let allows_colors = game.env.has_easyrpg_extensions()
        || game.env.is_patch_maniac()
        || game.env.language.is_some();
    if bitmap.original_bpp() > 8 && !allows_colors {
        output::warning(format_args!(
            "Image {folder}/{name} has a bit depth of {} that is not supported by RPG_RT. Enable \
             EasyRPG Extensions or Maniac Patch to load such images.",
            bitmap.original_bpp()
        ));
        return None;
    }
    Some(bitmap)
}

fn check_size(game: &Game, material: Material, name: &str, bitmap: &Bitmap) {
    let Spec {
        folder,
        mut min,
        mut max,
        check_size,
        ..
    } = material.spec();
    if !check_size {
        return;
    }
    if material == Material::Backdrop {
        max.1 = if game.env.is_rpg2k() { 160 } else { 240 };
        min.1 = max.1;
    }
    let allows_all = match material {
        Material::Charset => name.starts_with('$') && game.env.has_easyrpg_extensions(),
        Material::System => game.env.is_patch_maniac(),
        _ => false,
    };
    let (width, height) = (bitmap.width(), bitmap.height());
    let is_valid = (min.0..=max.0).contains(&width) && (min.1..=max.1).contains(&height);
    if !is_valid && !allows_all {
        output::debug(format_args!(
            "Image size out of bounds: {folder}/{name} ({}x{} < {width}x{height} < {}x{})",
            min.0, min.1, max.0, max.1
        ));
    }
}

/// With the defaults of the folder
fn load_default(game: &Game, material: Material, name: &str) -> Rc<Bitmap> {
    let transparent = material.spec().transparent;
    load(game, material, name, transparent, Flags::default())
}

pub fn backdrop(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::Backdrop, name)
}

pub fn battle(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::Battle, name)
}

pub fn battle2(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::Battle2, name)
}

pub fn battle_charset(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::BattleCharset, name)
}

pub fn battle_weapon(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::BattleWeapon, name)
}

pub fn charset(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::Charset, name)
}

pub fn chipset(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::Chipset, name)
}

/// `DynRpgAsset`: `name` is a path from the folder of the game, with or without extension. An
/// image that is missing is empty.
pub fn dynrpg_asset(game: &Game, name: &str, transparent: bool) -> Rc<Bitmap> {
    let name = dynrpg::strip_image_extension(name);
    load(
        game,
        Material::DynRpgAsset,
        name,
        transparent,
        Flags::default(),
    )
}

pub fn faceset(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::Faceset, name)
}

pub fn frame(game: &Game, name: &str, transparent: bool) -> Rc<Bitmap> {
    load(game, Material::Frame, name, transparent, Flags::default())
}

pub fn game_over(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::GameOver, name)
}

pub fn monster(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::Monster, name)
}

pub fn panorama(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::Panorama, name)
}

pub fn picture(game: &Game, name: &str, transparent: bool) -> Rc<Bitmap> {
    load(game, Material::Picture, name, transparent, Flags::default())
}

pub fn title(game: &Game, name: &str) -> Rc<Bitmap> {
    load_default(game, Material::Title, name)
}

/// `System(bg_preserve_transparent_color)`: the system graphic of the game now, `None` without
/// one. With `keep_background`, and always for RPG Maker 2000, the transparent color of the
/// background of windows is visible behind it.
pub fn system(game: &Game, keep_background: bool) -> Option<Rc<Bitmap>> {
    let name = &game.images.system_name;
    (!name.is_empty()).then(|| system_with_name(game, name, keep_background))
}

/// `System(file, bg_preserve_transparent_color)`: any system graphic
pub fn system_with_name(game: &Game, name: &str, keep_background: bool) -> Rc<Bitmap> {
    let flags = Flags {
        keep_system_background: keep_background || game.env.is_rpg2k(),
        ..Default::default()
    };
    load(game, Material::System, name, true, flags)
}

/// `SystemOrBlack`
pub fn system_or_black(game: &Game, keep_background: bool) -> Rc<Bitmap> {
    system(game, keep_background).unwrap_or_else(|| game.images.black())
}

/// `System2`: symbols of battles, `None` without them.
pub fn system2(game: &Game) -> Option<Rc<Bitmap>> {
    let name = &game.images.system2_name;
    (!name.is_empty()).then(|| load_default(game, Material::System2, name))
}

/// `Tile`: a tile of the upper layer, for events that look like one.
pub fn tile(game: &Game, chipset_name: &str, tile_id: i32) -> Rc<Bitmap> {
    const SIZE: i32 = 16;
    let key = (chipset_name.to_owned(), tile_id);
    let known = game.images.lists.borrow().tiles.get(&key).cloned();
    if let Some(bitmap) = known.and_then(|bitmap| bitmap.upgrade()) {
        return bitmap;
    }
    let chipset = chipset(game, chipset_name);
    let (x, y, index) = match tile_id {
        1..48 => (288, 128, tile_id),
        48..96 => (384, 0, tile_id - 48),
        96..144 => (384, 128, tile_id - 96),
        // The empty tile
        _ => (288, 128, 0),
    };
    let rect = Rect::new(x + index % 6 * SIZE, y + index / 6 * SIZE, SIZE, SIZE);
    let mut bitmap = Bitmap::needed(SIZE, SIZE, true);
    bitmap.blit(0, 0, &chipset, &rect, Opacity::OPAQUE);
    bitmap.set_id(format!("{}/{tile_id}", chipset.id()));
    let bitmap = Rc::new(bitmap);
    let tiles = &mut game.images.lists.borrow_mut().tiles;
    remove_dead(tiles);
    tiles.insert(key, Rc::downgrade(&bitmap));
    bitmap
}

/// `SpriteEffect`: the part `rect` of an image with other colors, a color over it (its alpha
/// says how much) and turned around. `None` if nothing of this is asked for or nothing is
/// left. `is_changed` tells that the image is another one than before under the same name.
pub fn sprite_effect(
    game: &Game,
    bitmap: &Rc<Bitmap>,
    rect: &Rect,
    flip: (bool, bool),
    tone: Tone,
    blend: Color,
    is_changed: bool,
) -> Option<Rc<Bitmap>> {
    let key = EffectKey {
        id: match bitmap.id() {
            "" => format!("{:p}", Rc::as_ptr(bitmap)),
            id => id.to_owned(),
        },
        transparent: bitmap.is_transparent(),
        rect: [rect.x, rect.y, rect.width, rect.height],
        flip,
        tone: [tone.red, tone.green, tone.blue, tone.gray],
        blend: blend.to_argb(),
    };
    if !is_changed {
        let known = game.images.lists.borrow().effects.get(&key).cloned();
        if let Some(bitmap) = known.and_then(|bitmap| bitmap.upgrade()) {
            return Some(bitmap);
        }
    }
    let has_tone = tone != Tone::default();
    let has_blend = blend != Color::default();
    let mut result = Bitmap::new(rect.width, rect.height, true)?;
    if has_tone {
        result.tone_blit(0, 0, bitmap, rect, tone, Opacity::OPAQUE);
    }
    match (has_blend, has_tone) {
        (false, _) => {}
        (true, true) => result.blend(blend),
        (true, false) => result.blend_blit(0, 0, bitmap, rect, blend, Opacity::OPAQUE),
    }
    match flip {
        (false, false) if !has_tone && !has_blend => return None,
        (false, false) => {}
        (x, y) if has_tone || has_blend => result.flip(x, y),
        (x, y) => result.flip_blit(0, 0, bitmap, rect, x, y, Opacity::OPAQUE),
    }
    let result = Rc::new(result);
    let effects = &mut game.images.lists.borrow_mut().effects;
    remove_dead(effects);
    effects.insert(key, Rc::downgrade(&result));
    Some(result)
}

/// The original lets the list grow until the title. Here it loses what nobody has any more,
/// each time when it would need more memory.
fn remove_dead<K: Eq + std::hash::Hash>(list: &mut HashMap<K, Weak<Bitmap>>) {
    if list.len() == list.capacity() {
        list.retain(|_, bitmap| bitmap.strong_count() > 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::output::{Level, take_messages};
    use crate::engine::testing::{Image, TestFolder, game};
    use crate::files::{GameFiles, View};

    const PALETTE: [[u8; 3]; 3] = [[255, 0, 255], [200, 40, 10], [10, 220, 60]];

    fn game_with_files(name: &str, files: &[(&str, Vec<u8>)]) -> (TestFolder, Game) {
        let folder = TestFolder::new(name);
        for (path, bytes) in files {
            let path = folder.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let mut game = game(vec![]);
        let view = View::disk(None).enter(folder.0.to_str().unwrap()).unwrap();
        game.files = GameFiles::new(view);
        take_messages();
        (folder, game)
    }

    fn warnings() -> Vec<String> {
        let messages = take_messages().into_iter();
        let warnings = messages.filter(|message| message.level == Level::Warning);
        warnings.map(|message| message.text).collect()
    }

    fn next_frames(game: &mut Game, count: usize) {
        (0..count).for_each(|_| game.images.next_frame());
    }

    #[test]
    fn too_many_images_are_forgotten_in_order() {
        const NAMES: [&str; 8] = ["f", "b", "h", "a", "d", "g", "c", "e"];
        let kind = Kind {
            material: Material::Picture,
            transparent: true,
            keep_system_background: false,
        };
        let mut cache = Cache::default();
        for name in NAMES {
            // 2 MiB each
            let bitmap = Bitmap::new(512, 1024, true).unwrap();
            cache.add(kind, name, Rc::new(bitmap));
        }
        cache.time += KEEP_TIME_FULL + 1;
        cache.free_unused();
        let left = NAMES.map(|name| cache.find(kind, name).is_some());
        let expected = NAMES.map(|name| name > "c");
        assert_eq!(left, expected);
    }

    /// The game goes on without them, also when no image can be made any more.
    #[test]
    fn no_room_for_images() {
        let game = game(vec![]);
        let full: Vec<_> = std::iter::from_fn(|| Bitmap::new(256, 512, true)).collect();
        assert!(full.len() > 1000);
        assert_eq!(tile(&game, "", 1).width(), 16);
        assert_eq!(tile(&game, "Basis", 60).width(), 16);
        assert!(charset(&game, "Hero").width() > 0);
        assert!(system_or_black(&game, true).width() > 0);
    }

    #[test]
    fn a_missing_image_warns_again_after_three_seconds() {
        let (_folder, mut game) = game_with_files("cache-missing", &[]);
        let warning = ["Image not found: CharSet/no"];
        let bitmap = charset(&game, "no");
        assert_eq!((bitmap.width(), bitmap.height()), (288, 256));
        assert_ne!(bitmap.pixels()[0], bitmap.pixels()[16]);
        assert_eq!(bitmap.pixels()[0], bitmap.pixels()[16 * 288 + 16]);
        assert_eq!(warnings(), warning);
        drop(bitmap);
        // Only loading another file looks for what is old
        next_frames(&mut game, 180);
        charset(&game, "other");
        warnings();
        charset(&game, "no");
        assert!(warnings().is_empty());
        next_frames(&mut game, 181);
        charset(&game, "third");
        warnings();
        charset(&game, "no");
        assert_eq!(warnings(), warning);
    }

    #[test]
    fn an_image_in_use_stays() {
        let (_folder, mut game) = game_with_files("cache-used", &[]);
        let bitmap = panorama(&game, "no");
        next_frames(&mut game, 1000);
        panorama(&game, "other");
        warnings();
        assert!(Rc::ptr_eq(&bitmap, &panorama(&game, "no")));
        assert!(warnings().is_empty());
    }

    #[test]
    fn replacements() {
        let files = [("Picture/bad.xyz", b"XYZ1 and no more".to_vec())];
        let (_folder, mut game) = game_with_files("cache-replaced", &files);
        assert_eq!(picture(&game, "bad", true).width(), 640);
        assert_eq!(warnings().last().unwrap(), "Invalid image: Picture/bad");
        // Images of plugins are empty then, instead of a board over the whole screen
        assert_eq!(dynrpg_asset(&game, "Picture\\bad.xyz", true).width(), 1);
        assert_eq!(dynrpg_asset(&game, "no.PNG", true).pixels(), [0]);
        let warning = ["Invalid image: /Picture\\bad", "Image not found: /no"];
        assert_eq!(warnings()[1..], warning);
        // Nobody misses a monster: it is empty
        let bitmap = monster(&game, "no");
        assert_eq!((bitmap.width(), bitmap.height()), (16, 16));
        assert!(bitmap.pixels().iter().all(|&pixel| pixel == 0));
        assert!(warnings().is_empty());
        // No name, and a name without a file
        assert!(system(&game, false).is_none());
        assert!(Rc::ptr_eq(
            &system_or_black(&game, false),
            &game.images.black()
        ));
        game.images.set_system_name("no".into());
        let bitmap = system(&game, false).unwrap();
        assert_eq!((bitmap.width(), bitmap.height()), (160, 80));
        assert!(bitmap.pixels().iter().any(|&pixel| pixel & 0xFF_FFFF != 0));
        assert_eq!(warnings(), ["Image not found: System/no"]);
    }

    #[test]
    fn tiles_of_events() {
        // Each tile has another color than those next to it
        let color = |x: usize, y: usize| 1 + (x / 16 + y / 16) % 2;
        let image = Image::new(480, 256, &PALETTE, color).png();
        let (_folder, game) = game_with_files("cache-tiles", &[("ChipSet/a.png", image)]);
        let chipset = chipset(&game, "a");
        let pixel = |x: usize, y: usize| chipset.pixels()[y * 480 + x];
        for (id, x, y) in [
            (0, 288, 128),
            (7, 304, 144),
            (47, 368, 240),
            (48, 384, 0),
            (95, 464, 112),
            (96, 384, 128),
            (143, 464, 240),
            (144, 288, 128),
            (-1, 288, 128),
        ] {
            let bitmap = tile(&game, "a", id);
            assert_eq!((bitmap.width(), bitmap.height()), (16, 16));
            assert_eq!(bitmap.pixels()[0], pixel(x, y), "tile {id}");
        }
        assert!(warnings().is_empty());
    }

    #[test]
    fn the_first_color_is_transparent_if_asked() {
        let image = Image::new(8, 8, &PALETTE, |x, _| x % 2).png();
        let (_folder, game) = game_with_files("cache-holes", &[("Picture/a.png", image)]);
        assert_eq!(picture(&game, "a", true).pixels()[0], 0);
        assert_eq!(picture(&game, "a", false).pixels()[0], 0xFFFF_00FF);
        assert_eq!(picture(&game, "a", true).pixels()[1], 0xFFC8_280A);
    }
}
