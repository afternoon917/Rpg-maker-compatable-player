//! The battle that goes on: `src/game_battle.cpp`, with the enemies (`game_enemyparty.cpp`) and
//! the questions to both parties (`game_party_base.cpp`). The scene is in `scene_battle`.

use super::battle_animation::BattleAnimation;
use super::battler::{self, Battler, BattlerId, BattlerMut, Side, Weapon};
use super::enemy::Enemy;
use super::env::Env;
use super::game::{Game, InterpreterId};
use super::interpreter::battle::BattleInterpreter;
use super::interpreter::commands_maniac_battle::{self, Hook};
use super::player::{TeleportTarget, TeleportType};
use super::runtime_patches::Scaling;
use super::view::battle_animation::AnimationSprite;
use super::view::list::Id;
use super::view::spriteset_battle;
use super::{actors, dynrpg, output, pictures, runtime_patches};
use crate::lcf::{self, BattleCommands, State, System};

/// How a battle ended: `BattleResult`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BattleResult {
    Victory,
    Escape,
    Defeat,
    Abort,
}

/// `Game_Battle` and `Game_EnemyParty`. `env.is_battle_running` tells whether there is a battle.
#[derive(Default)]
pub struct Battle {
    /// 0 without a battle
    pub troop_id: i32,
    /// Stays the same from the start to the end; those that are gone are hidden or dead.
    pub enemies: Vec<Enemy>,
    /// Set before the battle starts. Empty for that of the terrain.
    pub background_name: String,
    pub terrain_id: i32,
    /// `System::BATTLE_CONDITION_...`
    pub condition: i32,
    /// `System::BATTLE_FORMATION_...`
    pub formation: i32,
    /// `Scene_Battle::IsEscapeAllowed()`
    pub allow_escape: bool,
    /// Which of the two scenes runs. It is chosen with the flags of the event that calls it, and
    /// stays the same when an event of the battle changes them.
    pub is_scene_of_2000: bool,
    pub interpreter: BattleInterpreter,
    /// `maniac_interpreter`: runs the common events of [`Hook`], in the middle of whatever calls
    /// them, while an event of the battle can wait
    pub hook_interpreter: BattleInterpreter,
    /// `maniac_hooks`: common event and first variable of each [`Hook`]. They stay after a battle.
    pub maniac_hooks: [(i32, i32); 5],
    /// Hooks that run inside of each other
    pub hook_depth: u32,
    /// An event has changed `System::easyrpg_battle_options`: the scene makes that window again.
    pub options_changed: bool,
    /// Animations at the actors and at the enemies, by [`Side`]
    pub animations: [Option<BattleAnimation>; 2],
}

impl Battle {
    /// The part of an interpreter that only battles have. Hooks know nothing of the action that
    /// runs, and an escape that they force counts for nobody.
    pub fn interpreter(&self, id: InterpreterId) -> &BattleInterpreter {
        match id {
            InterpreterId::BattleHook => &self.hook_interpreter,
            _ => &self.interpreter,
        }
    }

    /// As [`Battle::interpreter`]
    pub fn interpreter_mut(&mut self, id: InterpreterId) -> &mut BattleInterpreter {
        match id {
            InterpreterId::BattleHook => &mut self.hook_interpreter,
            _ => &mut self.interpreter,
        }
    }
}

/// `Init`: the battle begins, with the things that it shows (`view.battle`).
pub fn init(game: &mut Game, troop_id: i32) {
    let db = game.env.db.clone();
    // The ID is valid: the scene has checked it
    let troop = lcf::element(&db.troops, troop_id);
    game.battle.troop_id = troop_id;
    game.env.is_battle_running = true;
    game.party.data.turns = 0;

    reset_enemies(game, troop_id);
    reset_actors(game);

    let pages = troop.map_or(0, |troop| troop.pages.len());
    game.battle.interpreter = BattleInterpreter::new(pages);
    game.battle.hook_interpreter = BattleInterpreter::default();
    game.battle.options_changed = false;
    spriteset_battle::create(game);
    spriteset_battle::update(game);
    game.battle.animations = [None, None];

    let ids: Vec<i32> = game.party.actor_ids().collect();
    for id in ids {
        actors::reset_equipment_states(game, id, true);
    }
}

/// `Game_EnemyParty::ResetBattle`: the enemies of the troop, none for an invalid ID.
pub(super) fn reset_enemies(game: &mut Game, troop_id: i32) {
    game.battle.enemies.clear();
    let db = game.env.db.clone();
    let Some(troop) = lcf::element(&db.troops, troop_id) else {
        return;
    };

    let mut non_hidden = troop.members.len();
    for member in &troop.members {
        let scaling = Scaling::new(game, member.id);
        let enemy = Enemy::with_scaling(&game.env, &mut game.rand, member, scaling);
        non_hidden -= usize::from(enemy.battle.hidden);
        game.battle.enemies.push(enemy);
    }

    if troop.appear_randomly {
        for enemy in &mut game.battle.enemies {
            // At least one must be visible
            if non_hidden <= 1 {
                break;
            }
            if enemy.battle.hidden {
                continue;
            }
            if game.rand.percent_chance(40) {
                enemy.battle.hidden = true;
                non_hidden -= 1;
            }
        }
    }
}

/// `Game_Actors::ResetBattle`: every actor of the database
fn reset_actors(game: &mut Game) {
    for actor in &mut game.actors.list {
        BattlerMut::Actor(actor).reset_battle(&mut game.rand);
    }
}

/// `Quit`: when the scene is gone. Does nothing without a battle.
pub fn quit(game: &mut Game) {
    if !game.is_battle_running() {
        return;
    }
    game.battle.interpreter = BattleInterpreter::default();
    game.view.battle = None;
    game.battle.animations = [None, None];

    game.env.is_battle_running = false;
    game.battle.terrain_id = 0;

    // Remove the states which end after a battle
    for id in battlers(game, Side::Allies) {
        let (mut battler, env) = game.battler_mut(id);
        battler.remove_battle_states(env);
        battler.data().algorithm = None;
    }

    reset_actors(game);
    game.battle.enemies.clear();
    game.battle.troop_id = 0;
    pictures::on_battle_end(game);
}

/// `UpdateAnimation`
pub fn update_animation(game: &mut Game) {
    for side in [Side::Allies, Side::Enemies] {
        let Some(mut animation) = game.battle.animations[side as usize].take() else {
            continue;
        };
        animation.update(game);
        if !animation.is_done() {
            game.battle.animations[side as usize] = Some(animation);
        } else if let Some(view) = &mut game.view.battle {
            view.animations[side as usize] = None;
        }
    }
}

/// `ShowBattleAnimation`: returns its frames. `cutoff` is the number of frames or -1.
pub fn show_battle_animation(
    game: &mut Game,
    animation_id: i32,
    targets: Vec<BattlerId>,
    only_sound: bool,
    cutoff: i32,
    invert: bool,
) -> i32 {
    let db = game.env.db.clone();
    let Some(data) = lcf::element(&db.animations, animation_id) else {
        output::warning(format_args!(
            "ShowBattleAnimation Many: Invalid animation ID {animation_id}"
        ));
        return 0;
    };

    let main_side = targets.first().map_or(Side::Allies, |target| target.side());
    let (targets, others): (Vec<_>, Vec<_>) = targets
        .into_iter()
        .partition(|target| target.side() == main_side);

    let mut start = |side: Side, targets| {
        let animation =
            BattleAnimation::for_battle(animation_id, data, targets, only_sound, cutoff);
        let frames = animation.num_frames;
        game.battle.animations[side as usize] = Some(animation);
        if game.view.battle.is_some() {
            let mut cells = AnimationSprite::new(game, data);
            cells.invert = invert;
            if let Some(view) = &mut game.view.battle {
                view.animations[side as usize] = Some(cells);
            }
            game.view.list.add(Id::TargetAnimation(side));
        }
        frames
    };
    let frames = start(main_side, targets);
    if !others.is_empty() {
        start(main_side.other(), others);
    }
    // The original does not count the frames of the other side
    frames.max(0)
}

/// `IsBattleAnimationWaiting`
pub fn is_battle_animation_waiting(game: &Game) -> bool {
    game.battle.animations.iter().any(Option::is_some)
}

/// `CheckWin`. Takes a random number if there still is an enemy.
pub fn check_win(game: &mut Game) -> bool {
    !is_any_active(game, Side::Enemies)
}

/// `CheckLose`
pub fn check_lose(game: &Game) -> bool {
    !battlers(game, Side::Allies).into_iter().any(|id| {
        let actor = game.battler(id);
        !actor.is_hidden() && actor.can_act_or_recoverable(&game.env)
    })
}

/// `UpdateAtbGauges`
pub fn update_atb_gauges(game: &mut Game) {
    let all = all_battlers(game);
    let use_2k3e_algo = game.env.is_rpg2k3_e();

    // Dead and restricted battlers count too
    let mut sum_agi: i32 = 0;
    for &id in &all {
        let battler = game.battler(id);
        if !battler.is_hidden() {
            sum_agi = sum_agi.wrapping_add(battler.agi(&game.env, Weapon::All));
        }
    }
    sum_agi = sum_agi.wrapping_mul(100);

    // `ApplyBattleSpeedSetting` of the DynRPG patch
    let battle_speed = match game.env.is_patch_dynrpg() {
        true => dynrpg::battle_speed(game),
        false => 100,
    };

    for &id in &all {
        let battler = game.battler(id);
        // Enemies also fill their gauge when they cannot act
        if battler.data().algorithm.is_some()
            || !battler::exists(game, id)
            || !(battler.can_act(&game.env) || id.is_enemy())
        {
            continue;
        }
        let agi = battler.agi(&game.env, Weapon::All);
        // The original would end with a division by zero where this gives 0
        let share = sum_agi.checked_div(agi.wrapping_add(1)).unwrap_or(0);
        let mut increment = battler::MAX_ATB_GAUGE.checked_div(share).unwrap_or(0);
        if use_2k3e_algo {
            let left = 275_000 - battler.data().atb_gauge();
            let multiplier = (f64::from(left) / 55000.0).max(1.0);
            increment = (multiplier * f64::from(increment)).round_ties_even() as i32;
        }
        if battle_speed != 100 {
            increment = increment.wrapping_mul(battle_speed) / 100;
        }
        if game.env.is_patch_maniac() {
            let gauge = game.battler_data(id).atb_gauge();
            commands_maniac_battle::run_hook(game, Hook::AtbIncrement, id, &[gauge, increment]);
        }
        game.battler_data_mut(id).increment_atb_gauge(increment);
    }
}

/// Tells the Maniac patch the states that somebody has got (`AddState`). To be called behind
/// everything that can add a state in a battle; it does nothing if there is no new one.
pub fn run_state_hooks(game: &mut Game, id: BattlerId) {
    if game.battler_data(id).new_states.is_empty() {
        return;
    }
    for state_id in std::mem::take(&mut game.battler_data_mut(id).new_states) {
        commands_maniac_battle::run_hook(game, Hook::SetState, id, &[state_id]);
    }
}

/// `GetTurn`
pub fn turn(game: &Game) -> i32 {
    game.party.data.turns
}

/// `CheckTurns`
pub fn check_turns(turns: i32, base: i32, multiple: i32) -> bool {
    if turns < base {
        return false;
    }
    let after = turns.wrapping_sub(base);
    if multiple == 0 {
        after == 0
    } else {
        after.wrapping_rem(multiple) == 0
    }
}

/// `HasDeathHandler`: in 2003 a lost battle can go on with a common event and a teleport.
pub fn has_death_handler(env: &Env) -> bool {
    env.is_rpg2k3() && env.db.battlecommands.death_handler
}

/// `GetDeathHandlerCommonEvent`: 0 for none
pub fn death_handler_common_event(env: &Env) -> i32 {
    if has_death_handler(env) {
        env.db.battlecommands.death_event
    } else {
        0
    }
}

/// `GetDeathHandlerTeleport`
pub fn death_handler_teleport(env: &Env) -> Option<TeleportTarget> {
    let db = &env.db.battlecommands;
    if !has_death_handler(env) || !db.death_teleport {
        return None;
    }
    let direction = db.death_teleport_face.wrapping_sub(1);
    Some(TeleportTarget {
        map_id: db.death_teleport_id,
        x: db.death_teleport_x,
        y: db.death_teleport_y,
        direction: (direction >= 0).then_some(direction),
        kind: TeleportType::Parallel,
    })
}

/// `Calculate2k3BattlePosition`. The size of its picture matters.
pub fn calculate_2k3_battle_position(game: &Game, id: BattlerId) -> (i32, i32) {
    let (half_width, half_height) = spriteset_battle::sprite_size(game, id)
        .map_or((0, 0), |(width, height)| (width / 2, height / 2));
    match id {
        BattlerId::Actor(actor_id) => actor_position(game, actor_id, half_width, half_height),
        BattlerId::Enemy(index) => enemy_position(game, index, half_width, half_height),
    }
}

/// `grid_tables`, the first three: how far a member is along the grid, by size of the party.
/// 0x4CC16C, 0x4CC36C and 0x4CC35C in DynRPG
const GRID_TABLES: [[[f64; 8]; 8]; 3] = [
    [
        [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.33, 0.66, 1.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.25, 0.5, 0.75, 1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 0.0, 0.0],
        [0.0, 0.25, 0.33, 0.5, 0.66, 0.75, 1.0, 0.0],
        [0.0, 0.0, 0.33, 0.33, 0.66, 0.66, 1.0, 1.0],
    ],
    [
        [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.75, 0.25, 1.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.5, 1.0, 0.25, 0.75, 0.0, 0.0, 0.0],
        [0.0, 0.4, 0.8, 0.2, 0.6, 1.0, 0.0, 0.0],
        [0.0, 0.33, 0.66, 1.0, 0.25, 0.5, 1.0, 0.0],
        [0.0, 0.28, 0.56, 0.84, 0.14, 0.42, 0.7, 0.98],
    ],
    [
        [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.33, 0.5, 0.66, 1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 0.0, 0.0],
        [0.0, 0.25, 0.33, 0.5, 0.66, 0.75, 1.0, 0.0],
        [0.0, 0.0, 0.33, 0.33, 0.66, 0.66, 1.0, 1.0],
    ],
];

/// The fourth of `grid_tables`, 0x4CC76C: a shift to the side in pixels
const GRID_SHIFTS: [[i32; 8]; 8] = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [24, 0, 0, 0, 0, 0, 0, 0],
    [48, 48, 0, 0, 0, 0, 0, 0],
    [48, 48, 0, 0, 0, 0, 0, 0],
    [56, 56, 56, 8, 8, 0, 0, 0],
    [56, 56, 56, 8, 8, 0, 0, 0],
    [64, 64, 64, 64, 16, 16, 16, 0],
    [64, 64, 64, 64, 16, 16, 16, 16],
];

/// The entry of a member in a table of `grid_tables`. The original reads beside the table for
/// a party without members or with more than eight; here that is 0.
fn grid_entry<T: Copy + Default>(table: &[[T; 8]; 8], index: i32, size: i32) -> T {
    let row = usize::try_from(size.wrapping_sub(1)).ok();
    let row = row.and_then(|row| table.get(row));
    let entry = usize::try_from(index).ok();
    row.zip(entry)
        .and_then(|(row, entry)| row.get(entry).copied())
        .unwrap_or_default()
}

/// `CalculateBaseGridPosition`
fn base_grid_position(game: &Game, index: i32, size: i32, table_y: usize) -> (i32, i32) {
    let mut top_y = 112;
    let mut elongation = 392.0;
    let mut inclination = 16000.0;
    let terrain_id = game.battle.terrain_id;
    if terrain_id > 0 {
        if let Some(terrain) = lcf::element(&game.env.db.terrains, terrain_id) {
            top_y = terrain.grid_top_y;
            elongation = f64::from(terrain.grid_elongation);
            inclination = f64::from(terrain.grid_inclination);
        }
    } else if game.battle.formation == System::BATTLE_FORMATION_TIGHT {
        top_y = 132;
        elongation = 196.0;
        inclination = 24000.0;
    }

    let along_x = grid_entry(&GRID_TABLES[0], index, size);
    let along_y = grid_entry(&GRID_TABLES[table_y], index, size);

    let x = ((1.0 - along_x) * (inclination / 1000.0)) as i32;
    let height = f64::sin(elongation / 1000.0) * 120.0 * along_y;
    (x, top_y.wrapping_add(height as i32))
}

/// `Utils::Clamp`, which does not mind limits in the wrong order
fn clamp(value: i32, min: i32, max: i32) -> i32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// `Calculate2k3BattlePosition(const Game_Enemy&)`
fn enemy_position(game: &Game, index: usize, half_width: i32, half_height: i32) -> (i32, i32) {
    let Some(enemy) = game.battle.enemies.get(index) else {
        return (0, 0);
    };
    let db = &game.env.db;
    let cond = game.battle.condition;
    let auto_alignment =
        lcf::element(&db.troops, game.battle.troop_id).is_some_and(|troop| troop.auto_alignment);
    let clamp_y = |y| clamp(y, half_height, 240 - half_height);

    if !auto_alignment
        && cond != System::BATTLE_CONDITION_PINCERS
        && cond != System::BATTLE_CONDITION_SURROUND
    {
        let (mut x, y) = game
            .battler(BattlerId::Enemy(index))
            .original_position(&game.env);
        if cond == System::BATTLE_CONDITION_BACK {
            x = 320i32.wrapping_sub(x);
        }
        // Only enemies are kept inside in this direction
        return (x, clamp_y(y));
    }

    // A hidden enemy counts all, a visible one only the visible ones
    let mut size = 0;
    let mut place = 0;
    let mut found_myself = false;
    for (other_index, other) in game.battle.enemies.iter().enumerate() {
        found_myself |= other_index == index;
        if enemy.battle.hidden || !other.battle.hidden {
            size += 1;
            place += i32::from(!found_myself);
        }
    }

    // RPG_RT uses the table of pincers only with a terrain
    let pincers_table = cond == System::BATTLE_CONDITION_PINCERS && game.battle.terrain_id >= 1;
    let table_y = if pincers_table { 2 } else { 1 };
    let (grid_x, grid_y) = base_grid_position(game, place, size, table_y);
    let shift = grid_entry(&GRID_SHIFTS, place, size);
    let is_odd = place & 1 != 0;

    let along = grid_x.wrapping_add(shift).wrapping_add(half_width);
    let x = match cond {
        System::BATTLE_CONDITION_NONE | System::BATTLE_CONDITION_INITIATIVE => along,
        System::BATTLE_CONDITION_BACK => 320i32.wrapping_sub(along),
        System::BATTLE_CONDITION_SURROUND => 160 + if is_odd { 16 } else { -16 },
        System::BATTLE_CONDITION_PINCERS => {
            let x = grid_x.wrapping_add(half_width).wrapping_add(16);
            if is_odd { x } else { 320i32.wrapping_sub(x) }
        }
        _ => 0,
    };
    (x, clamp_y(grid_y.wrapping_sub(half_height)))
}

/// `Calculate2k3BattlePosition(const Game_Actor&)`
fn actor_position(game: &Game, actor_id: i32, half_width: i32, half_height: i32) -> (i32, i32) {
    let Some(actor) = game.actors.get(actor_id) else {
        return (0, 0);
    };
    let id = BattlerId::Actor(actor_id);
    let cond = game.battle.condition;
    let row_x_offset = if actor.data.row == lcf::SaveActor::ROW_TYPE_FRONT {
        half_width
    } else {
        0
    };
    let clamp_x = |x| clamp(x, half_width, 320 - half_width);

    if game.env.db.battlecommands.placement == BattleCommands::PLACEMENT_MANUAL {
        let (x, y) = game.battler(id).original_position(&game.env);
        let x = if cond == System::BATTLE_CONDITION_BACK {
            320i32.wrapping_sub(x.wrapping_add(row_x_offset))
        } else {
            x.wrapping_sub(row_x_offset)
        };
        return (clamp_x(x), y);
    }

    let place = battler::party_index(game, id);
    let size = game.party.actor_ids().count() as i32;
    let table_y = if cond == System::BATTLE_CONDITION_SURROUND {
        2
    } else {
        0
    };
    let (grid_x, grid_y) = base_grid_position(game, place, size, table_y);
    let is_odd = place & 1 != 0;

    let along = grid_x.wrapping_add(half_width);
    let x = match cond {
        System::BATTLE_CONDITION_NONE | System::BATTLE_CONDITION_INITIATIVE => {
            320i32.wrapping_sub(along.wrapping_add(row_x_offset))
        }
        System::BATTLE_CONDITION_BACK => along.wrapping_add(half_width).wrapping_sub(row_x_offset),
        System::BATTLE_CONDITION_SURROUND => {
            let x = along.wrapping_add(row_x_offset);
            if is_odd { x } else { 320i32.wrapping_sub(x) }
        }
        System::BATTLE_CONDITION_PINCERS => 160 + half_width / 2 - row_x_offset,
        _ => 0,
    };
    (clamp_x(x), grid_y.wrapping_sub(half_height))
}

// `Game_Party_Base`

/// `GetBattlers`: everybody, in the order of the party
pub fn battlers(game: &Game, side: Side) -> Vec<BattlerId> {
    match side {
        Side::Allies => (game.party.actor_ids())
            .filter(|id| game.actors.get(*id).is_some())
            .map(BattlerId::Actor)
            .collect(),
        Side::Enemies => (0..game.battle.enemies.len())
            .map(BattlerId::Enemy)
            .collect(),
    }
}

/// The enemies and then the actors, as the original often wants them
pub fn all_battlers(game: &Game) -> Vec<BattlerId> {
    let mut all = battlers(game, Side::Enemies);
    all.extend(battlers(game, Side::Allies));
    all
}

/// `GetActiveBattlers`: those that exist
pub fn active_battlers(game: &Game, side: Side) -> Vec<BattlerId> {
    let mut list = battlers(game, side);
    list.retain(|&id| battler::exists(game, id));
    list
}

/// `GetDeadBattlers`
pub fn dead_battlers(game: &Game, side: Side) -> Vec<BattlerId> {
    let mut list = battlers(game, side);
    list.retain(|&id| game.battler(id).is_dead());
    list
}

/// `GetNextActiveBattler`
pub fn next_active_battler(game: &Game, battler: BattlerId) -> Option<BattlerId> {
    let list = battlers(game, battler.side());
    let place = list.iter().position(|&id| id == battler)?;
    let (before, from) = list.split_at(place);
    (from.iter().skip(1).chain(before))
        .copied()
        .find(|&id| battler::exists(game, id))
}

/// `GetRandomActiveBattler`. Takes a random number if there is one.
pub fn random_active_battler(game: &mut Game, side: Side) -> Option<BattlerId> {
    let list = active_battlers(game, side);
    random_of(game, &list)
}

fn random_of(game: &mut Game, list: &[BattlerId]) -> Option<BattlerId> {
    if list.is_empty() {
        return None;
    }
    let index = game.rand.number(0, list.len() as i32 - 1);
    list.get(index as usize).copied()
}

pub fn random_dead_battler(game: &mut Game, side: Side) -> Option<BattlerId> {
    let list = dead_battlers(game, side);
    random_of(game, &list)
}

/// `IsAnyActive`. The original looks for a random one, which takes a number.
pub fn is_any_active(game: &mut Game, side: Side) -> bool {
    random_active_battler(game, side).is_some()
}

pub fn average_agility(game: &Game, side: Side) -> i32 {
    let list = battlers(game, side);
    let sum = list.iter().fold(0i32, |sum, &id| {
        sum.wrapping_add(game.battler(id).agi(&game.env, Weapon::All))
    });
    match list.len() {
        0 => 1,
        count => sum / count as i32,
    }
}

// `Game_EnemyParty`

/// `GetVisibleBattlerCount`
pub fn visible_enemy_count(game: &Game) -> i32 {
    let enemies = game.battle.enemies.iter();
    enemies.filter(|enemy| !enemy.battle.hidden).count() as i32
}

/// `GetExp`: of the dead ones
pub fn exp(game: &Game) -> i32 {
    sum_of_dead(game, |enemy, db| {
        runtime_patches::exp_gained(game, enemy, db.exp)
    })
}

pub fn money(game: &Game) -> i32 {
    sum_of_dead(game, |enemy, db| {
        runtime_patches::money_gained(game, enemy, db.gold)
    })
}

fn sum_of_dead(game: &Game, value: impl Fn(&Enemy, &lcf::Enemy) -> i32) -> i32 {
    let dead = game.battle.enemies.iter().filter(|enemy| enemy.hp == 0);
    dead.fold(0i32, |sum, enemy| {
        sum.wrapping_add(value(enemy, enemy.db(&game.env)))
    })
}

/// `GenerateDrops`: IDs of items. Takes random numbers.
pub fn generate_drops(game: &mut Game) -> Vec<i32> {
    // Only roll if there is something to drop
    let mut drops = Vec::new();
    for enemy in game.battle.enemies.iter().filter(|enemy| enemy.hp == 0) {
        let db = enemy.db(&game.env);
        let item_id = runtime_patches::item_gained(game, enemy, db.drop_id);
        if item_id > 0 {
            let rate = runtime_patches::item_drop_rate(game, enemy, db.drop_prob);
            drops.push((item_id, rate));
        }
    }
    drops.retain(|(_, rate)| game.rand.chance_of(*rate, 100));
    drops.into_iter().map(|(item_id, _)| item_id).collect()
}

// What only battles use of `Game_Party`

/// `GetAverageLevel`
pub fn average_level(game: &Game) -> i32 {
    let actors = game.party.actor_ids().filter_map(|id| game.actors.get(id));
    let (sum, count) = actors.fold((0i32, 0i32), |(sum, count), actor| {
        (sum.wrapping_add(actor.level()), count + 1)
    });
    sum.checked_div(count).unwrap_or(0)
}

/// `GetFatigue`: percent. SP is a third of it, so without SP it stays below 67.
pub fn fatigue(game: &Game) -> i32 {
    let actors = battlers(game, Side::Allies);
    if actors.is_empty() {
        return 0;
    }
    let (mut hp, mut total_hp, mut sp, mut total_sp) = (0i32, 0i32, 0i32, 0i32);
    for id in actors {
        let actor = game.battler(id);
        hp = hp.wrapping_add(actor.hp());
        total_hp = total_hp.wrapping_add(actor.max_hp(&game.env));
        sp = sp.wrapping_add(actor.sp());
        total_sp = total_sp.wrapping_add(actor.max_sp(&game.env));
    }
    if total_sp == 0 {
        total_sp = 1;
    }
    let hp_part = f64::from(hp) / f64::from(total_hp) * 2.0;
    let sp_part = f64::from(sp) / f64::from(total_sp);
    let percent = 100.0 * ((hp_part + sp_part) / 3.0);
    // What is no number becomes 0, as with `lrint` of the original
    let percent = if percent.is_finite() {
        percent.round_ties_even() as i64 as i32
    } else {
        0
    };
    100i32.wrapping_sub(percent)
}

/// `IsAnyControllable`
pub fn is_any_controllable(game: &Game) -> bool {
    battlers(game, Side::Allies).into_iter().any(|id| {
        let normal =
            game.battler(id).significant_restriction(&game.env) == State::RESTRICTION_NORMAL;
        normal && matches!(game.battler(id), Battler::Actor(actor) if !actor.data.auto_battle)
    })
}

/// `IncTurns`
pub fn inc_turns(game: &mut Game) {
    let turns = &mut game.party.data.turns;
    *turns = turns.wrapping_add(1);
}

/// `IncBattleCount`
pub fn inc_battle_count(game: &mut Game) {
    let battles = &mut game.party.data.battles;
    *battles = battles.wrapping_add(1);
}

/// `IncWinCount`, `IncRunCount` or `IncDefeatCount`. Nothing for an aborted battle.
pub fn inc_result_count(game: &mut Game, result: BattleResult) {
    let data = &mut game.party.data;
    let count = match result {
        BattleResult::Victory => &mut data.victories,
        BattleResult::Escape => &mut data.escapes,
        BattleResult::Defeat => &mut data.defeats,
        BattleResult::Abort => return,
    };
    *count = count.wrapping_add(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::{database, game_with, map_with};
    use crate::lcf::{Animation, AnimationFrame, Database};

    fn game(change: impl FnOnce(&mut Database)) -> Game {
        let mut db = database();
        change(&mut db);
        game_with(db, map_with(vec![]))
    }

    #[test]
    fn places_of_actors_on_the_grid() {
        let mut game = game(|db| {
            db.actors = (1..=2)
                .map(|id| lcf::Actor {
                    id,
                    ..Default::default()
                })
                .collect();
            db.battlecommands.placement = BattleCommands::PLACEMENT_AUTOMATIC;
        });
        game.party.data.party = vec![1, 2];
        let place = |game: &Game, id| calculate_2k3_battle_position(game, BattlerId::Actor(id));
        assert_eq!([place(&game, 1), place(&game, 2)], [(304, 112), (320, 157)]);
        game.battle.formation = System::BATTLE_FORMATION_TIGHT;
        game.battle.condition = System::BATTLE_CONDITION_SURROUND;
        assert_eq!([place(&game, 1), place(&game, 2)], [(296, 143), (0, 143)]);
    }

    #[test]
    fn frames_of_an_animation_with_a_cutoff() {
        let mut game = game(|db| {
            db.animations = vec![Animation {
                id: 1,
                frames: vec![AnimationFrame::default(); 3],
                ..Default::default()
            }];
        });
        assert_eq!(
            show_battle_animation(&mut game, 2, vec![], false, -1, false),
            0
        );
        assert!(!is_battle_animation_waiting(&game));
        assert_eq!(
            show_battle_animation(&mut game, 1, vec![], false, -1, false),
            6
        );
        assert_eq!(
            show_battle_animation(&mut game, 1, vec![], false, 9, false),
            6
        );
        assert_eq!(
            show_battle_animation(&mut game, 1, vec![], false, 2, false),
            2
        );
        update_animation(&mut game);
        assert!(is_battle_animation_waiting(&game));
        update_animation(&mut game);
        assert!(!is_battle_animation_waiting(&game));
    }
}
