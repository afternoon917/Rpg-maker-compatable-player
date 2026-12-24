//! Commands for other scenes, and the branches after them.

use super::BranchTarget;
use super::command::Command;
use super::shared::*;
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::scene::{self, ActorChoice, SceneRequest};
use crate::engine::scene_shop::{NO_TRANSACTION, Offer, TRANSACTION};
use crate::engine::system::{self, Bgm, Sfx};
use crate::engine::{message, output};
use crate::lcf::{self, EventCommand};

/// Which branch after a battle runs
const VICTORY: u8 = 0;
const ESCAPE: u8 = 1;
const DEFEAT: u8 = 2;

/// `CommandEnemyEncounter`
pub fn command_enemy_encounter(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    let troop_id = value_or_variable(game, com.param(0), com.param(1));
    if lcf::element(&game.env.db.troops, troop_id).is_none() {
        output::warning(format_args!(
            "EnemyEncounter: Invalid Monster Party ID {troop_id}"
        ));
        game.interpreter_mut(id)
            .set_subcommand_index(com.indent, VICTORY);
        return true;
    }
    // M5: the terms of the battle (background, formation, first strike, ...) and the
    // continuation that chooses the branch
    if !(0..=2).contains(&com.param(2)) {
        return false;
    }
    let interpreter = game.interpreter_mut(id);
    if com.param(3) == 1 {
        interpreter.state.abort_on_escape = true;
    }
    request_battle(game);
    game.interpreter_mut(id).go_behind_command();
    reserve_result(game, id, com.indent, VICTORY);
    false
}

/// Makes the place for the result of a scene, which chooses the branch after it. `skipped` is
/// the result if the scene is not ported and left at once.
fn reserve_result(game: &mut Game, id: InterpreterId, indent: i32, skipped: u8) {
    let is_skipped = game.start.skip_missing_scenes;
    let interpreter = game.interpreter_mut(id);
    match is_skipped {
        true => interpreter.set_subcommand_index(indent, skipped),
        false => interpreter.reserve_subcommand_index(indent),
    }
}

/// `CommandVictoryHandler`
pub fn command_victory_handler(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let next = &[
        EventCommand::ESCAPE_HANDLER,
        EventCommand::DEFEAT_HANDLER,
        EventCommand::END_BATTLE,
    ];
    game.interpreter_mut(id)
        .command_option_generic(com.indent, VICTORY.into(), next)
}

/// `CommandEscapeHandler`
pub fn command_escape_handler(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let next = &[EventCommand::DEFEAT_HANDLER, EventCommand::END_BATTLE];
    game.interpreter_mut(id)
        .command_option_generic(com.indent, ESCAPE.into(), next)
}

/// `CommandDefeatHandler`
pub fn command_defeat_handler(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let next = &[EventCommand::END_BATTLE];
    game.interpreter_mut(id)
        .command_option_generic(com.indent, DEFEAT.into(), next)
}

/// `CommandEndBattle`
pub fn command_end_battle(_game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    true
}

/// `CommandOpenShop`
pub fn command_open_shop(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    let offer = Offer {
        goods: com.params(4..usize::MAX).to_vec(),
        shop_type: com.param(1),
        allow_buy: matches!(com.param(0), 0 | 1),
        allow_sell: matches!(com.param(0), 0 | 2),
        result: BranchTarget::reserve(game, id, com.indent),
    };
    request_scene(game, id, SceneRequest::Shop(offer));
    false
}

/// `CommandTransaction`
pub fn command_transaction(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let next = &[EventCommand::NO_TRANSACTION, EventCommand::END_SHOP];
    game.interpreter_mut(id)
        .command_option_generic(com.indent, TRANSACTION.into(), next)
}

/// `CommandNoTransaction`
pub fn command_no_transaction(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let next = &[EventCommand::END_SHOP];
    game.interpreter_mut(id)
        .command_option_generic(com.indent, NO_TRANSACTION.into(), next)
}

/// `CommandEndShop`
pub fn command_end_shop(_game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    true
}

/// `CommandEnterHeroName`
pub fn command_enter_hero_name(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    let actor_id = com.param(0);
    if lcf::element(&game.env.db.actors, actor_id).is_none() {
        output::warning(format_args!("EnterHeroName: Invalid actor ID {actor_id}"));
        return true;
    }
    let request = SceneRequest::Name {
        actor_id,
        charset: com.param(1),
        use_default_name: com.param(2) != 0,
    };
    request_scene(game, id, request);
    false
}

/// `CommandPlayMovie`
pub fn command_play_movie(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    // The original does not play movies either; what it remembers is not saved
    output::warning(format_args!(
        "Couldn't play movie: {}. Movie playback is not implemented (yet).",
        com.string
    ));
    true
}

/// `CommandOpenSaveMenu`
pub fn command_open_save_menu(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    scene::set_requested_scene(game, SceneRequest::Save);

    // The command "Call system functions" of the Maniac patch
    let function = com.param(0);
    if !game.env.is_patch_maniac() || function <= 0 {
        game.interpreter_mut(id).go_behind_command();
        return false;
    }
    match function {
        1 => command_open_load_menu(game, id, com),
        2 => command_open_main_menu(game, id, com),
        3 => command_toggle_fullscreen(game, id, com),
        4 => command_open_video_options(game, id, com),
        5 => {
            request_scene(game, id, SceneRequest::Debug);
            false
        }
        6 => true,
        7 => command_return_to_title_screen(game, id, com),
        200..210 if game.env.has_easyrpg_extensions() => {
            let actor_index = value_or_variable(game, com.param(1), com.param(2));
            let is_db_actor = value_or_variable(game, com.param(3), com.param(4)) != 0;
            if request_menu_scene(game, function - 200, actor_index, is_db_actor) {
                game.interpreter_mut(id).go_behind_command();
                return false;
            }
            true
        }
        _ => {
            output::warning(format_args!(
                "CommandOpenSaveMenu: Unsupported scene {function}"
            ));
            true
        }
    }
}

/// `CommandOpenMainMenu`
pub fn command_open_main_menu(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    if request_main_menu(game) {
        game.interpreter_mut(id).go_behind_command();
        return false;
    }
    true
}

/// `CommandOpenLoadMenu`
pub fn command_open_load_menu(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    if !game.env.is_rpg2k3e_commands() {
        return true;
    }
    if message::is_message_active(game) {
        return false;
    }
    request_scene(game, id, SceneRequest::Load);
    false
}

/// `CommandToggleAtbMode`
pub fn command_toggle_atb_mode(game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    if !game.env.is_rpg2k3e_commands() {
        return true;
    }
    system::toggle_atb_mode(game);
    true
}

/// `CommandGameOver`
pub fn command_game_over(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    request_scene(game, id, SceneRequest::Gameover);
    false
}

/// `CommandReturnToTitleScreen`
pub fn command_return_to_title_screen(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    game.interpreter_mut(id).async_op = Some(AsyncOp::ToTitle);
    true
}

/// `CommandExitGame`
pub fn command_exit_game(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    if !game.env.is_rpg2k3e_commands() {
        return true;
    }
    if message::is_message_active(game) {
        return false;
    }
    game.interpreter_mut(id).async_op = Some(AsyncOp::ExitGame);
    true
}

/// `CommandToggleFullscreen`
pub fn command_toggle_fullscreen(game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    if game.env.is_rpg2k3e_commands() {
        game.player_settings.toggle_fullscreen();
    }
    true
}

/// `CommandOpenVideoOptions`
pub fn command_open_video_options(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    if !game.env.is_rpg2k3e_commands() {
        return true;
    }
    if message::is_message_active(game) {
        return false;
    }
    // Not in the place of another scene that waits
    if game.scenes.has_requested_scene() {
        return false;
    }
    request_scene(game, id, SceneRequest::Settings);
    false
}

/// Asks for a battle. The constructor of `Scene_Battle` already does this much, also when the
/// battle never starts.
pub fn request_battle(game: &mut Game) {
    system::clear_message_face(game);
    let data = &mut game.system.data;
    data.before_battle_music.clone_from(&data.current_music);
    system::se_play_system(game, Sfx::BeginBattle);
    let music = game.system.system_bgm(&game.env, Bgm::Battle).clone();
    system::bgm_play(game, &music);
    scene::set_requested_scene(game, SceneRequest::Battle);
}

/// `RequestMainMenuScene` without a subscreen, also for the menu key of the player. False if
/// no scene was requested.
pub fn request_main_menu(game: &mut Game) -> bool {
    request_menu_scene(game, -1, 0, false)
}

/// `subscreen_id` -1 is the menu itself, which the patch "direct menu" can replace.
fn request_menu_scene(
    game: &mut Game,
    mut subscreen_id: i32,
    mut actor_index: i32,
    mut is_db_actor: bool,
) -> bool {
    let variable = game.env.config.patch_direct_menu;
    if variable != 0 && subscreen_id == -1 {
        subscreen_id = game.variables.get(variable);
        actor_index = game.variables.get(variable.wrapping_add(1));
        // A negative value is the ID of an actor, else it is a place in the party
        is_db_actor = actor_index < 0;
        actor_index = actor_index.wrapping_abs();
    }

    let request = match subscreen_id {
        1 => SceneRequest::Item,
        2..=4 => {
            let choice = if is_db_actor {
                if lcf::element(&game.env.db.actors, actor_index).is_none() {
                    output::warning(format_args!(
                        "RequestMainMenu: Invalid actor ID {actor_index}"
                    ));
                    return false;
                }
                ActorChoice {
                    actor_ids: vec![actor_index],
                    index: 0,
                }
            } else {
                // 0, 1 and 5 or more are the first actor
                if actor_index == 0 || actor_index > 4 {
                    actor_index = 1;
                }
                let index = actor_index.wrapping_sub(1);
                let size = game.party.actor_ids().count();
                let place = usize::try_from(index).ok().filter(|place| *place < size);
                let Some(place) = place else {
                    output::warning(format_args!(
                        "RequestMainMenu: Invalid actor party member {index}"
                    ));
                    return false;
                };
                ActorChoice::of_party(game, place)
            };
            match subscreen_id {
                2 => SceneRequest::Skill(choice),
                3 => SceneRequest::Equip {
                    choice,
                    equip_index: 0,
                },
                _ => SceneRequest::Status(choice),
            }
        }
        5 if game.env.has_row() => {
            if game.party.actor_ids().count() <= 1 {
                output::warning(format_args!(
                    "Party size must exceed '1' for 'Order' subscreen to be opened"
                ));
                return false;
            }
            SceneRequest::Order
        }
        6 => SceneRequest::Settings,
        7 => {
            if game.env.languages.is_empty() {
                return true;
            }
            SceneRequest::Language
        }
        _ => SceneRequest::Menu,
    };
    scene::set_requested_scene(game, request);
    true
}

/// What most commands for a scene do: ask for it and go on behind the command when the
/// scene is over.
fn request_scene(game: &mut Game, id: InterpreterId, request: SceneRequest) {
    scene::set_requested_scene(game, request);
    game.interpreter_mut(id).go_behind_command();
}
