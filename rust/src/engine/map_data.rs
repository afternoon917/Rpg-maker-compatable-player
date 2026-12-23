//! Numbers of tiles: `src/map_data.h`.
//!
//! A map stores chip IDs. The passages, terrains and substitutions use an index.

pub const BLOCK_A: i32 = 0;
pub const BLOCK_A_STRIDE: i32 = 1000;
pub const BLOCK_A_INDEX: i32 = 0;
pub const BLOCK_A_END: i32 = 2000;

pub const BLOCK_B: i32 = 2000;
pub const BLOCK_B_STRIDE: i32 = 1000;
pub const BLOCK_B_INDEX: i32 = 2;
pub const BLOCK_B_END: i32 = 3000;

pub const BLOCK_C: i32 = 3000;
pub const BLOCK_C_STRIDE: i32 = 50;
pub const BLOCK_C_INDEX: i32 = 3;
pub const BLOCK_C_END: i32 = 3150;

pub const BLOCK_D: i32 = 4000;
pub const BLOCK_D_STRIDE: i32 = 50;
pub const BLOCK_D_INDEX: i32 = 6;
pub const BLOCK_D_END: i32 = 4600;

pub const BLOCK_E: i32 = 5000;
pub const BLOCK_E_INDEX: i32 = 18;
pub const BLOCK_E_END: i32 = 5144;

pub const BLOCK_F: i32 = 10000;
pub const BLOCK_F_INDEX: i32 = 162;
pub const BLOCK_F_END: i32 = 10144;

pub const NUM_LOWER_TILES: i32 = 162;
pub const NUM_UPPER_TILES: i32 = 144;

/// Bits of the passages of a tile.
pub mod passable {
    pub const DOWN: i32 = 0x01;
    pub const LEFT: i32 = 0x02;
    pub const RIGHT: i32 = 0x04;
    pub const UP: i32 = 0x08;
    pub const ABOVE: i32 = 0x10;
    pub const WALL: i32 = 0x20;
    pub const COUNTER: i32 = 0x40;
}

pub fn chip_id_to_index(chip_id: i32) -> i32 {
    match chip_id {
        BLOCK_A..BLOCK_A_END => BLOCK_A_INDEX + (chip_id - BLOCK_A) / BLOCK_A_STRIDE,
        BLOCK_B..BLOCK_B_END => BLOCK_B_INDEX + (chip_id - BLOCK_B) / BLOCK_B_STRIDE,
        BLOCK_C..BLOCK_C_END => BLOCK_C_INDEX + (chip_id - BLOCK_C) / BLOCK_C_STRIDE,
        BLOCK_D..BLOCK_D_END => BLOCK_D_INDEX + (chip_id - BLOCK_D) / BLOCK_D_STRIDE,
        BLOCK_E..BLOCK_E_END => BLOCK_E_INDEX + (chip_id - BLOCK_E),
        BLOCK_F..BLOCK_F_END => BLOCK_F_INDEX + (chip_id - BLOCK_F),
        _ => 0,
    }
}

pub fn index_to_chip_id(index: i32) -> i32 {
    match index {
        BLOCK_A_INDEX..BLOCK_B_INDEX => BLOCK_A + (index - BLOCK_A_INDEX) * BLOCK_A_STRIDE,
        BLOCK_B_INDEX..BLOCK_C_INDEX => BLOCK_B + (index - BLOCK_B_INDEX) * BLOCK_B_STRIDE,
        BLOCK_C_INDEX..BLOCK_D_INDEX => BLOCK_C + (index - BLOCK_C_INDEX) * BLOCK_C_STRIDE,
        BLOCK_D_INDEX..BLOCK_E_INDEX => BLOCK_D + (index - BLOCK_D_INDEX) * BLOCK_D_STRIDE,
        BLOCK_E_INDEX..BLOCK_F_INDEX => BLOCK_E + (index - BLOCK_E_INDEX),
        BLOCK_F_INDEX.. => BLOCK_F + (index - BLOCK_F_INDEX),
        _ => 0,
    }
}
