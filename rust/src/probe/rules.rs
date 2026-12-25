//! `headless rules`: the rules of battles without a scene. The same command line and output as
//! `reference/host/rules.cpp`, which says what happens; `reference/check_rules.py` compares both.
//!
//! The choices of the script come from a generator of its own, so the order of its use has to be
//! the one of the C++.

use std::fmt::Display;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Failure, Outcome};
use crate::engine::actors;
use crate::engine::algo::{self, Blow};
use crate::engine::algorithm::{Algorithm, Kind, StateChange, Style, Target, default_style};
use crate::engine::auto_battle::{self, AutoBattle};
use crate::engine::battle;
use crate::engine::battler::{self, BattlerId, MAX_ATB_GAUGE, Side, Weapon};
use crate::engine::enemy_ai::{self, EnemyAi};
use crate::engine::game::Game;
use crate::engine::interpreter::battle::are_conditions_met;
use crate::engine::output::{self, Level};
use crate::engine::party;
use crate::engine::program;
use crate::engine::variables::Op;
use crate::lcf::{self, BattleCommand, Item, SaveActor, Skill, Sound, State};

const USAGE: &str = "usage: headless rules --project-path GAME --troop N [--condition C] \
    [--formation F] [--terrain T]\n  --seed S --rounds R [--party 1,2,3] [--level L] \
    [player options]";

/// Warnings count from the start of the battle on.
static REPORT_LOG: AtomicBool = AtomicBool::new(false);

fn log_line(level: Level, message: &str) {
    if level == Level::Error {
        println!("ERROR {message}");
    } else if level == Level::Warning
        && REPORT_LOG.load(Ordering::Relaxed)
        // Missing pictures are a matter of drawing, not of rules
        && !message.starts_with("Image not found")
    {
        println!("log {message}");
    }
}

/// splitmix64, only for the choices of this program
struct Choice {
    state: u64,
}

impl Choice {
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: i32) -> i32 {
        let value = self.next();
        if n > 0 { (value % n as u64) as i32 } else { 0 }
    }

    fn chance(&mut self, percent: i32) -> bool {
        self.below(100) < percent
    }

    /// An entry of a list that is not empty
    fn of<T: Copy>(&mut self, list: &[T]) -> Option<T> {
        if list.is_empty() {
            None
        } else {
            Some(list[self.below(list.len() as i32) as usize])
        }
    }
}

struct Setup {
    troop: i32,
    condition: i32,
    formation: i32,
    terrain: i32,
    seed: i32,
    rounds: i32,
    level: i32,
    party: Vec<i32>,
}

struct Run {
    game: Game,
    pick: Choice,
    setup: Setup,
}

pub fn run(args: &[String]) -> Outcome {
    let usage = || Failure::Usage(USAGE.to_owned());
    let mut setup = Setup {
        troop: 1,
        condition: 0,
        formation: -1,
        terrain: -1,
        seed: 1,
        rounds: 3,
        level: 0,
        party: Vec::new(),
    };
    let mut player_args = Vec::new();
    let mut has_game = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let number = match arg.as_str() {
            "--troop" => Some(&mut setup.troop),
            "--condition" => Some(&mut setup.condition),
            "--formation" => Some(&mut setup.formation),
            "--terrain" => Some(&mut setup.terrain),
            "--rounds" => Some(&mut setup.rounds),
            "--level" => Some(&mut setup.level),
            _ => None,
        };
        if let Some(number) = number {
            let value = args.next().ok_or_else(usage)?;
            *number = value.parse().map_err(|_| usage())?;
        } else if arg == "--seed" {
            let value = args.next().ok_or_else(usage)?;
            setup.seed = value.parse().map_err(|_| usage())?;
            player_args.extend([arg.clone(), value.clone()]);
        } else if arg == "--party" {
            let value = args.next().ok_or_else(usage)?;
            let ids = value.split(',').map(|id| id.parse().unwrap_or(0));
            setup.party.extend(ids);
        } else {
            has_game |= arg == "--project-path";
            player_args.push(arg.clone());
        }
    }
    if !has_game {
        return Err(usage());
    }

    output::set_callback(log_line);
    let mut game = super::play::load(&player_args).map_err(|(_, why)| Failure::Refused(why))?;
    program::create_game_objects(&mut game);
    let seed = setup.seed;
    let mut run = Run {
        game,
        pick: Choice {
            state: i64::from(seed) as u64 ^ 0x72_756c_6573,
        },
        setup,
    };
    run.battle()
}

fn join<T: Display>(values: impl IntoIterator<Item = T>) -> String {
    let values: Vec<String> = values.into_iter().map(|value| value.to_string()).collect();
    values.join(",")
}

fn flag(value: bool) -> i32 {
    i32::from(value)
}

fn weapon_of(number: i32) -> Weapon {
    match number {
        -1 => Weapon::All,
        0 => Weapon::None,
        1 => Weapon::Primary,
        _ => Weapon::Secondary,
    }
}

fn weapon_number(weapon: Weapon) -> i32 {
    match weapon {
        Weapon::All => -1,
        Weapon::None => 0,
        Weapon::Primary => 1,
        Weapon::Secondary => 2,
    }
}

fn side_of(enemies: bool) -> Side {
    if enemies { Side::Enemies } else { Side::Allies }
}

/// Skills and items that are for the other side
fn targets_enemies(skill: &Skill) -> bool {
    algo::skill_targets_enemies(skill)
}

impl Run {
    fn name(&self, id: BattlerId) -> String {
        match id {
            BattlerId::Actor(id) => format!("a{id}"),
            BattlerId::Enemy(index) => format!("e{index}"),
        }
    }

    fn name_or_none(&self, id: Option<BattlerId>) -> String {
        id.map_or_else(|| "-".to_owned(), |id| self.name(id))
    }

    fn print_rng(&self, place: &str) {
        println!("rng {place} {:08x}", self.game.rand.clone().next_u32());
    }

    /// The enemies and then the party
    fn all(&self) -> Vec<BattlerId> {
        battle::all_battlers(&self.game)
    }

    fn side(&self, enemies: bool) -> Vec<BattlerId> {
        battle::battlers(&self.game, side_of(enemies))
    }

    fn actor_ids(&self) -> Vec<i32> {
        self.game.party.actor_ids().collect()
    }

    fn any_of_all(&mut self) -> Option<BattlerId> {
        let all = self.all();
        self.pick.of(&all)
    }

    fn any_of_side(&mut self, enemies: bool) -> Option<BattlerId> {
        let list = self.side(enemies);
        self.pick.of(&list)
    }

    fn exists(&self, id: BattlerId) -> bool {
        battler::exists(&self.game, id)
    }

    fn is_dead(&self, id: BattlerId) -> bool {
        self.game.battler(id).is_dead()
    }

    fn skill_count(&self) -> i32 {
        self.game.env.db.skills.len() as i32
    }

    fn item_count(&self) -> i32 {
        self.game.env.db.items.len() as i32
    }

    fn state_count(&self) -> i32 {
        self.game.env.db.states.len() as i32
    }

    fn attribute_count(&self) -> i32 {
        self.game.env.db.attributes.len() as i32
    }

    fn has_2k3_rules(&self) -> bool {
        self.game.env.is_rpg2k3()
    }

    /// Everything that changes while a battle goes on, one line
    fn brief(&self, id: BattlerId) {
        let battler = self.game.battler(id);
        let data = battler.data();
        let turns = battler.states().iter().enumerate();
        let turns = turns.filter(|(_, turns)| **turns != 0);
        let turns = turns.flat_map(|(index, turns)| [index as i32 + 1, i32::from(*turns)]);
        let shifts = (1..=self.attribute_count())
            .map(|i| (i, battler.attribute_rate_shift(i)))
            .filter(|(_, shift)| *shift != 0)
            .flat_map(|(i, shift)| [i, shift]);
        let mut flags = String::new();
        flags.push(if data.defending { 'D' } else { '-' });
        flags.push(if data.charged { 'C' } else { '-' });
        flags.push(if data.hidden { 'H' } else { '-' });
        flags.push(if data.direction_flipped { 'F' } else { '-' });
        println!(
            "  {} id={} hp={} sp={} st={} mod={},{},{},{} shift={} {flags} atb={} turn={} \
             combo={},{},{} pos={},{} algo={}",
            self.name(id),
            battler.id(),
            battler.hp(),
            battler.sp(),
            join(turns),
            data.atk_modifier,
            data.def_modifier,
            data.spi_modifier,
            data.agi_modifier,
            join(shifts),
            data.atb_gauge(),
            data.battle_turn,
            data.combo_command_id,
            data.combo_times,
            data.last_battle_action,
            data.position.0,
            data.position.1,
            data.algorithm.as_ref().map_or(-1, Algorithm::type_number),
        );
    }

    fn brief_all(&self) {
        for id in self.all() {
            self.brief(id);
        }
    }

    /// Every value that somebody can be asked for
    fn values(&self, id: BattlerId) {
        let env = &self.game.env;
        let b = self.game.battler(id);
        println!(
            "values {} name={} id={} index={}",
            self.name(id),
            b.name(env),
            b.id(),
            battler::party_index(&self.game, id)
        );
        println!(
            " hp={}/{} sp={}/{} full={}{} exists={} dead={}",
            b.hp(),
            b.max_hp(env),
            b.sp(),
            b.max_sp(env),
            flag(b.has_full_hp(env)),
            flag(b.has_full_sp(env)),
            flag(self.exists(id)),
            flag(b.is_dead())
        );
        let by_priority = b.states_by_priority(env);
        println!(
            " states={} inflicted={} priority={} significant={} restriction={}",
            join(b.states()),
            join(b.inflicted_states()),
            join(by_priority.iter().map(|state| state.id)),
            b.significant_state(env).map_or(0, |state| state.id),
            b.significant_restriction(env)
        );
        println!(
            " act={} recover={} evade_all={} reflect={} immune={}",
            flag(b.can_act(env)),
            flag(b.can_act_or_recoverable(env)),
            flag(b.evades_all_physical_attacks(env)),
            flag(b.has_reflect_state(env)),
            flag(b.is_immune_to_attribute_downshifts(env))
        );
        let states = 1..=self.state_count();
        println!(
            " probability={}",
            join(states.map(|i| b.state_probability(env, i)))
        );
        let attributes = 1..=self.attribute_count();
        println!(
            " rate={} shift={} up={} down={}",
            join(attributes.clone().map(|i| b.attribute_rate(env, i))),
            join(attributes.clone().map(|i| b.attribute_rate_shift(i))),
            join(
                attributes
                    .clone()
                    .map(|i| b.can_shift_attribute_rate(env, i, 1))
            ),
            join(attributes.map(|i| b.can_shift_attribute_rate(env, i, -1)))
        );
        for w in -1..=2 {
            let weapon = weapon_of(w);
            println!(
                " w{w} atk={}/{} def={}/{} spi={}/{} agi={}/{} hit={} crit={:08x}",
                b.atk(env, weapon),
                b.base_atk(env, weapon),
                b.def(env, weapon),
                b.base_def(env, weapon),
                b.spi(env, weapon),
                b.base_spi(env, weapon),
                b.agi(env, weapon),
                b.base_agi(env, weapon),
                b.hit_chance(env, weapon),
                b.critical_hit_chance(env, weapon).to_bits()
            );
            println!(
                " w{w} preemptive={} attacks={} all={} ignore={} sp_cost={}",
                flag(b.has_preemptive_attack(env, weapon)),
                b.number_of_attacks(env, weapon),
                flag(b.has_attack_all(env, weapon)),
                flag(b.attack_ignores_evasion(env, weapon)),
                b.calculate_weapon_sp_cost(env, weapon)
            );
        }
        print!(" change");
        for change in [-10000, -50, 50, 10000] {
            print!(
                " {},{},{},{}",
                b.can_change_atk_modifier(env, change),
                b.can_change_def_modifier(env, change),
                b.can_change_spi_modifier(env, change),
                b.can_change_agi_modifier(env, change)
            );
        }
        println!();
        println!(
            " hit_mod={} strong={} no_crit={} evasion_up={}",
            b.hit_chance_modifier_from_states(env),
            flag(b.has_strong_defense(env)),
            flag(b.prevents_critical(env)),
            flag(b.has_physical_evasion_up(env))
        );
        let mut usable = Vec::new();
        for i in 1..=self.skill_count() {
            if b.is_skill_usable(env, i) {
                usable.extend([
                    i,
                    b.calculate_skill_cost(env, i),
                    b.calculate_skill_hp_cost(env, i),
                ]);
            }
        }
        println!(" usable={}", join(usable));
        let skills = 1..=self.skill_count().min(40);
        println!(
            " costs={}",
            join(skills.map(|i| b.calculate_skill_cost(env, i)))
        );
        let original = b.original_position(env);
        let display = b.display_position(env, &self.game.screen);
        let flying = match id {
            BattlerId::Actor(_) => 0,
            BattlerId::Enemy(index) => self.game.battle.enemies[index].flying_offset(env),
        };
        println!(
            " animation={} original={},{} display={},{} fly={flying} frame={} atb_full={}",
            b.battle_animation_id(env),
            original.0,
            original.1,
            display.0,
            display.1,
            b.data().frame_counter,
            flag(b.data().is_atb_gauge_full())
        );
        self.brief(id);
    }

    /// The calculations of `algo` between two, without variance
    fn calculations(&mut self, source_id: BattlerId, target_id: BattlerId) {
        let cond = self.game.battle.condition;
        let bug = self.pick.chance(50);
        let env = &self.game.env;
        let source = self.game.battler(source_id);
        let target = self.game.battler(target_id);
        // Piece by piece as the original writes it, so that log lines fall in the same places
        print!(
            "calc {} {} bug={}",
            self.name(source_id),
            self.name(target_id),
            flag(bug)
        );
        for w in -1..=2 {
            let weapon = weapon_of(w);
            let effect = |is_critical_hit, is_charged| {
                let blow = Blow {
                    weapon,
                    is_critical_hit,
                    is_charged,
                };
                algo::calc_normal_attack_effect(env, None, source, target, blow, cond, bug)
            };
            print!(
                " | {} {} {},{},{},{}",
                algo::calc_normal_attack_to_hit(env, source, target, weapon, cond, bug),
                algo::calc_critical_hit_chance(env, source, target, weapon, -1),
                effect(false, false),
                effect(true, false),
                effect(false, true),
                effect(true, true)
            );
        }
        println!();
        println!(
            " row={}{}{}{} self={} defend={}",
            flag(algo::is_row_adjusted(source, cond, true, false)),
            flag(algo::is_row_adjusted(source, cond, true, true)),
            flag(algo::is_row_adjusted(target, cond, false, false)),
            flag(algo::is_row_adjusted(target, cond, false, true)),
            algo::calc_self_destruct_effect(env, None, source, target),
            algo::adjust_damage_for_defend(env, 1000, target)
        );
        let count = self.skill_count();
        for _ in 0..3 {
            if count == 0 {
                break;
            }
            let id = 1 + self.pick.below(count);
            let crit = self.pick.chance(30);
            let env = &self.game.env;
            let source = self.game.battler(source_id);
            let target = self.game.battler(target_id);
            let skill = &env.db.skills[id as usize - 1];
            println!(
                " skill {id} hit={} effect={}",
                algo::calc_skill_to_hit(env, source, target, skill, cond, bug),
                algo::calc_skill_effect_in_battle(
                    env, None, source, target, skill, crit, cond, bug
                )
            );
        }
    }

    fn page_conditions(&self) {
        let db = self.game.env.db.clone();
        let Some(troop) = lcf::element(&db.troops, self.setup.troop) else {
            return;
        };
        let all = self.all();
        for (number, page) in troop.pages.iter().enumerate() {
            let sources = std::iter::once(None).chain(all.iter().copied().map(Some));
            let met: String = sources
                .map(|source| {
                    if are_conditions_met(&self.game, &page.condition, source) {
                        '1'
                    } else {
                        '0'
                    }
                })
                .collect();
            println!("page {number} {met}");
        }
    }

    /// Turns switches and variables of the page conditions, as events would
    fn turn_page_switches(&mut self) {
        let db = self.game.env.db.clone();
        let Some(troop) = lcf::element(&db.troops, self.setup.troop) else {
            return;
        };
        for page in &troop.pages {
            let c = &page.condition;
            if c.flags.switch_a && self.pick.chance(40) {
                let value = self.pick.chance(75);
                self.game.switches.set(c.switch_a_id, value);
            }
            if c.flags.switch_b && self.pick.chance(40) {
                let value = self.pick.chance(75);
                self.game.switches.set(c.switch_b_id, value);
            }
            if c.flags.variable && self.pick.chance(40) {
                let value = c.variable_value.wrapping_sub(1) + self.pick.below(3);
                self.game.variables.op(c.variable_id, Op::Set, value);
            }
        }
    }

    fn item_usability(&self) {
        let actors = self.actor_ids();
        for item in 1..=self.item_count() {
            let digit = |value: bool| if value { '1' } else { '0' };
            let mut usable = String::new();
            usable.push(digit(party::is_item_usable(&self.game, item, None)));
            for &id in &actors {
                usable.push(digit(party::is_item_usable(&self.game, item, Some(id))));
                let actor = self.game.actors.get(id);
                usable.push(digit(
                    actor.is_some_and(|actor| actor.is_item_usable(&self.game.env, item)),
                ));
            }
            println!("item {item} {usable}");
        }
    }

    fn describe_sound(&self, what: &str, sound: Option<Sound>) {
        match sound {
            None => println!(" {what}=-"),
            Some(sound) => println!(
                " {what}={},{},{},{}",
                sound.name, sound.volume, sound.tempo, sound.balance
            ),
        }
    }

    /// What an action is, without running it
    fn describe(&self, what: &str, action: Option<&Algorithm>) {
        let Some(a) = action else {
            println!("{what} none");
            return;
        };
        let mut line = format!("{what} {} type={}", self.name(a.source), a.type_number());
        match &a.kind {
            Kind::Normal(normal) => {
                let dual = a.source.is_enemy() && normal.hits_multiplier == 2;
                line += &format!(
                    " dual={} charged={} weapon={}",
                    flag(dual),
                    flag(normal.charged_attack),
                    weapon_number(a.weapon())
                );
            }
            Kind::Skill {
                skill_id, item_id, ..
            } => line += &format!(" skill={skill_id} item={}", item_id.unwrap_or(0)),
            Kind::Item { item_id } => line += &format!(" item={item_id}"),
            Kind::Transform { new_enemy_id } => line += &format!(" enemy={new_enemy_id}"),
            _ => {}
        }
        let originals: String = a
            .original_targets()
            .iter()
            .map(|&target| self.name(target) + ";")
            .collect();
        println!(
            "{line} targets={originals} party={} single={} repeat={}/{}",
            a.original_party_target().map_or(-1, |side| side as i32),
            self.name_or_none(a.original_single_target()),
            a.current_repeat(),
            a.total_repetitions()
        );
    }

    /// The action of somebody, and whether it can be done
    fn describe_choice(&mut self, what: &str, id: BattlerId) {
        let action = self.game.battler_data(id).algorithm.clone();
        self.describe(what, action.as_ref());
        if let Some(action) = action {
            println!(" possible={}", flag(action.action_is_possible(&self.game)));
        }
        self.print_rng(what);
    }

    /// Without somebody to aim at the original has no target and crashes; a battle would be over
    /// by then.
    fn both_sides(&self) -> bool {
        [Side::Allies, Side::Enemies]
            .iter()
            .all(|&side| !battle::active_battlers(&self.game, side).is_empty())
    }

    /// Brings somebody back if a whole side is gone
    fn keep_sides(&mut self) {
        for enemies in [false, true] {
            let active = battle::active_battlers(&self.game, side_of(enemies));
            let list = self.side(enemies);
            if !active.is_empty() {
                continue;
            }
            let Some(id) = self.pick.of(&list) else {
                continue;
            };
            self.game.battler_data_mut(id).hidden = false;
            if self.is_dead(id) {
                let (mut b, env) = self.game.battler_mut(id);
                b.remove_state(env, 1, false);
            }
            println!("keep {}", self.name(id));
            self.brief(id);
        }
    }

    fn enemy_choices(&mut self) {
        for index in 0..self.game.battle.enemies.len() {
            let id = BattlerId::Enemy(index);
            if !self.exists(id) {
                continue;
            }
            for ai in EnemyAi::ALL {
                let defending = self.game.battler_data(id).defending;
                enemy_ai::set_enemy_ai_action(&mut self.game, index, ai);
                self.describe_choice("ai", id);
                let data = self.game.battler_data_mut(id);
                data.algorithm = None;
                data.defending = defending;
            }
            let count = self.skill_count();
            for _ in 0..4 {
                if count == 0 {
                    break;
                }
                let skill_id = 1 + self.pick.below(count);
                let db = self.game.env.db.clone();
                let skill = &db.skills[skill_id as usize - 1];
                let mut bits = String::new();
                for target in self.all() {
                    for emulate_bugs in [false, true] {
                        let effective = enemy_ai::is_skill_effective_on(
                            &self.game,
                            skill,
                            target,
                            emulate_bugs,
                        );
                        bits.push(if effective { '1' } else { '0' });
                    }
                }
                println!("effective {skill_id} {bits}");
            }
        }
    }

    fn ranks(&mut self, actor_id: i32) {
        let bug = self.pick.chance(50);
        let variance = self.pick.chance(30);
        let game = &mut self.game;
        for w in -1..=2 {
            let weapon = weapon_of(w);
            let rank = auto_battle::calc_normal_attack_rank(game, actor_id, weapon, variance, bug);
            print!("rank normal {w} {:016x}", rank.to_bits());
            for target in battle::battlers(game, Side::Enemies) {
                let rank = auto_battle::calc_normal_attack_target_rank(
                    game, actor_id, target, weapon, variance, bug,
                );
                print!(" {:016x}", rank.to_bits());
            }
            println!();
        }
        let learned = self.game.actors.get(actor_id);
        let mut skills: Vec<i32> = learned.map_or_else(Vec::new, |actor| {
            actor.data.skills.iter().map(|&id| i32::from(id)).collect()
        });
        let count = self.skill_count();
        for _ in 0..3 {
            if count == 0 {
                break;
            }
            skills.push(1 + self.pick.below(count));
        }
        let db = self.game.env.db.clone();
        for id in skills {
            let Some(skill) = lcf::element(&db.skills, id) else {
                continue;
            };
            let game = &mut self.game;
            let rank = auto_battle::calc_skill_rank(game, actor_id, skill, variance, bug);
            print!("rank skill {id} {:016x}", rank.to_bits());
            for target in battle::all_battlers(game) {
                let heal = auto_battle::calc_skill_heal_target_rank(
                    game, actor_id, target, skill, variance, bug,
                );
                let damage = auto_battle::calc_skill_damage_target_rank(
                    game, actor_id, target, skill, variance, bug,
                );
                print!(" {:016x},{:016x}", heal.to_bits(), damage.to_bits());
            }
            println!();
        }
        self.print_rng("rank");
    }

    fn actor_choices(&mut self) {
        for actor_id in self.actor_ids() {
            let id = BattlerId::Actor(actor_id);
            if !self.exists(id) {
                continue;
            }
            for ai in AutoBattle::ALL {
                let defending = self.game.battler_data(id).defending;
                auto_battle::set_auto_battle_action(&mut self.game, actor_id, ai);
                self.describe_choice("auto", id);
                let data = self.game.battler_data_mut(id);
                data.algorithm = None;
                data.defending = defending;
            }
            self.ranks(actor_id);
        }
    }

    /// `Scene_Battle::PrepareBattleAction`
    fn prepare(&mut self, id: BattlerId) {
        if self.game.battler_data(id).algorithm.is_none() {
            return;
        }
        let env = &self.game.env;
        if !self.game.battler(id).can_act(env) {
            let none = Algorithm::none(id);
            let data = self.game.battler_data(id);
            if data
                .algorithm
                .as_ref()
                .is_some_and(|action| action.kind != Kind::None)
            {
                self.game.battler_data_mut(id).set_algorithm(none);
            }
            return;
        }
        let restriction = self.game.battler(id).significant_restriction(env);
        if restriction == State::RESTRICTION_ATTACK_ALLY
            || restriction == State::RESTRICTION_ATTACK_ENEMY
        {
            let enemies = id.is_enemy() == (restriction == State::RESTRICTION_ATTACK_ALLY);
            let target = battle::random_active_battler(&mut self.game, side_of(enemies));
            if let Some(target) = target {
                let action = Algorithm::normal(&self.game, id, Target::One(target));
                self.game.battler_data_mut(id).set_algorithm(action);
            }
            return;
        }
        let data = self.game.battler_data(id);
        let possible = data
            .algorithm
            .as_ref()
            .is_some_and(|action| action.action_is_possible(&self.game));
        if !possible {
            self.game
                .battler_data_mut(id)
                .set_algorithm(Algorithm::none(id));
        }
    }

    /// A target of the side; mostly one that exists
    fn aim(&mut self, enemies: bool) -> Option<BattlerId> {
        let list = self.side(enemies);
        let existing: Vec<BattlerId> = list.iter().copied().filter(|&id| self.exists(id)).collect();
        let anyone = self.pick.chance(20);
        self.pick.of(if anyone || existing.is_empty() {
            &list
        } else {
            &existing
        })
    }

    fn normal_attack(&mut self, id: BattlerId) -> Algorithm {
        let mut enemies = !id.is_enemy();
        if self.pick.chance(10) {
            enemies = !enemies;
        }
        let style = match self.pick.below(3) {
            0 => default_style(&self.game.env),
            1 => Style::Combined,
            _ => Style::MultiHit,
        };
        let hits = if self.pick.chance(10) { 2 } else { 1 };
        if self.pick.chance(8) {
            let target = Target::Party(side_of(enemies));
            return Algorithm::normal_with(&self.game, id, target, hits, style);
        }
        match self.aim(enemies) {
            Some(target) => {
                Algorithm::normal_with(&self.game, id, Target::One(target), hits, style)
            }
            None => Algorithm::do_nothing(id),
        }
    }

    fn skill_action(&mut self, id: BattlerId, skill: &Skill, item: Option<&Item>) -> Algorithm {
        let mut enemies = id.is_enemy() != targets_enemies(skill);
        if self.pick.chance(8) {
            enemies = !enemies;
        }
        if skill.scope == Skill::SCOPE_SELF {
            return Algorithm::skill(&self.game, id, Target::One(id), skill, item);
        }
        if skill.scope == Skill::SCOPE_ENEMIES || skill.scope == Skill::SCOPE_PARTY {
            let target = Target::Party(side_of(enemies));
            return Algorithm::skill(&self.game, id, target, skill, item);
        }
        match self.aim(enemies) {
            Some(target) => Algorithm::skill(&self.game, id, Target::One(target), skill, item),
            None => Algorithm::do_nothing(id),
        }
    }

    fn any_skill(&mut self, id: BattlerId) -> Algorithm {
        let count = self.skill_count();
        if count == 0 {
            return self.normal_attack(id);
        }
        let env = &self.game.env;
        let battler = self.game.battler(id);
        let usable: Vec<i32> = (1..=count)
            .filter(|&skill| battler.is_skill_usable(env, skill))
            .collect();
        let known = self.pick.chance(55);
        let skill = match (known, self.pick_from(known, &usable)) {
            (true, Some(skill)) => skill,
            _ => 1 + self.pick.below(count),
        };
        let db = self.game.env.db.clone();
        self.skill_action(id, &db.skills[skill as usize - 1], None)
    }

    /// Only takes a choice if it is wanted
    fn pick_from(&mut self, wanted: bool, list: &[i32]) -> Option<i32> {
        if wanted { self.pick.of(list) } else { None }
    }

    fn any_item(&mut self, id: BattlerId) -> Algorithm {
        let db = self.game.env.db.clone();
        let items: Vec<i32> = db
            .items
            .iter()
            .filter(|item| {
                let skill = (item.r#type == Item::TYPE_SPECIAL || item.use_skill)
                    && lcf::element(&db.skills, item.skill_id).is_some();
                item.r#type == Item::TYPE_MEDICINE || item.r#type == Item::TYPE_SWITCH || skill
            })
            .map(|item| item.id)
            .collect();
        let Some(item_id) = self.pick.of(&items) else {
            return self.normal_attack(id);
        };
        let item = &db.items[item_id as usize - 1];
        if item.r#type == Item::TYPE_SWITCH {
            return Algorithm::item(&self.game, id, Target::One(id), item);
        }
        if item.r#type == Item::TYPE_MEDICINE {
            let enemies = id.is_enemy();
            if item.entire_party {
                let target = Target::Party(side_of(enemies));
                return Algorithm::item(&self.game, id, target, item);
            }
            return match self.any_of_side(enemies) {
                Some(target) => Algorithm::item(&self.game, id, Target::One(target), item),
                None => Algorithm::do_nothing(id),
            };
        }
        let skill = &db.skills[item.skill_id as usize - 1];
        self.skill_action(id, skill, Some(item))
    }

    /// Chooses an action for the battler; the AIs set it themselves and return nothing.
    fn choose(&mut self, id: BattlerId) -> Option<Algorithm> {
        let kind = self.pick.below(100);
        Some(match kind {
            0..24 => self.normal_attack(id),
            24..54 => self.any_skill(id),
            54..68 => self.any_item(id),
            68..73 => Algorithm::defend(id),
            73..76 => Algorithm::observe(id),
            76..81 => Algorithm::charge(id),
            81..84 => Algorithm::self_destruct(&self.game, id, id.side().other()),
            84..86 => Algorithm::escape(id),
            86..89 => {
                let enemy = 1 + self.pick.below(self.game.env.db.enemies.len() as i32);
                Algorithm::transform(id, enemy)
            }
            89..91 => Algorithm::do_nothing(id),
            91 => Algorithm::none(id),
            _ => {
                match id {
                    BattlerId::Enemy(index) => {
                        let ai = EnemyAi::ALL[usize::from(!self.pick.chance(50))];
                        enemy_ai::set_enemy_ai_action(&mut self.game, index, ai);
                    }
                    BattlerId::Actor(actor_id) => {
                        let ai = AutoBattle::ALL[self.pick.below(3) as usize];
                        auto_battle::set_auto_battle_action(&mut self.game, actor_id, ai);
                    }
                }
                return None;
            }
        })
    }

    fn print_effect(&self, a: &Algorithm, result: bool) {
        let e = &a.effect;
        println!(
            "execute {} ok={} success={} positive={} critical={} revived={}",
            self.name_or_none(a.target()),
            flag(result),
            flag(e.success),
            flag(e.positive),
            flag(e.critical_hit),
            flag(e.revived)
        );
        let mut line = String::new();
        let changes = [
            ("hp", e.hp),
            ("sp", e.sp),
            ("atk", e.atk),
            ("def", e.def),
            ("spi", e.spi),
            ("agi", e.agi),
        ];
        for (what, change) in changes {
            line += &format!(
                " {what}={},{},{}",
                change.value,
                flag(change.is_set),
                flag(change.is_absorbed)
            );
        }
        line += &format!(" switch={} states=", e.switch_id);
        for state in &e.states {
            let change = match state.change {
                StateChange::None => 0,
                StateChange::Inflicted => 1,
                StateChange::AlreadyInflicted => 2,
                StateChange::Healed => 3,
                StateChange::HealedByAttack => 4,
            };
            line += &format!("{}:{change},", state.state_id);
        }
        line += " attributes=";
        for (id, shift) in &e.attributes {
            line += &format!("{id}:{shift},");
        }
        println!("{line}");
    }

    /// `Scene_Battle_Rpg2k3::ProcessBattleActionApply`, or for 2000 the same without its bugs
    fn apply(&mut self, a: &mut Algorithm) {
        let was_absorb_hp = a.effect.hp.is_absorbed;
        if self.has_2k3_rules() && a.effect.hp.is_absorbed && a.effect.hp.value > 0 {
            a.effect.hp.is_absorbed = false;
        }
        let hp = a.apply_hp_effect(&mut self.game);
        let mut again = 0;
        if self.has_2k3_rules()
            && !a.effect.positive
            && !was_absorb_hp
            && a.effect.hp.is_set
            && a.effect.hp.value > 0
        {
            again = a.apply_hp_effect(&mut self.game);
        }
        let sp = a.apply_sp_effect(&mut self.game);
        let atk = a.apply_atk_effect(&mut self.game);
        let def = a.apply_def_effect(&mut self.game);
        let spi = a.apply_spi_effect(&mut self.game);
        let agi = a.apply_agi_effect(&mut self.game);
        a.apply_state_effects(&mut self.game);
        a.apply_attribute_shift_effects(&mut self.game);
        println!("applied {hp} {again} {sp} {atk} {def} {spi} {agi}");
    }

    /// Runs a chosen action as the scenes do
    fn run_action(&mut self, a: &mut Algorithm) {
        let source = a.source;
        let mut steps = 0;
        loop {
            a.start(&mut self.game);
            let first = a.start_message(&self.game, 0);
            let second = a.start_message(&self.game, 1);
            println!(
                "start target={} repeat={}/{} pose={} movement={} afterimage={}",
                self.name_or_none(a.target()),
                a.current_repeat(),
                a.total_repetitions(),
                a.source_pose(&self.game),
                a.cba_movement(&self.game),
                a.cba_afterimage(&self.game)
            );
            println!(" message={first}|{second}");
            if let Some(data) = a.weapon_animation_data(&self.game) {
                println!(
                    " weapon_animation={},{},{},{},{}",
                    data.r#type,
                    data.weapon_animation_id,
                    flag(data.ranged),
                    data.ranged_animation_id,
                    data.battle_animation_id
                );
            }
            if let Some(weapon) = a.weapon_data(&self.game) {
                println!(" weapon={}", weapon.id);
            }
            self.describe_sound("start_se", a.start_se(&self.game));
            self.brief(source);
            self.print_rng("start");

            let animation = a.animation_id(&self.game, 0);
            println!(" animation={animation},{}", a.animation_id(&self.game, 1));
            let invert = self.pick.chance(30);
            if animation != 0 {
                let frames = a.play_animation(&mut self.game, animation, false, -1, invert);
                let waiting = battle::is_battle_animation_waiting(&self.game);
                println!(" frames={frames} waiting={}", flag(waiting));
            }
            if a.reflect_targets(&mut self.game) {
                println!(
                    " reflect={} target={}",
                    self.name_or_none(a.reflect_target()),
                    self.name_or_none(a.target())
                );
                if animation != 0 {
                    let frames = a.play_animation(&mut self.game, animation, false, -1, invert);
                    println!(" frames={frames}");
                }
            }
            battle::update_animation(&mut self.game);

            while a.is_current_target_valid(&self.game) && steps < 60 {
                steps += 1;
                let result = a.execute(&mut self.game);
                self.print_effect(a, result);
                self.print_rng("execute");
                if !self.has_2k3_rules() && self.pick.chance(30) {
                    a.apply_all(&mut self.game);
                } else {
                    a.apply_custom_effect(&mut self.game);
                    let switched = a.apply_switch_effect(&mut self.game);
                    println!(" switched={switched}");
                    self.apply(a);
                }
                if !a.effect.success {
                    let failure = a.failure_message(&self.game);
                    println!(" failure={failure}");
                    self.describe_sound("failure_se", a.failure_se(&self.game));
                }
                self.brief_all();
                self.print_rng("apply");
                if !a.target_next(&mut self.game) {
                    break;
                }
            }
            if steps >= 60 || !a.repeat_next(&mut self.game, false) {
                break;
            }
        }
        a.process_post_action_switches(&mut self.game);
    }

    fn act(&mut self, id: BattlerId) {
        println!("act {}", self.name(id));
        let actor_id = match id {
            BattlerId::Actor(actor_id) => Some(actor_id),
            BattlerId::Enemy(_) => None,
        };
        let db = self.game.env.db.clone();
        if actor_id.is_some() && self.pick.chance(25) {
            let commands = &db.battlecommands.commands;
            let command = if commands.is_empty() {
                1
            } else {
                commands[self.pick.below(commands.len() as i32) as usize].id
            };
            let times = 1 + self.pick.below(3);
            let data = self.game.battler_data_mut(id);
            data.combo_command_id = command;
            data.combo_times = times;
            data.last_battle_action = command;
        }
        // A menu item or skill, as used by the menu of a battle
        if self.pick.chance(8) {
            let target = self.any_of_all();
            let item = self.pick.chance(60);
            let count = if item {
                self.item_count()
            } else {
                self.skill_count()
            };
            if let Some(target) = target
                && count > 0
            {
                let used_id = 1 + self.pick.below(count);
                let used = if item {
                    battler::use_item(&mut self.game, target, used_id, id)
                } else {
                    let skill = &db.skills[used_id as usize - 1];
                    battler::use_skill(&mut self.game, target, skill, id)
                };
                println!(
                    "use {} {used_id} on {} = {}",
                    flag(item),
                    self.name(target),
                    flag(used)
                );
                self.brief(target);
                self.print_rng("use");
            }
        }

        if !self.both_sides() {
            return;
        }
        if let Some(chosen) = self.choose(id) {
            self.game.battler_data_mut(id).set_algorithm(chosen);
        }
        self.describe("chosen", self.game.battler_data(id).algorithm.as_ref());
        if self.pick.chance(12) && self.state_count() > 0 {
            let death = self.pick.chance(10);
            let state = if death {
                1
            } else {
                1 + self.pick.below(self.state_count())
            };
            let who = if self.pick.chance(70) {
                Some(id)
            } else {
                self.any_of_all()
            };
            if let Some(who) = who {
                let (mut b, env) = self.game.battler_mut(who);
                let added = b.add_state(env, state, true);
                println!(
                    "event state {state} on {} = {}",
                    self.name(who),
                    flag(added)
                );
                self.brief(who);
                self.describe("after", self.game.battler_data(id).algorithm.as_ref());
            }
        }
        self.prepare(id);
        self.describe("prepared", self.game.battler_data(id).algorithm.as_ref());
        self.print_rng("prepare");
        // The scene works on its own copy while the action runs
        let Some(mut running) = self.game.battler_data(id).algorithm.clone() else {
            return;
        };
        if running.kind == Kind::None && self.is_dead(id) {
            self.game.battler_data_mut(id).algorithm = None;
            return;
        }
        let front = match actor_id {
            Some(_) => self.has_2k3_rules(),
            None => self.pick.chance(10),
        };
        if front {
            running.set_treat_enemies_as_if_in_front_row(true);
        }
        if actor_id.is_some() {
            let data = self.game.battler_data(id);
            let command = data.combo_command_id;
            let times = data.combo_times;
            if times > 1 && command >= 0 && command == data.last_battle_action {
                let entry = lcf::element(&db.battlecommands.commands, command);
                if entry.is_some_and(|entry| {
                    matches!(
                        entry.r#type,
                        BattleCommand::TYPE_ATTACK
                            | BattleCommand::TYPE_SKILL
                            | BattleCommand::TYPE_SUBSKILL
                    )
                }) {
                    running.apply_combo_hits_multiplier(times);
                }
            }
        }
        if self.pick.chance(10) {
            let on = 1 + self.pick.below(5);
            running.set_switch_enable(on);
            let off = 1 + self.pick.below(5);
            running.set_switch_disable(off);
        }
        self.describe("running", Some(&running));
        if self.both_sides() {
            self.run_action(&mut running);
        }
        self.game.battler_data_mut(id).algorithm = None;
    }

    fn inventory(&self) {
        let data = &self.game.party.data;
        let mut line = String::from("inventory");
        for (index, id) in data.item_ids.iter().enumerate() {
            let count = data.item_counts.get(index).copied().unwrap_or(0);
            let usage = data.item_usage.get(index).copied().unwrap_or(0);
            line += &format!(" {id}:{count}/{usage}");
        }
        println!("{line}");
        let mut line = String::from("switches");
        for (index, on) in self.game.switches.data().iter().enumerate() {
            if *on {
                line += &format!(" {}", index + 1);
            }
        }
        println!("{line}");
    }

    /// `Scene_Battle_Rpg2k3::InitEnemies` and `InitActors`
    fn place(&mut self) {
        let cond = self.game.battle.condition;
        let enemies = self.game.battle.enemies.len();
        let actors = self.actor_ids();
        // The tables of positions have eight places
        let fits = enemies <= 8 && actors.len() <= 8;
        let mut visible = 0;
        for real in 0..enemies {
            let id = BattlerId::Enemy(real);
            let hidden = self.game.battler_data(id).hidden;
            let index = if hidden { real } else { visible };
            if self.has_2k3_rules() && fits {
                let position = battle::calculate_2k3_battle_position(&self.game, id);
                self.game.battler_data_mut(id).position = position;
            }
            self.game.battler_data_mut(id).direction_flipped = match cond {
                lcf::System::BATTLE_CONDITION_NONE => false,
                lcf::System::BATTLE_CONDITION_PINCERS => index & 1 == 0,
                _ => true,
            };
            visible += usize::from(!hidden);
        }
        for (index, actor_id) in actors.into_iter().enumerate() {
            let id = BattlerId::Actor(actor_id);
            if self.has_2k3_rules() && fits {
                let position = battle::calculate_2k3_battle_position(&self.game, id);
                self.game.battler_data_mut(id).position = position;
            }
            self.game.battler_data_mut(id).direction_flipped =
                cond == lcf::System::BATTLE_CONDITION_SURROUND && index & 1 != 0;
        }
    }

    fn make_party(&mut self) {
        party::setup_new_game(&mut self.game);
        if !self.setup.party.is_empty() {
            for id in self.actor_ids() {
                party::remove_actor(&mut self.game, id);
            }
            for id in self.setup.party.clone() {
                party::add_actor(&mut self.game, id);
            }
        }
        let db = self.game.env.db.clone();
        let mut by_type: [Vec<i32>; 6] = Default::default();
        for item in &db.items {
            if (1..=5).contains(&item.r#type) {
                by_type[item.r#type as usize].push(item.id);
            }
        }
        for id in self.actor_ids() {
            let level = if self.setup.level > 0 {
                self.setup.level
            } else {
                let actor = self.game.actors.get(id);
                let max = actor.map_or(1, |actor| actor.max_level(&self.game.env));
                1 + self.pick.below(max.min(60))
            };
            actors::change_level(&mut self.game, id, level, None);
            let two_weapons = self.pick.chance(25);
            for slot in 1..=5 {
                let env = &self.game.env;
                let Some(actor) = self.game.actors.get_mut(id) else {
                    break;
                };
                if slot == 1 && two_weapons {
                    actor.data.two_weapon = true;
                }
                if !self.pick.chance(75) {
                    continue;
                }
                let kind = if slot == 2 && actor.has_two_weapons() {
                    1
                } else {
                    slot as usize
                };
                if let Some(item) = self.pick.of(&by_type[kind]) {
                    actor.set_equipment(env, slot, item);
                }
            }
            let learn = self.pick.below(8);
            for _ in 0..learn {
                let count = self.skill_count();
                if count == 0 {
                    break;
                }
                let skill = 1 + self.pick.below(count);
                actors::learn_skill(&mut self.game, id, skill, None);
            }
            let row = if self.pick.chance(35) {
                SaveActor::ROW_TYPE_BACK
            } else {
                SaveActor::ROW_TYPE_FRONT
            };
            let env = &self.game.env;
            if let Some(actor) = self.game.actors.get_mut(id) {
                actor.data.row = row;
                actor.set_hp(env, actor.max_hp(env));
                actor.set_sp(env, actor.max_sp(env));
            }
        }
        for item in 1..=self.item_count() {
            let count = 1 + self.pick.below(3);
            self.game.party.add_item(&self.game.env, item, count);
        }
    }

    /// Damage, states and the like, as if the battle had gone on for a while
    fn disturb(&mut self) {
        for id in self.all() {
            if self.pick.chance(25) && self.state_count() > 1 {
                let state = 2 + self.pick.below(self.state_count() - 1);
                let (mut b, env) = self.game.battler_mut(id);
                let added = b.add_state(env, state, true);
                println!("state {state} on {} = {}", self.name(id), flag(added));
            }
            if self.pick.chance(40) {
                let max = self.game.battler(id).max_hp(&self.game.env);
                let hp = 1 + self.pick.below(max);
                let (mut b, env) = self.game.battler_mut(id);
                b.set_hp(env, hp);
            }
            if self.pick.chance(30) {
                let max = self.game.battler(id).max_sp(&self.game.env);
                let sp = self.pick.below(max.wrapping_add(1));
                let (mut b, env) = self.game.battler_mut(id);
                b.set_sp(env, sp);
            }
            if self.pick.chance(15) {
                let which = self.pick.below(4);
                let change = self.pick.below(101) - 50;
                let (mut b, env) = self.game.battler_mut(id);
                match which {
                    0 => b.change_atk_modifier(env, change),
                    1 => b.change_def_modifier(env, change),
                    2 => b.change_spi_modifier(env, change),
                    _ => b.change_agi_modifier(env, change),
                };
            }
            if self.pick.chance(10) && self.attribute_count() > 0 {
                let attribute = 1 + self.pick.below(self.attribute_count());
                let shift = if self.pick.chance(50) { 1 } else { -1 };
                let (mut b, env) = self.game.battler_mut(id);
                println!("shifted {}", b.shift_attribute_rate(env, attribute, shift));
            }
            if self.pick.chance(15) {
                self.game.battler_data_mut(id).charged = true;
            }
            if self.pick.chance(10) {
                let data = self.game.battler_data_mut(id);
                data.direction_flipped = !data.direction_flipped;
            }
            if !id.is_enemy() {
                let gauge = self.pick.below(MAX_ATB_GAUGE);
                self.game.battler_data_mut(id).set_atb_gauge(gauge);
            }
        }
    }

    fn round(&mut self, round: i32) {
        println!("round {round}");
        self.print_rng("round");
        let turns = &mut self.game.party.data.turns;
        *turns = turns.wrapping_add(1);
        for id in self.all() {
            if self.pick.chance(80) {
                self.game.battler_data_mut(id).battle_turn += 1;
            }
        }
        for id in self.all() {
            if self.is_dead(id) && self.pick.chance(35) {
                let (mut b, env) = self.game.battler_mut(id);
                let removed = b.remove_state(env, 1, false);
                println!("revive {} = {}", self.name(id), flag(removed));
            }
            if self.game.battler_data(id).hidden && self.pick.chance(20) {
                self.game.battler_data_mut(id).hidden = false;
                println!("appear {}", self.name(id));
            }
        }
        self.turn_page_switches();
        for item in 1..=self.item_count() {
            if self.game.party.item_count(item) == 0 && self.pick.chance(30) {
                self.game.party.add_item(&self.game.env, item, 1);
            }
        }
        if let Some(id) = self.any_of_all() {
            let color = [
                self.pick.below(32),
                self.pick.below(32),
                self.pick.below(32),
            ];
            let power = self.pick.below(32);
            let flash_frames = 1 + self.pick.below(20);
            let data = self.game.battler_data_mut(id);
            data.flash(color, power, flash_frames);
            let strength = 1 + self.pick.below(9);
            let speed = 1 + self.pick.below(9);
            let shake_frames = self.pick.below(20);
            let data = self.game.battler_data_mut(id);
            data.shake_once(strength, speed, shake_frames);
            let frames = 1 + self.pick.below(8);
            for _ in 0..frames {
                for other in self.all() {
                    battler::update_battle(&mut self.game, other);
                }
            }
            let battler = self.game.battler(id);
            let color = battler.data().flash_color();
            let display = battler.display_position(&self.game.env, &self.game.screen);
            println!(
                "shake {} display={},{} color={},{},{},{}",
                self.name(id),
                display.0,
                display.1,
                color.red,
                color.green,
                color.blue,
                color.alpha
            );
        }
        battle::update_atb_gauges(&mut self.game);
        let mut gauges = String::from("gauges");
        for id in self.all() {
            gauges += &format!(" {}", self.game.battler_data(id).atb_gauge());
        }
        println!("{gauges}");

        for id in self.all() {
            self.values(id);
        }
        for source in self.all() {
            if let Some(target) = self.any_of_all() {
                self.calculations(source, target);
            }
        }
        self.page_conditions();
        self.item_usability();
        self.keep_sides();
        if self.both_sides() {
            self.enemy_choices();
            self.actor_choices();
        }
        self.print_rng("choices");

        let order = self.all();
        let size = order.len();
        let first = self.pick.below(size as i32) as usize;
        for i in 0..size {
            let id = order[(first + i) % size];
            self.keep_sides();
            if !self.both_sides() {
                break;
            }
            if self.exists(id) || self.pick.chance(3) {
                self.act(id);
            }
        }

        let mut active = battle::active_battlers(&self.game, Side::Allies);
        active.extend(battle::active_battlers(&self.game, Side::Enemies));
        for id in active {
            let healed = battler::battle_state_heal(&mut self.game, id);
            let (mut b, env) = self.game.battler_mut(id);
            let damage = b.apply_conditions(env);
            println!(
                "conditions {} healed={} damage={damage}",
                self.name(id),
                join(healed)
            );
            self.brief(id);
        }
        let drops = battle::generate_drops(&mut self.game);
        println!(
            "exp={} money={} drops={}",
            battle::exp(&self.game),
            battle::money(&self.game),
            join(drops)
        );
        let lose = battle::check_lose(&self.game);
        let win = battle::check_win(&mut self.game);
        println!(
            "lose={} win={} turn={} visible={} agility={},{}",
            flag(lose),
            flag(win),
            battle::turn(&self.game),
            battle::visible_enemy_count(&self.game),
            battle::average_agility(&self.game, Side::Allies),
            battle::average_agility(&self.game, Side::Enemies)
        );
        for side in [Side::Allies, Side::Enemies] {
            let alive = battle::active_battlers(&self.game, side);
            let dead = battle::dead_battlers(&self.game, side);
            let mut names = String::from("active=");
            for &id in &alive {
                names += &(self.name(id) + ";");
            }
            names += " dead=";
            for &id in &dead {
                names += &(self.name(id) + ";");
            }
            if let Some(&front) = alive.first() {
                let next = battle::next_active_battler(&self.game, front);
                names += &format!(" next={}", self.name_or_none(next));
            }
            let random = battle::random_active_battler(&mut self.game, side);
            names += &format!(" random={}", self.name_or_none(random));
            let random = battle::random_dead_battler(&mut self.game, side);
            names += &format!(" random_dead={}", self.name_or_none(random));
            println!("side {} {names}", side as i32);
        }
        self.inventory();
        self.print_rng("end");
    }

    fn battle(&mut self) -> Outcome {
        let db = self.game.env.db.clone();
        if lcf::element(&db.troops, self.setup.troop).is_none() {
            let why = format!("headless rules: no troop {}", self.setup.troop);
            return Err(Failure::Refused(why));
        }
        // Whatever the start has used of them
        self.game.rand.seed(self.setup.seed);
        self.game.system.data.atb_mode = db.battlecommands.easyrpg_default_atb_mode;
        self.make_party();

        let terrains = db.terrains.len() as i32;
        let terrain = match self.setup.terrain {
            terrain @ 0.. => terrain,
            _ if terrains > 0 => 1 + self.pick.below(terrains),
            _ => 1,
        };
        let formation = match self.setup.formation {
            formation @ 0.. => formation,
            _ => self.pick.below(3),
        };
        let battle = &mut self.game.battle;
        battle.terrain_id = terrain;
        battle.background_name.clear();
        battle.condition = self.setup.condition;
        battle.formation = formation;
        println!(
            "battle troop={} condition={} formation={formation} terrain={terrain}",
            self.setup.troop, self.setup.condition
        );
        battle::init(&mut self.game, self.setup.troop);
        REPORT_LOG.store(true, Ordering::Relaxed);
        self.print_rng("init");
        self.place();
        self.disturb();
        self.brief_all();
        self.print_rng("disturbed");
        // Before the first turn
        self.page_conditions();

        for round in 0..self.setup.rounds {
            self.round(round);
        }

        battle::quit(&mut self.game);
        println!("quit");
        for id in self.actor_ids() {
            self.brief(BattlerId::Actor(id));
        }
        self.print_rng("quit");
        Ok(())
    }
}
