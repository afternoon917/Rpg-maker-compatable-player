//! Game state and rules. `rust/ARCHITECTURE.md` explains how the parts work together.

// While the parts of M2 are ported: functions that are not written yet do not use their
// parameters, and nobody calls some of them. Goes away with the last `todo!()`.
#![allow(unused_variables, dead_code)]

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
pub mod party;
pub mod state;
pub mod system;
pub mod targets;

pub mod audio;
pub mod battle_animation;
pub mod flash;
pub mod font;
pub mod images;
pub mod message;
pub mod pending_message;
pub mod pictures;
pub mod screen;
pub mod terms;
pub mod transition;
pub mod window_message;
pub mod window_number_input;
pub mod window_selectable;
pub mod windows;

pub mod input;
pub mod input_source;
pub mod program;
pub mod save;
pub mod scene;
pub mod scene_language;
pub mod scene_logo;
pub mod scene_map;
pub mod scene_title;

#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
