//! The character that the player moves: `src/game_player.cpp`.

use super::character::{self, *};
use super::env::Env;
use super::event;
use super::game::{CharId, Game};
use super::input::Button;
use super::interpreter::commands_scene;
use super::map::{self, SCREEN_TILE_SIZE, TILE_SIZE};
use super::passability;
use super::scene::SceneRequest;
use super::system::{self, Sfx};
use super::vehicle::{self, VehicleType};
use super::{message, output, party, pictures, scene, scene_battle, screen};
use crate::lcf::{self, EventPage, SavePartyLocation, TreeMap};

const ID: CharId = CharId::Player;
const TOUCH: [i32; 2] = [EventPage::TRIGGER_TOUCHED, EventPage::TRIGGER_COLLISION];

/// Why a teleport happens (`TeleportTarget::Type`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeleportType {
    /// Goes on as soon as the map is loaded
    Parallel,
    Foreground,
    Skill,
    /// The party is aboard the vehicle that `Set vehicle location` puts on another map. The
    /// screen stays as it is, and so do pictures and animations.
    AsyncQuick,
}

/// `TeleportTarget`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeleportTarget {
    pub map_id: i32,
    pub x: i32,
    pub y: i32,
    /// `None` keeps the direction.
    pub direction: Option<i32>,
    pub kind: TeleportType,
}

pub struct Player {
    pub data: SavePartyLocation,
    pub original_move_frequency: i32,
    pub teleport_target: Option<TeleportTarget>,
    /// Row of the table of encounters. It only goes up until the rate is set.
    last_encounter_idx: usize,
    /// Place of the map while it is moved by parts of a pixel (`maniac_pan_current_x` and `y`).
    /// Not saved.
    maniac_pan_current: (f64, f64),
}

/// How the pixel commands of the Maniac patch move the map: the last three parameters of
/// `StartPixelPan`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelPan {
    /// The speed is a number of frames.
    pub interpolated: bool,
    /// The place is the one in the middle of the screen.
    pub centered: bool,
    /// From where the map is now, not from the player
    pub relative: bool,
}

impl Default for Player {
    fn default() -> Self {
        let mut data = SavePartyLocation::default();
        data.base.direction = DOWN;
        data.base.move_speed = 4;
        data.base
            .set_animation_type(EventPage::ANIM_TYPE_NON_CONTINUOUS);
        Self {
            data,
            original_move_frequency: 2,
            teleport_target: None,
            last_encounter_idx: 0,
            maniac_pan_current: (0.0, 0.0),
        }
    }
}

impl Player {
    /// `GetVehicleType`
    pub fn vehicle_type(&self) -> Option<VehicleType> {
        VehicleType::from_number(self.data.vehicle)
    }

    pub fn in_airship(&self) -> bool {
        self.vehicle_type() == Some(VehicleType::Airship)
    }

    /// `total_encounter_rate`: grows with each step until a battle starts.
    pub fn set_total_encounter_rate(&mut self, rate: i32) {
        self.last_encounter_idx = 0;
        self.data.total_encounter_rate = rate;
    }

    pub fn update_save_counts(&mut self, database: i32, map: i32) {
        self.data.database_save_count = database;
        self.data.map_save_count = map;
    }

    fn is_pan_active(&self) -> bool {
        self.data.pan_current_x != self.data.pan_finish_x
            || self.data.pan_current_y != self.data.pan_finish_y
    }

    fn is_pan_locked(&self) -> bool {
        self.data.pan_state == SavePartyLocation::PAN_STATE_FIXED
    }

    /// `ReserveTeleport`: the map scene does it after the frame.
    pub fn reserve_teleport(&mut self, target: TeleportTarget) {
        self.teleport_target = Some(target);
    }

    /// `StartPan`: `direction` is one of `UP`, `RIGHT`, `DOWN`, `LEFT`.
    pub fn start_pan(&mut self, env: &Env, direction: i32, distance: i32, speed: i32) {
        let distance = distance.wrapping_mul(SCREEN_TILE_SIZE);
        let data = &mut self.data;
        match direction {
            UP => data.pan_finish_y = data.pan_finish_y.wrapping_add(distance),
            RIGHT => data.pan_finish_x = data.pan_finish_x.wrapping_sub(distance),
            DOWN => data.pan_finish_y = data.pan_finish_y.wrapping_sub(distance),
            LEFT => data.pan_finish_x = data.pan_finish_x.wrapping_add(distance),
            _ => {}
        }
        self.set_pan_speed(env, speed);
    }

    pub fn reset_pan(&mut self, env: &Env, speed: i32) {
        (self.data.pan_finish_x, self.data.pan_finish_y) = default_pan(env);
        self.set_pan_speed(env, speed);
    }

    /// `speed` is 1 to 6
    fn set_pan_speed(&mut self, env: &Env, speed: i32) {
        let speed = 2 << speed;
        self.data.pan_speed = speed;
        if env.is_patch_maniac() {
            self.data.maniac_horizontal_pan_speed = speed.into();
            self.data.maniac_vertical_pan_speed = speed.into();
        }
    }

    /// `GetPanWait`: frames until the pan is done.
    pub fn pan_wait(&self, env: &Env) -> i32 {
        let data = &self.data;
        let distance = i32::max(
            (data.pan_current_x.wrapping_sub(data.pan_finish_x)).wrapping_abs(),
            (data.pan_current_y.wrapping_sub(data.pan_finish_y)).wrapping_abs(),
        );
        let speed = if env.is_patch_maniac() {
            let horizontal = data.maniac_horizontal_pan_speed.abs();
            horizontal.max(data.maniac_vertical_pan_speed.abs()) as i32
        } else {
            data.pan_speed
        };
        // A damaged saved game can have 0
        let speed = speed.max(1);
        distance / speed + i32::from(distance % speed != 0)
    }
}

/// `StartPixelPan`: moves the map by pixels, or in thousandths of a pixel per frame.
pub fn start_pixel_pan(game: &mut Game, x: i32, y: i32, speed: i32, pan: PixelPan) {
    let character = game.character(ID);
    let sprite = (character.sprite_x(), character.sprite_y());
    let default = default_pan(&game.env);
    let screen = (game.env.screen_width, game.env.screen_height);
    let data = &mut game.player.data;

    let target = |offset: i32, finish: i32, sprite: i32, default: i32, screen: i32| {
        let offset = offset.wrapping_mul(TILE_SIZE);
        match (pan.relative, pan.centered) {
            (true, true) => {
                let middle = (screen + 1).div_euclid(2) * TILE_SIZE;
                (f64::from(finish) - f64::from(offset.wrapping_sub(middle)) * 0.5) as i32
            }
            (true, false) => finish.wrapping_sub(offset),
            (false, true) => sprite.wrapping_add(default).wrapping_sub(offset),
            (false, false) => sprite.wrapping_sub(offset),
        }
    };
    let speed_to = |target: i32, current: i32| {
        let distance = (f64::from(target) - f64::from(current)).abs();
        if speed == 0 {
            distance
        } else if pan.interpolated {
            distance / f64::from(speed.wrapping_add(1))
        } else {
            (f64::from(speed.wrapping_mul(TILE_SIZE)) * 0.001).max(1.0)
        }
    };
    let current = (data.pan_current_x, data.pan_current_y);
    data.pan_finish_x = target(x, data.pan_finish_x, sprite.0, default.0, screen.0);
    data.pan_finish_y = target(y, data.pan_finish_y, sprite.1, default.1, screen.1);
    data.maniac_horizontal_pan_speed = speed_to(data.pan_finish_x, current.0);
    data.maniac_vertical_pan_speed = speed_to(data.pan_finish_y, current.1);
    game.player.maniac_pan_current = (current.0.into(), current.1.into());
}

/// `GetDefaultPanX` and `Y`: the player in the middle of the screen.
fn default_pan(env: &Env) -> (i32, i32) {
    let middle = |pixels: i32| {
        let tiles = pixels.div_euclid(TILE_SIZE * 2);
        let rest = i32::from(pixels.rem_euclid(TILE_SIZE * 2) != 0);
        (tiles + rest - 1) * SCREEN_TILE_SIZE
    };
    (middle(env.screen_width), middle(env.screen_height))
}

pub fn is_boarding_or_unboarding(game: &Game) -> bool {
    game.player.data.boarding || game.player.data.unboarding
}

pub fn is_vehicle_ascending_or_descending(game: &Game) -> bool {
    let vehicle = game.player.vehicle_type();
    vehicle.is_some_and(|which| game.vehicle(which).is_ascending_or_descending())
}

/// `ReserveTeleport` for a target of a teleport skill or item. The map can be an area.
pub fn reserve_teleport_to(game: &mut Game, target: &lcf::SaveTarget) {
    let mut info = map::map_info(game, target.map_id);
    if info.r#type == TreeMap::MAP_TYPE_AREA {
        info = map::map_info(game, info.parent_map);
    }
    game.player.reserve_teleport(TeleportTarget {
        map_id: info.id,
        x: target.map_x,
        y: target.map_y,
        direction: Some(DOWN),
        kind: TeleportType::Skill,
    });
    if target.switch_on {
        game.switches.set(target.switch_id, true);
        game.map.set_need_refresh(true);
    }
}

/// Does the reserved teleport. The scene calls it while the screen is dark.
pub fn perform_teleport(game: &mut Game) {
    let Some(target) = game.player.teleport_target else {
        return;
    };
    if target.map_id <= 0 {
        game.error(format_args!(
            "Invalid Teleport map id! mapid={} x={} y={} d={}",
            target.map_id,
            target.x,
            target.y,
            target.direction.unwrap_or(-1)
        ));
        game.player.teleport_target = None;
        return;
    }
    let map_changed = game.map_id() != target.map_id;
    move_to(game, target.map_id, target.x, target.y);
    if let Some(direction) = target.direction {
        let character = game.character_mut(ID);
        character.direction = direction;
        character.update_facing();
    }
    if map_changed && target.kind != TeleportType::AsyncQuick {
        screen::on_map_change(game);
        pictures::on_map_change(game);
        // `Game_Interpreter_Map::OnMapChange`: the event that teleported is gone
        super::interpreter::on_map_change(game);
    }
    game.player.teleport_target = None;
}

/// Puts the player somewhere and loads the map if it is another one.
pub fn move_to(game: &mut Game, map_id: i32, x: i32, y: i32) {
    let map_changed = game.map_id() != map_id;
    base_move_to(game.character_mut(ID), map_id, x, y);
    game.player.set_total_encounter_rate(0);
    game.player.data.menu_calling = false;
    if let Some(which) = game.player.vehicle_type() {
        character::move_to(game, CharId::Vehicle(which), map_id, x, y);
    }

    if map_changed {
        let (pan_x, pan_y) = default_pan(&game.env);
        let data = &mut game.player.data;
        data.pan_speed = SavePartyLocation::PAN_SPEED_DEFAULT;
        data.pan_finish_x = pan_x;
        data.pan_finish_y = pan_y;
        data.pan_current_x = pan_x;
        data.pan_current_y = pan_y;
        game.player.maniac_pan_current = (pan_x.into(), pan_y.into());
        data.base.reset_animation();

        let Some(map) = map::load_map_file(game, map_id) else {
            return;
        };
        map::setup(game, map);
        map::play_bgm(game);
        game.player.data.base.jumping = false;
    } else {
        let data = &game.player.data;
        let x = data.base.sprite_x().wrapping_sub(data.pan_current_x);
        let y = data.base.sprite_y().wrapping_sub(data.pan_current_y);
        map::set_position_x(game, x, true);
        map::set_position_y(game, y, true);
    }
    reset_graphic(game);
}

pub fn make_way(game: &mut Game, from_x: i32, from_y: i32, x: i32, y: i32) -> bool {
    let id = match game.player.vehicle_type() {
        Some(which) if game.player.data.aboard => CharId::Vehicle(which),
        _ => ID,
    };
    passability::make_way(game, id, from_x, from_y, x, y)
}

pub fn move_route_set_sprite_graphic(game: &mut Game, name: &str, index: i32) {
    let id = match game.player.vehicle_type() {
        Some(which) => CharId::Vehicle(which),
        None => ID,
    };
    game.character_mut(id).set_sprite_graphic(name, index);
}

/// The graphic of the first actor.
pub fn reset_graphic(game: &mut Game) {
    let Game {
        party,
        actors,
        env,
        player,
        ..
    } = game;
    let character = &mut player.data.base;
    let actor = party.actor_id(0).and_then(|actor| actors.get(actor));
    let Some(actor) = actor else {
        character.set_sprite_graphic("", 0);
        character.set_transparency(0);
        return;
    };
    character.set_sprite_graphic(actor.sprite_name(env), actor.sprite_index(env));
    character.set_transparency(actor.sprite_transparency(env));
}

pub fn update(game: &mut Game) {
    character::update(game, ID);

    if game.character(ID).is_stopping() {
        let data = &mut game.player.data;
        data.unboarding = false;
        if data.boarding {
            data.aboard = true;
            data.boarding = false;
            data.base.facing = LEFT;
            if let Some(which) = game.player.vehicle_type() {
                game.player.data.base.move_speed = game.vehicle(which).data.base.move_speed;
            }
        }
    }
    if game.player.data.aboard
        && let Some(which) = game.player.vehicle_type()
    {
        vehicle::sync_with_rider(game, which);
    }
    update_pan(game);

    if game.system.data.menu_allowed
        && !message::is_message_active(game)
        && !character::is_foreground_running(game)
        && game.input.is_triggered(Button::Cancel)
    {
        game.player.data.menu_calling = true;
    }
}

fn update_airship(game: &mut Game) -> bool {
    let Some(which) = game.player.vehicle_type() else {
        return false;
    };
    if !game.vehicle(which).data.base.flying || !vehicle::animate_ascent_descent(game, which) {
        return false;
    }
    if !game.vehicle(which).data.base.flying {
        let data = &mut game.player.data;
        data.base.flying = false;
        data.aboard = false;
        data.base.facing = DOWN;
        data.vehicle = 0;
        data.base.move_speed = data.preboard_move_speed;
        play_music_before_vehicle(game);
    }
    true
}

pub fn update_next_movement_action(game: &mut Game) {
    if update_airship(game) {
        return;
    }
    update_forced_move_route(game, ID);

    if character::is_foreground_running(game) {
        game.player.data.menu_calling = false;
        return;
    }
    let character = game.character(ID);
    if character.pause || character.move_route_overwrite || message::is_message_active(game) {
        return;
    }
    if game.player.data.encounter_calling {
        game.player.data.menu_calling = false;
        game.player.data.encounter_calling = false;
        if let Some(args) = map::prepare_encounter(game) {
            let request = scene_battle::create(game, args);
            scene::set_requested_scene(game, request);
            return;
        }
    }
    if game.player.data.menu_calling {
        game.player.data.menu_calling = false;
        game.character_mut(ID).reset_animation();
        system::se_play_system(game, Sfx::Decision);
        commands_scene::request_main_menu(game);
        return;
    }

    check_event_trigger_here(game, &[EventPage::TRIGGER_COLLISION], false);
    if map::is_any_event_starting(game) {
        return;
    }

    let direction = match game.input.dir4 {
        2 => Some(DOWN),
        4 => Some(LEFT),
        6 => Some(RIGHT),
        8 => Some(UP),
        _ => None,
    };
    if let Some(direction) = direction {
        let walks_through = game.env.debug_flag && game.input.is_pressed(Button::DebugThrough);
        let character = game.character_mut(ID);
        character.through = walks_through || character.move_route_through;
        character::move_(game, ID, direction);
        game.character_mut(ID).reset_through();

        if game.character(ID).is_stopping() {
            let (x, y) = front(game);
            check_event_trigger_there(game, &TOUCH, x, y, false);
        }
    }
    if game.character(ID).is_stopping() {
        if game.input.is_triggered(Button::Decision) && !get_on_off_vehicle(game) {
            check_action_event(game);
        }
        return;
    }

    party::inc_steps(game);
    if party::apply_state_damage(game) {
        screen::flash_map_step_damage(game);
    }
    update_encounter_steps(game);
}

/// The tile before the player
fn front(game: &Game) -> (i32, i32) {
    let character = game.character(ID);
    let direction = character.direction;
    (
        game.map.x_with_direction(character.position_x, direction),
        game.map.y_with_direction(character.position_y, direction),
    )
}

pub fn update_movement(game: &mut Game, amount: i32) {
    let was_jumping = game.character(ID).jumping;
    base_update_movement(game, ID, amount);
    update_scroll(game, amount, was_jumping);

    let character = game.character(ID);
    if !character.move_route_overwrite && character.is_stopping() {
        check_event_trigger_here(game, &TOUCH, false);
    }
}

/// Moves the map with the player.
fn update_scroll(game: &mut Game, amount: i32, was_jumping: bool) {
    if game.player.is_pan_locked() {
        return;
    }
    /// The way from the position of the map to where it has to be, on the shorter side
    fn way(env: &Env, tiles: i32, tile: i32, position: i32, pan: i32, screen: i32) -> i32 {
        let size = tiles * SCREEN_TILE_SIZE;
        // Wraps as in the original with positions and pans far off
        let way = tile
            .wrapping_mul(SCREEN_TILE_SIZE)
            .wrapping_sub(position)
            .wrapping_sub(pan)
            .wrapping_add(map::offset_of_small_map(env, tiles, screen));
        (way.wrapping_add(size / 2))
            .rem_euclid(size.max(1))
            .wrapping_sub(size / 2)
    }
    let (map, data) = (&game.map, &game.player.data);
    let character = &data.base;
    let sx = way(
        &game.env,
        map.tiles_x(),
        character.position_x,
        map.info.position_x,
        data.pan_current_x,
        game.env.screen_width,
    )
    .signum();
    let sy = way(
        &game.env,
        map.tiles_y(),
        character.position_y,
        map.info.position_y,
        data.pan_current_y,
        game.env.screen_height,
    )
    .signum();

    if was_jumping {
        let dx = character.position_x.wrapping_sub(character.begin_jump_x);
        let dx = sx.wrapping_mul(dx.wrapping_abs());
        let dy = character.position_y.wrapping_sub(character.begin_jump_y);
        let dy = sy.wrapping_mul(dy.wrapping_abs());
        map::scroll(game, amount.wrapping_mul(dx), amount.wrapping_mul(dy));
        if !game.character(ID).jumping {
            // The fraction that was lost is added at the end
            let round = |position: i32| {
                let tiles = f64::from(position) / f64::from(SCREEN_TILE_SIZE);
                (tiles.round_ties_even() as i32).wrapping_mul(SCREEN_TILE_SIZE)
            };
            let info = &game.map.info;
            let (x, y) = (round(info.position_x), round(info.position_y));
            map::set_position_x(game, x, false);
            map::set_position_y(game, y, false);
        }
        return;
    }

    let direction = character.direction;
    let dx = if dx_from_direction(direction) == sx {
        sx
    } else {
        0
    };
    let dy = if dy_from_direction(direction) == sy {
        sy
    } else {
        0
    };
    map::scroll(game, dx * amount, dy * amount);
}

/// The commands `Pan screen` move the map away from the player.
fn update_pan(game: &mut Game) {
    if !game.player.is_pan_active() {
        return;
    }
    let data = &game.player.data;
    let remaining_x = data.pan_current_x.wrapping_sub(data.pan_finish_x);
    let remaining_y = data.pan_current_y.wrapping_sub(data.pan_finish_y);
    let (mut dx, mut dy) = if game.env.is_patch_maniac() {
        let (speed_x, speed_y) = (
            data.maniac_horizontal_pan_speed,
            data.maniac_vertical_pan_speed,
        );
        let current = &mut game.player.maniac_pan_current;
        (
            fractional_step(speed_x, remaining_x, &mut current.0),
            fractional_step(speed_y, remaining_y, &mut current.1),
        )
    } else {
        // The speed can be anything, also negative: it then moves even with nothing left
        let step = |remaining: i32| {
            let step = data.pan_speed.min(remaining.wrapping_abs());
            if remaining >= 0 {
                step
            } else {
                step.wrapping_neg()
            }
        };
        (step(remaining_x), step(remaining_y))
    };

    let (mut x, mut y) = (game.map.info.position_x, game.map.info.position_y);
    map::add_screen_x(&game.map, &mut x, &mut dx);
    map::add_screen_y(&game.map, &mut y, &mut dy);
    if dx == 0 && dy == 0 {
        return;
    }
    map::scroll(game, dx, dy);
    let data = &mut game.player.data;
    data.pan_current_x = data.pan_current_x.wrapping_sub(dx);
    data.pan_current_y = data.pan_current_y.wrapping_sub(dy);
}

/// One frame of the pan with the Maniac patch, for one direction. `current` is the exact place, by
/// which the step is rounded up or down.
fn fractional_step(speed: f64, remaining: i32, current: &mut f64) -> i32 {
    let distance = f64::from(remaining).abs();
    let step = if distance < speed { distance } else { speed };
    let step = if remaining >= 0 { step } else { -step };
    *current -= step;
    let place = current.abs();
    if place.round_ties_even() == place.ceil() {
        step.floor() as i32
    } else {
        step.ceil() as i32
    }
}

/// The decision key: talks to or uses what is before or below the player.
fn check_action_event(game: &mut Game) -> bool {
    if game.character(ID).flying {
        return false;
    }
    const ACTION: [i32; 1] = [EventPage::TRIGGER_ACTION];
    let (mut x, mut y) = front(game);

    // All of these run, one after the other
    let mut result = check_event_trigger_there(game, &TOUCH, x, y, true);
    result |= check_event_trigger_here(game, &ACTION, true);
    let mut got_action = check_event_trigger_there(game, &ACTION, x, y, true);

    // Up to three counters between
    let direction = game.character(ID).direction;
    for _ in 0..3 {
        if got_action || !passability::is_counter(game, x, y) {
            break;
        }
        x = game.map.x_with_direction(x, direction);
        y = game.map.y_with_direction(y, direction);
        got_action |= check_event_trigger_there(game, &ACTION, x, y, true);
    }
    result || got_action
}

/// Starts events on the tile of the player that are above or below.
fn check_event_trigger_here(game: &mut Game, triggers: &[i32], by_decision_key: bool) -> bool {
    let character = game.character(ID);
    let (x, y) = (character.position_x, character.position_y);
    check_event_trigger(game, triggers, (x, y), false, by_decision_key, true)
}

/// Starts events on another tile that are on the same layer.
fn check_event_trigger_there(
    game: &mut Game,
    triggers: &[i32],
    x: i32,
    y: i32,
    by_decision_key: bool,
) -> bool {
    check_event_trigger(game, triggers, (x, y), true, by_decision_key, true)
}

/// `TriggerEventAt`: starts events on a tile as if the player had talked to them.
pub fn trigger_event_at(
    game: &mut Game,
    x: i32,
    y: i32,
    by_decision_key: bool,
    face_player: bool,
) -> bool {
    let triggers = [EventPage::TRIGGER_ACTION];
    check_event_trigger(game, &triggers, (x, y), true, by_decision_key, face_player)
}

fn check_event_trigger(
    game: &mut Game,
    triggers: &[i32],
    (x, y): (i32, i32),
    same_layer: bool,
    by_decision_key: bool,
    face_player: bool,
) -> bool {
    if game.player.in_airship() {
        return false;
    }
    let mut result = false;
    for index in 0..game.map.events.len() {
        let event = game.event(index);
        let character = &event.data.base;
        if character.active
            && character.is_in_position(x, y)
            && (character.layer == EventPage::LAYERS_SAME) == same_layer
            && event
                .trigger()
                // The original's set of triggers has one word of bits: it takes the number mod 64
                .is_some_and(|trigger| triggers.contains(&(trigger & 63)))
        {
            game.player.data.encounter_calling = false;
            result |=
                event::schedule_foreground_execution(game, index, by_decision_key, face_player);
        }
    }
    result
}

/// `GetOnOffVehicle`: also the command "Enter or exit vehicle".
pub fn get_on_off_vehicle(game: &mut Game) -> bool {
    let character = game.character_mut(ID);
    if character.direction >= 4 {
        character.direction = character.facing;
    }
    if game.player.data.aboard {
        get_off_vehicle(game)
    } else {
        get_on_vehicle(game)
    }
}

fn get_on_vehicle(game: &mut Game) -> bool {
    let character = game.character(ID);
    let (x, y) = (character.position_x, character.position_y);
    let is_at = |which, x, y| character::is_in_position(game, CharId::Vehicle(which), x, y);

    const AIR: VehicleType = VehicleType::Airship;
    let is_stopping = character.is_stopping() && game.vehicle(AIR).data.base.is_stopping();
    let which = if is_at(AIR, x, y) && is_stopping {
        let speed = game.vehicle(AIR).data.base.move_speed;
        let data = &mut game.player.data;
        data.vehicle = AIR.number();
        data.aboard = true;
        // The original has no steps to change the direction
        data.base.facing = LEFT;
        data.preboard_move_speed = data.base.move_speed;
        data.base.move_speed = speed;
        game.vehicle_mut(AIR).start_ascent();
        game.player.data.base.flying = game.vehicle(AIR).data.base.flying;
        AIR
    } else {
        let (front_x, front_y) = front(game);
        let which = if is_at(VehicleType::Ship, front_x, front_y) {
            VehicleType::Ship
        } else if is_at(VehicleType::Boat, front_x, front_y) {
            VehicleType::Boat
        } else {
            return false;
        };
        if !passability::can_embark_ship(game, front_x, front_y) {
            return false;
        }
        move_through(game);
        let data = &mut game.player.data;
        data.vehicle = which.number();
        data.preboard_move_speed = data.base.move_speed;
        data.boarding = true;
        which
    };
    let data = &mut game.system.data;
    data.before_vehicle_music = data.current_music.clone();
    vehicle::play_bgm(game, which);
    true
}

/// The step onto a boat or from it to the land
fn move_through(game: &mut Game) {
    let direction = game.player.data.base.direction;
    game.player.data.base.through = true;
    move_(game, direction);
    game.player.data.base.reset_through();
}

fn get_off_vehicle(game: &mut Game) -> bool {
    let Some(which) = game.player.vehicle_type() else {
        return false;
    };
    if which == VehicleType::Airship {
        if game.vehicle(which).is_ascending_or_descending() {
            return false;
        }
        // The rest comes when it has landed
        game.player.data.base.facing = LEFT;
        game.vehicle_mut(which).start_descent();
        return true;
    }
    let (front_x, front_y) = front(game);
    if !passability::can_disembark_ship(game, front_x, front_y) {
        return false;
    }
    game.vehicle_mut(which).set_default_direction();
    let data = &mut game.player.data;
    data.aboard = false;
    data.base.move_speed = data.preboard_move_speed;
    data.unboarding = true;
    move_through(game);
    game.player.data.vehicle = 0;
    play_music_before_vehicle(game);
    true
}

fn play_music_before_vehicle(game: &mut Game) {
    let music = game.system.data.before_vehicle_music.clone();
    system::bgm_play(game, &music);
}

/// Gets off without a step, before a teleport from a menu
pub fn force_get_off_vehicle(game: &mut Game) {
    if !game.player.data.aboard {
        return;
    }
    if let Some(which) = game.player.vehicle_type() {
        let vehicle = game.vehicle_mut(which);
        vehicle.force_land();
        vehicle.set_default_direction();
    }
    let data = &mut game.player.data;
    data.base.flying = false;
    data.aboard = false;
    data.base.move_speed = data.preboard_move_speed;
    data.unboarding = true;
    data.vehicle = 0;
    play_music_before_vehicle(game);
}

pub fn move_(game: &mut Game, direction: i32) -> bool {
    if !game.character(ID).is_stopping() {
        return true;
    }
    base_move(game, ID, direction);
    let character = game.character(ID);
    if character.is_stopping() {
        return false;
    }
    if game.player.in_airship() {
        return true;
    }

    let (x, y) = (character.position_x, character.position_y);
    // Keeps the entry while the party changes
    let db = game.env.db.clone();
    let terrain_id = passability::terrain_tag(game, x, y);
    let Some(terrain) = lcf::element(&db.terrains, terrain_id) else {
        output::warning(format_args!(
            "Player BeginMove: Invalid terrain ID {terrain_id} at ({x}, {y})"
        ));
        return true;
    };
    let mut red_flash = false;
    if terrain.damage != 0 {
        let env = &game.env;
        for actor_id in game.party.actor_ids() {
            let Some(actor) = game.actors.get_mut(actor_id) else {
                continue;
            };
            if terrain.damage > 0 && actor.prevents_terrain_damage(env) {
                continue;
            }
            red_flash |= terrain.damage > 0;
            let damage = if terrain.easyrpg_damage_in_percent {
                let share = actor.max_hp(env).wrapping_mul(terrain.damage) / 100;
                share.abs().max(1) * terrain.damage.signum()
            } else {
                terrain.damage
            };
            actor.change_hp(env, damage.wrapping_neg(), terrain.easyrpg_damage_can_kill);
        }
        if terrain.damage > 0
            && terrain.easyrpg_damage_can_kill
            && !party::is_any_active(game)
            && !game.party.data.party.is_empty()
        {
            scene::set_requested_scene(game, SceneRequest::Gameover);
            return true;
        }
    }
    if (!terrain.on_damage_se || red_flash) && game.env.is_rpg2k3() {
        system::se_play(game, &terrain.footstep, false);
    }
    if red_flash {
        screen::flash_map_step_damage(game);
    }
    true
}

fn update_encounter_steps(game: &mut Game) {
    if game.env.debug_flag && game.input.is_pressed(Button::DebugThrough) {
        return;
    }
    if game.character(ID).flying {
        return;
    }
    if game.map.info.encounter_steps <= 0 {
        game.player.set_total_encounter_rate(0);
        return;
    }
    let encounter_steps = game.map.info.encounter_steps;
    let character = game.character(ID);
    let (x, y) = (character.position_x, character.position_y);
    let Some(terrain) = passability::terrain(game, x, y) else {
        output::warning(format_args!(
            "UpdateEncounterSteps: Invalid terrain at ({x}, {y})"
        ));
        return;
    };
    let terrain_rate = terrain.encounter_rate;
    let total = &mut game.player.data.total_encounter_rate;
    *total = total.wrapping_add(terrain_rate);

    // The factor holds until the ratio of the next row
    const TABLE: [(i32, f32); 9] = [
        (0, 0.0625),
        (20, 0.125),
        (40, 0.25),
        (60, 0.5),
        (100, 2.0),
        (140, 4.0),
        (160, 8.0),
        (180, 16.0),
        (i32::MAX, 16.0),
    ];
    let ratio = *total / encounter_steps;
    let row = &mut game.player.last_encounter_idx;
    while *row + 1 < TABLE.len() && ratio >= TABLE[*row + 1].0 {
        *row += 1;
    }
    let factor = TABLE[*row].1;
    let chance = 1.0 / encounter_steps as f32 * factor * (terrain_rate as f32 / 100.0);
    if game.rand.percent_chance_float(chance) {
        game.player.set_total_encounter_rate(0);
        game.player.data.encounter_calling = true;
    }
}

/// `SetSaveData`
pub fn set_save_data(game: &mut Game, save: SavePartyLocation) {
    game.player.data = save;
    game.player.data.base.sanitize("Player Party");
    // A graphic that a move route has set is lost, as in RPG_RT
    reset_graphic(game);
}
