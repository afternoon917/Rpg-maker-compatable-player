//! All about an actor: `src/scene_status.cpp`.

use super::game::Game;
use super::input::Button;
use super::scene;
use super::scene::{ActorChoice, SceneRequest};
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::view::window::Window;
use super::view::window_actorinfo::WindowActorInfo;
use super::view::window_actorstatus::WindowActorStatus;
use super::view::window_equip::WindowEquip;
use super::view::window_gold::WindowGold;
use super::view::window_paramstatus::WindowParamStatus;

const LEFT_WIDTH: i32 = 124;
const RIGHT_WIDTH: i32 = 196;
const INFO_HEIGHT: i32 = 208;

pub struct SceneStatus {
    choice: ActorChoice,
    info: WindowActorInfo,
    gold: WindowGold,
    status: WindowActorStatus,
    parameters: WindowParamStatus,
    equipment: WindowEquip,
}

impl SceneStatus {
    pub fn start(game: &mut Game, choice: ActorChoice) -> Self {
        let (x, y) = game.env.menu_offset;
        let actor_id = choice.actor_id();
        let info = WindowActorInfo::new(game, x, y, LEFT_WIDTH, INFO_HEIGHT, actor_id);
        let gold = WindowGold::new(game, x, y + INFO_HEIGHT, LEFT_WIDTH, 32);
        let x = x + LEFT_WIDTH;
        let status = WindowActorStatus::new(game, x, y, RIGHT_WIDTH, 64, actor_id);
        let mut parameters = WindowParamStatus::new(game, x, y + 64, RIGHT_WIDTH, 80, actor_id);
        let mut equipment = WindowEquip::new(game, x, y + 64 + 80, RIGHT_WIDTH, 96, actor_id);
        equipment.window.active = false;
        parameters.window.active = false;
        equipment.list.set_index(&mut equipment.window, -1);
        Self {
            choice,
            info,
            gold,
            status,
            parameters,
            equipment,
        }
    }
}

impl SceneStatus {
    /// The scene of another actor comes in the place of this one.
    fn show_actor(&mut self, game: &mut Game, index: usize) {
        system::se_play_system(game, Sfx::Cursor);
        let choice = ActorChoice {
            index,
            ..self.choice.clone()
        };
        scene::replace(game, SceneRequest::Status(choice));
    }
}

impl Scene for SceneStatus {
    fn update(&mut self, game: &mut Game) {
        // The others keep the system graphic that they were made with, as in the original
        self.gold.window.update(game);
        self.parameters.window.update(game);
        self.equipment.update(game);
        let count = self.choice.actor_ids.len();
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            scene::pop(game);
        } else if count > 1 && game.input.is_triggered(Button::Right) {
            self.show_actor(game, (self.choice.index + 1) % count);
        } else if count > 1 && game.input.is_triggered(Button::Left) {
            self.show_actor(game, (self.choice.index + count - 1) % count);
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [
            &self.info.window,
            &self.gold.window,
            &self.status.window,
            &self.parameters.window,
            &self.equipment.window,
        ];
        windows.get(index).copied()
    }
}
