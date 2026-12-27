//! The map with its events: `src/game_map.cpp`.
//!
//! The passages are in `passability`, the background picture in `parallax`.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use super::async_op::{AsyncOp, MapUpdateAsyncContext, SuspendedAt};
use super::battle::{self, BattleResult};
use super::character::{DOWN, LEFT, RIGHT, UP};
use super::common_event::{self, CommonEvent};
use super::env::Env;
use super::event::{self, Event, EventData};
use super::game::{CharId, Game, InterpreterId};
use super::interpreter::{self, ExecutionType, Interpreter};
use super::map_data::*;
use super::parallax::{self, Parallax};
use super::scene::{self, SceneKind, SceneRequest};
use super::scene_battle::{BattleArgs, BattleEnd};
use super::variables::Op;
use super::vehicle::{self, Vehicle, VehicleType};
use super::view::spriteset_map;
use super::{
    character, message, output, party, passability, pictures, player, screen, system, translation,
};
use crate::lcf::{
    self, Chipset, EventPage, MapInfo, SaveMapEvent, SaveMapInfo, SavePanorama, System, TreeMap,
};

/// Size of a tile in 1/16 pixels
pub const SCREEN_TILE_SIZE: i32 = 256;
/// Size of a tile in pixels
pub const TILE_SIZE: i32 = 16;

pub struct Map {
    /// The file of the map, without its events: they are in `events`.
    pub data: lcf::Map,
    /// `events` is empty here, and `save::fill_save` changes some fields.
    pub info: SaveMapInfo,
    pub panorama: SavePanorama,
    pub parallax: Parallax,
    /// In the order of the file. `CharId::Event` and `InterpreterId::Event` are indexes.
    pub events: Vec<Event>,
    /// `InterpreterId::Common` is an index.
    pub common_events: Vec<CommonEvent>,
    /// `Game_Map::interpreter`
    pub foreground: Interpreter,
    /// By `VehicleType`
    pub vehicles: [Vehicle; 3],
    /// ID of the used chipset, 0 if there is no such one
    pub chipset: i32,
    pub passages_down: Vec<u8>,
    pub passages_up: Vec<u8>,
    pub animation_type: i32,
    pub animation_fast: bool,
    /// Size of the screen in 1/16 pixels
    pub screen_width: i32,
    pub screen_height: i32,
    /// `translation_changed`: the common events begin anew on the next map, in this language.
    needs_common_events: bool,
    need_refresh: bool,
    need_delayed_refresh: bool,
    /// A variable that a plugin of the DynRPG patch has written while a command wrote another
    /// one, 0 for none. It has no map then, so [`Map::is_refresh_delayed`] looks at it.
    pub written_by_plugin: Rc<Cell<i32>>,
    cache: RefreshCache,
}

/// Switches and variables that conditions of the events ask for (`Caching::MapCache`).
#[derive(Default)]
struct RefreshCache {
    switches: HashSet<i32>,
    variables: HashSet<i32>,
}

impl Map {
    /// `Game_Map::Init`
    pub fn new(env: &Env) -> Self {
        let mut map = Self {
            data: lcf::Map::default(),
            info: SaveMapInfo::default(),
            panorama: SavePanorama::default(),
            parallax: Parallax::default(),
            events: Vec::new(),
            common_events: Vec::new(),
            foreground: Interpreter::new(true),
            vehicles: [VehicleType::Boat, VehicleType::Ship, VehicleType::Airship]
                .map(|which| Vehicle::new(env, which)),
            chipset: 0,
            passages_down: vec![0x0F; NUM_LOWER_TILES as usize],
            passages_up: vec![0x0F; NUM_UPPER_TILES as usize],
            animation_type: 0,
            animation_fast: false,
            screen_width: env.screen_width * TILE_SIZE,
            screen_height: env.screen_height * TILE_SIZE,
            needs_common_events: false,
            need_refresh: true,
            need_delayed_refresh: false,
            written_by_plugin: Rc::default(),
            cache: RefreshCache::default(),
        };
        map.init_common_events(env);
        map
    }

    fn init_common_events(&mut self, env: &Env) {
        self.common_events = (env.db.commonevents.iter())
            .map(|event| CommonEvent::new(env, event.id))
            .collect();
        self.needs_common_events = false;
    }

    pub fn tiles_x(&self) -> i32 {
        self.data.width
    }

    pub fn tiles_y(&self) -> i32 {
        self.data.height
    }

    pub fn loop_horizontal(&self) -> bool {
        matches!(
            self.data.scroll_type,
            lcf::Map::SCROLL_TYPE_HORIZONTAL | lcf::Map::SCROLL_TYPE_BOTH
        )
    }

    pub fn loop_vertical(&self) -> bool {
        matches!(
            self.data.scroll_type,
            lcf::Map::SCROLL_TYPE_VERTICAL | lcf::Map::SCROLL_TYPE_BOTH
        )
    }

    pub fn is_valid(&self, x: i32, y: i32) -> bool {
        (0..self.tiles_x()).contains(&x) && (0..self.tiles_y()).contains(&y)
    }

    /// `RoundX` with one unit for a tile
    pub fn round_x(&self, x: i32) -> i32 {
        self.round_x_units(x, 1)
    }

    pub fn round_y(&self, y: i32) -> i32 {
        self.round_y_units(y, 1)
    }

    fn round_x_units(&self, x: i32, units: i32) -> i32 {
        if self.loop_horizontal() {
            x.rem_euclid((self.tiles_x() * units).max(1))
        } else {
            x
        }
    }

    fn round_y_units(&self, y: i32, units: i32) -> i32 {
        if self.loop_vertical() {
            y.rem_euclid((self.tiles_y() * units).max(1))
        } else {
            y
        }
    }

    pub fn x_with_direction(&self, x: i32, direction: i32) -> i32 {
        let dx = i32::from(direction == RIGHT) - i32::from(direction == LEFT);
        self.round_x(x.wrapping_add(dx))
    }

    pub fn y_with_direction(&self, y: i32, direction: i32) -> i32 {
        let dy = i32::from(direction == DOWN) - i32::from(direction == UP);
        self.round_y(y.wrapping_add(dy))
    }

    /// Chip IDs of the lower and the upper layer, `None` outside of the map.
    pub fn tile_index(&self, x: i32, y: i32) -> Option<usize> {
        if !self.is_valid(x, y) {
            return None;
        }
        // Without a map (a start on map 0) the size is there but no tiles
        Some((x + y * self.tiles_x()) as usize).filter(|&index| index < self.data.lower_layer.len())
    }

    pub fn set_need_refresh(&mut self, refresh: bool) {
        self.need_refresh = refresh;
    }

    pub fn set_need_refresh_for_switch_change(&mut self, switch_id: i32) {
        if self.is_refresh_delayed() || self.cache.switches.contains(&switch_id) {
            self.need_refresh = true;
        }
    }

    #[inline]
    pub fn set_need_refresh_for_var_change(&mut self, variable_id: i32) {
        if self.is_refresh_delayed() || self.cache.variables.contains(&variable_id) {
            self.need_refresh = true;
        }
    }

    fn is_refresh_delayed(&self) -> bool {
        let written = self.written_by_plugin.get();
        self.need_delayed_refresh || (written != 0 && self.cache.variables.contains(&written))
    }

    /// For switches and variables that plugins of the DynRPG patch change: the pages of events are
    /// chosen anew with the next one that the command of an event changes.
    pub fn set_need_delayed_refresh_for_switch_change(&mut self, switch_id: i32) {
        self.need_delayed_refresh |= self.cache.switches.contains(&switch_id);
    }

    pub fn set_need_delayed_refresh_for_var_change(&mut self, variable_id: i32) {
        self.need_delayed_refresh |= self.cache.variables.contains(&variable_id);
    }

    fn add_event_to_cache(&mut self, event: &EventData) {
        for page in &event.pages {
            let condition = &page.data.condition;
            for (wanted, id) in [
                (condition.flags.switch_a, condition.switch_a_id),
                (condition.flags.switch_b, condition.switch_b_id),
            ] {
                if wanted {
                    self.cache.switches.insert(id);
                }
            }
            if condition.flags.variable {
                self.cache.variables.insert(condition.variable_id);
            }
        }
    }

    /// The last event of the list there (`GetEventAt`).
    pub fn event_at(&self, x: i32, y: i32, require_active: bool) -> Option<usize> {
        self.events.iter().rposition(|event| {
            let character = &event.data.base;
            character.is_in_position(x, y) && (!require_active || character.active)
        })
    }
}

impl Game {
    /// `Game_Map::GetMapId`
    pub fn map_id(&self) -> i32 {
        self.player.data.base.map_id
    }
}

/// `GetMapInfo`: the entry of the map tree, a default one with ID 0 if there is none.
pub fn map_info(game: &Game, map_id: i32) -> MapInfo {
    let maps = &game.env.tree.maps;
    let Some(info) = maps.iter().find(|info| info.id == map_id) else {
        output::debug(format_args!("Map {map_id} not in Maptree"));
        return MapInfo::default();
    };
    info.clone()
}

/// Loads the file of a map (`LoadMapFile`). Without one this is an error of the game.
pub fn load_map_file(game: &mut Game, map_id: i32) -> Option<lcf::Map> {
    // The original first looks for `Map0001.emu`, a map of the editor of EasyRPG in XML.
    // That comes with a reader for XML.
    // As the original's stream pads: "00-1" for -1
    let name = format!("Map{:0>4}.{}", map_id.to_string(), game.env.map_extension);
    let folder = game.files.folder();
    if folder.find(&name, &[]).is_none() {
        game.error(format_args!(
            "Loading of Map {name} failed.\nThe map was not found."
        ));
        return None;
    }
    let bytes = folder.open(&name, &[]).and_then(|file| file.into_bytes());
    let Ok(bytes) = bytes else {
        game.error(format_args!(
            "Loading of Map {name} failed.\nMap not readable."
        ));
        return None;
    };
    output::debug(format_args!("Loaded Map {name}"));
    match lcf::Map::read(&bytes, game.env.encoding) {
        Ok(map) => Some(map),
        Err(error) => {
            game.error(format_args!("{error}"));
            None
        }
    }
}

/// `SetEncounterSteps`: a negative number means that of the map tree.
pub fn set_encounter_steps(game: &mut Game, steps: i32) {
    game.map.info.encounter_steps = match steps {
        ..0 => map_info(game, game.map_id()).encounter_steps,
        _ => steps,
    };
}

/// `IsAnyEventStarting`: an event that stops the player will run in this frame.
pub fn is_any_event_starting(game: &Game) -> bool {
    let waiting = |event: &Event| {
        event.data.waiting_execution && event.has_commands() && event.data.base.active
    };
    game.map.events.iter().any(waiting)
        || (0..game.map.common_events.len())
            .any(|index| common_event::is_waiting_foreground_execution(game, index))
}

/// Enters a new map. The player is there already.
pub fn setup(game: &mut Game, map: lcf::Map) {
    dispose(game);
    setup_common(game, map);

    parallax::set_on_map_init(game);
    parallax::clear_changed_bg(game);

    let info = map_info(game, game.map_id());
    set_encounter_steps(game, info.encounter_steps);
    set_chipset(game, game.map.data.chipset_id);
    game.map.info.lower_tiles = (0..NUM_UPPER_TILES as u8).collect();
    game.map.info.upper_tiles = (0..NUM_UPPER_TILES as u8).collect();

    setup_permissions(game, info);

    let player = &game.player.data;
    let x = player.base.position_x.wrapping_mul(SCREEN_TILE_SIZE);
    let x = x.wrapping_sub(player.pan_current_x);
    let y = player.base.position_y.wrapping_mul(SCREEN_TILE_SIZE);
    let y = y.wrapping_sub(player.pan_current_y);
    set_position_x(game, x, true);
    set_position_y(game, y, true);

    let counts = (game.env.db.system.save_count, map_save_count(game));
    game.player.update_save_counts(counts.0, counts.1);
}

/// Saving, escaping and teleporting, which a map can take over from its parents.
fn setup_permissions(game: &mut Game, mut info: MapInfo) {
    const PARENT: i32 = MapInfo::TRI_STATE_PARENT;
    let map_id = info.id;
    let (mut save, mut escape, mut teleport) = (info.save, info.escape, info.teleport);
    // The original does not end for parents in a circle
    for _ in 0..=game.env.tree.maps.len() {
        if save != PARENT && escape != PARENT && teleport != PARENT {
            break;
        }
        let parent = map_info(game, info.parent_map);
        if parent.id == 0 {
            break;
        }
        if parent.id == map_id {
            output::warning(format_args!("Map {map_id} has parent pointing to itself!"));
            break;
        }
        info = parent;
        for (value, inherited) in [
            (&mut save, info.save),
            (&mut escape, info.escape),
            (&mut teleport, info.teleport),
        ] {
            if *value == PARENT {
                *value = inherited;
            }
        }
    }
    let system = &mut game.system.data;
    system.save_allowed = save != MapInfo::TRI_STATE_FORBID;
    system.escape_allowed = escape != MapInfo::TRI_STATE_FORBID;
    system.teleport_allowed = teleport != MapInfo::TRI_STATE_FORBID;
}

/// `SetupFromSave`. The player is loaded already. When the map was changed in the editor after
/// the game was saved, its events begin anew and the one that ran ends.
pub fn setup_from_save(game: &mut Game, map: lcf::Map, mut save: lcf::Save) {
    let saved_events = std::mem::take(&mut save.map_info.events);
    let is_clone = |event: &&SaveMapEvent| {
        event.base.easyrpg_clone_map_id as i32 > 0 || event.base.easyrpg_clone_event_id as i32 > 0
    };
    let clones: Vec<SaveMapEvent> = match game.env.has_easyrpg_extensions() {
        true => saved_events.iter().filter(is_clone).cloned().collect(),
        false => Vec::new(),
    };
    game.map.info = save.map_info;
    game.map.panorama = save.panorama;
    setup_common(game, map);

    let player = &game.player.data;
    let same_database = player.database_save_count == game.env.db.system.save_count;
    let same_map = player.map_save_count == map_save_count(game);

    let Game { map, env, .. } = &mut *game;
    map.init_common_events(env);
    if same_database && same_map {
        for (event, save) in map.common_events.iter_mut().zip(save.common_events) {
            event.set_save_data(env, save.parallel_event_execstate);
        }
    }
    if same_map {
        map.load_events(env, saved_events);
    }
    // Those that `CloneMapEvent` has made, also if the map was changed
    for save in clones {
        let character = &save.base;
        let source = (
            character.easyrpg_clone_map_id as i32,
            character.easyrpg_clone_event_id as i32,
        );
        let position = (character.position_x, character.position_y);
        let name = &character.easyrpg_clone_event_name;
        if clone_map_event(game, source, position, save.id, name)
            && let Some(index) = game.event_index(save.id)
        {
            game.map.events[index].set_save_data(&game.env, save);
        }
    }
    game.map.foreground.clear();

    vehicle::set_save_data(game, VehicleType::Boat, save.boat_location);
    vehicle::set_save_data(game, VehicleType::Ship, save.ship_location);
    vehicle::set_save_data(game, VehicleType::Airship, save.airship_location);

    let Game { map, env, .. } = &mut *game;
    if same_map {
        map.foreground
            .set_state(env, save.foreground_event_execstate);
    } else {
        map.panorama = SavePanorama::default();
    }

    set_encounter_steps(game, game.map.info.encounter_steps);
    // Only the English version loads the chipset
    let chipset_id = match game.env.is_rpg2k3_e() {
        true => game.map.info.chipset_id,
        false => 0,
    };
    set_chipset(game, chipset_id);
    parallax::change_bg_to_current(game);
}

impl Map {
    /// The list is sorted like the events of the map. An event that is not in it was destroyed
    /// by a command. The cache keeps its switches and variables, as in the original.
    fn load_events(&mut self, env: &Env, saved_events: Vec<SaveMapEvent>) {
        let mut saved_events = saved_events.into_iter().peekable();
        self.events.retain_mut(|event| {
            let id = event.event.id;
            let Some(save) = saved_events.next_if(|save| save.id == id) else {
                let Some(save) = saved_events.peek() else {
                    return true;
                };
                if save.id < id {
                    output::debug(format_args!(
                        "SetupFromSave: Unexpected ID {}/{id}",
                        save.id
                    ));
                }
                return save.id < id;
            };
            event.set_save_data(env, save);
            true
        });
    }
}

pub fn dispose(game: &mut Game) {
    let map = &mut game.map;
    map.events.clear();
    map.data = lcf::Map::default();
    map.info = SaveMapInfo::default();
    map.panorama = SavePanorama::default();
}

/// Limits for the size of a map, far above what the editor makes (500 by 500).
const MAX_SIDE: i32 = 1 << 16;
const MAX_TILES: i64 = 1 << 22;
const EDITOR_SIDE: i32 = 500;

fn setup_common(game: &mut Game, mut data: lcf::Map) {
    // A damaged size would ask for any amount of memory, and the original ends. Such a map
    // becomes at most as large as the editor makes them.
    let tiles = |data: &lcf::Map| i64::from(data.width.max(0)) * i64::from(data.height.max(0));
    if tiles(&data) > MAX_TILES || data.width.max(data.height) > MAX_SIDE {
        data.width = data.width.min(EDITOR_SIDE);
        data.height = data.height.min(EDITOR_SIDE);
    }
    data.width = data.width.max(0);
    data.height = data.height.max(0);
    // Tiles that do not exist become the first of their layer. A layer that is too short
    // for the size of the map gets the same tiles, so that no index is out of range.
    let count = usize::try_from(tiles(&data)).unwrap_or(0);
    data.lower_layer.resize(count, BLOCK_E as i16);
    data.upper_layer.resize(count, BLOCK_F as i16);
    for tile in &mut data.lower_layer {
        if !(0..BLOCK_E_END).contains(&i32::from(*tile)) {
            *tile = BLOCK_E as i16;
        }
    }
    for tile in &mut data.upper_layer {
        if !(BLOCK_F..BLOCK_F_END).contains(&i32::from(*tile)) {
            *tile = BLOCK_F as i16;
        }
    }

    let map_id = game.map_id();
    translation::rewrite_map(game, map_id, &mut data);
    let events = std::mem::take(&mut data.events);
    let map = &mut game.map;
    map.data = data;
    map.screen_width = game.env.screen_width * TILE_SIZE;
    map.screen_height = game.env.screen_height * TILE_SIZE;
    map.need_refresh = true;
    if map.needs_common_events {
        map.init_common_events(&game.env);
    }
    map.cache = RefreshCache::default();

    // A page condition can use the state of the game, but not the other events
    for data in events {
        let data = Rc::new(EventData::new(data));
        game.map.add_event_to_cache(&data);
        let event = event::create(game, map_id, data);
        game.map.events.push(event);
    }
}

/// The save count of the map file, which tells whether a saved game still fits.
pub fn map_save_count(game: &Game) -> i32 {
    let map = &game.map.data;
    if game.env.is_rpg2k3() && map.save_count_2k3e > 0 {
        map.save_count_2k3e
    } else {
        map.save_count
    }
}

/// 0 is the chipset of the map file.
pub fn set_chipset(game: &mut Game, id: i32) {
    let map = &mut game.map;
    let id = if id == 0 { map.data.chipset_id } else { id };
    map.info.chipset_id = id;
    match lcf::element(&game.env.db.chipsets, id) {
        None => {
            // The passages stay those of the last one, but all terrains are 1
            map.chipset = 0;
            output::warning(format_args!("SetChipset: Invalid chipset ID {id}"));
        }
        Some(chipset) => {
            map.chipset = id;
            map.passages_down.clone_from(&chipset.passable_data_lower);
            map.passages_up.clone_from(&chipset.passable_data_upper);
            map.animation_type = chipset.animation_type;
            map.animation_fast = chipset.animation_speed != 0;
        }
    }
    for (passages, count) in [
        (&mut map.passages_down, NUM_LOWER_TILES as usize),
        (&mut map.passages_up, NUM_UPPER_TILES as usize),
    ] {
        if passages.len() < count {
            passages.resize(count, 0x0F);
        }
    }
}

/// `OnTranslationChanged`: the passages stay those of the chipset before.
pub fn on_translation_changed(game: &mut Game) {
    let map = &mut game.map;
    let id = map.info.chipset_id;
    map.chipset = lcf::element(&game.env.db.chipsets, id).map_or(0, |_| id);
    // Now they can be running
    map.needs_common_events = true;
}

pub fn chipset(game: &Game) -> Option<&Chipset> {
    lcf::element(&game.env.db.chipsets, game.map.chipset)
}

/// Chooses the page of every event again.
pub fn refresh(game: &mut Game) {
    if game.map_id() > 0 {
        for index in 0..game.map.events.len() {
            event::refresh_page(game, index);
        }
    }
    game.map.need_refresh = false;
    game.map.need_delayed_refresh = false;
    game.map.written_by_plugin.set(0);
}

/// `GetNeedRefresh`: the AntiLag patch can hold refreshes back.
pub fn need_refresh(game: &Game) -> bool {
    let anti_lag = game.env.config.patch_anti_lag_switch;
    game.map.need_refresh && !(anti_lag > 0 && game.switches.get(anti_lag))
}

/// One frame. When a command needs the scene, `suspended` says where the update stopped,
/// and the next call goes on there. With `is_preupdate` only the events run, before a new
/// map is shown.
pub fn update(game: &mut Game, suspended: &mut Option<MapUpdateAsyncContext>, is_preupdate: bool) {
    if need_refresh(game) {
        refresh(game);
    }

    // The position to go on from. Every step takes it out when it was meant.
    let mut resume = suspended.take().map(|context| context.at);
    let stop = |op: AsyncOp, at: SuspendedAt| Some(MapUpdateAsyncContext { op, at });

    if resume.is_none() {
        update_processed_flags(game, is_preupdate);
    }
    if matches!(resume, None | Some(SuspendedAt::CommonEvent(_)))
        && let Some((op, at)) = update_common_events(game, resume.take())
    {
        *suspended = stop(op, at);
        return;
    }
    if matches!(resume, None | Some(SuspendedAt::MapEvent(_)))
        && let Some((op, at)) = update_map_events(game, resume.take())
    {
        *suspended = stop(op, at);
        return;
    }
    if is_preupdate {
        return;
    }
    if resume.is_none() {
        player::update(game);
        for which in VehicleType::ALL {
            if game.vehicle(which).data.base.map_id == game.map_id() {
                vehicle::update(game, which);
            }
        }
        // The message has no state for going on: after its operation it is done
        if let Some(op) = message::update(game) {
            *suspended = stop(op, SuspendedAt::Message);
            return;
        }
    }
    if matches!(resume, None | Some(SuspendedAt::Message)) {
        resume = None;
        party::update_timers(game);
        screen::update(game);
        pictures::update(game, false);
    }
    if let Some(op) = update_foreground_events(game, resume.is_some()) {
        *suspended = stop(op, SuspendedAt::Foreground);
        return;
    }
    parallax::update(game);
}

fn update_processed_flags(game: &mut Game, is_preupdate: bool) {
    for event in &mut game.map.events {
        event.data.base.processed = false;
    }
    if !is_preupdate {
        game.player.data.base.processed = false;
        let map_id = game.map_id();
        for vehicle in &mut game.map.vehicles {
            if vehicle.data.base.map_id == map_id {
                vehicle.data.base.processed = false;
            }
        }
    }
}

fn update_common_events(
    game: &mut Game,
    resume: Option<SuspendedAt>,
) -> Option<(AsyncOp, SuspendedAt)> {
    let mut wanted = match resume {
        Some(SuspendedAt::CommonEvent(id)) => Some(id),
        _ => None,
    };
    for index in 0..game.map.common_events.len() {
        let id = game.map.common_events[index].id;
        if wanted.is_some_and(|wanted| wanted != id) {
            continue;
        }
        let resume_async = wanted.take().is_some();
        if let Some(op) = common_event::update(game, index, resume_async) {
            return Some((op, SuspendedAt::CommonEvent(id)));
        }
    }
    None
}

fn update_map_events(
    game: &mut Game,
    resume: Option<SuspendedAt>,
) -> Option<(AsyncOp, SuspendedAt)> {
    let mut wanted = match resume {
        Some(SuspendedAt::MapEvent(id)) => Some(id),
        _ => None,
    };
    for index in 0..game.map.events.len() {
        let id = game.event(index).data.id;
        if wanted.is_some_and(|wanted| wanted != id) {
            continue;
        }
        let resume_async = wanted.take().is_some();
        if let Some(op) = event::update(game, index, resume_async) {
            return Some((op, SuspendedAt::MapEvent(id)));
        }
    }
    None
}

pub fn update_foreground_events(game: &mut Game, resume: bool) -> Option<AsyncOp> {
    const ID: InterpreterId = InterpreterId::Foreground;
    // Going on after an operation does not reset the count of commands
    interpreter::update(game, ID, !resume);

    loop {
        let foreground = &mut game.map.foreground;
        if foreground.async_op.is_some() {
            return foreground.async_op.clone();
        }
        if foreground.is_running() || foreground.reached_loop_limit() || game.report.error.is_some()
        {
            return None;
        }
        foreground.clear();

        // What waits stays for the next frame once a scene was called
        if game.scenes.has_requested_scene() && game.map.foreground.loop_count > 0 {
            return None;
        }

        let common = (0..game.map.common_events.len())
            .find(|index| common_event::is_waiting_foreground_execution(game, *index));
        if let Some(index) = common {
            interpreter::push_common_event(game, ID, index, ExecutionType::AutoStart);
        }
        if let Some(index) = next_waiting_event(game) {
            let event = game.event(index);
            let execution = match event.trigger() {
                _ if event.data.triggered_by_decision_key => Some(ExecutionType::Action),
                Some(EventPage::TRIGGER_TOUCHED) => Some(ExecutionType::Touch),
                Some(EventPage::TRIGGER_COLLISION) => Some(ExecutionType::Collision),
                Some(EventPage::TRIGGER_AUTO_START) => Some(ExecutionType::AutoStart),
                Some(EventPage::TRIGGER_ACTION | EventPage::TRIGGER_PARALLEL) | None => {
                    Some(ExecutionType::Action)
                }
                // A trigger that does not exist starts nothing
                Some(_) => None,
            };
            if let Some(execution) = execution {
                interpreter::push_event(game, ID, index, execution);
            }
            game.event_mut(index).data.waiting_execution = false;
        }
        if !game.map.foreground.is_running() {
            return None;
        }
        interpreter::update(game, ID, false);
    }
}

/// The first event that waits. Those that were switched off stop waiting.
fn next_waiting_event(game: &mut Game) -> Option<usize> {
    game.map.events.iter_mut().position(|event| {
        let data = &mut event.data;
        if data.waiting_execution && !data.base.active {
            data.waiting_execution = false;
        }
        data.waiting_execution
    })
}

/// Moves the visible part of the map (`Scroll`).
pub fn scroll(game: &mut Game, mut dx: i32, mut dy: i32) {
    let (mut x, mut y) = (game.map.info.position_x, game.map.info.position_y);
    add_screen_x(&game.map, &mut x, &mut dx);
    add_screen_y(&game.map, &mut y, &mut dy);
    game.map.info.position_x = x;
    game.map.info.position_y = y;
    if dx == 0 && dy == 0 {
        return;
    }
    screen::on_map_scrolled(game, dx, dy);
    pictures::on_map_scrolled(game, dx, dy);
    parallax::scroll_right(game, dx);
    parallax::scroll_down(game, dy);
}

/// Adds to a position; `inc` becomes what was really added.
pub fn add_screen_x(map: &Map, screen_x: &mut i32, inc: &mut i32) {
    let width = map.tiles_x().wrapping_mul(SCREEN_TILE_SIZE);
    add_screen(
        map.loop_horizontal(),
        width,
        map.screen_width,
        screen_x,
        inc,
    );
}

pub fn add_screen_y(map: &Map, screen_y: &mut i32, inc: &mut i32) {
    let height = map.tiles_y().wrapping_mul(SCREEN_TILE_SIZE);
    add_screen(
        map.loop_vertical(),
        height,
        map.screen_height,
        screen_y,
        inc,
    );
}

fn add_screen(looping: bool, size: i32, screen: i32, position: &mut i32, inc: &mut i32) {
    let old = *position;
    if looping {
        *position = old.wrapping_add(*inc) % size.max(1);
    } else {
        // Not clamp: the map can be smaller than the screen
        *position = old.wrapping_add(*inc).min(size.wrapping_sub(screen)).max(0);
        *inc = position.wrapping_sub(old);
    }
}

/// `GetDisplayX`: the position with the shaking of the screen.
pub fn display_x(game: &Game) -> i32 {
    let shake = game.screen.shake_offset_x().wrapping_mul(16);
    game.map.info.position_x.wrapping_add(shake)
}

pub fn display_y(game: &Game) -> i32 {
    let shake = game.screen.shake_offset_y().wrapping_mul(16);
    game.map.info.position_y.wrapping_add(shake)
}

/// `SetPositionX`; the original always resets the parallax except after a scroll.
pub fn set_position_x(game: &mut Game, x: i32, reset_panorama: bool) {
    let map = &mut game.map;
    let position = place(
        &game.env,
        x,
        map.loop_horizontal(),
        map.tiles_x(),
        game.env.screen_width,
    );
    map.info.position_x = position;
    if reset_panorama {
        parallax::set_position_x(game, position);
        parallax::reset_position_x(game);
    }
}

pub fn set_position_y(game: &mut Game, y: i32, reset_panorama: bool) {
    let map = &mut game.map;
    let position = place(
        &game.env,
        y,
        map.loop_vertical(),
        map.tiles_y(),
        game.env.screen_height,
    );
    map.info.position_y = position;
    if reset_panorama {
        parallax::set_position_y(game, position);
        parallax::reset_position_y(game);
    }
}

fn place(env: &Env, position: i32, looping: bool, tiles: i32, screen: i32) -> i32 {
    let size = tiles * SCREEN_TILE_SIZE;
    if !looping {
        return position.min(size - screen * TILE_SIZE).max(0);
    }
    position.rem_euclid(size.max(1)) + offset_of_small_map(env, tiles, screen)
}

/// With the setting "fake resolution" a map that is smaller than the screen is in its middle.
pub fn offset_of_small_map(env: &Env, tiles: i32, screen: i32) -> i32 {
    let border = screen - tiles * TILE_SIZE;
    if env.config.fake_resolution && border > 0 {
        border / 2 / TILE_SIZE * SCREEN_TILE_SIZE
    } else {
        0
    }
}

/// Whether a character still follows a route of an event command (`IsAnyMovePending`).
pub fn is_any_move_pending(game: &Game) -> bool {
    let map_id = game.map_id();
    let pending = |character: &lcf::SaveMapEventBase| {
        character.move_route_overwrite && !character.move_route_finished
    };
    let player = &game.player.data.base;
    if pending(player) {
        return true;
    }
    (game.map.vehicles.iter())
        .map(|vehicle| &vehicle.data.base)
        .any(|vehicle| vehicle.map_id == map_id && pending(vehicle))
        || (game.map.events.iter()).any(|event| pending(&event.data.base))
}

/// `RemoveAllPendingMoves`, the command "Halt all movement".
pub fn remove_all_pending_moves(game: &mut Game) {
    let map_id = game.map_id();
    character::cancel_move_route(game, CharId::Player);
    for which in VehicleType::ALL {
        if game.vehicle(which).data.base.map_id == map_id {
            character::cancel_move_route(game, CharId::Vehicle(which));
        }
    }
    for index in 0..game.map.events.len() {
        character::cancel_move_route(game, CharId::Event(index));
    }
}

/// Troops that can appear at a place: those of the map and of the areas there that like the
/// terrain under the player (`GetEncountersAt`).
fn encounters_at(game: &Game, x: i32, y: i32) -> Vec<i32> {
    let player = &game.player.data.base;
    let terrain_tag = passability::terrain_tag(game, player.position_x, player.position_y);
    let is_acceptable = |troop_id: &i32| {
        let Some(troop) = lcf::element(&game.env.db.troops, *troop_id) else {
            output::warning(format_args!(
                "GetEncountersAt: Invalid troop ID {troop_id} in encounter list"
            ));
            return false;
        };
        // Missing entries stand for true
        *lcf::element(&troop.terrain_set, terrain_tag).unwrap_or(&true)
    };
    let is_here = |map: &&MapInfo| {
        let area = &map.area_rect;
        map.id == game.map_id()
            || (map.parent_map == game.map_id()
                && map.r#type == TreeMap::MAP_TYPE_AREA
                && (i64::from(area.l)..area.r.into()).contains(&x.into())
                && (i64::from(area.t)..area.b.into()).contains(&y.into()))
    };
    (game.env.tree.maps.iter())
        .filter(is_here)
        .flat_map(|map| &map.encounters)
        .map(|encounter| encounter.troop_id)
        .filter(is_acceptable)
        .collect()
}

/// `PrepareEncounter`: a battle because of a step. `None` if there are no enemies here.
pub fn prepare_encounter(game: &mut Game) -> Option<BattleArgs> {
    let player = &game.player.data.base;
    let encounters = encounters_at(game, player.position_x, player.position_y);
    if encounters.is_empty() {
        return None;
    }
    let number = game.rand.number(0, encounters.len() as i32 - 1);
    let troop_id = encounters[number as usize];
    if alert_encounter(game, troop_id) {
        return None;
    }
    let mut args = BattleArgs {
        troop_id,
        on_battle_end: BattleEnd::Encounter,
        ..Default::default()
    };
    if game.env.has_rpg2k_battle_system() {
        args.first_strike = game.rand.chance_of(1, 32);
    } else {
        args.condition = encounter_condition(game);
    }
    setup_battle(game, &mut args);
    Some(args)
}

/// Who surprises whom in a random encounter of 2003
fn encounter_condition(game: &mut Game) -> i32 {
    let player = &game.player.data.base;
    let (x, y) = (player.position_x, player.position_y);
    let Some(terrain) = passability::terrain(game, x, y) else {
        output::warning(format_args!(
            "PrepareEncounter: Invalid terrain at ({x}, {y})"
        ));
        return System::BATTLE_CONDITION_NONE;
    };
    let flags = &terrain.special_flags;
    // Who has the advantage: the first that happens
    let conditions = [
        (
            System::BATTLE_CONDITION_INITIATIVE,
            flags.back_party,
            terrain.special_back_party,
        ),
        (
            System::BATTLE_CONDITION_BACK,
            flags.back_enemies,
            terrain.special_back_enemies,
        ),
        (
            System::BATTLE_CONDITION_SURROUND,
            flags.lateral_party,
            terrain.special_lateral_party,
        ),
        (
            System::BATTLE_CONDITION_PINCERS,
            flags.lateral_enemies,
            terrain.special_lateral_enemies,
        ),
    ];
    conditions
        .into_iter()
        .find(|(_, is_possible, rate)| *is_possible && game.rand.percent_chance(*rate))
        .map_or(System::BATTLE_CONDITION_NONE, |(condition, ..)| condition)
}

/// `SetupBattle`: terrain and background of the place where the party is
pub fn setup_battle(game: &Game, args: &mut BattleArgs) {
    let player = &game.player.data.base;
    args.terrain_id = passability::terrain_tag(game, player.position_x, player.position_y);
    let mut info = map_info(game, game.map_id());
    // The original does not end for parents in a circle
    for _ in 0..=game.env.tree.maps.len() {
        let parent = map_info(game, info.parent_map);
        if info.background_type != 0 || parent.id == info.id {
            break;
        }
        info = parent;
    }
    if info.background_type == 2 {
        args.background = info.background_name;
    }
}

/// `OnEncounterEnd`: after a battle because of a step
pub fn on_encounter_end(game: &mut Game, result: BattleResult) {
    if result != BattleResult::Defeat {
        return;
    }
    if !battle::has_death_handler(&game.env) {
        scene::push(game, SceneRequest::Gameover);
        return;
    }
    // The death handler of 2003
    let event_id = battle::death_handler_common_event(&game.env);
    let index = usize::try_from(event_id.wrapping_sub(1)).ok();
    if let Some(index) = index.filter(|index| *index < game.map.common_events.len()) {
        let foreground = InterpreterId::Foreground;
        interpreter::push_common_event(game, foreground, index, ExecutionType::DeathHandler);
    }
    if let Some(target) = battle::death_handler_teleport(&game.env) {
        game.player.reserve_teleport(target);
    }
}

/// A patch that tells the event of the game about an encounter instead of starting a battle
/// (`RuntimePatches::EncounterRandomnessAlert`).
fn alert_encounter(game: &mut Game, troop_id: i32) -> bool {
    let config = &game.env.config;
    let variable_id = config.patch_encounter_random_alert_var;
    let switch_id = config.patch_encounter_random_alert_sw;
    if variable_id <= 0 {
        return false;
    }
    game.player.set_total_encounter_rate(0);
    game.player.data.encounter_calling = false;
    game.variables.op(variable_id, Op::Set, troop_id);
    if switch_id > 0 {
        game.switches.set(switch_id, true);
    }
    refresh(game);
    true
}

pub fn play_bgm(game: &mut Game) {
    let mut info = map_info(game, game.map_id());
    // The original does not end for parents in a circle
    for _ in 0..=game.env.tree.maps.len() {
        if info.music_type != MapInfo::MUSIC_TYPE_PARENT {
            break;
        }
        let parent = map_info(game, info.parent_map);
        if parent.id == info.id {
            break;
        }
        info = parent;
    }
    if info.id <= 0 || info.music.name.is_empty() || info.music_type == MapInfo::MUSIC_TYPE_EVENT {
        return;
    }
    if game.player.data.aboard {
        // It plays after leaving the vehicle
        game.system.data.before_vehicle_music = info.music;
    } else {
        system::bgm_play(game, &info.music);
    }
}

/// `GetChipsetName`, empty without a chipset
pub fn chipset_name(game: &Game) -> &str {
    chipset(game).map_or("", |chipset| &chipset.chipset_name)
}

/// Shows another tile in the place of a tile of the lower layer.
pub fn substitute_down(game: &mut Game, old_id: i32, new_id: i32) {
    substitute(game, 0, old_id, new_id);
}

pub fn substitute_up(game: &mut Game, old_id: i32, new_id: i32) {
    substitute(game, 1, old_id, new_id);
}

fn substitute(game: &mut Game, layer: usize, old_id: i32, new_id: i32) {
    let info = &mut game.map.info;
    let tiles = match layer {
        0 => &mut info.lower_tiles,
        _ => &mut info.upper_tiles,
    };
    let mut has_changed = false;
    for tile in tiles {
        if i32::from(*tile) == old_id {
            *tile = new_id as u8;
            has_changed = true;
        }
    }
    if has_changed {
        spriteset_map::on_substitute(game, layer);
    }
}

/// `CloneMapEvent`: puts a copy of an event on this map. `source` is a map and an event. The copy
/// takes the place of the event `target`, or gets a new ID if that is not above 0. An empty
/// `name` keeps that of the source.
///
/// Runs between frames, because it changes the length of `events`. The saved game does not get
/// the name, `easyrpg_clone_event_name` is always empty.
pub fn clone_map_event(
    game: &mut Game,
    source: (i32, i32),
    position: (i32, i32),
    target: i32,
    name: &str,
) -> bool {
    let (source_map, source_event) = source;
    let event = if source_map == game.map_id() {
        let index = game.event_index(source_event);
        index.map(|index| EventData::clone(&game.map.events[index].event))
    } else {
        // Without the file the original ends
        let Some(mut map) = load_map_file(game, source_map) else {
            return false;
        };
        translation::rewrite_map(game, source_map, &mut map);
        let mut events = map.events.into_iter();
        let event = events.find(|event| event.id == source_event);
        event.map(EventData::new)
    };
    let Some(mut event) = event else {
        output::warning(format_args!(
            "CloneMapEvent: Event ID {source_event} not found on source map {source_map}"
        ));
        return false;
    };
    event.id = if target > 0 {
        remove_event(game, target);
        target
    } else {
        // Not the highest one if the events of the map are not sorted
        let last = game.map.events.last();
        last.map_or(1, |last| last.event.id.wrapping_add(1))
    };
    (event.x, event.y) = position;
    if !name.is_empty() {
        event.name = name.to_owned();
    }

    let event = Rc::new(event);
    game.map.add_event_to_cache(&event);
    let mut event = event::create(game, game.map_id(), event);
    event.data.base.easyrpg_clone_event_id = source_event as u32;
    event.data.base.easyrpg_clone_map_id = source_map as u32;
    let index = place_of_event(&game.map.events, event.event.id);
    game.map.events.insert(index, event);
    on_events_changed(game);
    true
}

/// `std::upper_bound`: behind the last one with a smaller or the same ID. The steps are those of
/// the C++ library, which decide for a list that is not sorted.
fn place_of_event(events: &[Event], id: i32) -> usize {
    let (mut first, mut count) = (0, events.len());
    while count > 0 {
        let half = count / 2;
        if id < events[first + half].event.id {
            count = half;
        } else {
            first += half + 1;
            count -= half + 1;
        }
    }
    first
}

/// `DestroyMapEvent`. Like [`clone_map_event`] only between frames.
pub fn destroy_map_event(game: &mut Game, event_id: i32) {
    if remove_event(game, event_id) {
        on_events_changed(game);
    } else {
        output::warning(format_args!(
            "DestroyMapEvent: Event ID {event_id} not found on current map"
        ));
    }
}

/// `DestroyMapEvent`, the part for an event that a copy replaces. The cache keeps its switches
/// and variables: the original only forgets that they were for this event.
fn remove_event(game: &mut Game, event_id: i32) -> bool {
    let Some(index) = game.event_index(event_id) else {
        return false;
    };
    game.map.events.remove(index);
    // The rest of its commands runs without an event
    if let Some(frame) = game.map.foreground.stack.first_mut()
        && frame.data.event_id == event_id
    {
        frame.data.event_id = 0;
    }
    true
}

/// `UpdateUnderlyingEventReferences` and what else follows a change of the list
fn on_events_changed(game: &mut Game) {
    screen::update_target_of_animation(game);
    if game.scenes.contains(SceneKind::Map) {
        spriteset_map::refresh(game);
        game.map.set_need_refresh(true);
    }
}
