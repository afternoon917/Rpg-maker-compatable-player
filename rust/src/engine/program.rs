//! From the start of the program to the end of a frame: `src/player.cpp`.

use super::actors::Actors;
use super::config_file;
use super::env::{FPS, SCREEN_SIZE};
use super::game::Game;
use super::global_save::{self, GlobalSave};
use super::input::{self, Button};
use super::map::Map;
use super::scene::{self, SceneEntry, SceneKind, SceneRequest};
use super::scene_battle::{self, BattleArgs};
use super::variables::Op;
use super::view::list;
use super::view::{self, message_overlay, quit_window};
use super::{
    actors, destiny, dynrpg, file_font, ineluki, output, party, player, runtime_patches, system,
    transition,
};
use crate::lcf::{self, Item};
use crate::setup::GameSetup;

/// What the command line says about the start (`Player::...` flags). `--new-game` is in
/// `GameConfig`, `--test-play` in `Env`.
#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    pub hide_title: bool,
    /// Goes on with this saved game, 0 without
    pub load_game_id: i32,
    pub start_map_id: Option<i32>,
    pub start_x: Option<i32>,
    pub start_y: Option<i32>,
    /// Empty for the party of the database
    pub start_party: Vec<i32>,
    /// `--language`; empty for the language of the game itself
    pub language: Option<String>,
    /// The time in saved games in seconds since 1970, `None` for that of the clock
    pub fixed_time: Option<i64>,
    /// `--battle-test`: a battle in place of the title
    pub battle_test: Option<BattleTest>,
}

/// `Game_Battle::battle_test`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BattleTest {
    pub troop_id: i32,
    /// This and the rest only for 2003
    pub formation: i32,
    pub condition: i32,
    pub terrain_id: i32,
}

/// Makes the game and pushes the first scene (`Player::Init` and `Run`). The caller sets
/// `game.input.source` for a replay.
pub fn start(setup: GameSetup, options: StartOptions, seed: i32) -> Game {
    let mut game = Game::new(setup.env, setup.files);
    game.start = options;
    game.scenes.extra_logos = setup.extra_logos;
    game.rand.seed(seed);
    // The one at the bottom does nothing. Coming to it ends the program
    game.scenes.stack.push(SceneEntry::default());
    scene::push(&mut game, SceneRequest::Logo);
    // The original learns the size of the game when it reads it, after the first frame
    let env = &mut game.env;
    game.scenes.logo.game_size = Some((env.screen_width, env.screen_height));
    (env.screen_width, env.screen_height) = SCREEN_SIZE;
    view::start(&mut game);
    message_overlay::start(&mut game, setup.messages);
    list::change_scene(&mut game);
    game
}

/// What a frame was for the outside
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// It counts, and there are more.
    Done,
    /// `Output::Error`: the frame does not count, there are no more. `report.error` has the
    /// text.
    Error,
    /// The program was left. This frame does not count.
    Over,
}

/// One frame with its picture (`MainLoop`).
pub fn main_loop(game: &mut Game) -> Frame {
    let frame = next_frame(game);
    if frame != Frame::Error {
        view::draw(game);
    }
    frame
}

/// One frame without its picture. The app draws only the last of several frames.
pub fn next_frame(game: &mut Game) -> Frame {
    game.time = game.time.wrapping_add(1);
    if game.start.fixed_time.is_some() {
        dynrpg::next_frame(game);
    }
    game.images.next_frame();
    update_input(game);
    scene::main_function(game);
    file_font::tell_error(game);
    if game.report.error.is_some() {
        return Frame::Error;
    }
    message_overlay::update(game);
    scene::end_covered_battle(game);
    if !game.transition.is_active() && game.scenes.current() == SceneKind::Null {
        // `Player::Exit`
        if game.player_settings.settings_autosave {
            config_file::save(game, true);
        }
        global_save::save(game, true);
        return Frame::Over;
    }
    Frame::Done
}

/// `UpdateInput`, before each frame. For a picture without any frame the app calls it itself.
pub fn update_input(game: &mut Game) {
    if game.objects_ready {
        game.reset_flag |= game.quit_time_left <= 0.0;
    }
    if game.input.is_triggered(Button::ShowLog) {
        message_overlay::toggle_all(game);
    }
    if game.input.is_triggered(Button::ToggleFps) {
        game.player_settings.video.toggle_fps();
    }
}

/// `IncFrame`
pub fn inc_frame(game: &mut Game) {
    game.frames = game.frames.wrapping_add(1);
    if game.objects_ready {
        game.system.inc_frame_counter();
    }
}

/// `Player::Update`. Without `update_scene` only the input and what the scene waits for go on.
pub fn update(game: &mut Game, mut update_scene: bool) {
    if game.exit_flag {
        scene::pop_until(game, SceneKind::Null);
    } else if game.reset_flag && !scene::is_async_pending(game) {
        game.reset_flag = false;
        if scene::return_to_title(game) {
            system::bgm_fade(game, 800, false);
            game.audio.stop_sounds();
            // Not before it was set up
            update_scene = false;
        }
    }

    if update_scene {
        inc_frame(game);
    }
    input::update(game);
    // Not with the other keys of `next_frame`: the first frame of a scene has no input, and
    // the key would count twice
    if game.input.is_triggered(Button::ToggleFullscreen) {
        game.player_settings.toggle_fullscreen();
    }
    update_quit(game);
    if game.transition.is_active() {
        transition::update(game);
    } else if let Some(entry) = game.scenes.stack.last_mut() {
        entry.delay_frames = (entry.delay_frames - 1).max(0);
    }
    if update_scene {
        if game.objects_ready {
            ineluki::update(game);
            dynrpg::on_frame(game);
        }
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
        quit_window::update(game, None);
    } else {
        if game.quit_time_left > 0.0 {
            game.quit_time_left -= game.system.options.frame_length();
        }
        quit_window::update(game, Some(game.quit_time_left));
    }
}

fn quit_time(game: &Game) -> f64 {
    f64::from(2 * FPS + i32::from(!game.env.debug_flag))
}

/// `Player::ResetGameObjects`: everything as before a new game. Limits that came from
/// `RPG_RT.exe` are lost then, as in the original.
pub fn reset_game_objects(game: &mut Game) {
    global_save::save(game, true);
    init_game_objects(game);
    game.resets_clock = true;
    system::reload_system_graphic(game);
    runtime_patches::on_reset_game_objects(game);
}

/// A variable of the patch PowerMode2003 tells whether there is a saved game.
pub fn set_has_savegame(game: &mut Game) {
    const HAS_SAVEGAME: i32 = 1;
    if game.env.config.patch_powermode != 0 {
        let has_savegame = i32::from(game.files.save.has_savegame());
        game.variables.op(HAS_SAVEGAME, Op::Set, has_savegame);
    }
}

/// The objects themselves, without loading a file
pub(super) fn init_game_objects(game: &mut Game) {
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
    let parallax = std::mem::take(&mut game.map.parallax);
    game.map = Map::new(env);
    game.map.parallax = parallax;
    game.system = Default::default();
    game.targets = Default::default();
    game.party = Default::default();
    game.player = Default::default();
    game.global_save = GlobalSave {
        // It still is after `reset_game_objects` if it could not be saved
        is_open: game.global_save.is_open,
        ..GlobalSave::new(super::game::new_variables(&game.env))
    };
    game.dynrpg = Default::default();
    game.ineluki = Default::default();
    game.destiny = Default::default();
    game.quit_time_left = quit_time(game);
    view::reset_game_objects(game);
}

/// The end of `Player::CreateGameObjects`. What comes before it is `setup::load`.
pub fn create_game_objects(game: &mut Game) {
    message_overlay::add_messages_of_setup(game);
    if let Some((width, height)) = game.scenes.logo.game_size.take() {
        (game.env.screen_width, game.env.screen_height) = (width, height);
    }
    // The objects are still made with the limits of the engine
    let constants = game.env.constants.clone();
    reset_game_objects(game);
    game.env.constants = constants;
    let (min, max) = game.env.variable_limits();
    if min >= max {
        game.error(format_args!("Variables: Invalid var range: [{min}, {max}]"));
    }
    game.objects_ready = true;
    file_font::load(game);
    if game.env.is_patch_key_patch() {
        ineluki::autorun(game);
    }
    if game.env.is_patch_destiny() {
        destiny::load(game);
    }
}

/// `Player::SetupNewGame` and `OnMapFileReady`
pub fn setup_new_game(game: &mut Game) {
    system::bgm_fade(game, 800, true);
    game.system.data.frame_count = 0;
    game.scenes.restart_title = true;
    game.system.data.atb_mode = game.env.db.battlecommands.easyrpg_default_atb_mode;
    party::setup_new_game(game);
    dynrpg::on_new_game(game);

    let start = &game.env.tree.start;
    let map_id = game.start.start_map_id.unwrap_or(start.party_map_id);
    let x = game.start.start_x.unwrap_or(start.party_x);
    let y = game.start.start_y.unwrap_or(start.party_y);
    if !game.start.start_party.is_empty() {
        game.party.data.party.clear();
        for actor_id in game.start.start_party.clone() {
            party::add_actor(game, actor_id);
        }
    }
    output::debug(format_args!("Starting on map {map_id} at ({x}, {y})"));
    player::move_to(game, map_id, x, y);
    scene::push(game, SceneRequest::Map { from_save_id: 0 });
}

/// `Player::SetupBattleTest`: a battle with the party of the database for it
pub fn setup_battle_test(game: &mut Game, test: &BattleTest) {
    let background = &game.env.db.system.battletest_background;
    let troop_id = test.troop_id;
    let mut args = BattleArgs {
        troop_id,
        background: background.clone(),
        // 2000 does not ask for it
        terrain_id: 1,
        ..Default::default()
    };
    if game.env.is_rpg2k3() {
        let (formation, condition) = (test.formation, test.condition);
        let terrain_id = match formation {
            lcf::System::BATTLE_FORMATION_TERRAIN => test.terrain_id,
            _ => 1,
        };
        output::debug(format_args!(
            "BattleTest Mode 2k3 troop=({troop_id}) background=({background}) \
             formation=({formation}) condition=({condition}) terrain=({terrain_id})"
        ));
        args = BattleArgs {
            formation,
            condition,
            terrain_id,
            ..args
        };
    } else {
        output::debug(format_args!(
            "BattleTest Mode 2k troop=({troop_id}) background=({background})"
        ));
    }
    if lcf::element(&game.env.db.troops, troop_id).is_none() {
        game.error(format_args!(
            "BattleTest: Invalid Monster Party ID {troop_id}"
        ));
        return;
    }
    setup_test_party(game);
    game.env.debug_flag = true;
    let request = scene_battle::create(game, args);
    scene::push(game, request);
}

/// `Game_Party::SetupBattleTest`
fn setup_test_party(game: &mut Game) {
    game.party.data.party.clear();
    let db = game.env.db.clone();
    for member in &db.system.battletest_data {
        party::add_actor(game, member.actor_id);
        // The original crashes without the actor
        let Some(actor) = game.actors.get_mut(member.actor_id) else {
            continue;
        };
        for (equip_type, item_id) in [
            (Item::TYPE_WEAPON, member.weapon_id),
            (Item::TYPE_SHIELD, member.shield_id),
            (Item::TYPE_ARMOR, member.armor_id),
            (Item::TYPE_HELMET, member.helmet_id),
            (Item::TYPE_ACCESSORY, member.accessory_id),
        ] {
            // The editor leaves garbage in the upper half
            let item_id = Some(item_id & 0xFFFF);
            let item_id = item_id.filter(|&id| lcf::element(&db.items, id).is_some());
            actor.set_equipment(&game.env, equip_type, item_id.unwrap_or(0));
        }
        actors::change_level(game, member.actor_id, member.level, None);
        if let Some(actor) = game.actors.get_mut(member.actor_id) {
            actor.set_hp(&game.env, actor.max_hp(&game.env));
            actor.set_sp(&game.env, actor.max_sp(&game.env));
        }
    }
}
