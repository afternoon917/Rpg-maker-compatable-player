//! Other tiles for the map that is shown, a command of the Maniac patch: `SetMapTileDataAt` of
//! `src/tilemap_layer.cpp` and what `src/spriteset_map.cpp` does before it.
//!
//! The next loading of the map brings the old tiles back, also that of a saved game.

use super::map_data::*;
use crate::lcf::Map;

/// The bits of the neighbors, `NEIGHBOR_...`
const NW: u8 = 0x80;
const N: u8 = 0x40;
const NE: u8 = 0x20;
const W: u8 = 0x10;
const E: u8 = 0x08;
const SW: u8 = 0x04;
const S: u8 = 0x02;
const SE: u8 = 0x01;

const NEIGHBORS: [(i32, i32, u8); 8] = [
    (-1, -1, NW),
    (0, -1, N),
    (1, -1, NE),
    (-1, 0, W),
    (1, 0, E),
    (-1, 1, SW),
    (0, 1, S),
    (1, 1, SE),
];

/// `AUTOTILE_D_VARIANTS_MAP`: the neighbors that each shape of a tile is joined with
#[rustfmt::skip]
const SHAPES: [u8; 47] = [
    0b11111111, 0b01111111, 0b11011111, 0b01011111, 0b11111110, 0b01111110, 0b11011110,
    0b01011110, 0b11111011, 0b01111011, 0b11011011, 0b01011011, 0b11111010, 0b01111010,
    0b11011010, 0b01011010, 0b01101011, 0b01001011, 0b01101010, 0b01001010, 0b00011111,
    0b00011110, 0b00011011, 0b00011010, 0b11010110, 0b11010010, 0b01010110, 0b01010010,
    0b11111000, 0b01111000, 0b11011000, 0b01011000, 0b01000010, 0b00011000, 0b00001011,
    0b00001010, 0b00010110, 0b00010010, 0b11010000, 0b01010000, 0b01101000, 0b01001000,
    0b00000010, 0b00001000, 0b01000000, 0b00010000, 0b00000000,
];

/// `ReplaceDownAt`. A tile of water or ground is joined with those around it, which change too.
pub fn replace_lower(map: &mut Map, x: i32, y: i32, index: i32, is_joined: bool) {
    let id = index_to_chip_id(index.min(BLOCK_F_INDEX - 1));
    if tile(map, x, y).is_none() {
        return;
    }
    if !is_joined || !(is_water(id) || is_ground(id)) {
        set_tile(map, x, y, id);
        return;
    }
    join(map, x, y, id);
    for (dx, dy, _) in NEIGHBORS {
        if let Some(id) = tile(map, x + dx, y + dy) {
            join(map, x + dx, y + dy, id);
        }
    }
}

/// `ReplaceUpAt`
pub fn replace_upper(map: &mut Map, x: i32, y: i32, index: i32) {
    let index = match index {
        0..NUM_UPPER_TILES => index,
        _ => 0,
    };
    if let Some(place) = place(map, x, y)
        && let Some(tile) = map.upper_layer.get_mut(place)
    {
        *tile = index_to_chip_id(index + BLOCK_F_INDEX) as i16;
    }
}

fn place(map: &Map, x: i32, y: i32) -> Option<usize> {
    let is_inside = (0..map.width).contains(&x) && (0..map.height).contains(&y);
    is_inside.then(|| (x + y * map.width) as usize)
}

/// Of the lower layer
fn tile(map: &Map, x: i32, y: i32) -> Option<i32> {
    let tile = map.lower_layer.get(place(map, x, y)?);
    tile.copied().map(i32::from)
}

fn set_tile(map: &mut Map, x: i32, y: i32, id: i32) {
    if let Some(place) = place(map, x, y)
        && let Some(tile) = map.lower_layer.get_mut(place)
    {
        *tile = id as i16;
    }
}

/// `IsWaterTile`
fn is_water(id: i32) -> bool {
    (BLOCK_A..BLOCK_C).contains(&id)
}

/// `IsDeepWaterTile`
fn is_deep_water(id: i32) -> bool {
    (BLOCK_B..BLOCK_C).contains(&id)
}

/// Water, or one of the animated tiles between the water and the ground
fn is_water_or_animated(id: i32) -> bool {
    (BLOCK_A..BLOCK_D).contains(&id)
}

fn is_ground(id: i32) -> bool {
    (BLOCK_D..BLOCK_D_END).contains(&id)
}

/// `RecalculateAutotile`: puts the tile there in the shape that fits to its neighbors.
fn join(map: &mut Map, x: i32, y: i32, id: i32) {
    let new_id = if is_water(id) {
        let shore = shape(map, x, y, id, is_water_or_animated);
        let kind = id / BLOCK_A_STRIDE;
        kind * BLOCK_A_STRIDE + deep_corners(map, x, y, kind) * 50 + shore
    } else if is_ground(id) {
        let block = chip_id_to_index(id);
        let shape = shape(map, x, y, id, |other| chip_id_to_index(other) == block);
        index_to_chip_id(block) + shape
    } else {
        return;
    };
    set_tile(map, x, y, new_id);
}

/// The number of the shape. The end of the map is like the same tile.
fn shape(map: &Map, x: i32, y: i32, id: i32, is_same: impl Fn(i32) -> bool) -> i32 {
    let mut neighbors = 0;
    for (dx, dy, bit) in NEIGHBORS {
        if is_same(tile(map, x + dx, y + dy).unwrap_or(id)) {
            neighbors |= bit;
        }
    }
    // `ApplyCornerFixups`: a corner only counts with both of its sides
    for (corner, sides) in [(NW, N | W), (NE, N | E), (SW, S | W), (SE, S | E)] {
        if neighbors & sides != sides {
            neighbors &= !corner;
        }
    }
    let shape = SHAPES.iter().position(|shape| *shape == neighbors);
    shape.unwrap_or(0) as i32
}

/// Bits for the corners of water where deep and shallow water meet: top left, top right, bottom
/// left, bottom right.
fn deep_corners(map: &Map, x: i32, y: i32, kind: i32) -> i32 {
    let is_deep = kind == BLOCK_B / BLOCK_A_STRIDE;
    let is_blocked = |dx, dy| match tile(map, x + dx, y + dy) {
        // Sic: deep water ends with the map, but its shore does not
        None => is_deep,
        Some(id) if is_deep => is_water_or_animated(id) && !is_deep_water(id),
        Some(id) => is_deep_water(id),
    };
    let goes_on = |dx, dy| is_deep && tile(map, x + dx, y + dy).is_some_and(is_deep_water);
    let corners = [(-1, -1), (1, -1), (-1, 1), (1, 1)];
    (0..).zip(corners).fold(0, |bits, (bit, (dx, dy))| {
        let is_cut = is_blocked(0, dy) && is_blocked(dx, 0) && !goes_on(dx, dy);
        bits | i32::from(is_cut) << bit
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(width: i32, height: i32, tile: i16) -> Map {
        let count = (width * height) as usize;
        Map {
            width,
            height,
            lower_layer: vec![tile; count],
            upper_layer: vec![BLOCK_F as i16; count],
            ..Default::default()
        }
    }

    #[test]
    fn all_neighbors_have_a_shape() {
        let mut shapes = SHAPES.to_vec();
        shapes.sort_unstable();
        shapes.dedup();
        assert_eq!(shapes.len(), 47);
        for neighbors in 0..=u8::MAX {
            let mut map = map(3, 3, BLOCK_E as i16);
            for (dx, dy, bit) in NEIGHBORS {
                if neighbors & bit != 0 {
                    set_tile(&mut map, 1 + dx, 1 + dy, BLOCK_D);
                }
            }
            let shape = shape(&map, 1, 1, BLOCK_D, |id| id == BLOCK_D);
            assert_eq!(SHAPES[shape as usize] & !neighbors, 0);
        }
    }

    #[test]
    fn ground_joins_with_its_neighbors() {
        let mut map = map(4, 3, BLOCK_E as i16);
        replace_lower(&mut map, 1, 1, BLOCK_D_INDEX + 2, true);
        assert_eq!(tile(&map, 1, 1), Some(BLOCK_D + 100 + 46));
        replace_lower(&mut map, 2, 1, BLOCK_D_INDEX + 2, true);
        assert_eq!(tile(&map, 1, 1), Some(BLOCK_D + 100 + 43));
        assert_eq!(tile(&map, 2, 1), Some(BLOCK_D + 100 + 45));
        // Another ground does not, and the first shape is the one without an edge
        replace_lower(&mut map, 1, 0, BLOCK_D_INDEX, false);
        assert_eq!(tile(&map, 1, 0), Some(BLOCK_D));
        assert_eq!(tile(&map, 1, 1), Some(BLOCK_D + 100 + 43));
    }

    #[test]
    fn water_has_a_shore_and_a_depth() {
        let mut map = map(3, 3, BLOCK_E as i16);
        replace_lower(&mut map, 1, 1, 0, true);
        assert_eq!(tile(&map, 1, 1), Some(46));
        replace_lower(&mut map, 0, 0, 2, true);
        // Deep water in the corner of the map: one of its corners is shallow
        assert_eq!(tile(&map, 0, 0), Some(2000 + 50 + 38));
        assert_eq!(tile(&map, 1, 1), Some(46));
    }

    #[test]
    fn numbers_that_no_tile_has() {
        let mut map = map(2, 2, BLOCK_E as i16);
        replace_lower(&mut map, 0, 0, 1000, true);
        assert_eq!(tile(&map, 0, 0), Some(BLOCK_E_END - 1));
        replace_lower(&mut map, 0, 0, -5, false);
        assert_eq!(tile(&map, 0, 0), Some(0));
        for index in [-1, 144] {
            replace_upper(&mut map, 1, 1, index);
            assert_eq!(map.upper_layer[3], BLOCK_F as i16);
        }
        replace_upper(&mut map, 1, 1, 143);
        assert_eq!(map.upper_layer[3], BLOCK_F_END as i16 - 1);
        for (x, y) in [(-1, 0), (2, 0), (0, 2), (i32::MAX, i32::MIN)] {
            replace_upper(&mut map, x, y, 5);
            replace_lower(&mut map, x, y, 5, true);
        }
        assert_eq!(map.lower_layer[1..], [BLOCK_E as i16; 3]);
    }
}
