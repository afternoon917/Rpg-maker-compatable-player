//! The state in the form of a saved game: `Scene_Save::Save` and `Game_Map::PrepareSave`.
//! The trace hashes it, so it is made for every compared frame.

use std::time::SystemTime;

use super::battler::{self, BattlerId};
use super::game::Game;
use super::scene::SceneKind;
use super::vehicle::VehicleType;
use super::{dynrpg, output, pictures};
use crate::files::savegame_name;
use crate::lcf::{self, Save, SaveCommonEvent, SaveSystem, SaveTitle};
use crate::probe::fnv1a;
use crate::text::Encoding;

/// `PLAYER_SAVEGAME_VERSION`: version 0.8.1 of EasyRPG
pub const VERSION: i32 = 810;

/// `Scene_Save::Save`: writes the file with this number. False if this fails; the player sees
/// a warning, and a file that was there before is still there.
///
/// The original does not notice a full disk: then the old file is lost without a word.
pub fn save(game: &mut Game, slot: i32) -> bool {
    let name = savegame_name(slot);
    let name = game.files.save.find(&name).unwrap_or(name);
    output::debug(format_args!("Saving to {name}"));

    let old = (game.system.data.save_slot, game.system.data.save_count);
    let bytes = make_file(game, slot).map_err(std::io::Error::other);
    if let Err(error) = bytes.and_then(|bytes| game.files.save.write(&name, &bytes)) {
        output::debug(format_args!("{error}"));
        output::warning(format_args!("Failed saving to {name}"));
        (game.system.data.save_slot, game.system.data.save_count) = old;
        return false;
    }
    dynrpg::save(game, slot);
    true
}

/// The content of the file. The game counts that it was saved.
pub fn make_file(game: &mut Game, slot: i32) -> lcf::Result<Vec<u8>> {
    if game.pictures.count() > pictures::MAX_SAVED_PICTURES {
        return Err(lcf::Error("There are too many pictures"));
    }
    let mut save = fill_save(game);
    save.title = title(game);
    save.system.save_slot = slot;
    // The texts of a translation do not always fit into the encoding of the game
    let codepage = if game.env.language.is_some() {
        65001
    } else {
        0
    };
    save.prepare_save(VERSION, codepage, now(game));
    save.system.scene = rpg_rt_scene(game.scenes.current());
    if game.env.is_rpg2k() {
        for event in &mut save.map_info.events {
            event.base.map_id = 0;
        }
    }
    let system = &mut game.system.data;
    system.save_slot = slot;
    system.save_count = save.system.save_count;
    save.write(game.env.lcf_engine(), game.env.encoding)
}

/// Seconds since 1970
pub fn now(game: &Game) -> i64 {
    game.start.fixed_time.unwrap_or_else(|| {
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        time.map_or(0, |time| time.as_secs() as i64)
    })
}

/// What the list of the saved games shows
fn title(game: &Game) -> SaveTitle {
    let env = &game.env;
    let mut title = SaveTitle::default();
    for (index, id) in game.party.actor_ids().take(4).enumerate() {
        let Some(actor) = game.actors.get(id) else {
            continue;
        };
        let (face_name, face_id) = match index {
            0 => (&mut title.face1_name, &mut title.face1_id),
            1 => (&mut title.face2_name, &mut title.face2_id),
            2 => (&mut title.face3_name, &mut title.face3_id),
            _ => (&mut title.face4_name, &mut title.face4_id),
        };
        let (name, face) = actor.face(env);
        face_name.push_str(name);
        *face_id = face;
        if index == 0 {
            title.hero_name = actor.name(env).to_owned();
            title.hero_level = actor.level();
            title.hero_hp = actor.hp();
        }
    }
    title
}

/// `Scene::rpgRtSceneFromSceneType`
fn rpg_rt_scene(kind: SceneKind) -> i32 {
    match kind {
        SceneKind::Null | SceneKind::GameBrowser | SceneKind::Logo => -1,
        SceneKind::Title => SaveSystem::SCENE_TITLE,
        SceneKind::Map => SaveSystem::SCENE_MAP,
        SceneKind::Menu
        | SceneKind::Item
        | SceneKind::Skill
        | SceneKind::Equip
        | SceneKind::ActorTarget
        | SceneKind::Status
        | SceneKind::Teleport
        | SceneKind::Order
        | SceneKind::End
        | SceneKind::Settings
        | SceneKind::Language => SaveSystem::SCENE_MENU,
        SceneKind::File | SceneKind::Save | SceneKind::Load => SaveSystem::SCENE_FILE,
        SceneKind::Battle => SaveSystem::SCENE_BATTLE,
        SceneKind::Shop => SaveSystem::SCENE_SHOP,
        SceneKind::Name => SaveSystem::SCENE_NAME,
        SceneKind::Gameover => SaveSystem::SCENE_GAME_OVER,
        SceneKind::Debug => SaveSystem::SCENE_DEBUG,
    }
}

/// All chunks as the driver of the original fills them (`FillAll` in `reference/host/play.cpp`).
/// What an object keeps in another form is put together by its `save_data`.
pub fn fill_save(game: &Game) -> Save {
    let mut save = Save {
        party_location: game.player.data.clone(),
        targets: game.targets.save_data(),
        system: game.system.data.clone(),
        inventory: game.party.data.clone(),
        actors: game.actors.save_data(),
        screen: game.screen.data.clone(),
        pictures: game.pictures.save_data(&game.env, &game.view),
        ..Default::default()
    };
    save.system.switches = game.switches.data().to_vec();
    save.system.variables = game.variables.data().to_vec();
    save.system.maniac_strings = game.strings.save_data();
    save.easyrpg_data.windows = game.windows.save_data();
    prepare_map(game, &mut save);
    save
}

/// `Game_Map::PrepareSave`
fn prepare_map(game: &Game, save: &mut Save) {
    let (env, map) = (&game.env, &game.map);
    save.foreground_event_execstate = map.foreground.save_state(env);
    save.boat_location = game.vehicle(VehicleType::Boat).data.clone();
    save.ship_location = game.vehicle(VehicleType::Ship).data.clone();
    save.airship_location = game.vehicle(VehicleType::Airship).data.clone();

    save.map_info = map.info.clone();
    // 0 means the chipset of the map. Else it is the number that the chipset itself has, which
    // can be any in a damaged database
    save.map_info.chipset_id = match super::map::chipset(game).map_or(0, |chipset| chipset.id) {
        chipset if chipset == map.data.chipset_id => 0,
        chipset => chipset,
    };
    if map.info.encounter_steps == super::map::map_info(game, game.map_id()).encounter_steps {
        save.map_info.encounter_steps = -1;
    }
    save.map_info.events = (map.events.iter())
        .map(|event| event.save_data(env))
        .collect();
    save.panorama = map.panorama.clone();
    save.common_events = (map.common_events.iter())
        .map(|event| SaveCommonEvent {
            id: event.id,
            parallel_event_execstate: event.save_data(env),
        })
        .collect();
}

/// Number and hash of every chunk of the file, as in the trace of `reference/host/play.cpp`:
/// 65 system with switches and variables, 66 screen, 67 pictures, 68 player, 69 to 6b
/// vehicles, 6c actors, 6d party, 6e targets, 6f the map and its events with their parallel
/// interpreters, 70 panorama, 71 the foreground interpreter, 72 common events.
pub fn chunk_hashes(game: &Game) -> Vec<(u32, u64)> {
    let utf8 = Encoding::for_name("UTF-8").expect("UTF-8 is known");
    let bytes = fill_save(game)
        .write(game.env.lcf_engine(), utf8)
        .expect("no code page is set");
    let mut rest = bytes.as_slice();
    let header = number(&mut rest) as usize;
    rest = &rest[header..];
    let mut hashes = Vec::new();
    while !rest.is_empty() {
        let id = number(&mut rest);
        if id == 0 {
            break;
        }
        let size = number(&mut rest) as usize;
        let (chunk, after) = rest.split_at(size);
        hashes.push((id, fnv1a(chunk)));
        rest = after;
    }
    hashes
}

/// The end of a line of the trace, after the number of the frame (`TraceState` in `play.cpp`).
/// The chunks are the slow part.
pub fn trace_state(game: &Game, with_chunks: bool) -> String {
    let scene = game.scenes.current().name();
    let rng = game.rand.clone().next_u32();
    let mut line = format!(" scene={scene} rng={rng:x}");
    // A test battle has no map
    if !game.scenes.contains(SceneKind::Map) && !game.is_battle_running() {
        return line;
    }
    let (counter, player) = (game.system.data.frame_count, &game.player.data.base);
    let (x, y) = (player.position_x, player.position_y);
    line += &format!(" gf={counter} map={}:{x},{y}", game.map_id());
    if with_chunks {
        for (id, hash) in chunk_hashes(game) {
            line += &format!(" {id:x}={hash:x}");
        }
    }
    if game.is_battle_running() {
        for id in game.party.actor_ids() {
            line += &format!(" a{id}={}", battler_trace(game, BattlerId::Actor(id)));
        }
        for (index, enemy) in game.battle.enemies.iter().enumerate() {
            let values = battler_trace(game, BattlerId::Enemy(index));
            line += &format!(" e{}={values}/{}", index + 1, enemy.enemy_id);
        }
    }
    line
}

/// `TraceBattler` in `play.cpp`, which explains the values
fn battler_trace(game: &Game, id: BattlerId) -> String {
    let env = &game.env;
    let battler = game.battler(id);
    let data = battler.data();
    let states: Vec<u8> = { battler.states().iter() }
        .flat_map(|turns| turns.to_le_bytes())
        .collect();
    let attributes: String = (1..=env.db.attributes.len() as i32)
        .map(|id| (id, battler.attribute_rate_shift(id)))
        .filter(|(_, shift)| *shift != 0)
        .map(|(id, shift)| format!("{id}:{shift},"))
        .collect();
    let action = data.algorithm.as_ref().map_or(String::new(), |action| {
        let targets = { action.original_targets().iter() }.map(|target| {
            let side = if target.is_enemy() { 'e' } else { 'a' };
            format!("{side}{}", battler::party_index(game, *target))
        });
        let targets: String = targets.collect();
        format!("{}{targets}", action.type_number())
    });
    let (x, y) = battler.display_position(env, &game.screen);
    format!(
        "{}/{}/{}/{}/{:x}/{}/{}{}{}/{},{},{},{}/{attributes}/{},{},{}/{x},{y}/{action}",
        battler.hp(),
        battler.sp(),
        data.atb_gauge(),
        u8::from(data.hidden),
        fnv1a(&states) & 0xFFFF_FFFF,
        data.battle_turn,
        u8::from(data.defending),
        u8::from(data.charged),
        u8::from(data.direction_flipped),
        data.atk_modifier,
        data.def_modifier,
        data.spi_modifier,
        data.agi_modifier,
        data.combo_command_id,
        data.battle_combo_times(),
        data.last_battle_action,
    )
}

/// A number in the format of the files: 7 bits in each byte.
fn number(rest: &mut &[u8]) -> u32 {
    let mut value = 0;
    while let [byte, after @ ..] = *rest {
        *rest = after;
        value = value << 7 | u32::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            break;
        }
    }
    value
}
