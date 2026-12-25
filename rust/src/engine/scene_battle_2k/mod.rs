//! Battles of RPG Maker 2000: `src/scene_battle_rpg2k.cpp`. Also games of 2003 can have them.
//! Everybody chooses first, then all act one after the other, and a window tells what happens.
//! Here is what happens in each frame, what the player chooses and how a battle ends. `action`
//! has the steps of an action that runs.

mod action;

use super::algorithm::Algorithm;
use super::game::Game;
use super::scene::SceneKind;
use super::scene_battle::{self, Base, BattleArgs};
use super::scene_state::Scene;
use super::view::window::Window;
use super::view::window_battlemessage::WindowBattleMessage;
use action::Steps;

pub struct SceneBattle2k {
    pub base: Base,
    /// `battle_message_window`
    message_window: WindowBattleMessage,
    /// `battle_result_messages` from `battle_result_messages_it` on: lines that are still to come
    result_messages: Vec<String>,
    /// The action that runs. It is out of here while a step of it runs.
    pending_battle_action: Option<Algorithm>,
    steps: Steps,
    /// Place in the party of the actor for whom the player chooses next
    actor_index: usize,
    scene_action_substate: i32,
    select_target_flash_count: i32,
    /// Frames that the scene still waits, and how many of them no button shortens
    battle_action_wait: i32,
    battle_action_min_wait: i32,
    resume_from_debug_scene: bool,
}

impl SceneBattle2k {
    /// `Start`. `None` if there is no such troop: then the battle is over at once.
    pub fn start(_game: &mut Game, _args: BattleArgs) -> Option<Self> {
        todo!("M5-2000: Start, CreateUi")
    }

    /// `SetWait`
    fn set_wait(&mut self, _min_wait: i32, _max_wait: i32) {
        todo!("M5-2000: SetWait")
    }
}

impl Scene for SceneBattle2k {
    /// `vUpdate`
    fn update(&mut self, _game: &mut Game) {
        todo!("M5-2000: vUpdate")
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let messages = || (index == MESSAGE_WINDOW).then_some(&self.message_window.window);
        scene_battle::window(&self.base, index).or_else(messages)
    }

    fn continue_(&mut self, game: &mut Game, previous: SceneKind) {
        self.base.continue_(game, previous);
    }

    fn transition_in(&mut self, game: &mut Game, previous: SceneKind) {
        scene_battle::transition_in(game, previous);
    }

    fn transition_out(&mut self, game: &mut Game, next: SceneKind) {
        scene_battle::transition_out(game, next);
    }
}

/// Number of the window with what happens, behind those of [`scene_battle::window`]
const MESSAGE_WINDOW: usize = 7;
