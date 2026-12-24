//! Water and ground with edges: tiles that are put together from quarters of tiles of the
//! chipset. From `src/tilemap_layer.cpp`.
//!
//! All tiles that a map needs are drawn into one image when the map or the chipset changes.

use std::collections::HashMap;
use std::rc::Rc;

use super::tile_image::{Look, TileImage};
use crate::engine::map_data::{BLOCK_C, BLOCK_D, BLOCK_E};
use crate::engine::output;
use crate::gfx::bitmap::{Bitmap, Flags};
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

/// Number of tiles in a row of the image
const COLUMNS: u16 = 64;

const TILE: i32 = Bitmap::TILE_SIZE;

/// Column and row of a tile in the chipset for each quarter: top left, top right, bottom left,
/// bottom right.
type Quarters = [(u8, u8); 4];

/// No shore: the quarter shows shallow or deep water.
const N: u8 = u8::MAX;

/// Rows of the chipset with the shore, for the last part of the number of a water tile
#[rustfmt::skip]
const SHORES: [[u8; 4]; 47] = [
    [N, N, N, N], [3, N, N, N], [N, 3, N, N], [3, 3, N, N],
    [N, N, N, 3], [3, N, N, 3], [N, 3, N, 3], [3, 3, N, 3],
    [N, N, 3, N], [3, N, 3, N], [N, 3, 3, N], [3, 3, 3, N],
    [N, N, 3, 3], [3, N, 3, 3], [N, 3, 3, 3], [3, 3, 3, 3],
    [1, N, 1, N], [1, 3, 1, N], [1, N, 1, 3], [1, 3, 1, 3],
    [2, 2, N, N], [2, 2, N, 3], [2, 2, 3, N], [2, 2, 3, 3],
    [N, 1, N, 1], [N, 1, 3, 1], [3, 1, N, 1], [3, 1, 3, 1],
    [N, N, 2, 2], [3, N, 2, 2], [N, 3, 2, 2], [3, 3, 2, 2],
    [1, 1, 1, 1], [2, 2, 2, 2], [0, 2, 1, N], [0, 2, 1, 3],
    [2, 0, N, 1], [2, 0, 3, 1], [N, 1, 2, 0], [3, 1, 2, 0],
    [1, N, 0, 2], [1, 3, 0, 2], [0, 0, 1, 1], [0, 2, 0, 2],
    [1, 1, 0, 0], [2, 0, 2, 0], [0, 0, 0, 0],
];
const SHORE_COUNT: usize = SHORES.len();

/// Column and row in the block of a ground, for the last part of the number of its tile
#[rustfmt::skip]
const EDGES: [Quarters; 50] = [
    [(1, 2), (1, 2), (1, 2), (1, 2)], [(2, 0), (1, 2), (1, 2), (1, 2)],
    [(1, 2), (2, 0), (1, 2), (1, 2)], [(2, 0), (2, 0), (1, 2), (1, 2)],
    [(1, 2), (1, 2), (1, 2), (2, 0)], [(2, 0), (1, 2), (1, 2), (2, 0)],
    [(1, 2), (2, 0), (1, 2), (2, 0)], [(2, 0), (2, 0), (1, 2), (2, 0)],
    [(1, 2), (1, 2), (2, 0), (1, 2)], [(2, 0), (1, 2), (2, 0), (1, 2)],
    [(1, 2), (2, 0), (2, 0), (1, 2)], [(2, 0), (2, 0), (2, 0), (1, 2)],
    [(1, 2), (1, 2), (2, 0), (2, 0)], [(2, 0), (1, 2), (2, 0), (2, 0)],
    [(1, 2), (2, 0), (2, 0), (2, 0)], [(2, 0), (2, 0), (2, 0), (2, 0)],
    [(0, 2), (0, 2), (0, 2), (0, 2)], [(0, 2), (2, 0), (0, 2), (0, 2)],
    [(0, 2), (0, 2), (0, 2), (2, 0)], [(0, 2), (2, 0), (0, 2), (2, 0)],
    [(1, 1), (1, 1), (1, 1), (1, 1)], [(1, 1), (1, 1), (1, 1), (2, 0)],
    [(1, 1), (1, 1), (2, 0), (1, 1)], [(1, 1), (1, 1), (2, 0), (2, 0)],
    [(2, 2), (2, 2), (2, 2), (2, 2)], [(2, 2), (2, 2), (2, 0), (2, 2)],
    [(2, 0), (2, 2), (2, 2), (2, 2)], [(2, 0), (2, 2), (2, 0), (2, 2)],
    [(1, 3), (1, 3), (1, 3), (1, 3)], [(2, 0), (1, 3), (1, 3), (1, 3)],
    [(1, 3), (2, 0), (1, 3), (1, 3)], [(2, 0), (2, 0), (1, 3), (1, 3)],
    [(0, 2), (2, 2), (0, 2), (2, 2)], [(1, 1), (1, 1), (1, 3), (1, 3)],
    [(0, 1), (0, 1), (0, 1), (0, 1)], [(0, 1), (0, 1), (0, 1), (2, 0)],
    [(2, 1), (2, 1), (2, 1), (2, 1)], [(2, 1), (2, 1), (2, 0), (2, 1)],
    [(2, 3), (2, 3), (2, 3), (2, 3)], [(2, 0), (2, 3), (2, 3), (2, 3)],
    [(0, 3), (0, 3), (0, 3), (0, 3)], [(0, 3), (2, 0), (0, 3), (0, 3)],
    [(0, 1), (2, 1), (0, 1), (2, 1)], [(0, 1), (0, 1), (0, 3), (0, 3)],
    [(0, 3), (2, 3), (0, 3), (2, 3)], [(2, 1), (2, 1), (2, 3), (2, 3)],
    [(0, 1), (2, 1), (0, 3), (2, 3)], [(1, 2), (1, 2), (1, 2), (1, 2)],
    [(1, 2), (1, 2), (1, 2), (1, 2)], [(0, 0), (0, 0), (0, 0), (0, 0)],
];

/// Kinds of water: grass with a shore, snow with a shore, deep water
const WATERS: usize = 3;
/// Combinations of shallow and deep quarters
const DEPTHS: usize = 16;
/// Pictures of the animation
const STEPS: usize = 3;
const GROUND_COUNT: usize = 12 * EDGES.len();

/// Number of water tiles, for one picture of the animation
pub const WATER_COUNT: usize = WATERS * DEPTHS * SHORE_COUNT;

/// The tiles of one sort
pub struct Autotiles {
    pub image: TileImage,
    /// Numbers of the tiles in the image, by [`water_index`] or [`ground_index`]
    places: Vec<Option<u16>>,
}

impl Autotiles {
    /// Draws the tile with this index at `x`, `y`. `number` is for [`TileImage::draw`], tiles
    /// that cannot exist share the index of others.
    pub fn draw(
        &mut self,
        dst: &mut Bitmap,
        at: (i32, i32),
        index: usize,
        number: usize,
        look: Look,
    ) {
        // Sic: a tile that cannot exist looks like the first one
        let place = self.places.get(index).copied().flatten().unwrap_or(0);
        let place = (place % COLUMNS, place / COLUMNS);
        self.image
            .draw(dst, at, (place.0.into(), place.1.into()), number, look);
    }
}

/// The index of a water tile for the first picture of the animation, those of the next ones are
/// [`WATER_COUNT`] higher. A tile that cannot exist has the index of another one, as in the
/// memory of the original.
pub fn water_index(id: i32) -> usize {
    let (kind, depth, shore) = split_water(id);
    (kind * DEPTHS + depth) * SHORE_COUNT + shore
}

fn split_water(id: i32) -> (usize, usize, usize) {
    let id = id as usize;
    (id / 1000, id % 1000 / 50, id % 50)
}

/// From `GROUND_COUNT` on the tile cannot exist.
pub fn ground_index(id: i32) -> usize {
    (id - BLOCK_D) as usize
}

/// The water and the ground of a map (`SetMapData`). `tiles` is its lower layer.
pub fn generate(chipset: &Bitmap, tiles: &[i16]) -> (Autotiles, Autotiles) {
    let mut water = Builder::new(STEPS * WATER_COUNT);
    let mut ground = Builder::new(GROUND_COUNT);
    for &id in tiles {
        match i32::from(id) {
            id @ 0..BLOCK_C => add_water(&mut water, id),
            id @ BLOCK_D..BLOCK_E => add_ground(&mut ground, id),
            _ => {}
        }
    }
    (water.finish(chipset), ground.finish(chipset))
}

/// `GenerateAutotileAB` for all pictures of the animation
fn add_water(water: &mut Builder, id: i32) {
    let (kind, depth, shore) = split_water(id);
    let wrong_part = match (depth, shore) {
        (DEPTHS.., _) => Some(("b", depth)),
        (_, SHORE_COUNT..) => Some(("a", shore)),
        _ => None,
    };
    if let Some((name, part)) = wrong_part {
        for _ in 0..STEPS {
            output::warning(format_args!(
                "Invalid AB autotile ID: {id} ({name}_subtile = {part})"
            ));
        }
        return;
    }
    if water.places[water_index(id)].is_some() {
        return;
    }
    let snow_or_grass = if kind == 1 { 3 } else { 0 };
    // The rows with shallow and deep quarters
    let depths = if kind == 2 { [7, 6] } else { [4, 5] };
    for step in 0..STEPS {
        let mut quarters = Quarters::default();
        for (i, quarter) in quarters.iter_mut().enumerate() {
            let is_deep = depth >> i & 1;
            *quarter = match SHORES[shore][i] {
                row if row != N && is_deep == 0 => (step as u8 + snow_or_grass, row),
                _ => (step as u8, depths[is_deep]),
            };
        }
        water.add(water_index(id) + step * WATER_COUNT, quarters);
    }
}

/// `GenerateAutotileD`
fn add_ground(ground: &mut Builder, id: i32) {
    let index = ground_index(id);
    let (block, edge) = (index / EDGES.len(), index % EDGES.len());
    if index >= GROUND_COUNT {
        output::warning(format_args!("Tilemap index out of range: {block} {edge}"));
        return;
    }
    if ground.places[index].is_some() {
        return;
    }
    // Four blocks are below the water, the others right of it
    let (left, top) = match block {
        0..4 => (0, 8 + block / 2 * 4),
        _ => (6, (block - 4) / 2 * 4),
    };
    let left = left + block % 2 * 3;
    let quarters = EDGES[edge].map(|(x, y)| (left as u8 + x, top as u8 + y));
    ground.add(index, quarters);
}

struct Builder {
    places: Vec<Option<u16>>,
    /// Many tiles look the same
    numbers: HashMap<Quarters, u16>,
}

impl Builder {
    fn new(count: usize) -> Self {
        Self {
            places: vec![None; count],
            numbers: HashMap::new(),
        }
    }

    fn add(&mut self, index: usize, quarters: Quarters) {
        let next = self.numbers.len() as u16;
        self.places[index] = Some(*self.numbers.entry(quarters).or_insert(next));
    }

    /// `GenerateAutotiles`
    fn finish(self, chipset: &Bitmap) -> Autotiles {
        const HALF: i32 = TILE / 2;
        let rows = self.numbers.len().div_ceil(COLUMNS.into()) as i32;
        let image = Bitmap::new(i32::from(COLUMNS) * TILE, rows * TILE, true);
        let mut image = image.expect("there are not many different tiles");
        for (quarters, number) in &self.numbers {
            let (column, row) = (number % COLUMNS, number / COLUMNS);
            for (i, (from_column, from_row)) in (0..).zip(quarters) {
                let (right, below) = (i % 2 * HALF, i / 2 * HALF);
                let x = i32::from(*from_column) * TILE + right;
                let y = i32::from(*from_row) * TILE + below;
                image.blit_fast(
                    i32::from(column) * TILE + right,
                    i32::from(row) * TILE + below,
                    chipset,
                    &Rect::new(x, y, HALF, HALF),
                    Opacity::OPAQUE,
                );
            }
        }
        if rows > 0 {
            image.check_pixels(Flags {
                chipset: true,
                read_only: true,
                ..Default::default()
            });
        }
        Autotiles {
            image: TileImage::new(Rc::new(image)),
            places: self.places,
        }
    }
}
