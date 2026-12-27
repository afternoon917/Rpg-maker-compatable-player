//! The scene of the map: `src/scene_map.cpp`.
//!
//! `map::update` can stop because a command needs the scene. The rest of the frame is then a
//! [`Continuation`] with the place to go on from.

use super::async_op::{AsyncOp, MapUpdateAsyncContext, SuspendedAt};
use super::env::FPS;
use super::game::Game;
use super::input::Button;
use super::player::{TeleportTarget, TeleportType};
use super::scene::{self, Continuation, SceneKind, SceneRequest, async_next};
use super::system::{self, Bgm, SystemTransition};
use super::transition::{self, Type};
use super::variables::Op;
use super::view::spriteset_map;
use super::{actors, dynrpg, load, map, message, pictures, player, save, screen, window_message};
use crate::files::savegame_name;
use crate::lcf::Music;

/// How a teleport goes on (`TeleportParams`)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TeleportParams {
    pub run_foreground_events: bool,
    pub erase_screen: bool,
    pub use_default_transition_in: bool,
    pub defer_recursive_teleports: bool,
}

/// A new one for each `push`
#[derive(Debug, Default)]
pub struct SceneMap {
    /// Number of the saved game that was loaded, 0 for a new game
    pub from_save_id: i32,
    pub screen_erased_by_event: bool,
    /// `Game::time` when the inn began
    pub inn_start: Option<i32>,
    pub activate_inn: bool,
    pub music_before_inn: Music,
    /// What goes on after an inn or a quick teleport
    pub map_async_continuation: Option<Continuation>,
    pub teleports_in_frame: u32,
    /// Saved games that commands have loaded, see [`MAX_LOADS_IN_FRAME`]
    pub loads_in_frame: u32,
    /// All operations of commands, see [`MAX_OPERATIONS_IN_FRAME`]
    pub operations_in_frame: u32,
}

/// Where the update of the map goes on, `None` from the start
type At = Option<MapUpdateAsyncContext>;

const THIS: SceneKind = SceneKind::Map;

/// With more the maps send the party to each other without end. The original calls itself until
/// the stack is full. Here they are inside of each other too, so not more than fit.
const MAX_TELEPORTS_IN_FRAME: u32 = 300;
/// The same for a saved game in which the next command loads it again
const MAX_LOADS_IN_FRAME: u32 = 10;
/// The same for an event that puts a copy of itself in its place, which does this again
const MAX_OPERATIONS_IN_FRAME: u32 = 20_000;

/// `GetRunForegroundEvents`
fn runs_foreground_events(kind: TeleportType) -> bool {
    kind == TeleportType::Foreground
}

/// For a teleport that was reserved before the scene began or came back
fn hidden_teleport(kind: TeleportType) -> TeleportParams {
    TeleportParams {
        run_foreground_events: runs_foreground_events(kind),
        erase_screen: false,
        use_default_transition_in: true,
        defer_recursive_teleports: false,
    }
}

pub fn start(game: &mut Game) {
    game.debug_positions = Default::default();
    spriteset_map::create(game);
    window_message::create(game);
    if game.scenes.map.from_save_id > 0 {
        let music = game.system.data.current_music.clone();
        system::bgm_stop(game);
        system::bgm_play(game, &music);
        dynrpg::load(game, game.scenes.map.from_save_id);
    } else {
        map::play_bgm(game);
    }
    screen::init_graphics(game);
    pictures::init_graphics(game);
    game.resets_clock = true;
    start2(game, None);
}

/// `StartFromSave`: the scene goes on with a saved game that a command has loaded.
pub fn start_from_save(game: &mut Game, save_id: i32) {
    game.scenes.map.from_save_id = save_id;
    start(game);
}

pub fn start2(game: &mut Game, mut at: At) {
    loop {
        map::update(game, &mut at, true);
        spriteset_map::update(game);
        let Some(suspended) = at else {
            break;
        };
        at = on_async_suspend(game, suspended, true, Continuation::MapStart2);
        if at.is_none() {
            return;
        }
    }
    if let Some(target) = game.player.teleport_target {
        start_pending_teleport(game, hidden_teleport(target.kind));
        return;
    }
    if game.transition.is_erased_not_active() {
        transition::init_show(game, Type::FadeIn, None);
    }
    async_next(game, THIS, Continuation::MapUpdateSceneCalling);
}

pub fn continue_(game: &mut Game, previous: SceneKind) {
    if previous == SceneKind::Battle {
        // `Game_Map::OnContinueFromBattle`
        let music = game.system.data.before_battle_music.clone();
        system::bgm_play(game, &music);
    }
    if let Some(target) = game.player.teleport_target {
        let tp = TeleportParams {
            defer_recursive_teleports: target.kind == TeleportType::Skill,
            ..hidden_teleport(target.kind)
        };
        finish_pending_teleport(game, tp);
        return;
    }
    spriteset_map::update(game);
}

pub fn transition_in(game: &mut Game, previous: SceneKind) {
    // A teleport has already set up a transition
    if game.transition.is_active() || game.scenes.map.screen_erased_by_event {
        return;
    }
    if previous == SceneKind::Battle {
        let kind = (game.system).transition(&game.env, SystemTransition::EndBattleShow);
        transition::init_show(game, kind, None);
        return;
    }
    scene::default_transition_in(game);
}

/// Also for scenes of later stages: it takes random numbers, and the state of the frame that
/// calls a scene is compared.
pub fn transition_out(game: &mut Game, next: SceneKind) {
    let keeps_erased = [
        SceneKind::Battle,
        SceneKind::Debug,
        SceneKind::Settings,
        SceneKind::Language,
    ];
    if !keeps_erased.contains(&next) {
        game.scenes.map.screen_erased_by_event = false;
    }
    match next {
        SceneKind::Debug => transition::init_erase(game, Type::CutOut, None),
        // The screen is dark already: nothing for 40 frames
        SceneKind::Battle if game.transition.is_erased_not_active() => {
            transition::init_erase(game, Type::None, Some(40));
        }
        SceneKind::Battle => {
            let kind = (game.system).transition(&game.env, SystemTransition::BeginBattleErase);
            match kind {
                // RPG_RT flashes and then waits 40 frames
                Type::None => transition::init_erase(game, Type::CutOut, Some(40)),
                _ => transition::init_erase(game, kind, None),
            }
            transition::prepend_flashes(game, [31; 3], 31, 10, 2);
        }
        SceneKind::Gameover => transition::init_erase(game, Type::FadeOut, None),
        SceneKind::Title => {
            system::bgm_stop(game);
            scene::default_transition_out(game);
        }
        _ => scene::default_transition_out(game),
    }
}

pub fn update(game: &mut Game) {
    if game.scenes.map.activate_inn {
        update_inn(game);
        return;
    }
    update_stage1(game, None);
}

pub fn update_stage1(game: &mut Game, mut at: At) {
    loop {
        map::update(game, &mut at, false);
        spriteset_map::update(game);
        let Some(suspended) = at else {
            break;
        };
        at = on_async_suspend(game, suspended, false, Continuation::MapUpdateStage1);
        if at.is_none() {
            return;
        }
    }
    async_next(game, THIS, Continuation::MapUpdateStage2);
}

pub fn update_stage2(game: &mut Game) {
    if let Some(target) = game.player.teleport_target {
        let tp = TeleportParams {
            run_foreground_events: runs_foreground_events(target.kind),
            erase_screen: true,
            use_default_transition_in: false,
            defer_recursive_teleports: false,
        };
        start_pending_teleport(game, tp);
        return;
    }
    update_scene_calling(game);
}

/// Changes to the scene that a command or a key wants.
pub fn update_scene_calling(game: &mut Game) {
    let mut call = game.scenes.take_requested_scene(THIS);
    let mut or_key = |button: Button, request: SceneRequest| {
        if call.is_none() && game.input.is_triggered(button) {
            call = Some(request);
        }
    };
    or_key(Button::SettingsMenu, SceneRequest::Settings);
    if game.env.debug_flag {
        or_key(Button::DebugMenu, SceneRequest::Debug);
        or_key(Button::DebugSave, SceneRequest::Save);
    }
    if let Some(request) = call {
        scene::push(game, request);
    }
}

fn start_pending_teleport(game: &mut Game, tp: TeleportParams) {
    if !game.transition.is_erased_not_active() && tp.erase_screen {
        let kind = (game.system).transition(&game.env, SystemTransition::TeleportErase);
        transition::init_erase(game, kind, None);
    }
    async_next(game, THIS, Continuation::MapFinishPendingTeleport(tp));
}

pub fn finish_pending_teleport(game: &mut Game, tp: TeleportParams) {
    game.scenes.map.teleports_in_frame += 1;
    if game.scenes.map.teleports_in_frame > MAX_TELEPORTS_IN_FRAME {
        game.error(format_args!("Teleports without end between maps."));
        return;
    }
    let old_map_id = game.map_id();
    player::perform_teleport(game);
    if game.report.error.is_none() {
        if game.map_id() != old_map_id {
            spriteset_map::refresh(game);
        }
        finish_pending_teleport2(game, None, tp);
    }
}

/// The new map runs its first update while the screen is dark.
pub fn finish_pending_teleport2(game: &mut Game, mut at: At, mut tp: TeleportParams) {
    loop {
        map::update(game, &mut at, true);
        spriteset_map::update(game);
        let Some(suspended) = at else {
            break;
        };
        at = on_async_suspend(game, suspended, true, |at| {
            Continuation::MapFinishPendingTeleport2(at, tp)
        });
        if at.is_none() {
            return;
        }
    }
    // Teleport and escape skills ignore a teleport of the new map until its first frame
    if !tp.defer_recursive_teleports && game.player.teleport_target.is_some() {
        tp.erase_screen = false;
        start_pending_teleport(game, tp);
        return;
    }
    if tp.use_default_transition_in {
        if game.transition.is_erased_not_active() {
            transition::init_show(game, Type::FadeIn, None);
        }
    } else if !game.scenes.map.screen_erased_by_event {
        let kind = (game.system).transition(&game.env, SystemTransition::TeleportShow);
        transition::init_show(game, kind, None);
    }
    async_next(
        game,
        THIS,
        Continuation::MapFinishPendingTeleport3(None, tp),
    );
}

/// The event that teleported goes on as soon as the map is visible.
pub fn finish_pending_teleport3(game: &mut Game, mut at: At, mut tp: TeleportParams) {
    if tp.run_foreground_events {
        loop {
            let op = map::update_foreground_events(game, at.is_some());
            spriteset_map::update(game);
            let Some(op) = op else {
                break;
            };
            let suspended = MapUpdateAsyncContext {
                op,
                at: SuspendedAt::Foreground,
            };
            at = on_async_suspend(game, suspended, true, |at| {
                Continuation::MapFinishPendingTeleport3(at, tp)
            });
            if at.is_none() {
                return;
            }
        }
        if !tp.defer_recursive_teleports && game.player.teleport_target.is_some() {
            tp.erase_screen = false;
            start_pending_teleport(game, tp);
            return;
        }
    }
    async_next(game, THIS, Continuation::MapUpdateSceneCalling);
}

/// `OnAsyncSuspend`: does the operation of a command. When it is over, the scene goes on with
/// `then(at)`.
///
/// If it is over at once this returns `at`, and the caller goes on itself. The original calls it
/// from here, so the stack gets full when an event has thousands of such commands in a frame.
fn on_async_suspend(
    game: &mut Game,
    at: MapUpdateAsyncContext,
    is_preupdate: bool,
    then: impl FnOnce(At) -> Continuation,
) -> At {
    let op = at.op.clone();
    if scene::check_scene_exit(game, &op) {
        return None;
    }
    game.scenes.map.operations_in_frame += 1;
    if game.scenes.map.operations_in_frame > MAX_OPERATIONS_IN_FRAME {
        game.error(format_args!("An event interrupts the map without end."));
        return None;
    }
    let at = Some(at);
    match op {
        AsyncOp::EraseScreen(kind) => {
            match kind {
                // RPG_RT waits 30 frames, then the screen gets black
                Type::None => transition::init_erase(game, Type::CutOut, Some(30)),
                _ => transition::init_erase(game, kind, None),
            }
            if !is_preupdate {
                // Else the scene shows the screen again
                game.scenes.map.screen_erased_by_event = true;
            }
        }
        AsyncOp::ShowScreen(kind) => {
            transition::init_show(game, kind, None);
            game.scenes.map.screen_erased_by_event = false;
        }
        AsyncOp::CallInn => {
            let map = &mut game.scenes.map;
            map.activate_inn = true;
            map.inn_start = None;
            map.music_before_inn = game.system.data.current_music.clone();
            map.map_async_continuation = Some(then(at));
            system::bgm_fade(game, 800, false);
            update_inn(game);
            return None;
        }
        AsyncOp::QuickTeleport { map_id, x, y } => {
            // A teleport that was reserved before comes after this one
            let original = game.player.teleport_target;
            game.player.reserve_teleport(TeleportTarget {
                map_id,
                x,
                y,
                direction: None,
                kind: TeleportType::AsyncQuick,
            });
            if scene::is_async_pending(game) {
                game.scenes.map.map_async_continuation = Some(then(at));
                async_next(game, THIS, Continuation::MapPerformAsyncTeleport(original));
                return None;
            }
            finish_async_teleport(game, original);
        }
        AsyncOp::CloneMapEvent {
            map_id,
            source,
            x,
            y,
            target,
            name,
        } => {
            map::clone_map_event(game, (map_id, source), (x, y), target, &name);
        }
        AsyncOp::DestroyMapEvent { target } => map::destroy_map_event(game, target),
        AsyncOp::Save { slot, result_var } => {
            let is_saved = save::save(game, slot);
            if result_var > 0 {
                game.variables.op(result_var, Op::Set, is_saved.into());
                game.map.set_need_refresh(true);
            }
        }
        AsyncOp::Load { slot } => {
            game.scenes.map.loads_in_frame += 1;
            if game.scenes.map.loads_in_frame > MAX_LOADS_IN_FRAME {
                game.error(format_args!("A saved game loads itself without end."));
                return None;
            }
            let name = savegame_name(slot);
            let name = game.files.save.find(&name).unwrap_or(name);
            load::load_savegame(game, &name, slot);
        }
        AsyncOp::Yield | AsyncOp::YieldRepeat => {}
        // Done by `check_scene_exit`, or only in battles
        AsyncOp::ExitGame | AsyncOp::ToTitle | AsyncOp::TerminateBattle { .. } => {}
    }
    if scene::is_async_pending(game) {
        async_next(game, THIS, then(at));
        return None;
    }
    at.filter(|_| game.report.error.is_none())
}

/// `PerformAsyncTeleport`
pub fn perform_async_teleport(game: &mut Game, original: Option<TeleportTarget>) {
    finish_async_teleport(game, original);
    go_on(game);
}

fn finish_async_teleport(game: &mut Game, original: Option<TeleportTarget>) {
    player::perform_teleport(game);
    game.player.teleport_target = original;
    spriteset_map::refresh(game);
}

fn go_on(game: &mut Game) {
    if let Some(then) = game.scenes.map.map_async_continuation.take() {
        async_next(game, THIS, then);
    }
}

pub fn start_inn(game: &mut Game) {
    let music = game.system.system_bgm(&game.env, Bgm::Inn).clone();
    if system::is_stop_music_filename(game, &music.name) {
        finish_inn(game);
        return;
    }
    system::bgm_play(game, &music);
}

fn finish_inn(game: &mut Game) {
    // Shows the screen also if an event erased it before
    game.scenes.map.screen_erased_by_event = false;
    transition::init_show(game, Type::FadeIn, None);
    let music = game.scenes.map.music_before_inn.clone();
    system::bgm_play(game, &music);
    let ids: Vec<i32> = game.party.actor_ids().collect();
    for actor_id in ids {
        actors::full_heal(game, actor_id);
    }
    game.scenes.map.activate_inn = false;
    game.scenes.map.inn_start = None;
    go_on(game);
}

fn update_inn(game: &mut Game) {
    if message::is_message_active(game) {
        // Only the message goes on. The original drops an operation that it returns here
        message::update(game);
        return;
    }
    let Some(start) = game.scenes.map.inn_start else {
        transition::init_erase(game, Type::FadeOut, None);
        game.scenes.map.inn_start = Some(game.time);
        async_next(game, THIS, Continuation::MapStartInn);
        return;
    };
    // Until the music has ended once, but not longer than 10 seconds
    let passed = f64::from(game.time.wrapping_sub(start)) * game.system.options.frame_length();
    if game.audio.is_music_playing()
        && !game.audio.has_music_played_once(game.frames)
        && passed <= f64::from(10 * FPS)
    {
        return;
    }
    system::bgm_stop(game);
    finish_inn(game);
}
