//! From the start of the program to the end of a frame: `src/player.cpp`.

use super::actors::Actors;
use super::game::Game;
use super::input::{self, Button};
use super::map::Map;
use super::scene::{self, SceneEntry, SceneKind};
use super::{output, party, player, screen, system, transition};
use crate::setup::GameSetup;

/// What the command line says about the start (`Player::...` flags). `--new-game` is in
/// `GameConfig`, `--test-play` in `Env`.
#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    pub hide_title: bool,
    /// 0 without. M4
    pub load_game_id: i32,
    pub start_map_id: Option<i32>,
    pub start_position: Option<(i32, i32)>,
    /// Empty for the party of the database
    pub start_party: Vec<i32>,
    /// `--language`; empty for the language of the game itself
    pub language: Option<String>,
}

/// Makes the game and pushes the first scene (`Player::Init` and `Run`). The caller sets
/// `game.input.source` for a replay.
pub fn start(setup: GameSetup, options: StartOptions, seed: i32) -> Game {
    let mut game = Game::new(setup.env, setup.files);
    game.start = options;
    game.has_savegame = setup.has_savegame;
    game.scenes.extra_logos = setup.extra_logos;
    game.rand.seed(seed);
    // The one at the bottom does nothing. Coming to it ends the program
    game.scenes.stack.push(SceneEntry::default());
    scene::push(&mut game, SceneKind::Logo);
    game.scenes.shown = SceneKind::Logo;
    game
}

/// What a frame was for the outside
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// It counts, and there are more.
    Done,
    /// It counts, but the scene that it entered is not ported: the last one.
    /// `report.missing_scene` has the name.
    MissingScene,
    /// `Output::Error`: the frame does not count, there are no more. `report.error` has the
    /// text.
    Error,
    /// The program was left. This frame does not count.
    Over,
}

/// One frame (`MainLoop`).
pub fn main_loop(game: &mut Game) -> Frame {
    // `UpdateInput`
    if game.objects_ready {
        game.reset_flag |= game.quit_time_left <= 0;
    }
    scene::main_function(game);
    if game.report.error.is_some() {
        return Frame::Error;
    }
    // `Draw`
    if !game.transition.is_active() && !game.transition.is_erased_not_active() {
        screen::create_weather_overlay(game);
    }
    if game.report.missing_scene.is_some() {
        return Frame::MissingScene;
    }
    if !game.transition.is_active() && game.scenes.current() == SceneKind::Null {
        return Frame::Over;
    }
    Frame::Done
}

/// `Player::Update`. Without `update_scene` only the input and what the scene waits for go on.
pub fn update(game: &mut Game, mut update_scene: bool) {
    if game.exit_flag {
        scene::pop_until(game, SceneKind::Null);
    } else if game.reset_flag && !scene::is_async_pending(game) {
        game.reset_flag = false;
        if scene::return_to_title(game) {
            system::bgm_fade(game, 800, false);
            // Not before it was set up
            update_scene = false;
        }
    }

    if update_scene {
        game.frames = game.frames.wrapping_add(1);
        if game.objects_ready {
            game.system.inc_frame_counter();
        }
    }
    input::update(game);
    update_quit(game);
    if game.transition.is_active() {
        transition::update(game);
    } else if let Some(entry) = game.scenes.stack.last_mut() {
        entry.delay_frames = (entry.delay_frames - 1).max(0);
    }
    if update_scene {
        scene::update(game);
    }
}

/// `Game_Quit::Update`: the game goes back to the title when RESET is held for 2 seconds.
fn update_quit(game: &mut Game) {
    let scenes = &game.scenes;
    if !game.objects_ready
        || scenes.current() == SceneKind::Title
        || !scenes.contains(SceneKind::Title)
        || !game.input.is_pressed(Button::Reset)
    {
        game.quit_time_left = quit_time(game);
    } else {
        game.quit_time_left = (game.quit_time_left - 1).max(0);
    }
}

fn quit_time(game: &Game) -> i32 {
    2 * 60 + i32::from(!game.env.debug_flag)
}

/// `Player::ResetGameObjects`: everything as before a new game. Limits that came from
/// `RPG_RT.exe` are lost then, as in the original.
pub fn reset_game_objects(game: &mut Game) {
    game.env.constants = Default::default();
    let env = &game.env;
    game.switches = Default::default();
    game.switches.set_lower_limit(env.db.switches.len());
    game.variables = super::game::new_variables(env);
    game.variables.set_lower_limit(env.db.variables.len());
    game.strings = Default::default();
    game.screen = Default::default();
    game.pictures = Default::default();
    game.windows = Default::default();
    game.actors = Actors::new(env);
    game.map = Map::new(env);
    game.system = Default::default();
    game.targets = Default::default();
    game.party = Default::default();
    game.player = Default::default();
    game.quit_time_left = quit_time(game);
}

/// The end of `Player::CreateGameObjects`. What comes before it is `setup::load`.
pub fn create_game_objects(game: &mut Game) {
    // The objects are still made with the limits of the engine
    let constants = game.env.constants.clone();
    reset_game_objects(game);
    game.env.constants = constants;
    game.objects_ready = true;
}

/// `Player::SetupNewGame` and `OnMapFileReady`
pub fn setup_new_game(game: &mut Game) {
    system::bgm_fade(game, 800, true);
    game.system.data.frame_count = 0;
    game.scenes.title.game_was_started = true;
    game.system.data.atb_mode = game.env.db.battlecommands.easyrpg_default_atb_mode;
    party::setup_new_game(game);

    let start = &game.env.tree.start;
    let map_id = game.start.start_map_id.unwrap_or(start.party_map_id);
    let position = game.start.start_position;
    let (x, y) = position.unwrap_or((start.party_x, start.party_y));
    if !game.start.start_party.is_empty() {
        game.party.data.party.clear();
        for actor_id in game.start.start_party.clone() {
            party::add_actor(game, actor_id);
        }
    }
    output::debug(format_args!("Starting on map {map_id} at ({x}, {y})"));
    player::move_to(game, map_id, x, y);
    scene::push(game, SceneKind::Map);
}
