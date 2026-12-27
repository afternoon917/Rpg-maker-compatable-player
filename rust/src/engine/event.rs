//! Events of the map: `src/game_event.cpp`.

use std::rc::Rc;

use super::async_op::AsyncOp;
use super::character::{self, *};
use super::command_list::CommandList;
use super::env::Env;
use super::game::{CharId, Game, InterpreterId};
use super::interpreter::{self, ExecutionType, Interpreter};
use super::map::TILE_SIZE;
use super::move_route::{self, RouteRef};
use super::rand::Rand;
use crate::lcf::{self, EventPage, MoveRoute, SaveMapEvent};

/// An event as the file of the map has it. Shared, so that a command can look at it while
/// the game changes.
#[derive(Clone)]
pub struct EventData {
    pub id: i32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub pages: Vec<Page>,
}

#[derive(Clone)]
pub struct Page {
    /// `event_commands` is empty here, see `commands`.
    pub data: EventPage,
    pub commands: CommandList,
}

impl EventData {
    pub fn new(event: lcf::Event) -> Self {
        let pages = (event.pages.into_iter())
            .map(|mut data| Page {
                commands: CommandList::new(std::mem::take(&mut data.event_commands)),
                data,
            })
            .collect();
        Self {
            id: event.id,
            name: event.name,
            x: event.x,
            y: event.y,
            pages,
        }
    }
}

pub struct Event {
    /// `parallel_event_execstate` is written when the state is saved.
    pub data: SaveMapEvent,
    pub original_move_frequency: i32,
    pub event: Rc<EventData>,
    /// Index of the page that is active, `None` if there is none
    pub page: Option<usize>,
    /// Made for the first parallel page and never taken away; other pages leave it empty.
    pub interpreter: Option<Box<Interpreter>>,
}

impl Event {
    /// `GetActivePage`
    pub fn active_page(&self) -> Option<&Page> {
        self.page.map(|index| &self.event.pages[index])
    }

    /// `GetPage`: counts from 1.
    pub fn page(&self, number: i32) -> Option<&Page> {
        lcf::element(&self.event.pages, number)
    }

    /// One of `EventPage::TRIGGER_...`
    pub fn trigger(&self) -> Option<i32> {
        self.active_page().map(|page| page.data.trigger)
    }

    /// `GetList`
    pub fn commands(&self) -> CommandList {
        self.active_page()
            .map(|page| page.commands.clone())
            .unwrap_or_default()
    }

    pub fn has_commands(&self) -> bool {
        self.active_page()
            .is_some_and(|page| !page.commands.is_empty())
    }

    /// `GetSaveData`: the state in the form of a saved game.
    pub fn save_data(&self, env: &Env) -> SaveMapEvent {
        let mut save = self.data.clone();
        save.parallel_event_execstate = Default::default();
        if self.trigger() == Some(EventPage::TRIGGER_PARALLEL) {
            if let Some(interpreter) = &self.interpreter {
                save.parallel_event_execstate = interpreter.save_state(env);
            }
            if save.parallel_event_execstate.stack.is_empty() && !self.has_commands() {
                save.parallel_event_execstate
                    .stack
                    .push(lcf::SaveEventExecFrame {
                        event_id: self.data.id,
                        ..Default::default()
                    });
            }
        }
        save
    }
}

/// The constructor. It chooses the page, which can draw a random number.
pub fn create(game: &mut Game, map_id: i32, data: Rc<EventData>) -> Event {
    let mut event = Event {
        data: SaveMapEvent {
            id: data.id,
            ..Default::default()
        },
        original_move_frequency: 2,
        event: data,
        page: None,
        interpreter: None,
    };
    event.data.base.map_id = map_id;
    event.data.base.position_x = event.event.x;
    event.data.base.position_y = event.event.y;
    let page = choose_page(game, &event.event);
    apply_page(&mut game.rand, &mut event, page);
    event
}

impl Event {
    /// `SetSaveData`. The page is the one that fits the switches and variables, which are
    /// loaded before.
    pub fn set_save_data(&mut self, env: &Env, mut save: SaveMapEvent) {
        let state = std::mem::take(&mut save.parallel_event_execstate);
        // Saved games of RPG Maker 2000 do not name the map
        save.base.map_id = self.data.base.map_id;
        save.id = self.event.id;
        self.data = save;

        let name = format!("Event {}", self.event.name);
        self.data.base.sanitize(&name);
        let Some(page) = self.page.map(|index| &self.event.pages[index]) else {
            return;
        };
        character::sanitize_move_route(
            &name,
            &page.data.move_route,
            &mut self.data.original_move_route_index,
            "original_move_route_index",
        );
        // An event that has just been made has an interpreter if its page has commands, but the
        // commands that were running can be others
        let is_parallel = page.data.trigger == EventPage::TRIGGER_PARALLEL;
        if self.data.base.active && is_parallel && interpreter::has_commands(&state) {
            let interpreter = self.interpreter.get_or_insert_default();
            interpreter.set_state(env, state);
        }
    }
}

/// Looks for the page whose conditions are met. A new page changes the graphic and the
/// movement and ends the parallel interpreter, which can be the one that runs now.
pub fn refresh_page(game: &mut Game, index: usize) {
    let page = choose_page(game, &game.event(index).event);
    if page.is_some() && page == game.event(index).page {
        return;
    }
    // The random number is drawn while the event is changed
    let Game { rand, map, .. } = game;
    apply_page(rand, &mut map.events[index], page);
}

fn choose_page(game: &Game, event: &EventData) -> Option<usize> {
    (event.pages.iter()).rposition(|page| are_conditions_met(game, &page.data))
}

/// `RefreshPage` after the search.
fn apply_page(rand: &mut Rand, event: &mut Event, new_page: Option<usize>) {
    let data = &mut event.data;
    let character = &mut data.base;
    data.waiting_execution = false;
    character.pause = false;

    let old_page = std::mem::replace(&mut event.page, new_page);
    let Some(new_page) = new_page else {
        character.through = true;
        return;
    };
    let page = &event.event.pages[new_page].data;
    let old_page = old_page.map(|index| &event.event.pages[index].data);

    character.set_sprite_graphic(&page.character_name, page.character_index);
    if character.is_stopping()
        && old_page.is_none_or(|old_page| {
            old_page.character_direction != page.character_direction
                || old_page.character_pattern != page.character_pattern
        })
    {
        character.facing = page.character_direction;
        character.direction = page.character_direction;
    }
    event.original_move_frequency = page.move_frequency;
    character.set_transparency(if page.translucent { 3 } else { 0 });
    character.move_frequency = page.move_frequency;
    character.layer = page.layer;
    character.overlap_forbidden = page.overlap_forbidden;
    character.set_animation_type(page.animation_type);
    character.move_speed = page.move_speed;
    if character.lock_facing {
        character.facing = page.character_direction;
    }
    if matches!(
        character.animation_type,
        EventPage::ANIM_TYPE_FIXED_GRAPHIC | EventPage::ANIM_TYPE_SPIN
    ) {
        character.anim_frame = page.character_pattern;
    }
    match page.move_type {
        EventPage::MOVE_TYPE_RANDOM => set_max_stop_count_for_random(rand, character),
        EventPage::MOVE_TYPE_CUSTOM => character.set_max_stop_count_for_turn(),
        _ => character.set_max_stop_count_for_step(),
    }
    if old_page.is_none_or(|old_page| !same_commands(&old_page.move_route, &page.move_route)) {
        data.original_move_route_index = 0;
    }
    character.reset_through();

    if page.trigger == EventPage::TRIGGER_PARALLEL
        && !event.event.pages[new_page].commands.is_empty()
    {
        event.interpreter.get_or_insert_default();
    }
    if let Some(interpreter) = &mut event.interpreter {
        interpreter.clear();
    }
}

/// `CompareMoveRouteCommandCodes`
fn same_commands(left: &MoveRoute, right: &MoveRoute) -> bool {
    let left = left.move_commands.iter().map(|command| command.command_id);
    left.eq(right.move_commands.iter().map(|command| command.command_id))
}

fn are_conditions_met(game: &Game, page: &EventPage) -> bool {
    let condition = &page.condition;
    let flags = &condition.flags;
    if flags.switch_a && !game.switches.get(condition.switch_a_id) {
        return false;
    }
    if flags.switch_b && !game.switches.get(condition.switch_b_id) {
        return false;
    }
    if flags.variable {
        let value = game.variables.get(condition.variable_id);
        let operator = if game.env.is_rpg2k() {
            1
        } else {
            condition.compare_operator
        };
        // An unknown operator is as if there was no condition
        if (0..=5).contains(&operator)
            && !interpreter::shared::check_operator(value, condition.variable_value, operator)
        {
            return false;
        }
    }
    if flags.item
        && game.party.item_count(condition.item_id)
            + super::party::equipped_item_count(game, condition.item_id)
            == 0
    {
        return false;
    }
    if flags.actor && !game.party.is_actor_in_party(condition.actor_id) {
        return false;
    }
    if flags.timer && game.party.timer_seconds(0) > condition.timer_sec {
        return false;
    }
    !(flags.timer2
        && game.env.is_rpg2k3_commands()
        && game.party.timer_seconds(1) > condition.timer2_sec)
}

/// Lets the event run as soon as the foreground interpreter is free.
pub fn schedule_foreground_execution(
    game: &mut Game,
    index: usize,
    by_decision_key: bool,
    face_player: bool,
) -> bool {
    let event = game.event_mut(index);
    event.data.triggered_by_decision_key = by_decision_key;
    if !event.data.base.active || event.data.waiting_execution || !event.has_commands() {
        return false;
    }
    let character = &event.data.base;
    if face_player && !(character.lock_facing || character.is_spinning()) {
        let id = CharId::Event(index);
        let direction = direction_to_character(game, id, CharId::Player);
        game.character_mut(id).facing = direction;
    }
    let data = &mut game.event_mut(index).data;
    data.waiting_execution = true;
    data.base.pause = true;
    true
}

pub fn on_finish_foreground_event(game: &mut Game, index: usize) {
    let character = game.character_mut(CharId::Event(index));
    character.update_facing();
    character.pause = false;
}

fn check_event_autostart(game: &mut Game, index: usize) {
    if game.event(index).trigger() == Some(EventPage::TRIGGER_AUTO_START) {
        schedule_foreground_execution(game, index, false, false);
    }
}

fn check_event_collision(game: &mut Game, index: usize) {
    let event = game.event(index);
    let player = &game.player.data.base;
    if event.trigger() == Some(EventPage::TRIGGER_COLLISION)
        && event.data.base.layer != EventPage::LAYERS_SAME
        && !player.move_route_overwrite
        && !character::is_foreground_running(game)
        && (event.data.base).is_in_position(player.position_x, player.position_y)
    {
        schedule_foreground_execution(game, index, false, true);
        game.character_mut(CharId::Event(index)).stop_count = 0;
    }
}

fn check_collision_on_move_failure(game: &mut Game, index: usize) {
    if character::is_foreground_running(game) {
        return;
    }
    let event = game.event(index);
    let character = &event.data.base;
    let front_x = game
        .map
        .x_with_direction(character.position_x, character.direction);
    let front_y = game
        .map
        .y_with_direction(character.position_y, character.direction);
    if game.player.data.base.is_in_position(front_x, front_y)
        && character.layer == EventPage::LAYERS_SAME
        && event.trigger() == Some(EventPage::TRIGGER_COLLISION)
    {
        schedule_foreground_execution(game, index, false, true);
        game.character_mut(CharId::Event(index)).stop_count = 0;
    }
}

pub fn move_(game: &mut Game, index: usize, direction: i32) -> bool {
    let id = CharId::Event(index);
    base_move(game, id, direction);
    if game.character(id).is_stopping() {
        check_collision_on_move_failure(game, index);
        return false;
    }
    true
}

pub fn update_next_movement_action(game: &mut Game, index: usize) {
    let id = CharId::Event(index);
    if game.event(index).page.is_none() {
        return;
    }
    update_forced_move_route(game, id);
    check_event_autostart(game, index);
    if !game.character(id).is_stopping() {
        return;
    }
    check_event_collision(game, index);

    // The route can have switched the page
    let event = game.event(index);
    let character = &event.data.base;
    let Some(page) = event.page else {
        return;
    };
    if character.pause
        || character.move_route_overwrite
        || character.is_stop_count_active()
        || (!game.system.message_continue_events() && character::is_foreground_running(game))
    {
        return;
    }
    match event.event.pages[page].data.move_type {
        EventPage::MOVE_TYPE_RANDOM => move_type_random(game, index),
        EventPage::MOVE_TYPE_VERTICAL => move_type_cycle(game, index, DOWN),
        EventPage::MOVE_TYPE_HORIZONTAL => move_type_cycle(game, index, RIGHT),
        EventPage::MOVE_TYPE_TOWARD => move_type_towards_or_away_player(game, index, true),
        EventPage::MOVE_TYPE_AWAY => move_type_towards_or_away_player(game, index, false),
        EventPage::MOVE_TYPE_CUSTOM => move_route::update(game, id, RouteRef::Page(page)),
        _ => {}
    }
}

fn set_max_stop_count_for_random(rand: &mut Rand, character: &mut lcf::SaveMapEventBase) {
    let count = max_stop_count_for_step(character.move_frequency);
    character.max_stop_count = count.wrapping_mul(rand.number(0, 3) + 3) / 5;
}

/// After a move that failed: try again later, or look into the old direction again.
fn give_up_move(game: &mut Game, index: usize, old_direction: i32) {
    let data = &mut game.event_mut(index).data;
    let character = &mut data.base;
    if !character.is_stopping() {
        return;
    }
    if data.waiting_execution || character.stop_count >= character.max_stop_count.wrapping_add(60) {
        character.stop_count = 0;
    } else {
        character.direction = old_direction;
        if !character.lock_facing {
            character.facing = old_direction;
        }
    }
}

fn move_type_random(game: &mut Game, index: usize) {
    let id = CharId::Event(index);
    let draw = game.rand.number(0, 9);
    let old_direction = game.character(id).direction;
    let character = game.character_mut(id);
    match draw {
        ..3 => {}
        3..5 => character.turn_90_degree_left(),
        5..7 => character.turn_90_degree_right(),
        7 => character.turn_180_degree(),
        _ => {
            let max = character.max_stop_count;
            game.character_mut(id).stop_count = game.rand.number(0, max);
            return;
        }
    }
    let direction = game.character(id).direction;
    character::move_(game, id, direction);
    give_up_move(game, index, old_direction);
    let Game { rand, map, .. } = game;
    set_max_stop_count_for_random(rand, &mut map.events[index].data.base);
}

fn move_type_cycle(game: &mut Game, index: usize, default_direction: i32) {
    let id = CharId::Event(index);
    let character = game.character(id);
    if character.stop_count < character.max_stop_count {
        return;
    }
    let old_direction = character.direction;
    let mut direction = old_direction;
    if direction != reverse_dir(default_direction) {
        direction = default_direction;
    }
    character::move_(game, id, direction);

    let character = game.character(id);
    if character.is_stopping() && character.stop_count >= character.max_stop_count.wrapping_add(20)
    {
        character::move_(game, id, reverse_dir(direction));
    }
    give_up_move(game, index, old_direction);
    game.character_mut(id).set_max_stop_count_for_step();
}

fn move_type_towards_or_away_player(game: &mut Game, index: usize, towards: bool) {
    const OFFSET: i32 = TILE_SIZE * 2;
    let id = CharId::Event(index);
    let (x, y) = (screen_x(game, id), screen_y(game, id, true));
    let in_sight = (-OFFSET..=game.env.screen_width + OFFSET).contains(&x)
        && (-OFFSET..=game.env.screen_height + OFFSET).contains(&y);
    let old_direction = game.character(id).direction;

    let direction = if !in_sight {
        game.rand.number(0, 3)
    } else {
        match game.rand.number(0, 9) {
            0 => old_direction,
            1 => game.rand.number(0, 3),
            _ if towards => direction_to_character(game, id, CharId::Player),
            _ => direction_away_character(game, id, CharId::Player),
        }
    };
    character::move_(game, id, direction);
    give_up_move(game, index, old_direction);
    game.character_mut(id).set_max_stop_count_for_step();
}

/// One frame. Returns the operation at which a parallel event stopped; `resume_async` goes
/// on after it.
pub fn update(game: &mut Game, index: usize, resume_async: bool) -> Option<AsyncOp> {
    let event = game.event(index);
    if !event.data.base.active || (!resume_async && event.page.is_none()) {
        return None;
    }
    if (resume_async || event.trigger() == Some(EventPage::TRIGGER_PARALLEL))
        && let Some(interpreter) = &event.interpreter
    {
        let id = InterpreterId::Event(index);
        if !interpreter.is_running() && event.has_commands() {
            interpreter::push_event(game, id, index, ExecutionType::Parallel);
        }
        interpreter::update(game, id, !resume_async);

        if let Some(op) = &game.interpreter(id).async_op {
            return Some(op.clone());
        }
        // The event can have erased itself
        if !game.event(index).data.base.active {
            return None;
        }
    }
    character::update(game, CharId::Event(index));
    None
}
