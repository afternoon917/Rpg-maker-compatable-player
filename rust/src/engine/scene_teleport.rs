//! Where a skill for teleports goes: `src/scene_teleport.cpp`.

use super::game::Game;
use super::input::Button;
use super::scene::{self, SceneKind};
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::view::window::Window;
use super::view::window_teleport::WindowTeleport;
use super::{party, player};
use crate::lcf;

/// What is used when a place was chosen
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeleportBy {
    pub skill_id: i32,
    pub user: TeleportUser,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeleportUser {
    /// ID
    Actor(i32),
    /// ID of the item that has the skill
    Item(i32),
}

pub struct SceneTeleport {
    by: TeleportBy,
    targets: WindowTeleport,
}

impl SceneTeleport {
    pub fn start(game: &mut Game, by: TeleportBy) -> Self {
        let (width, height) = (game.env.screen_width, game.env.screen_height);
        let targets = WindowTeleport::new(game, 0, height - 80, width, 80);
        let mut scene = Self { by, targets };
        (scene.targets.list).set_index(&mut scene.targets.window, 0);
        scene
    }

    fn decide(&mut self, game: &mut Game) {
        // The original reads outside of the list if there is no target, which no way to this
        // scene allows
        let Some(target) = self.targets.target(game).cloned() else {
            return;
        };
        match self.by.user {
            TeleportUser::Item(item_id) => game.party.consume_item_use(&game.env, item_id),
            TeleportUser::Actor(actor_id) => {
                party::use_skill(game, self.by.skill_id, actor_id, Some(actor_id));
            }
        }
        let db = game.env.db.clone();
        if let Some(skill) = lcf::element(&db.skills, self.by.skill_id) {
            system::se_play(game, &skill.sound_effect, false);
        }
        player::force_get_off_vehicle(game);
        player::reserve_teleport_to(game, &target);
        scene::pop_until(game, SceneKind::Map);
    }
}

impl Scene for SceneTeleport {
    fn update(&mut self, game: &mut Game) {
        self.targets.update(game);
        if game.input.is_triggered(Button::Decision) {
            self.decide(game);
        } else if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            scene::pop(game);
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [&self.targets.window];
        windows.get(index).copied()
    }

    fn transition_out(&mut self, game: &mut Game, next: SceneKind) {
        if next == SceneKind::Map {
            transition::init_erase(game, Type::FadeOut, None);
        } else {
            scene::default_transition_out(game);
        }
    }
}
