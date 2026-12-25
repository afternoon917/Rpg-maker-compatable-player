//! The steps of an action in battles of 2000: `ProcessBattleAction...` of
//! `src/scene_battle_rpg2k.cpp`

use super::SceneBattle2k;
use crate::engine::algorithm::Algorithm;
use crate::engine::game::Game;

/// `BattleActionState`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ActionState {
    #[default]
    Begin,
    Usage,
    Animation,
    AnimationReflect,
    Execute,
    Critical,
    Apply,
    Failure,
    Damage,
    Params,
    States,
    Attributes,
    Finished,
}

/// `BattleActionReturn`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActionReturn {
    Continue,
    Finished,
}

/// Where the action is that runs. All of it begins anew with each action.
#[derive(Debug, Default)]
pub(super) struct Steps {
    /// `battle_action_state`
    state: ActionState,
    /// `battle_action_substate` and `battle_action_substate_index`
    substate: i32,
    index: usize,
    /// Numbers of lines in the window: after the start of the action, before its results and
    /// after the damage
    start_line: usize,
    results_line: usize,
    damage_line: usize,
    pending_message: String,
}

impl SceneBattle2k {
    /// `ProcessBattleAction`: the next step of the action. The scene calls it with `Steps`
    /// from the default until it is finished; `set_wait` says when the next step comes.
    pub(super) fn process_battle_action(
        &mut self,
        _game: &mut Game,
        _action: &mut Algorithm,
    ) -> ActionReturn {
        todo!("M5-2000: ProcessBattleAction")
    }
}
