//! What the player, vehicles and events have in common: `src/game_character.cpp`.
//!
//! The state is `lcf::SaveMapEventBase`, as in the saved game. A getter or setter of the
//! original that only reads or writes a field is not here: use the field. Those with a
//! rule are methods of `SaveMapEventBase`. All that needs more than one character is a
//! function with `&mut Game` and a [`CharId`].
//!
//! A virtual function of the original is a function with a `match` on the `CharId`; the
//! version of the base class is called `base_...`.
//!
//! No reference to a character is kept over a call of [`move_`] or [`make_way`]: they can
//! run the complete update of any other character, including its commands.

use super::flash;
use super::game::{CharId, Game, InterpreterId};
use super::map::{self, SCREEN_TILE_SIZE, TILE_SIZE};
use super::vehicle::VehicleType;
use super::{event, move_route, passability, player, vehicle};
use crate::gfx::color::Color;
use crate::lcf::{EventPage, MoveRoute, SaveMapEventBase};

pub use directions::*;

/// `Game_Character::Direction`; the first four are also facings.
mod directions {
    pub const UP: i32 = 0;
    pub const RIGHT: i32 = 1;
    pub const DOWN: i32 = 2;
    pub const LEFT: i32 = 3;
    pub const UP_RIGHT: i32 = 4;
    pub const DOWN_RIGHT: i32 = 5;
    pub const DOWN_LEFT: i32 = 6;
    pub const UP_LEFT: i32 = 7;
}

// Numbers of characters in event commands
pub const CHAR_PLAYER: i32 = 10001;
const CHAR_BOAT: i32 = 10002;
const CHAR_SHIP: i32 = 10003;
pub const CHAR_AIRSHIP: i32 = 10004;
pub const CHAR_THIS_EVENT: i32 = 10005;

fn direction_90_degree_left(direction: i32) -> i32 {
    direction.wrapping_add(3) % 4
}

fn direction_90_degree_right(direction: i32) -> i32 {
    direction.wrapping_add(1) % 4
}

fn direction_180_degree(direction: i32) -> i32 {
    direction.wrapping_add(2) % 4
}

pub fn reverse_dir(direction: i32) -> i32 {
    match direction {
        UP => DOWN,
        RIGHT => LEFT,
        DOWN => UP,
        LEFT => RIGHT,
        UP_RIGHT => DOWN_LEFT,
        DOWN_RIGHT => UP_LEFT,
        DOWN_LEFT => UP_RIGHT,
        _ => DOWN_RIGHT,
    }
}

pub fn dx_from_direction(direction: i32) -> i32 {
    match direction {
        RIGHT | UP_RIGHT | DOWN_RIGHT => 1,
        LEFT | DOWN_LEFT | UP_LEFT => -1,
        _ => 0,
    }
}

pub fn dy_from_direction(direction: i32) -> i32 {
    match direction {
        DOWN | DOWN_RIGHT | DOWN_LEFT => 1,
        UP | UP_RIGHT | UP_LEFT => -1,
        _ => 0,
    }
}

/// Frequencies of broken data shift by the low bits of the number, as on the processors the
/// original runs on.
fn frames_for(frequency: i32, exponent: i32) -> i32 {
    match frequency {
        8.. => 0,
        _ => 1i32.wrapping_shl(exponent.wrapping_sub(frequency) as u32),
    }
}

pub fn max_stop_count_for_step(frequency: i32) -> i32 {
    frames_for(frequency, 9)
}

fn max_stop_count_for_turn(frequency: i32) -> i32 {
    frames_for(frequency, 8)
}

fn max_stop_count_for_wait(frequency: i32) -> i32 {
    max_stop_count_for_turn(frequency).wrapping_add(20)
}

fn is_direction_fixed_animation_type(animation_type: i32) -> bool {
    matches!(
        animation_type,
        EventPage::ANIM_TYPE_FIXED_CONTINUOUS
            | EventPage::ANIM_TYPE_FIXED_GRAPHIC
            | EventPage::ANIM_TYPE_FIXED_NON_CONTINUOUS
    )
}

impl SaveMapEventBase {
    pub fn is_moving(&self) -> bool {
        !self.jumping && self.remaining_step > 0
    }

    pub fn is_stopping(&self) -> bool {
        !(self.is_moving() || self.jumping)
    }

    pub fn is_stop_count_active(&self) -> bool {
        self.stop_count < self.max_stop_count
    }

    pub fn is_in_position(&self, x: i32, y: i32) -> bool {
        self.position_x == x && self.position_y == y
    }

    pub fn is_spinning(&self) -> bool {
        self.animation_type == EventPage::ANIM_TYPE_SPIN
    }

    pub fn is_animated(&self) -> bool {
        self.anim_paused == 0
            && self.animation_type != EventPage::ANIM_TYPE_FIXED_GRAPHIC
            && self.animation_type != EventPage::ANIM_TYPE_STEP_FRAME_FIX
    }

    fn is_continuous(&self) -> bool {
        matches!(
            self.animation_type,
            EventPage::ANIM_TYPE_CONTINUOUS | EventPage::ANIM_TYPE_FIXED_CONTINUOUS
        )
    }

    /// The tile that is the graphic, 0 if the graphic is a picture.
    pub fn tile_id(&self) -> i32 {
        if self.sprite_name.is_empty() {
            self.sprite_id
        } else {
            0
        }
    }

    pub fn set_facing_locked(&mut self, locked: bool) {
        self.lock_facing = locked || is_direction_fixed_animation_type(self.animation_type);
    }

    pub fn set_animation_type(&mut self, animation_type: i32) {
        self.animation_type = animation_type;
        self.set_facing_locked(is_direction_fixed_animation_type(animation_type));
    }

    /// 255 is opaque.
    pub fn opacity(&self) -> i32 {
        let opaque_parts = 8i32.wrapping_sub(self.transparency);
        (opaque_parts.wrapping_mul(32).wrapping_sub(1)).clamp(0, 255)
    }

    pub fn flash_color(&self) -> Color {
        let color = [self.flash_red, self.flash_green, self.flash_blue];
        flash::color(color, self.flash_current_level)
    }

    pub fn set_transparency(&mut self, value: i32) {
        self.transparency = value.clamp(0, 7);
    }

    pub fn set_sprite_graphic(&mut self, name: &str, index: i32) {
        self.sprite_name.clear();
        self.sprite_name.push_str(name);
        self.sprite_id = index;
    }

    pub fn reset_through(&mut self) {
        self.through = self.move_route_through;
    }

    pub fn set_max_stop_count_for_step(&mut self) {
        self.max_stop_count = max_stop_count_for_step(self.move_frequency);
    }

    pub fn set_max_stop_count_for_turn(&mut self) {
        self.max_stop_count = max_stop_count_for_turn(self.move_frequency);
    }

    pub fn set_max_stop_count_for_wait(&mut self) {
        self.max_stop_count = max_stop_count_for_wait(self.move_frequency);
    }

    pub fn inc_anim_frame(&mut self) {
        self.anim_frame = self.anim_frame.wrapping_add(1) % 4;
        self.anim_count = 0;
    }

    pub fn reset_animation(&mut self) {
        self.anim_count = 0;
        if self.animation_type != EventPage::ANIM_TYPE_FIXED_GRAPHIC {
            self.anim_frame = EventPage::FRAME_MIDDLE;
        }
    }

    pub fn update_facing(&mut self) {
        if self.lock_facing || self.is_spinning() {
            return;
        }
        let direction = self.direction;
        if direction < 4 {
            self.facing = direction;
            return;
        }
        // Diagonal: [UR, DR, DL, UL] -> [U, D, D, U] and [R, R, L, L]
        let vertical = (direction.wrapping_add(i32::from(direction >= 6)) % 2) * 2;
        let horizontal = direction / 2 - i32::from(direction < 6);
        if self.facing != vertical && self.facing != horizontal {
            self.facing = self.facing.wrapping_add(2) % 4;
        }
    }

    pub fn turn_90_degree_left(&mut self) {
        self.direction = direction_90_degree_left(self.direction);
    }

    pub fn turn_90_degree_right(&mut self) {
        self.direction = direction_90_degree_right(self.direction);
    }

    pub fn turn_180_degree(&mut self) {
        self.direction = direction_180_degree(self.direction);
    }

    /// `Flash`: `power` is the level at the start.
    pub fn flash(&mut self, red: i32, green: i32, blue: i32, power: i32, frames: i32) {
        self.flash_red = red;
        self.flash_green = green;
        self.flash_blue = blue;
        self.flash_current_level = f64::from(power);
        self.flash_time_left = frames;
    }

    fn update_flash(&mut self) {
        flash::update(&mut self.flash_current_level, &mut self.flash_time_left);
    }

    /// Position in 1/16 pixels, between two tiles during a step.
    pub fn sprite_x(&self) -> i32 {
        let x = self.position_x.wrapping_mul(SCREEN_TILE_SIZE);
        if self.is_moving() {
            x.wrapping_sub(dx_from_direction(self.direction).wrapping_mul(self.remaining_step))
        } else if self.jumping {
            x.wrapping_sub(
                (self.position_x.wrapping_sub(self.begin_jump_x)).wrapping_mul(self.remaining_step),
            )
        } else {
            x
        }
    }

    pub fn sprite_y(&self) -> i32 {
        let y = self.position_y.wrapping_mul(SCREEN_TILE_SIZE);
        if self.is_moving() {
            y.wrapping_sub(dy_from_direction(self.direction).wrapping_mul(self.remaining_step))
        } else if self.jumping {
            y.wrapping_sub(
                (self.position_y.wrapping_sub(self.begin_jump_y)).wrapping_mul(self.remaining_step),
            )
        } else {
            y
        }
    }

    pub fn jump_height(&self) -> i32 {
        if !self.jumping {
            return 0;
        }
        let step = self.remaining_step;
        let height = step.min(SCREEN_TILE_SIZE - step) / 8;
        match height {
            ..5 => height * 2,
            5..13 => height + 4,
            _ => 16,
        }
    }

    /// `SanitizeData`: makes the index of a loaded route valid.
    pub fn sanitize(&mut self, name: &str) {
        sanitize_move_route(
            name,
            &self.move_route,
            &mut self.move_route_index,
            "move_route_index",
        );
    }
}

/// `name` is the text before the chunk in the warning, such as `Event 5`.
pub fn sanitize_move_route(name: &str, route: &MoveRoute, index: &mut i32, chunk: &str) {
    let count = route.move_commands.len() as i32;
    if !(0..=count).contains(index) {
        *index = count;
        super::output::warning(format_args!(
            "{name}: Save Data invalid {chunk}={count}. Fixing ..."
        ));
    }
}

/// `Game_Character::GetCharacter`: the character with a number of an event command.
/// `this_event` is the ID that stands for "this event".
pub fn get(game: &Game, character_id: i32, this_event: i32) -> Option<CharId> {
    match character_id {
        CHAR_PLAYER => Some(CharId::Player),
        CHAR_BOAT => Some(CharId::Vehicle(VehicleType::Boat)),
        CHAR_SHIP => Some(CharId::Vehicle(VehicleType::Ship)),
        CHAR_AIRSHIP => Some(CharId::Vehicle(VehicleType::Airship)),
        CHAR_THIS_EVENT => game.event_index(this_event).map(CharId::Event),
        event_id => game.event_index(event_id).map(CharId::Event),
    }
}

/// `Game_Character::Update`, the part that all three kinds have. Called by the `update`
/// functions of `event`, `player` and `vehicle`.
pub fn update(game: &mut Game, id: CharId) {
    let character = game.character_mut(id);
    if !character.active || character.processed {
        return;
    }
    character.processed = true;

    if character.is_stopping() {
        update_next_movement_action(game, id);
    }
    game.character_mut(id).update_flash();

    let character = game.character(id);
    if character.is_stopping() {
        if character.stop_count == 0
            || character.move_route_overwrite
            || ((game.system.message_continue_events() || !game.map.foreground.is_running())
                && !character.pause)
        {
            let character = game.character_mut(id);
            character.stop_count = character.stop_count.wrapping_add(1);
        }
    } else if character.jumping {
        const JUMP_SPEED: [i32; 6] = [8, 12, 16, 24, 32, 64];
        let amount = JUMP_SPEED[character.move_speed.clamp(1, 6) as usize - 1];
        update_movement(game, id, amount);
    } else {
        let amount = 1i32.wrapping_shl(character.move_speed.wrapping_add(1) as u32);
        update_movement(game, id, amount);
    }

    update_animation(game, id);
}

/// `virtual UpdateNextMovementAction`
fn update_next_movement_action(game: &mut Game, id: CharId) {
    match id {
        CharId::Player => player::update_next_movement_action(game),
        CharId::Vehicle(which) => vehicle::update_next_movement_action(game, which),
        CharId::Event(index) => event::update_next_movement_action(game, index),
    }
}

/// `virtual UpdateMovement`
fn update_movement(game: &mut Game, id: CharId, amount: i32) {
    match id {
        CharId::Player => player::update_movement(game, amount),
        _ => base_update_movement(game, id, amount),
    }
}

pub fn base_update_movement(game: &mut Game, id: CharId, amount: i32) {
    let character = game.character_mut(id);
    character.remaining_step = character.remaining_step.wrapping_sub(amount);
    if character.remaining_step <= 0 {
        character.remaining_step = 0;
        character.jumping = false;

        let route = &character.move_route;
        if character.move_route_overwrite
            && character.move_route_index >= route.move_commands.len() as i32
        {
            let repeat = route.repeat;
            character.move_route_finished = true;
            character.move_route_index = 0;
            if !repeat {
                // If the last command of a route is a move or jump, it ends at once
                cancel_move_route(game, id);
            }
        }
    }
    game.character_mut(id).stop_count = 0;
}

/// `virtual UpdateAnimation`
fn update_animation(game: &mut Game, id: CharId) {
    match id {
        CharId::Vehicle(which) => vehicle::update_animation(game, which),
        _ => base_update_animation(game.character_mut(id)),
    }
}

pub fn base_update_animation(character: &mut SaveMapEventBase) {
    const SPIN: [i32; 6] = [24, 16, 12, 8, 6, 4];
    const STATIONARY: [i32; 6] = [12, 10, 8, 6, 5, 4];
    const CONTINUOUS: [i32; 6] = [16, 12, 10, 8, 7, 6];
    let speed = character.move_speed.clamp(1, 6) as usize - 1;

    if character.is_spinning() {
        character.anim_count = character.anim_count.wrapping_add(1);
        if character.anim_count >= SPIN[speed] {
            character.facing = character.facing.wrapping_add(1) % 4;
            character.anim_count = 0;
        }
        return;
    }
    if character.anim_paused != 0 || character.jumping {
        character.reset_animation();
        return;
    }
    if !character.is_animated() {
        return;
    }

    let stationary = STATIONARY[speed];
    if character.is_continuous()
        || character.stop_count == 0
        || character.anim_frame == EventPage::FRAME_LEFT
        || character.anim_frame == EventPage::FRAME_RIGHT
        || character.anim_count < stationary - 1
    {
        character.anim_count = character.anim_count.wrapping_add(1);
    }
    if character.anim_count >= CONTINUOUS[speed]
        || (character.stop_count == 0 && character.anim_count >= stationary)
    {
        character.inc_anim_frame();
    }
}

/// `virtual Move`: false if the character stands still afterwards.
pub fn move_(game: &mut Game, id: CharId, direction: i32) -> bool {
    match id {
        CharId::Player => player::move_(game, direction),
        CharId::Vehicle(_) => base_move(game, id, direction),
        CharId::Event(index) => event::move_(game, index, direction),
    }
}

pub fn base_move(game: &mut Game, id: CharId, direction: i32) -> bool {
    let character = game.character_mut(id);
    if !character.is_stopping() {
        return true;
    }
    character.direction = direction;
    character.update_facing();

    // Read before make_way and written after it, although it can change them
    let (x, y) = (character.position_x, character.position_y);
    let (dx, dy) = (dx_from_direction(direction), dy_from_direction(direction));
    // An event of a damaged map can stand at the end of the numbers
    let (to_x, to_y) = (x.wrapping_add(dx), y.wrapping_add(dy));
    let success = match (dx, dy) {
        (0, 0) => false,
        (0, _) => make_way(game, id, x, y, x, to_y),
        (_, 0) => make_way(game, id, x, y, to_x, y),
        // Diagonal: vertical and then horizontal, if that fails the other way round
        _ => {
            (make_way(game, id, x, y, x, to_y) && make_way(game, id, x, to_y, to_x, to_y))
                || (make_way(game, id, x, y, to_x, y) && make_way(game, id, to_x, y, to_x, to_y))
        }
    };
    if !success {
        return false;
    }

    let (x, y) = (game.map.round_x(to_x), game.map.round_y(to_y));
    let character = game.character_mut(id);
    character.position_x = x;
    character.position_y = y;
    character.remaining_step = SCREEN_TILE_SIZE;
    true
}

/// `virtual MakeWay`: whether the character can go there. Others on the tile are updated
/// first, so that they can go away.
pub fn make_way(game: &mut Game, id: CharId, from_x: i32, from_y: i32, x: i32, y: i32) -> bool {
    match id {
        CharId::Player => player::make_way(game, from_x, from_y, x, y),
        _ => passability::make_way(game, id, from_x, from_y, x, y),
    }
}

pub fn turn_90_degree_left_or_right(game: &mut Game, id: CharId) {
    if game.rand.chance_of(1, 2) {
        game.character_mut(id).turn_90_degree_left();
    } else {
        game.character_mut(id).turn_90_degree_right();
    }
}

pub fn turn_random(game: &mut Game, id: CharId) {
    game.character_mut(id).direction = game.rand.number(0, 3);
}

pub fn direction_to_character(game: &Game, id: CharId, target: CharId) -> i32 {
    let (dx, dy) = distance(game, id, target);
    match dx.wrapping_abs() > dy.wrapping_abs() {
        true if dx > 0 => LEFT,
        true => RIGHT,
        false if dy > 0 => UP,
        false => DOWN,
    }
}

pub fn direction_away_character(game: &Game, id: CharId, target: CharId) -> i32 {
    direction_180_degree(direction_to_character(game, id, target))
}

pub fn turn_toward_character(game: &mut Game, id: CharId, target: CharId) {
    game.character_mut(id).direction = direction_to_character(game, id, target);
}

pub fn turn_away_from_character(game: &mut Game, id: CharId, target: CharId) {
    game.character_mut(id).direction = direction_away_character(game, id, target);
}

/// `GetDistanceXfromCharacter` and `Y`: the shorter way on a map that loops.
pub fn distance(game: &Game, id: CharId, target: CharId) -> (i32, i32) {
    fn shorter(distance: i32, looping: bool, tiles: i32) -> i32 {
        if looping && distance.wrapping_abs() > tiles / 2 {
            distance.wrapping_sub(distance.signum().wrapping_mul(tiles))
        } else {
            distance
        }
    }
    let (from, to) = (game.character(id), game.character(target));
    let map = &game.map;
    (
        shorter(
            from.position_x.wrapping_sub(to.position_x),
            map.loop_horizontal(),
            map.tiles_x(),
        ),
        shorter(
            from.position_y.wrapping_sub(to.position_y),
            map.loop_vertical(),
            map.tiles_y(),
        ),
    )
}

/// `Jump`: false if the way is blocked.
pub fn jump(game: &mut Game, id: CharId, mut x: i32, mut y: i32) -> bool {
    let character = game.character_mut(id);
    if !character.is_stopping() {
        return true;
    }
    let (mut begin_x, mut begin_y) = (character.position_x, character.position_y);
    let (dx, dy) = (x.wrapping_sub(begin_x), y.wrapping_sub(begin_y));

    character.direction = if dy.wrapping_abs() >= dx.wrapping_abs() {
        if dy >= 0 { DOWN } else { UP }
    } else if dx >= 0 {
        RIGHT
    } else {
        LEFT
    };
    character.jumping = true;

    if dx != 0 || dy != 0 {
        if !character.lock_facing {
            character.facing = character.direction;
        }
        if !make_way(game, id, begin_x, begin_y, x, y) {
            game.character_mut(id).jumping = false;
            return false;
        }
    }

    // On looping maps the start goes over the edge, which keeps the direction
    let map = &game.map;
    if map.loop_horizontal() && !(0..map.tiles_x()).contains(&x) {
        let old_x = x;
        x = map.round_x(x);
        begin_x = begin_x.wrapping_add(x.wrapping_sub(old_x));
    }
    if map.loop_vertical() && !(0..map.tiles_y()).contains(&y) {
        let old_y = y;
        y = map.round_y(y);
        begin_y = begin_y.wrapping_add(y.wrapping_sub(old_y));
    }

    let character = game.character_mut(id);
    character.begin_jump_x = begin_x;
    character.begin_jump_y = begin_y;
    character.position_x = x;
    character.position_y = y;
    character.jumping = true;
    character.remaining_step = SCREEN_TILE_SIZE;
    true
}

/// Puts a route of an event command in place of the character's own movement.
pub fn force_move_route(game: &mut Game, id: CharId, route: MoveRoute, frequency: i32) {
    if !game.character(id).move_route_overwrite {
        *game.original_move_frequency_mut(id) = game.character(id).move_frequency;
    }
    let original = *game.original_move_frequency_mut(id);
    let empty = route.move_commands.is_empty();

    let character = game.character_mut(id);
    character.pause = false;
    character.stop_count = 0xFFFF;
    character.move_route_index = 0;
    character.move_route_finished = false;
    character.move_frequency = frequency;
    character.move_route_overwrite = true;
    character.move_route = route;
    character.easyrpg_move_failure_count = 0;
    if frequency != original {
        character.set_max_stop_count_for_step();
    }
    if empty {
        cancel_move_route(game, id);
    }
}

pub fn cancel_move_route(game: &mut Game, id: CharId) {
    let original = *game.original_move_frequency_mut(id);
    let character = game.character_mut(id);
    if character.move_route_overwrite {
        character.move_frequency = original;
        character.set_max_stop_count_for_step();
    }
    character.move_route_overwrite = false;
    character.move_route_finished = false;
}

/// `virtual MoveTo`. Coordinates outside of the map stay as they are.
pub fn move_to(game: &mut Game, id: CharId, map_id: i32, x: i32, y: i32) {
    match id {
        CharId::Player => player::move_to(game, map_id, x, y),
        _ => base_move_to(game.character_mut(id), map_id, x, y),
    }
}

pub fn base_move_to(character: &mut SaveMapEventBase, map_id: i32, x: i32, y: i32) {
    character.map_id = map_id;
    character.position_x = x;
    character.position_y = y;
    character.remaining_step = 0;
}

/// `virtual IsVisible`
pub fn is_visible(game: &Game, id: CharId) -> bool {
    let character = game.character(id);
    let is_there = match id {
        CharId::Player => !game.player.data.aboard,
        CharId::Vehicle(_) => character.map_id == game.map_id(),
        CharId::Event(index) => game.event(index).page.is_some(),
    };
    is_there && character.active && !character.sprite_hidden && character.opacity() > 0
}

/// `virtual IsInPosition`: a vehicle also has to be on this map.
pub fn is_in_position(game: &Game, id: CharId, x: i32, y: i32) -> bool {
    let character = game.character(id);
    character.is_in_position(x, y)
        && (!matches!(id, CharId::Vehicle(_)) || character.map_id == game.map_id())
}

pub fn screen_x(game: &Game, id: CharId) -> i32 {
    let map = &game.map;
    let mut x = game.character(id).sprite_x() / TILE_SIZE - map::display_x(game) / TILE_SIZE;
    x = x.wrapping_add(TILE_SIZE);
    if map.loop_horizontal() {
        x = x.rem_euclid((map.tiles_x() * TILE_SIZE).max(1));
    }
    x.wrapping_sub(TILE_SIZE / 2)
}

/// `virtual GetScreenY`: vehicles subtract their altitude.
pub fn screen_y(game: &Game, id: CharId, apply_jump: bool) -> i32 {
    let map = &game.map;
    let character = game.character(id);
    let mut y = character.sprite_y() / TILE_SIZE - map::display_y(game) / TILE_SIZE + TILE_SIZE;
    if apply_jump {
        y = y.wrapping_sub(character.jump_height());
    }
    if map.loop_vertical() {
        y = y.rem_euclid((map.tiles_y() * TILE_SIZE).max(1));
    }
    match id {
        CharId::Vehicle(which) => y.wrapping_sub(game.vehicle(which).altitude()),
        _ => y,
    }
}

/// `UpdateMoveRoute` for the route that an event command has set.
pub fn update_forced_move_route(game: &mut Game, id: CharId) {
    move_route::update(game, id, move_route::RouteRef::Forced);
}

/// `Game_Map::GetInterpreter().IsRunning()`, asked by many movements.
pub fn is_foreground_running(game: &Game) -> bool {
    game.interpreter(InterpreterId::Foreground).is_running()
}
