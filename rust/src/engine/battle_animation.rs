//! Battle animations on the map: `src/battle_animation.cpp`.

use super::game::{CharId, Game};
use super::system;
use crate::lcf::{self, Animation, AnimationTiming};

/// `BattleAnimationMap`
pub struct BattleAnimation {
    pub animation_id: i32,
    pub frame: i32,
    /// Two for each frame of the database
    pub num_frames: i32,
    /// It covers the whole map instead of its target.
    pub global: bool,
    /// The original keeps a pointer to a place in the list of events. Only the quick teleport
    /// lets the animation go on: with the event that is in this place of the next map, if any.
    target: CharId,
    /// Indexes of the last timings with a flash
    screen_flash: Option<usize>,
    target_flash: Option<usize>,
}

impl BattleAnimation {
    pub fn new(animation_id: i32, data: &Animation, target: CharId, global: bool) -> Self {
        Self {
            animation_id,
            frame: 0,
            num_frames: data.frames.len() as i32 * 2,
            global,
            target,
            screen_flash: None,
            target_flash: None,
        }
    }

    pub fn is_done(&self) -> bool {
        self.frame >= self.num_frames
    }

    /// Frame of the database, from 0
    pub fn real_frame(&self) -> i32 {
        self.frame / 2
    }

    /// `None` if the target does not exist any more.
    pub fn target(&self, game: &Game) -> Option<CharId> {
        match self.target {
            CharId::Event(index) if index >= game.map.events.len() => None,
            target => Some(target),
        }
    }

    /// Goes to a frame in the middle, after loading a game.
    pub fn set_frame(&mut self, data: &Animation, frame: i32) {
        self.frame = frame;
        for (index, timing) in data.timings.iter().enumerate() {
            if timing.frame > self.real_frame() + 1 {
                break;
            }
            self.process_flash(index, timing);
        }
    }

    pub fn update(&mut self, game: &mut Game) {
        let db = game.env.db.clone();
        let Some(data) = lcf::element(&db.animations, self.animation_id) else {
            return;
        };
        if self.frame & 1 == 0 {
            for (index, timing) in data.timings.iter().enumerate() {
                if timing.frame == self.real_frame() + 1 {
                    system::se_play(game, &timing.se, false);
                    self.process_flash(index, timing);
                    // The shaking of a timing is only for battles (M5)
                }
            }
        }

        // Both set the flash also when there is none, which ends every other flash
        let (color, power) = self.flash(self.screen_flash.map(|index| &data.timings[index]));
        game.screen.flash_once(color, power, 0);
        let (color, power) = self.flash(self.target_flash.map(|index| &data.timings[index]));
        if let Some(target) = self.target(game) {
            let [red, green, blue] = color;
            game.character_mut(target).flash(red, green, blue, power, 0);
        }
        self.frame += 1;
    }

    fn process_flash(&mut self, index: usize, timing: &AnimationTiming) {
        match timing.flash_scope {
            AnimationTiming::FLASH_SCOPE_TARGET => self.target_flash = Some(index),
            AnimationTiming::FLASH_SCOPE_SCREEN => self.screen_flash = Some(index),
            _ => {}
        }
    }

    /// Color and power that the flash of a timing has in this frame (`UpdateFlashGeneric`)
    fn flash(&self, timing: Option<&AnimationTiming>) -> ([i32; 3], i32) {
        let Some(timing) = timing else {
            return ([0; 3], 0);
        };
        let start = timing.frame.wrapping_sub(1).wrapping_mul(2);
        let frames = self.frame.wrapping_sub(start);
        if frames > 10 {
            return ([0; 3], 0);
        }
        let color = [timing.flash_red, timing.flash_green, timing.flash_blue];
        let power = (7 - (frames + 1) / 2).wrapping_mul(timing.flash_power) / 6;
        (color, power.min(31))
    }
}
