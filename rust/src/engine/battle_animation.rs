//! Battle animations: the frames, sounds, flashes and shakes of `src/battle_animation.cpp`.
//! The pictures are in `view::battle_animation`.

use super::battler::BattlerId;
use super::game::{CharId, Game};
use super::system;
use crate::gfx::color::Color;
use crate::lcf::{self, Animation, AnimationTiming};

pub struct BattleAnimation {
    pub animation_id: i32,
    pub frame: i32,
    /// Two for each frame of the database, or fewer if it is cut off
    pub num_frames: i32,
    /// Nothing is drawn, flashed or shaken.
    pub only_sound: bool,
    /// `SetFlashEffect`: that of the whole screen after the last update
    pub flash: Color,
    target: Target,
    /// Indexes of the last timings with a flash
    screen_flash: Option<usize>,
    target_flash: Option<usize>,
}

/// Where an animation is shown: one for each class of the original
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    /// `BattleAnimationMap`. The original keeps a pointer to a place in the list of events. Only
    /// the quick teleport lets the animation go on: with the event that is in this place of the
    /// next map, if any.
    Map {
        target: CharId,
        /// It covers the whole map instead of its target.
        global: bool,
    },
    /// `BattleAnimationBattle`: at each of them
    Battlers(Vec<BattlerId>),
    /// `BattleAnimationBattler`: it is the pose of an actor.
    Pose(BattlerId),
}

impl BattleAnimation {
    /// On the map
    pub fn new(animation_id: i32, data: &Animation, target: CharId, global: bool) -> Self {
        Self::at(animation_id, data, Target::Map { target, global })
    }

    /// In a battle. `cutoff` is the number of frames, -1 for all.
    pub fn for_battle(
        animation_id: i32,
        data: &Animation,
        battlers: Vec<BattlerId>,
        only_sound: bool,
        cutoff: i32,
    ) -> Self {
        let mut animation = Self::at(animation_id, data, Target::Battlers(battlers));
        animation.only_sound = only_sound;
        if (0..animation.num_frames).contains(&cutoff) {
            animation.num_frames = cutoff;
        }
        animation
    }

    /// As the pose of an actor in a battle
    pub fn for_pose(animation_id: i32, data: &Animation, actor_id: i32) -> Self {
        Self::at(animation_id, data, Target::Pose(BattlerId::Actor(actor_id)))
    }

    fn at(animation_id: i32, data: &Animation, target: Target) -> Self {
        Self {
            animation_id,
            frame: 0,
            num_frames: data.frames.len() as i32 * 2,
            only_sound: false,
            flash: Color::default(),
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

    /// It covers the whole map.
    pub fn is_global(&self) -> bool {
        matches!(self.target, Target::Map { global: true, .. })
    }

    /// On the map. `None` if the target does not exist any more.
    pub fn target(&self, game: &Game) -> Option<CharId> {
        match self.target {
            Target::Map {
                target: CharId::Event(index),
                ..
            } if index >= game.map.events.len() => None,
            Target::Map { target, .. } => Some(target),
            _ => None,
        }
    }

    /// On the map: the target is at another place of the list.
    pub fn set_target(&mut self, new: CharId) {
        if let Target::Map { target, .. } = &mut self.target {
            *target = new;
        }
    }

    /// In a battle
    pub fn battlers(&self) -> &[BattlerId] {
        match &self.target {
            Target::Map { .. } => &[],
            Target::Battlers(battlers) => battlers,
            Target::Pose(battler) => std::slice::from_ref(battler),
        }
    }

    /// Goes to a frame in the middle: after loading a game, and when a pose starts again.
    pub fn set_frame(&mut self, data: &Animation, frame: i32) {
        self.frame = frame;
        self.screen_flash = None;
        self.target_flash = None;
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
        if !self.is_done() && self.frame & 1 == 0 {
            for (index, timing) in data.timings.iter().enumerate() {
                if timing.frame == self.real_frame() + 1 {
                    self.process_timing(game, index, timing);
                }
            }
        }

        // Both set the flash also when there is none, which ends every other flash. Only a
        // pose leaves the others alone.
        let is_pose = matches!(self.target, Target::Pose(_));
        let is_used = |[red, green, blue]: [i32; 3], power| {
            !is_pose || red > 0 || green > 0 || blue > 0 || power > 0
        };
        let (color, power) = self.flash_of(self.screen_flash.map(|index| &data.timings[index]));
        if is_used(color, power) {
            game.screen.flash_once(color, power, 0);
        }
        let (color, power) = self.flash_of(self.target_flash.map(|index| &data.timings[index]));
        if is_used(color, power) {
            self.flash_targets(game, color, power);
        }
        self.flash = game.screen.flash_color();
        self.frame += 1;
    }

    /// `ProcessAnimationTiming`
    fn process_timing(&mut self, game: &mut Game, index: usize, timing: &AnimationTiming) {
        system::se_play(game, &timing.se, false);
        if self.only_sound {
            return;
        }
        self.process_flash(index, timing);
        // That of a pose shakes nothing
        if !game.is_battle_running() || matches!(self.target, Target::Pose(_)) {
            return;
        }
        const POWER: i32 = 3;
        const SPEED: i32 = 5;
        const FRAMES: i32 = 32;
        match timing.screen_shake {
            AnimationTiming::SCREEN_SHAKE_TARGET => {
                for &battler in self.battlers() {
                    let battler = game.battler_data_mut(battler);
                    battler.shake_once(POWER, SPEED, FRAMES);
                }
            }
            AnimationTiming::SCREEN_SHAKE_SCREEN => {
                game.screen.shake_once(POWER, SPEED, FRAMES);
            }
            _ => {}
        }
    }

    /// `ProcessAnimationFlash`
    fn process_flash(&mut self, index: usize, timing: &AnimationTiming) {
        if self.only_sound {
            return;
        }
        let is_pose = matches!(self.target, Target::Pose(_));
        match timing.flash_scope {
            // Sic: a pose has only this one, and it is for the actor
            AnimationTiming::FLASH_SCOPE_SCREEN if is_pose => self.target_flash = Some(index),
            AnimationTiming::FLASH_SCOPE_SCREEN => self.screen_flash = Some(index),
            AnimationTiming::FLASH_SCOPE_TARGET if !is_pose => self.target_flash = Some(index),
            _ => {}
        }
    }

    /// `FlashTargets`
    fn flash_targets(&self, game: &mut Game, color: [i32; 3], power: i32) {
        if let Some(target) = self.target(game) {
            let [red, green, blue] = color;
            game.character_mut(target).flash(red, green, blue, power, 0);
        }
        for &battler in self.battlers() {
            game.battler_data_mut(battler).flash(color, power, 0);
        }
    }

    /// Color and power that the flash of a timing has in this frame (`UpdateFlashGeneric`)
    fn flash_of(&self, timing: Option<&AnimationTiming>) -> ([i32; 3], i32) {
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
