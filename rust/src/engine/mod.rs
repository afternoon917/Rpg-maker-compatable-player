//! Game state and rules. `rust/ARCHITECTURE.md` explains how the parts work together.

pub mod env;
pub mod game;
pub mod output;

pub mod async_op;
pub mod command_list;
pub mod constants;
pub mod interpreter;
pub mod rand;
pub mod strings;
pub mod switches;
pub mod variables;

pub mod character;
pub mod common_event;
pub mod event;
pub mod map;
pub mod map_data;
pub mod move_route;
pub mod parallax;
pub mod passability;
pub mod player;
pub mod vehicle;

pub mod actors;
pub mod algo;
pub mod algorithm;
pub mod auto_battle;
pub mod battle;
pub mod battler;
pub mod enemy;
pub mod enemy_ai;
pub mod party;
pub mod state;
pub mod system;
pub mod targets;

pub mod audio;
pub mod battle_animation;
pub mod flash;
pub mod font;
pub mod message;
pub mod pending_message;
pub mod pictures;
pub mod screen;
pub mod shake;
pub mod terms;
pub mod text_draw;
pub mod transition;
pub mod view;
pub mod window_message;
pub mod window_number_input;
pub mod window_selectable;
pub mod windows;

pub mod config_file;
pub mod input;
pub mod input_source;
pub mod keys;
pub mod load;
pub mod missing_scene;
pub mod player_settings;
pub mod program;
pub mod save;
pub mod scene;
pub mod scene_actortarget;
pub mod scene_battle;
pub mod scene_battle_2k;
pub mod scene_battle_2k3;
pub mod scene_end;
pub mod scene_equip;
pub mod scene_file;
pub mod scene_gameover;
pub mod scene_item;
pub mod scene_language;
pub mod scene_load;
pub mod scene_logo;
pub mod scene_map;
pub mod scene_menu;
pub mod scene_name;
pub mod scene_order;
pub mod scene_save;
pub mod scene_settings;
pub mod scene_shop;
pub mod scene_skill;
pub mod scene_state;
pub mod scene_status;
pub mod scene_teleport;
pub mod scene_title;
pub mod screenshot;

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
