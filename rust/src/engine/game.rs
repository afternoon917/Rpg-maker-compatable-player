//! The context of a running game: everything that `Main_Data`, `Player`, `Game_Map`,
//! `Input` and the other global objects of the original hold.
//!
//! There is one `Game`, passed as `&mut Game`. Things inside it that are shared in the
//! original by pointers are addressed by the ids below. See `rust/ARCHITECTURE.md`.

use std::fmt;

use super::actors::Actors;
use super::audio::Audio;
use super::battle::Battle;
use super::destiny::Destiny;
use super::dynrpg::DynRpg;
use super::env::Env;
use super::event::Event;
use super::global_save::GlobalSave;
use super::ineluki::Ineluki;
use super::input::Input;
use super::interpreter::{Interpreter, InterpreterKey};
use super::map::Map;
use super::message::Message;
use super::output::{self, Level};
use super::party::Party;
use super::pictures::Pictures;
use super::player::Player;
use super::player_settings::PlayerSettings;
use super::program::StartOptions;
use super::rand::Rand;
use super::scene::Scenes;
use super::scene_debug;
use super::screen::Screen;
use super::strings::Strings;
use super::switches::Switches;
use super::system::System;
use super::targets::Targets;
use super::transition::Transition;
use super::translation::Translation;
use super::variables::Variables;
use super::vehicle::{Vehicle, VehicleType};
use super::view::View;
use super::view::cache::Cache;
use super::windows::Windows;
use crate::files::GameFiles;
use crate::lcf::SaveMapEventBase;

/// A character on the map: `Game_Character*` of the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharId {
    Player,
    Vehicle(VehicleType),
    /// Index in `map.events`, valid until the list changes its length. That happens only
    /// between frames; what lives longer keeps the ID of the event.
    Event(usize),
}

/// An interpreter where it lives. Like `CharId`, not to be kept longer than a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterpreterId {
    /// `Game_Map::GetInterpreter()`, the one with `main_flag`
    Foreground,
    /// Index in `map.events`
    Event(usize),
    /// Index in `map.common_events`
    Common(usize),
    /// `Game_Battle::GetInterpreter()`
    Battle,
    /// `maniac_interpreter`, see [`Battle::hook_interpreter`]
    BattleHook,
}

pub struct Game {
    // What the game was started with, and services
    pub env: Env,
    pub files: GameFiles,
    pub translation: Translation,
    pub rand: Rand,
    pub input: Input,
    pub audio: Audio,
    /// Asked by `view::cache`
    pub images: Cache,

    // `Player` and the scenes
    pub start: StartOptions,
    pub player_settings: PlayerSettings,
    /// `Player::frames`: goes on over a new game, read only by the audio without sound.
    pub frames: i32,
    /// `Game_Clock::GetFrameTime` in frames: goes on while the screen changes, too.
    pub time: i32,
    pub exit_flag: bool,
    pub reset_flag: bool,
    /// `Game_Clock::ResetFrame`: no more frames in this picture, whatever time has passed
    pub resets_clock: bool,
    pub scenes: Scenes,
    /// Where the cursor was in the debug menu; `scene_map::start` clears it
    pub debug_positions: scene_debug::Positions,
    pub transition: Transition,
    /// What is on the screen
    pub view: View,
    /// `Main_Data` was filled: false only while the logo waits for its first update.
    pub objects_ready: bool,
    /// Frames for which RESET must still be held (`Game_Quit::time_left`)
    pub quit_time_left: f64,

    // Game objects, replaced by `program::reset_game_objects`
    pub switches: Switches,
    pub variables: Variables,
    pub strings: Strings,
    pub system: System,
    pub actors: Actors,
    pub party: Party,
    pub targets: Targets,
    pub screen: Screen,
    pub pictures: Pictures,
    pub windows: Windows,
    pub player: Player,
    pub map: Map,
    pub battle: Battle,
    /// The message window; the original keeps it in the scene of the map or of the battle.
    pub message: Message,

    // Patches, replaced with the objects above
    pub global_save: GlobalSave,
    pub dynrpg: DynRpg,
    pub ineluki: Ineluki,
    pub destiny: Destiny,

    pub report: Report,
}

/// What a run tells the outside besides the state.
#[derive(Default)]
pub struct Report {
    /// Text of the first `Output::Error`. The program ends after this frame.
    pub error: Option<String>,
    /// Counts of executed commands by code for `--coverage`, `None` if not wanted.
    pub coverage: Option<std::collections::BTreeMap<i32, u64>>,
}

impl Game {
    /// A game without anything on its map. The caller seeds the random numbers.
    pub fn new(env: Env, files: GameFiles) -> Self {
        let mut game = Self {
            files,
            rand: Rand::default(),
            input: Input::default(),
            audio: Audio::default(),
            images: Cache::default(),
            translation: Translation::default(),
            start: StartOptions::default(),
            player_settings: PlayerSettings::default(),
            frames: 0,
            time: 0,
            exit_flag: false,
            reset_flag: false,
            resets_clock: false,
            scenes: Scenes::default(),
            debug_positions: Default::default(),
            transition: Transition::default(),
            view: View::default(),
            objects_ready: false,
            quit_time_left: 0.0,
            switches: Switches::default(),
            variables: new_variables(&env),
            strings: Strings::default(),
            system: System::default(),
            actors: Actors::default(),
            party: Party::default(),
            targets: Targets::default(),
            screen: Screen::default(),
            pictures: Pictures::default(),
            windows: Windows::default(),
            player: Player::default(),
            map: Map::new(&env),
            battle: Battle::default(),
            message: Message::default(),
            global_save: GlobalSave::new(new_variables(&env)),
            dynrpg: DynRpg::default(),
            ineluki: Ineluki::default(),
            destiny: Destiny::default(),
            report: Report::default(),
            env,
        };
        // The logo makes the objects again, with the same messages
        output::silently(|| super::program::init_game_objects(&mut game));
        game.objects_ready = false;
        game
    }

    /// `Output::Error`: the original ends the program here. The port notes the text,
    /// the caller returns as soon as possible, and the main loop ends after the frame.
    pub fn error(&mut self, message: fmt::Arguments) {
        output::log(Level::Error, message);
        self.report.error.get_or_insert_with(|| message.to_string());
    }

    #[inline]
    pub fn character(&self, id: CharId) -> &SaveMapEventBase {
        match id {
            CharId::Player => &self.player.data.base,
            CharId::Vehicle(which) => &self.vehicle(which).data.base,
            CharId::Event(index) => &self.map.events[index].data.base,
        }
    }

    #[inline]
    pub fn character_mut(&mut self, id: CharId) -> &mut SaveMapEventBase {
        match id {
            CharId::Player => &mut self.player.data.base,
            CharId::Vehicle(which) => &mut self.vehicle_mut(which).data.base,
            CharId::Event(index) => &mut self.map.events[index].data.base,
        }
    }

    /// `Game_Character::original_move_frequency`, which is not saved.
    pub fn original_move_frequency_mut(&mut self, id: CharId) -> &mut i32 {
        match id {
            CharId::Player => &mut self.player.original_move_frequency,
            CharId::Vehicle(which) => &mut self.vehicle_mut(which).original_move_frequency,
            CharId::Event(index) => &mut self.map.events[index].original_move_frequency,
        }
    }

    #[inline]
    pub fn vehicle(&self, which: VehicleType) -> &Vehicle {
        &self.map.vehicles[which as usize]
    }

    #[inline]
    pub fn vehicle_mut(&mut self, which: VehicleType) -> &mut Vehicle {
        &mut self.map.vehicles[which as usize]
    }

    /// `Game_Map::GetEvent`: the index of the event with this ID.
    pub fn event_index(&self, event_id: i32) -> Option<usize> {
        let events = &self.map.events;
        events.iter().position(|event| event.data.id == event_id)
    }

    pub fn event(&self, index: usize) -> &Event {
        &self.map.events[index]
    }

    pub fn event_mut(&mut self, index: usize) -> &mut Event {
        &mut self.map.events[index]
    }

    /// Panics if the event has no interpreter; an `InterpreterId` is only made for those.
    #[inline]
    pub fn interpreter(&self, id: InterpreterId) -> &Interpreter {
        match id {
            InterpreterId::Foreground => &self.map.foreground,
            InterpreterId::Event(index) => self.map.events[index].interpreter.as_ref().unwrap(),
            InterpreterId::Common(index) => {
                self.map.common_events[index].interpreter.as_ref().unwrap()
            }
            InterpreterId::Battle => &self.battle.interpreter.interpreter,
            InterpreterId::BattleHook => &self.battle.hook_interpreter.interpreter,
        }
    }

    #[inline]
    pub fn interpreter_mut(&mut self, id: InterpreterId) -> &mut Interpreter {
        match id {
            InterpreterId::Foreground => &mut self.map.foreground,
            InterpreterId::Event(index) => self.map.events[index].interpreter.as_mut().unwrap(),
            InterpreterId::Common(index) => {
                self.map.common_events[index].interpreter.as_mut().unwrap()
            }
            InterpreterId::Battle => &mut self.battle.interpreter.interpreter,
            InterpreterId::BattleHook => &mut self.battle.hook_interpreter.interpreter,
        }
    }

    /// The name of an interpreter for things that live longer than a frame.
    pub fn interpreter_key(&self, id: InterpreterId) -> InterpreterKey {
        match id {
            InterpreterId::Foreground => InterpreterKey::Foreground,
            InterpreterId::Event(index) => InterpreterKey::Event(self.map.events[index].data.id),
            InterpreterId::Common(index) => {
                InterpreterKey::Common(self.map.common_events[index].id)
            }
            InterpreterId::Battle => InterpreterKey::Battle,
            InterpreterId::BattleHook => InterpreterKey::BattleHook,
        }
    }

    /// `None` if the event is gone or has no interpreter any more.
    pub fn find_interpreter(&self, key: InterpreterKey) -> Option<InterpreterId> {
        match key {
            InterpreterKey::Foreground => Some(InterpreterId::Foreground),
            InterpreterKey::Event(id) => {
                let index = self.event_index(id)?;
                self.map.events[index].interpreter.as_ref()?;
                Some(InterpreterId::Event(index))
            }
            InterpreterKey::Common(id) => {
                let events = &self.map.common_events;
                let index = events.iter().position(|event| event.id == id)?;
                events[index].interpreter.as_ref()?;
                Some(InterpreterId::Common(index))
            }
            InterpreterKey::Battle => Some(InterpreterId::Battle),
            InterpreterKey::BattleHook => Some(InterpreterId::BattleHook),
        }
    }

    /// `Game_Battle::IsBattleRunning()`: from the start of a battle until its scene is gone.
    pub fn is_battle_running(&self) -> bool {
        self.env.is_battle_running
    }
}

/// Variables with the limits of the engine.
pub(super) fn new_variables(env: &Env) -> Variables {
    let (min, max) = env.variable_limits();
    Variables::new(min, max)
        // A damaged database can have limits that exclude each other
        .or_else(|| Variables::new(i32::MIN, i32::MAX))
        .expect("the widest range is valid")
}
