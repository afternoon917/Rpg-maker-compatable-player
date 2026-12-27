//! The tiles of the map: `src/tilemap.cpp` and `tilemap_layer.cpp`.

use std::rc::Rc;

use super::autotile::{self, Autotiles};
use super::list::{Z, priority};
use super::tile_image::{Look, TileImage};
use crate::engine::game::Game;
use crate::engine::map::Map;
use crate::engine::map_data::*;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Tone;

/// Size of a tile in pixels
const SIZE: i32 = Bitmap::TILE_SIZE;

/// Both layers of the map (`Tilemap`). `Refresh` of the spriteset makes a new one.
#[derive(Default)]
pub struct Tilemap {
    pub ox: i32,
    pub oy: i32,
    render_ox: i32,
    render_oy: i32,
    /// Size of the map
    width: i32,
    height: i32,
    /// Nothing is behind the lower layer: its tiles can be copied without looking at their
    /// opacity.
    pub fast_blit: bool,
    tone: Tone,
    /// The water shows the pictures 1, 2, 3 and not 1, 2, 3, 2.
    is_circular: bool,
    /// Frames for a picture of the water
    animation_speed: u32,
    /// The lower and the upper layer, row by row
    cells: [Vec<Cell>; 2],
    images: Option<Images>,
}

struct Images {
    chipset: TileImage,
    water: Autotiles,
    ground: Autotiles,
}

/// What is at one place of a layer
#[derive(Clone, Copy)]
struct Cell {
    /// Covers the player
    is_above: bool,
    tile: Tile,
}

#[derive(Clone, Copy)]
enum Tile {
    /// Column and row in the chipset
    Fixed(u8, u8),
    /// The ID from `BLOCK_C` on. All of a block show the four pictures of the same column.
    Animated(u16),
    /// The ID, for [`autotile::water_index`]
    Water(u16),
    /// See [`autotile::ground_index`]
    Ground(u16),
}

/// The `z` of a part of a layer, `TilemapSubLayer`. The tiles that cover the player are above
/// the characters.
pub fn z(layer: usize, above: bool) -> Z {
    const TILE_ABOVE: Z = 100;
    match above {
        false => priority::TILESET_BELOW + layer as Z,
        true => priority::TILESET_ABOVE + TILE_ABOVE + layer as Z,
    }
}

impl Tilemap {
    pub fn new(map: &Map, (render_ox, render_oy): (i32, i32)) -> Self {
        Self {
            render_ox,
            render_oy,
            width: map.tiles_x(),
            height: map.tiles_y(),
            ..Default::default()
        }
    }

    /// `OnTilemapSpriteReady`: takes the tiles, their passages and the animation of the map
    /// over too.
    pub fn set_chipset(&mut self, map: &Map, chipset: &Rc<Bitmap>) {
        let (water, ground) = autotile::generate(chipset, &map.data.lower_layer);
        self.images = Some(Images {
            chipset: TileImage::new(chipset.clone()),
            water,
            ground,
        });
        self.is_circular = map.animation_type != 0;
        self.animation_speed = if map.animation_fast { 12 } else { 24 };
        self.on_substitute(map, 0);
        self.on_substitute(map, 1);
    }

    /// `SetMapData`: other tiles in `map.data`
    pub fn on_tiles_changed(&mut self, map: &Map, layer: usize) {
        if layer == 0
            && let Some(images) = &mut self.images
        {
            let chipset = images.chipset.image();
            (images.water, images.ground) = autotile::generate(chipset, &map.data.lower_layer);
        }
        self.on_substitute(map, layer);
    }

    /// `OnSubstituteDown` and `OnSubstituteUp`: other tiles in `map.info`
    pub fn on_substitute(&mut self, map: &Map, layer: usize) {
        self.cells[layer] = match layer {
            0 => {
                let cells = map.data.lower_layer.iter();
                cells.map(|&id| lower_cell(map, id.into())).collect()
            }
            _ => {
                let cells = map.data.upper_layer.iter();
                cells.map(|&id| upper_cell(map, id.into())).collect()
            }
        };
    }

    pub fn set_tone(&mut self, tone: Tone) {
        if tone == self.tone {
            return;
        }
        self.tone = tone;
        if let Some(images) = &mut self.images {
            images.chipset.forget_tinted();
            images.water.image.forget_tinted();
            images.ground.image.forget_tinted();
        }
    }

    /// One part of a layer (`TilemapLayer::Draw`)
    pub fn draw(&mut self, game: &Game, layer: usize, above: bool, dst: &mut Bitmap) {
        let Some(images) = &mut self.images else {
            return;
        };
        let x = self.ox.wrapping_sub(self.render_ox);
        let y = self.oy.wrapping_sub(self.render_oy);
        let (first_column, first_row) = (x.div_euclid(SIZE), y.div_euclid(SIZE));
        let (cut_x, cut_y) = (x.rem_euclid(SIZE), y.rem_euclid(SIZE));
        let columns = tiles_on(game.env.screen_width, cut_x);
        let rows = tiles_on(game.env.screen_height, cut_y);

        let frames = game.system.data.frame_count as u32;
        let picture_of_animated = (frames / 6 % 4) as i32;
        let picture = frames / self.animation_speed;
        let picture_of_water = match self.is_circular {
            true => picture as usize % 3,
            false => [0, 1, 2, 1][picture as usize % 4],
        };
        let look = Look {
            tone: self.tone,
            is_copied: self.fast_blit && layer == 0 && !above,
        };

        let (loop_x, loop_y) = (game.map.loop_horizontal(), game.map.loop_vertical());
        for row in 0..rows {
            let Some(map_y) = place_on_map(first_row + row, self.height, loop_y) else {
                continue;
            };
            let width = self.width as usize;
            let Some(cells) = self.cells[layer].get(map_y * width..(map_y + 1) * width) else {
                // Without a map the size is there but no tiles
                return;
            };
            for column in 0..columns {
                let Some(map_x) = place_on_map(first_column + column, self.width, loop_x) else {
                    continue;
                };
                let cell = cells[map_x];
                if cell.is_above != above {
                    continue;
                }
                let at = (column * SIZE - cut_x, row * SIZE - cut_y);
                match cell.tile {
                    Tile::Fixed(column, row) => {
                        images
                            .chipset
                            .draw_at(dst, at, (column.into(), row.into()), look);
                    }
                    Tile::Animated(id) => {
                        let id = i32::from(id);
                        let column = BLOCK_C_INDEX + id / BLOCK_C_STRIDE;
                        let place = (column, 4 + picture_of_animated);
                        let number = TileImage::PLACES + (id * 4 + picture_of_animated) as usize;
                        images.chipset.draw(dst, at, place, number, look);
                    }
                    Tile::Water(id) => {
                        let index = autotile::water_index(id.into());
                        let index = index + picture_of_water * autotile::WATER_COUNT;
                        let number = usize::from(id) + picture_of_water * BLOCK_C as usize;
                        images.water.draw(dst, at, index, number, look);
                    }
                    Tile::Ground(index) => {
                        let index = index.into();
                        images.ground.draw(dst, at, index, index, look);
                    }
                }
            }
        }
    }
}

/// Number of tiles that are visible, one more if the first one is cut
fn tiles_on(size: i32, cut: i32) -> i32 {
    (size + SIZE - 1) / SIZE + i32::from(cut != 0)
}

fn place_on_map(place: i32, size: i32, is_loop: bool) -> Option<usize> {
    let place = match is_loop {
        true => place.checked_rem_euclid(size)?,
        false => place,
    };
    (0..size).contains(&place).then_some(place as usize)
}

/// The tile that is shown for one of the tiles that can be replaced
fn substituted(tiles: &[u8], number: i32) -> u8 {
    let number = usize::try_from(number).unwrap_or(usize::MAX);
    tiles.get(number).copied().unwrap_or(0)
}

/// Whether the tile with this index covers the player. The original reads out of range for the
/// numbers that a substitution can have by mistake.
fn is_above(passages: &[u8], index: i32) -> bool {
    let passage = passages.get(index as usize).copied().unwrap_or(0);
    i32::from(passage) & passable::ABOVE != 0
}

/// The ID is from 0 to `BLOCK_E_END`, `map::setup` replaces others.
fn lower_cell(map: &Map, id: i32) -> Cell {
    let (tile, index) = match id {
        ..BLOCK_C => (Tile::Water(id as u16), id / BLOCK_A_STRIDE),
        BLOCK_C..BLOCK_D => {
            let index = (id - BLOCK_C) / BLOCK_C_STRIDE + BLOCK_C_INDEX;
            (Tile::Animated((id - BLOCK_C) as u16), index)
        }
        BLOCK_D..BLOCK_E => {
            let index = (id - BLOCK_D) / BLOCK_D_STRIDE + BLOCK_D_INDEX;
            (Tile::Ground(autotile::ground_index(id) as u16), index)
        }
        _ => {
            let number = substituted(&map.info.lower_tiles, id - BLOCK_E);
            // Six columns with 16 rows, then six with 8
            let tile = match number {
                ..96 => Tile::Fixed(12 + number % 6, number / 6),
                _ => Tile::Fixed(18 + number % 6, (number - 96) / 6),
            };
            (tile, i32::from(number) + BLOCK_E_INDEX)
        }
    };
    Cell {
        is_above: is_above(&map.passages_down, index),
        tile,
    }
}

/// The ID is from `BLOCK_F` to `BLOCK_F_END`.
fn upper_cell(map: &Map, id: i32) -> Cell {
    let number = substituted(&map.info.upper_tiles, id - BLOCK_F);
    let tile = match number {
        ..48 => Tile::Fixed(18 + number % 6, 8 + number / 6),
        _ => Tile::Fixed(24 + number % 6, (number - 48) / 6),
    };
    Cell {
        is_above: is_above(&map.passages_up, number.into()),
        tile,
    }
}
