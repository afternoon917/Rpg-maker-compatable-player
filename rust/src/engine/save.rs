//! The state in the form of a saved game: `Scene_Save::Save` and `Game_Map::PrepareSave`.
//! The trace hashes it, so it is made for every compared frame. M4 writes files.

use super::game::Game;
use super::scene::SceneKind;
use super::vehicle::VehicleType;
use crate::lcf::{Save, SaveCommonEvent, SaveMapEvent};
use crate::probe::fnv1a;
use crate::text::Encoding;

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
        pictures: game.pictures.save_data(&game.env),
        ..Default::default()
    };
    save.system.switches = game.switches.data().to_vec();
    save.system.variables = game.variables.data().to_vec();
    save.system.maniac_strings = game.strings.save_data();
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
    // 0 means the chipset of the map
    // The number of the chipset itself, which a damaged database can have anywhere
    save.map_info.chipset_id = match super::map::chipset(game).map_or(0, |chipset| chipset.id) {
        chipset if chipset == map.data.chipset_id => 0,
        chipset => chipset,
    };
    if map.info.encounter_steps == super::map::map_info(game, game.map_id()).encounter_steps {
        save.map_info.encounter_steps = -1;
    }
    save.map_info.events = events(game);
    save.panorama = map.panorama.clone();
    save.common_events = (map.common_events.iter())
        .map(|event| SaveCommonEvent {
            id: event.id,
            parallel_event_execstate: event.save_data(env),
        })
        .collect();
}

fn events(game: &Game) -> Vec<SaveMapEvent> {
    let events = game.map.events.iter();
    events.map(|event| event.save_data(&game.env)).collect()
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
    if !game.scenes.contains(SceneKind::Map) {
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
    line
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
