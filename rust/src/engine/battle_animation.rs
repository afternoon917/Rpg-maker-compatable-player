//! Battle animations on the map: `src/battle_animation.cpp`.

use super::game::Game;

/// `BattleAnimationMap`
pub struct BattleAnimation {
    pub animation_id: i32,
    pub frame: i32,
    /// Two for each frame of the database
    pub num_frames: i32,
    pub global: bool,
    /// Event ID or another number of a character
    pub target_id: i32,
}

pub(super) fn update(game: &mut Game) {
    todo!("Map and screen")
}
