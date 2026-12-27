//! The table of event commands: `ExecuteCommand` of `src/game_interpreter_map.cpp`,
//! `src/game_interpreter_battle.cpp` and `src/game_interpreter.cpp`.

use super::command::Command;
use super::{
    commands_battle, commands_character, commands_easyrpg, commands_flow, commands_maniac,
    commands_maniac_battle, commands_maniac_picture, commands_map, commands_message,
    commands_party, commands_picture, commands_scene, commands_screen, commands_strings,
    commands_system, commands_values, key_input,
};
use crate::engine::game::{Game, InterpreterId};
use crate::lcf::EventCommand;

/// Returns true when the interpreter goes on with the next command in this frame, false when
/// it stops here for this frame.
///
/// After true the index of the frame goes one on, unless the command has changed it. After
/// false it stays, so the command runs again in the next frame. A command that stops for
/// this frame and is done increases the index itself.
pub type Handler = fn(&mut Game, InterpreterId, &Command) -> bool;

/// The function for a command and the least number of parameters: missing ones are 0.
/// Unknown commands do nothing. Some exist only on the map or only in battles.
#[inline]
pub fn handler(code: i32, id: InterpreterId, is_rpg2k: bool) -> Option<(Handler, usize)> {
    common_handler(code).or_else(|| match id {
        InterpreterId::Battle | InterpreterId::BattleHook => battle_handler(code),
        _ => map_handler(code, is_rpg2k),
    })
}

/// `Game_Interpreter_Map`
fn map_handler(code: i32, is_rpg2k: bool) -> Option<(Handler, usize)> {
    let handler: (Handler, usize) = match code {
        EventCommand::RECALL_TO_LOCATION => (commands_map::command_recall_to_location, 3),
        EventCommand::ENEMY_ENCOUNTER => (
            commands_scene::command_enemy_encounter,
            if is_rpg2k { 6 } else { 10 },
        ),
        EventCommand::VICTORY_HANDLER => (commands_scene::command_victory_handler, 0),
        EventCommand::ESCAPE_HANDLER => (commands_scene::command_escape_handler, 0),
        EventCommand::DEFEAT_HANDLER => (commands_scene::command_defeat_handler, 0),
        EventCommand::END_BATTLE => (commands_scene::command_end_battle, 0),
        EventCommand::OPEN_SHOP => (commands_scene::command_open_shop, 4),
        EventCommand::TRANSACTION => (commands_scene::command_transaction, 0),
        EventCommand::NO_TRANSACTION => (commands_scene::command_no_transaction, 0),
        EventCommand::END_SHOP => (commands_scene::command_end_shop, 0),
        EventCommand::SHOW_INN => (commands_message::command_show_inn, 3),
        EventCommand::STAY => (commands_message::command_stay, 0),
        EventCommand::NO_STAY => (commands_message::command_no_stay, 0),
        EventCommand::END_INN => (commands_message::command_end_inn, 0),
        EventCommand::ENTER_HERO_NAME => (commands_scene::command_enter_hero_name, 3),
        EventCommand::TELEPORT => (commands_map::command_teleport, 3),
        EventCommand::ENTER_EXIT_VEHICLE => (commands_character::command_enter_exit_vehicle, 0),
        EventCommand::PAN_SCREEN => (commands_screen::command_pan_screen, 5),
        EventCommand::SHOW_BATTLE_ANIMATION => (commands_screen::command_show_battle_animation, 4),
        EventCommand::FLASH_SPRITE => (commands_character::command_flash_sprite, 7),
        EventCommand::PROCEED_WITH_MOVEMENT => {
            (commands_character::command_proceed_with_movement, 0)
        }
        EventCommand::HALT_ALL_MOVEMENT => (commands_character::command_halt_all_movement, 0),
        EventCommand::PLAY_MOVIE => (commands_scene::command_play_movie, 5),
        EventCommand::OPEN_SAVE_MENU => (commands_scene::command_open_save_menu, 0),
        EventCommand::OPEN_MAIN_MENU => (commands_scene::command_open_main_menu, 0),
        EventCommand::OPEN_LOAD_MENU => (commands_scene::command_open_load_menu, 0),
        EventCommand::TOGGLE_ATB_MODE => (commands_scene::command_toggle_atb_mode, 0),
        EventCommand::EASYRPG_TRIGGER_EVENT_AT => {
            (commands_easyrpg::command_easyrpg_trigger_event_at, 4)
        }
        EventCommand::EASYRPG_WAIT_FOR_SINGLE_MOVEMENT => (
            commands_easyrpg::command_easyrpg_wait_for_single_movement,
            6,
        ),
        EventCommand::EASYRPG_PATHFINDER => (commands_easyrpg::command_easyrpg_pathfinder, 13),
        _ => return None,
    };
    Some(handler)
}

/// `Game_Interpreter_Battle`
fn battle_handler(code: i32) -> Option<(Handler, usize)> {
    let handler: (Handler, usize) = match code {
        EventCommand::CALL_COMMON_EVENT => (commands_battle::command_call_common_event, 1),
        EventCommand::FORCE_FLEE => (commands_battle::command_force_flee, 3),
        EventCommand::ENABLE_COMBO => (commands_battle::command_enable_combo, 3),
        EventCommand::CHANGE_MONSTER_HP => (commands_battle::command_change_monster_hp, 5),
        EventCommand::CHANGE_MONSTER_MP => (commands_battle::command_change_monster_mp, 4),
        EventCommand::CHANGE_MONSTER_CONDITION => {
            (commands_battle::command_change_monster_condition, 3)
        }
        EventCommand::SHOW_HIDDEN_MONSTER => (commands_battle::command_show_hidden_monster, 1),
        EventCommand::CHANGE_BATTLE_BG => (commands_battle::command_change_battle_bg, 0),
        EventCommand::SHOW_BATTLE_ANIMATION_B => {
            (commands_battle::command_show_battle_animation, 3)
        }
        EventCommand::TERMINATE_BATTLE => (commands_battle::command_terminate_battle, 0),
        EventCommand::CONDITIONAL_BRANCH_B => {
            (commands_battle::command_conditional_branch_battle, 5)
        }
        EventCommand::ELSE_BRANCH_B => (commands_battle::command_else_branch_battle, 0),
        EventCommand::END_BRANCH_B => (commands_battle::command_end_branch_battle, 0),
        EventCommand::MANIAC_CONTROL_BATTLE => {
            (commands_maniac_battle::command_maniac_control_battle, 4)
        }
        EventCommand::MANIAC_CONTROL_ATB_GAUGE => {
            (commands_maniac_battle::command_maniac_control_atb_gauge, 7)
        }
        EventCommand::MANIAC_CHANGE_BATTLE_COMMAND_EX => (
            commands_maniac_battle::command_maniac_change_battle_command_ex,
            2,
        ),
        EventCommand::MANIAC_GET_BATTLE_INFO => {
            (commands_maniac_battle::command_maniac_get_battle_info, 5)
        }
        _ => return None,
    };
    Some(handler)
}

/// `Game_Interpreter`
#[inline]
fn common_handler(code: i32) -> Option<(Handler, usize)> {
    let handler: (Handler, usize) = match code {
        EventCommand::SHOW_MESSAGE => (commands_message::command_show_message, 0),
        EventCommand::MESSAGE_OPTIONS => (commands_message::command_message_options, 4),
        EventCommand::CHANGE_FACE_GRAPHIC => (commands_message::command_change_face_graphic, 3),
        EventCommand::SHOW_CHOICE => (commands_message::command_show_choices, 1),
        EventCommand::SHOW_CHOICE_OPTION => (commands_message::command_show_choice_option, 1),
        EventCommand::SHOW_CHOICE_END => (commands_message::command_show_choice_end, 0),
        EventCommand::INPUT_NUMBER => (commands_message::command_input_number, 2),
        EventCommand::CONTROL_SWITCHES => (commands_values::command_control_switches, 4),
        EventCommand::CONTROL_VARS => (commands_values::command_control_variables, 7),
        EventCommand::TIMER_OPERATION => (commands_party::command_timer_operation, 5),
        EventCommand::CHANGE_GOLD => (commands_party::command_change_gold, 3),
        EventCommand::CHANGE_ITEMS => (commands_party::command_change_items, 5),
        EventCommand::CHANGE_PARTY_MEMBERS => (commands_party::command_change_party_member, 3),
        EventCommand::CHANGE_EXP => (commands_party::command_change_exp, 6),
        EventCommand::CHANGE_LEVEL => (commands_party::command_change_level, 6),
        EventCommand::CHANGE_PARAMETERS => (commands_party::command_change_parameters, 6),
        EventCommand::CHANGE_SKILLS => (commands_party::command_change_skills, 5),
        EventCommand::CHANGE_EQUIPMENT => (commands_party::command_change_equipment, 5),
        EventCommand::CHANGE_HP => (commands_party::command_change_hp, 6),
        EventCommand::CHANGE_SP => (commands_party::command_change_sp, 5),
        EventCommand::CHANGE_CONDITION => (commands_party::command_change_condition, 4),
        EventCommand::FULL_HEAL => (commands_party::command_full_heal, 2),
        EventCommand::SIMULATED_ATTACK => (commands_party::command_simulated_attack, 8),
        EventCommand::WAIT => (commands_flow::command_wait, 1),
        EventCommand::PLAY_BGM => (commands_system::command_play_bgm, 4),
        EventCommand::FADE_OUT_BGM => (commands_system::command_fade_out_bgm, 1),
        EventCommand::PLAY_SOUND => (commands_system::command_play_sound, 3),
        EventCommand::END_EVENT_PROCESSING => (commands_flow::command_end_event_processing, 0),
        EventCommand::COMMENT | EventCommand::COMMENT_2 => (commands_flow::command_comment, 0),
        EventCommand::GAME_OVER => (commands_scene::command_game_over, 0),
        EventCommand::CHANGE_HERO_NAME => (commands_party::command_change_hero_name, 1),
        EventCommand::CHANGE_HERO_TITLE => (commands_party::command_change_hero_title, 1),
        EventCommand::CHANGE_SPRITE_ASSOCIATION => {
            (commands_party::command_change_sprite_association, 3)
        }
        EventCommand::CHANGE_ACTOR_FACE => (commands_party::command_change_actor_face, 2),
        EventCommand::CHANGE_VEHICLE_GRAPHIC => {
            (commands_character::command_change_vehicle_graphic, 2)
        }
        EventCommand::CHANGE_SYSTEM_BGM => (commands_system::command_change_system_bgm, 5),
        EventCommand::CHANGE_SYSTEM_SFX => (commands_system::command_change_system_sfx, 4),
        EventCommand::CHANGE_SYSTEM_GRAPHICS => {
            (commands_system::command_change_system_graphics, 2)
        }
        EventCommand::CHANGE_SCREEN_TRANSITIONS => {
            (commands_system::command_change_screen_transitions, 2)
        }
        EventCommand::MEMORIZE_LOCATION => (commands_map::command_memorize_location, 3),
        EventCommand::SET_VEHICLE_LOCATION => (commands_character::command_set_vehicle_location, 5),
        EventCommand::CHANGE_EVENT_LOCATION => {
            (commands_character::command_change_event_location, 4)
        }
        EventCommand::TRADE_EVENT_LOCATIONS => {
            (commands_character::command_trade_event_locations, 2)
        }
        EventCommand::STORE_TERRAIN_ID => (commands_map::command_store_terrain_id, 4),
        EventCommand::STORE_EVENT_ID => (commands_map::command_store_event_id, 4),
        EventCommand::ERASE_SCREEN => (commands_screen::command_erase_screen, 1),
        EventCommand::SHOW_SCREEN => (commands_screen::command_show_screen, 1),
        EventCommand::TINT_SCREEN => (commands_screen::command_tint_screen, 6),
        EventCommand::FLASH_SCREEN => (commands_screen::command_flash_screen, 6),
        EventCommand::SHAKE_SCREEN => (commands_screen::command_shake_screen, 4),
        EventCommand::WEATHER_EFFECTS => (commands_screen::command_weather_effects, 2),
        EventCommand::SHOW_PICTURE => (commands_picture::command_show_picture, 14),
        EventCommand::MOVE_PICTURE => (commands_picture::command_move_picture, 16),
        EventCommand::ERASE_PICTURE => (commands_picture::command_erase_picture, 1),
        EventCommand::PLAYER_VISIBILITY => (commands_character::command_player_visibility, 1),
        EventCommand::MOVE_EVENT => (commands_character::command_move_event, 4),
        EventCommand::MEMORIZE_BGM => (commands_system::command_memorize_bgm, 0),
        EventCommand::PLAY_MEMORIZED_BGM => (commands_system::command_play_memorized_bgm, 0),
        EventCommand::KEY_INPUT_PROC => (key_input::command_key_input_proc, 5),
        EventCommand::CHANGE_MAP_TILESET => (commands_map::command_change_map_tileset, 1),
        EventCommand::CHANGE_PBG => (commands_map::command_change_pbg, 6),
        EventCommand::CHANGE_ENCOUNTER_STEPS => (commands_map::command_change_encounter_steps, 1),
        EventCommand::TILE_SUBSTITUTION => (commands_map::command_tile_substitution, 3),
        EventCommand::TELEPORT_TARGETS => (commands_system::command_teleport_targets, 6),
        EventCommand::CHANGE_TELEPORT_ACCESS => {
            (commands_system::command_change_teleport_access, 1)
        }
        EventCommand::ESCAPE_TARGET => (commands_system::command_escape_target, 5),
        EventCommand::CHANGE_ESCAPE_ACCESS => (commands_system::command_change_escape_access, 1),
        EventCommand::CHANGE_SAVE_ACCESS => (commands_system::command_change_save_access, 1),
        EventCommand::CHANGE_MAIN_MENU_ACCESS => {
            (commands_system::command_change_main_menu_access, 1)
        }
        EventCommand::CONDITIONAL_BRANCH => (commands_flow::command_conditional_branch, 6),
        EventCommand::JUMP_TO_LABEL => (commands_flow::command_jump_to_label, 1),
        EventCommand::LOOP => (commands_flow::command_loop, 0),
        EventCommand::BREAK_LOOP => (commands_flow::command_break_loop, 0),
        EventCommand::END_LOOP => (commands_flow::command_end_loop, 0),
        EventCommand::ERASE_EVENT => (commands_flow::command_erase_event, 0),
        EventCommand::CALL_EVENT => (commands_flow::command_call_event, 3),
        EventCommand::RETURNTO_TITLE_SCREEN => (commands_scene::command_return_to_title_screen, 0),
        EventCommand::CHANGE_CLASS => (commands_party::command_change_class, 7),
        EventCommand::CHANGE_BATTLE_COMMANDS => (commands_party::command_change_battle_commands, 4),
        EventCommand::ELSE_BRANCH => (commands_flow::command_else_branch, 0),
        EventCommand::END_BRANCH => (commands_flow::command_end_branch, 0),
        EventCommand::EXIT_GAME => (commands_scene::command_exit_game, 0),
        EventCommand::TOGGLE_FULLSCREEN => (commands_scene::command_toggle_fullscreen, 0),
        EventCommand::OPEN_VIDEO_OPTIONS => (commands_scene::command_open_video_options, 0),
        EventCommand::MANIAC_GET_SAVE_INFO => (commands_maniac::command_maniac_get_save_info, 12),
        EventCommand::MANIAC_LOAD => (commands_maniac::command_maniac_load, 3),
        EventCommand::MANIAC_SAVE => (commands_maniac::command_maniac_save, 3),
        EventCommand::MANIAC_END_LOAD_PROCESS => {
            (commands_maniac::command_maniac_end_load_process, 0)
        }
        EventCommand::MANIAC_GET_MOUSE_POSITION => {
            (commands_maniac::command_maniac_get_mouse_position, 2)
        }
        EventCommand::MANIAC_SET_MOUSE_POSITION => {
            (commands_maniac::command_maniac_set_mouse_position, 3)
        }
        EventCommand::MANIAC_SHOW_STRING_PICTURE => (
            commands_maniac_picture::command_maniac_show_string_picture,
            23,
        ),
        EventCommand::MANIAC_GET_PICTURE_INFO => {
            (commands_maniac_picture::command_maniac_get_picture_info, 8)
        }
        EventCommand::MANIAC_CONTROL_VAR_ARRAY => {
            (commands_maniac::command_maniac_control_var_array, 5)
        }
        EventCommand::MANIAC_KEY_INPUT_PROC_EX => {
            (commands_maniac::command_maniac_key_input_proc_ex, 4)
        }
        EventCommand::MANIAC_REWRITE_MAP => (commands_maniac::command_maniac_rewrite_map, 9),
        EventCommand::MANIAC_CONTROL_GLOBAL_SAVE => {
            (commands_maniac::command_maniac_control_global_save, 6)
        }
        EventCommand::MANIAC_CHANGE_PICTURE_ID => {
            (commands_maniac_picture::command_maniac_change_picture_id, 6)
        }
        EventCommand::MANIAC_SET_GAME_OPTION => {
            (commands_maniac::command_maniac_set_game_option, 4)
        }
        EventCommand::MANIAC_CALL_COMMAND => (commands_maniac::command_maniac_call_command, 6),
        EventCommand::MANIAC_CONTROL_STRINGS => {
            (commands_strings::command_maniac_control_strings, 8)
        }
        EventCommand::MANIAC_GET_GAME_INFO => (commands_maniac::command_maniac_get_game_info, 8),
        EventCommand::MANIAC_EDIT_PICTURE => {
            (commands_maniac_picture::command_maniac_edit_picture, 8)
        }
        EventCommand::MANIAC_WRITE_PICTURE => {
            (commands_maniac_picture::command_maniac_write_picture, 5)
        }
        EventCommand::EASYRPG_SET_INTERPRETER_FLAG => {
            (commands_easyrpg::command_easyrpg_set_interpreter_flag, 2)
        }
        EventCommand::EASYRPG_PROCESS_JSON => (commands_strings::command_easyrpg_process_json, 8),
        EventCommand::EASYRPG_CLONE_MAP_EVENT => {
            (commands_easyrpg::command_easyrpg_clone_map_event, 10)
        }
        EventCommand::EASYRPG_DESTROY_MAP_EVENT => {
            (commands_easyrpg::command_easyrpg_destroy_map_event, 2)
        }
        _ => return None,
    };
    Some(handler)
}
