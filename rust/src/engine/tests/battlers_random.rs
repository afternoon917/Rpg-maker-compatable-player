//! Battlers of random databases and what happens to them, compared with the original.

use std::fmt::Write;

use crate::engine::actors::{self, Actors, ParamMode, Parameter, SkillMode};
use crate::engine::algo::{self, Blow};
use crate::engine::battler::{self, Battler, BattlerId, BattlerMut, Weapon};
use crate::engine::enemy::{self, Enemy};
use crate::engine::env::engine_type;
use crate::engine::game::Game;
use crate::engine::output;
use crate::engine::testing::{game_with, map_with};
use crate::lcf::{
    self, Attribute, BattlerAnimation, BattlerAnimationItemSkill, Class, Database, Item, Learning,
    Parameters, Skill, State, TroopMember,
};
use crate::probe::fnv1a;
use crate::text::Encoding;

const STATES: usize = 9;
const ATTRIBUTES: usize = 6;
const SKILLS: usize = 24;
const ITEMS: usize = 30;
const ENEMIES: usize = 7;
const CLASSES: usize = 3;

/// splitmix64
struct Choice(u64);

impl Choice {
    fn below(&mut self, n: i32) -> i32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as i32
    }

    fn between(&mut self, from: i32, to: i32) -> i32 {
        from + self.below(to - from + 1)
    }

    fn chance(&mut self, percent: i32) -> bool {
        self.below(100) < percent
    }

    fn pick(&mut self, values: &[i32]) -> i32 {
        values[self.below(values.len() as i32) as usize]
    }

    /// A list that is sometimes too short or too long, as games have it
    fn set(&mut self, size: usize, percent: i32) -> Vec<bool> {
        let size = self.size(size);
        (0..size).map(|_| self.chance(percent)).collect()
    }

    fn ranks(&mut self, size: usize) -> Vec<u8> {
        let size = self.size(size);
        (0..size).map(|_| self.below(5) as u8).collect()
    }

    fn size(&mut self, size: usize) -> usize {
        match self.below(6) {
            0 => self.below(size as i32) as usize,
            1 => size + 2,
            _ => size,
        }
    }

    fn animation_data(&mut self) -> Vec<BattlerAnimationItemSkill> {
        let of = |attacks| BattlerAnimationItemSkill {
            attacks,
            ..Default::default()
        };
        (0..self.below(4)).map(|_| of(self.below(4))).collect()
    }

    fn parameters(&mut self) -> Parameters {
        let mut curve = |max: i32| -> Vec<i16> {
            let start = self.between(1, max);
            let step = self.below(30);
            let value = |level: i32| (start + level * step) as i16;
            (0..99).map(value).collect()
        };
        Parameters {
            maxhp: curve(900),
            maxsp: curve(300),
            attack: curve(400),
            defense: curve(300),
            spirit: curve(300),
            agility: curve(300),
        }
    }
}

fn state(c: &mut Choice, id: i32) -> State {
    let is_death = id == State::DEATH_ID;
    State {
        id,
        r#type: c.below(2),
        priority: if is_death {
            100
        } else {
            c.pick(&[0, 10, 45, 50, 60, 70, 100])
        },
        restriction: if is_death {
            1
        } else {
            c.pick(&[0, 0, 0, 1, 2, 3])
        },
        a_rate: c.between(0, 120),
        b_rate: c.between(0, 100),
        c_rate: c.between(0, 100),
        d_rate: c.between(0, 60),
        e_rate: c.between(-10, 40),
        hold_turn: c.below(4),
        auto_release_prob: c.pick(&[0, 20, 50, 100]),
        affect_type: c.below(3),
        affect_attack: c.chance(40),
        affect_defense: c.chance(40),
        affect_spirit: c.chance(40),
        affect_agility: c.chance(40),
        reduce_hit_ratio: c.pick(&[100, 100, 100, 50, 0, 150]),
        avoid_attacks: c.chance(15),
        reflect_magic: c.chance(15),
        cursed: c.chance(10),
        restrict_skill: c.chance(20),
        restrict_skill_level: c.below(10),
        restrict_magic: c.chance(20),
        restrict_magic_level: c.below(10),
        hp_change_type: c.below(3),
        sp_change_type: c.below(3),
        hp_change_max: c.below(40),
        hp_change_val: c.between(-5, 90),
        sp_change_max: c.below(40),
        sp_change_val: c.between(-5, 90),
        easyrpg_immune_states: if c.chance(30) {
            c.set(STATES, 15)
        } else {
            vec![]
        },
        ..Default::default()
    }
}

fn skill(c: &mut Choice, id: i32) -> Skill {
    let mut skill = Skill {
        id,
        r#type: c.pick(&[0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5]),
        sp_type: c.below(2),
        sp_percent: c.between(0, 60),
        sp_cost: c.between(0, 60),
        scope: c.below(5),
        switch_id: c.between(1, 5),
        failure_message: c.below(4),
        occasion_field: c.chance(50),
        occasion_battle: c.chance(50),
        reverse_state_effect: c.chance(25),
        physical_rate: c.below(11),
        magical_rate: c.below(11),
        variance: c.below(11),
        power: c.between(-20, 400),
        hit: c.pick(&[100, 90, 70, 33, 0, -1]),
        affect_hp: c.chance(70),
        affect_sp: c.chance(40),
        ignore_defense: c.chance(20),
        state_effects: c.set(STATES, 20),
        attribute_effects: c.set(ATTRIBUTES, 25),
        easyrpg_ignore_restrict_skill: c.chance(10),
        easyrpg_ignore_restrict_magic: c.chance(10),
        easyrpg_affected_by_evade_all_physical_attacks: c.chance(20),
        easyrpg_critical_hit_chance: c.pick(&[0, 0, 40, -1]),
        easyrpg_affected_by_row_modifiers: c.chance(30),
        easyrpg_hp_type: c.below(2),
        easyrpg_hp_percent: c.pick(&[0, 0, 15, 40]),
        easyrpg_hp_cost: c.pick(&[0, 0, 7, 50]),
        ..Default::default()
    };
    // With more the original reads behind the end of its lists
    skill.attribute_effects.truncate(ATTRIBUTES);
    skill.state_effects.truncate(STATES);
    skill
}

fn item(c: &mut Choice, id: i32) -> Item {
    let mut item = Item {
        id,
        // Weapons to accessories, medicine, book, material, special item, switch
        r#type: match id {
            1..=8 => Item::TYPE_WEAPON,
            9..=18 => c.between(Item::TYPE_SHIELD, Item::TYPE_ACCESSORY),
            _ => c.between(0, Item::TYPE_SWITCH),
        },
        atk_points1: c.between(-20, 120),
        def_points1: c.between(-20, 120),
        spi_points1: c.between(-20, 120),
        agi_points1: c.between(-20, 120),
        two_handed: c.chance(15),
        sp_cost: c.pick(&[0, 0, 5, 11]),
        hit: c.between(30, 100),
        critical_hit: c.pick(&[0, 0, 10, 35, 100]),
        preemptive: c.chance(20),
        dual_attack: c.chance(20),
        attack_all: c.chance(20),
        ignore_evasion: c.chance(20),
        prevent_critical: c.chance(20),
        raise_evasion: c.chance(20),
        half_sp_cost: c.chance(20),
        no_terrain_damage: c.chance(20),
        cursed: c.chance(5),
        recover_hp_rate: c.pick(&[0, 10, 50]),
        recover_hp: c.pick(&[0, 30, 200]),
        recover_sp_rate: c.pick(&[0, 10, 50]),
        recover_sp: c.pick(&[0, 30, 200]),
        ko_only: c.chance(20),
        max_hp_points: c.pick(&[0, 0, 20]),
        max_sp_points: c.pick(&[0, 0, 20]),
        atk_points2: c.pick(&[0, 0, 3]),
        def_points2: c.pick(&[0, 0, 3]),
        spi_points2: c.pick(&[0, 0, 3]),
        agi_points2: c.pick(&[0, 0, 3]),
        skill_id: c.between(0, SKILLS as i32 + 1),
        state_set: c.set(STATES, 20),
        attribute_set: c.set(ATTRIBUTES, 25),
        state_chance: c.between(0, 110),
        reverse_state_effect: c.chance(20),
        weapon_animation: c.below(3),
        animation_data: c.animation_data(),
        use_skill: c.chance(20),
        ..Default::default()
    };
    if !(Item::TYPE_WEAPON..=Item::TYPE_ACCESSORY).contains(&item.r#type) {
        item.state_set.truncate(STATES);
    }
    item
}

fn actor(c: &mut Choice, id: i32, engine: i32) -> lcf::Actor {
    let mut actor = lcf::Actor {
        id,
        initial_level: c.between(1, 40),
        final_level: c.pick(&[50, 99, 60]),
        critical_hit: c.chance(70),
        critical_hit_chance: c.pick(&[30, 10, 1, 0, 7]),
        two_weapon: c.chance(50),
        lock_equipment: c.chance(10),
        auto_battle: c.chance(10),
        super_guard: c.chance(30),
        parameters: c.parameters(),
        exp_base: c.between(1, 60),
        exp_inflation: c.between(1, 60),
        exp_correction: c.between(0, 40),
        class_id: if engine == engine_type::RPG2K {
            0
        } else {
            c.between(0, CLASSES as i32)
        },
        battle_x: c.between(0, 320),
        battle_y: c.between(0, 160),
        battler_animation: c.between(0, 5),
        state_ranks: c.ranks(STATES),
        attribute_ranks: c.ranks(ATTRIBUTES),
        easyrpg_prevent_critical: c.chance(15),
        easyrpg_raise_evasion: c.chance(15),
        easyrpg_immune_to_attribute_downshifts: c.chance(20),
        easyrpg_ignore_evasion: c.chance(20),
        easyrpg_unarmed_hit: c.pick(&[-1, -1, 75]),
        easyrpg_unarmed_attribute_set: c.set(ATTRIBUTES, 20),
        easyrpg_dual_attack: c.chance(20),
        easyrpg_attack_all: c.chance(20),
        ..Default::default()
    };
    let mut slot = || {
        if c.chance(60) {
            c.between(1, 18) as i16
        } else {
            0
        }
    };
    let equipment = &mut actor.initial_equipment;
    equipment.weapon_id = if slot() > 0 { 1 + (id as i16 % 8) } else { 0 };
    equipment.shield_id = slot();
    equipment.armor_id = slot();
    equipment.helmet_id = slot();
    equipment.accessory_id = slot();
    actor
}

fn class(c: &mut Choice, id: i32) -> Class {
    Class {
        id,
        two_weapon: c.chance(50),
        super_guard: c.chance(30),
        parameters: c.parameters(),
        exp_base: c.between(1, 60),
        exp_inflation: c.between(1, 60),
        exp_correction: c.between(0, 40),
        battler_animation: c.between(0, 5),
        skills: (1..4)
            .map(|id| Learning {
                id,
                level: c.between(1, 20),
                skill_id: c.between(1, SKILLS as i32),
            })
            .collect(),
        state_ranks: c.ranks(STATES),
        attribute_ranks: c.ranks(ATTRIBUTES),
        ..Default::default()
    }
}

fn enemy(c: &mut Choice, id: i32) -> lcf::Enemy {
    lcf::Enemy {
        id,
        max_hp: c.between(1, 900),
        max_sp: c.between(0, 300),
        attack: c.between(0, 500),
        defense: c.between(0, 300),
        spirit: c.between(0, 300),
        agility: c.between(0, 300),
        critical_hit: c.chance(70),
        critical_hit_chance: c.pick(&[30, 10, 1, 0, 7]),
        miss: c.chance(30),
        levitate: c.chance(30),
        state_ranks: c.ranks(STATES),
        attribute_ranks: c.ranks(ATTRIBUTES),
        easyrpg_prevent_critical: c.chance(15),
        easyrpg_raise_evasion: c.chance(15),
        easyrpg_immune_to_attribute_downshifts: c.chance(20),
        easyrpg_ignore_evasion: c.chance(20),
        easyrpg_hit: c.pick(&[-1, -1, 75]),
        easyrpg_attribute_set: c.set(ATTRIBUTES, 20),
        easyrpg_super_guard: c.chance(20),
        easyrpg_attack_all: c.chance(20),
        ..Default::default()
    }
}

/// Everything of the rules is random, but nothing is so big that the numbers of the original
/// overflow.
fn random_database(c: &mut Choice, engine: i32) -> Database {
    let ids = |size: usize| 1..=size as i32;
    let mut database = Database {
        attributes: ids(ATTRIBUTES)
            .map(|id| Attribute {
                id,
                r#type: c.below(2),
                a_rate: c.pick(&[300, 200, 150]),
                b_rate: c.pick(&[200, 150, 120]),
                c_rate: c.pick(&[100, 100, 90]),
                d_rate: c.pick(&[50, 33, 0]),
                e_rate: c.pick(&[0, -50, -100]),
                ..Default::default()
            })
            .collect(),
        states: ids(STATES).map(|id| state(c, id)).collect(),
        skills: ids(SKILLS).map(|id| skill(c, id)).collect(),
        items: ids(ITEMS).map(|id| item(c, id)).collect(),
        actors: ids(4).map(|id| actor(c, id, engine)).collect(),
        classes: ids(CLASSES).map(|id| class(c, id)).collect(),
        enemies: ids(ENEMIES).map(|id| enemy(c, id)).collect(),
        battleranimations: ids(4)
            .map(|id| BattlerAnimation {
                id,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let system = &mut database.system;
    system.ldb_id = if engine == engine_type::RPG2K {
        0
    } else {
        2003
    };
    if c.chance(30) {
        system.easyrpg_max_stat_battle_value = c.between(100, 700);
        system.easyrpg_max_stat_base_value = c.between(100, 700);
        system.easyrpg_max_actor_hp = c.between(100, 700);
        system.easyrpg_max_actor_sp = c.between(100, 700);
    }
    for attribute in &mut database.attributes {
        // A damaged file has any order
        if c.chance(10) {
            std::mem::swap(&mut attribute.a_rate, &mut attribute.e_rate);
        }
    }
    database
}

/// Number, battler and four values
type Step = [i32; 6];
const STEPS: usize = 160;
/// How many kinds of steps `Trace::step` knows
const KINDS: i32 = 28;

fn random_steps(c: &mut Choice) -> Vec<Step> {
    (0..STEPS)
        .map(|_| {
            let values = match c.below(KINDS) {
                kind @ 0..=2 => [kind, c.between(-300, 300), c.between(-300, 300), 0, 0],
                3 => [3, c.below(4), c.between(-400, 400), 0, 0],
                4 => [
                    4,
                    c.between(0, ATTRIBUTES as i32 + 1),
                    c.pick(&[-2, -1, 1, 2]),
                    0,
                    0,
                ],
                // What matters most comes more often
                5 | 23 => [5, c.between(1, STATES as i32), c.below(2), 0, 0],
                6 | 24 => [6, c.between(1, STATES as i32), c.below(2), 0, 0],
                11 => [11, c.between(1, 5), c.between(0, 18), 0, 0],
                14 => [14, c.between(1, ENEMIES as i32 + 1), 0, 0, 0],
                17 => [17, c.between(0, ITEMS as i32 + 1), c.below(8), 0, 0],
                18 => [18, c.between(1, SKILLS as i32), c.below(8), 0, 0],
                20 | 27 => [
                    20,
                    c.below(8),
                    c.pick(&[-1, 0, 1, 2]),
                    c.below(5),
                    c.below(16),
                ],
                21 => [
                    21,
                    c.below(8),
                    c.between(1, SKILLS as i32),
                    c.below(5),
                    c.below(16),
                ],
                22 => [22, c.below(8), c.below(2), 0, 0],
                25 => [
                    25,
                    c.between(0, CLASSES as i32 + 1),
                    c.between(1, 60),
                    c.below(3),
                    c.below(4),
                ],
                kind => [
                    kind,
                    c.between(-100, 600),
                    c.between(0, 10),
                    c.between(0, 10),
                    0,
                ],
            };
            let [kind, a, b, d, e] = values;
            [kind, c.below(8), a, b, d, e]
        })
        .collect()
}

const WEAPONS: [Weapon; 4] = [
    Weapon::All,
    Weapon::None,
    Weapon::Primary,
    Weapon::Secondary,
];

struct Trace {
    game: Game,
    out: String,
}

/// Numbers with commas
fn list<T: Into<i64> + Copy>(values: &[T]) -> String {
    let values = values.iter().map(|value| (*value).into().to_string());
    values.collect::<Vec<_>>().join(",")
}

fn id(number: i32) -> BattlerId {
    match number {
        0..=3 => BattlerId::Actor(number + 1),
        _ => BattlerId::Enemy(number as usize - 4),
    }
}

impl Trace {
    fn new(database: Database, engine: i32, seed: i32) -> Self {
        let mut game = game_with(database, map_with(vec![]));
        game.env.config.engine = engine;
        game.actors = Actors::new(&game.env);
        game.party.data.party = vec![1, 2, 3, 4];
        game.rand.seed(seed);
        output::take_messages();
        for id in 1..=4 {
            let member = TroopMember {
                id,
                enemy_id: id,
                x: 10 * id,
                y: 7 * id,
                ..Default::default()
            };
            let enemy = Enemy::new(&game.env, &mut game.rand, &member);
            game.battle.enemies.push(enemy);
        }
        game.env.is_battle_running = true;
        Self {
            game,
            out: String::new(),
        }
    }

    fn line(&mut self, text: std::fmt::Arguments) {
        writeln!(self.out, "{text}").unwrap();
    }

    /// Everything that a battler can be asked
    fn all_of(&mut self, number: i32) {
        let env = &self.game.env;
        let b = self.game.battler(id(number));
        let states = STATES as i32 + 1;
        let mut out = String::new();
        let max = [b.max_hp(env), b.max_sp(env)];
        let has_full = [b.has_full_hp(env), b.has_full_sp(env)].map(i32::from);
        writeln!(out, "max {} full {}", list(&max), list(&has_full)).unwrap();
        for weapon in WEAPONS {
            let values = [
                b.base_atk(env, weapon),
                b.base_def(env, weapon),
                b.base_spi(env, weapon),
                b.base_agi(env, weapon),
                b.atk(env, weapon),
                b.def(env, weapon),
                b.spi(env, weapon),
                b.agi(env, weapon),
                b.hit_chance(env, weapon),
                b.critical_hit_chance(env, weapon).to_bits() as i32,
                b.has_preemptive_attack(env, weapon).into(),
                b.number_of_attacks(env, weapon),
                b.has_attack_all(env, weapon).into(),
                b.attack_ignores_evasion(env, weapon).into(),
                b.calculate_weapon_sp_cost(env, weapon),
            ];
            writeln!(out, "weapon {}", list(&values)).unwrap();
        }
        let flags = [
            b.prevents_critical(env),
            b.has_physical_evasion_up(env),
            b.has_strong_defense(env),
            b.can_act(env),
            b.can_act_or_recoverable(env),
            b.evades_all_physical_attacks(env),
            b.has_reflect_state(env),
            b.is_dead(),
            b.is_immune_to_attribute_downshifts(env),
        ];
        let position = b.original_position(env);
        let values = [
            b.hit_chance_modifier_from_states(env),
            b.significant_state(env).map_or(0, |state| state.id),
            b.significant_restriction(env),
            b.battle_animation_id(env),
            position.0,
            position.1,
            b.flying_offset(env),
        ];
        writeln!(out, "is {} {}", list(&flags.map(i32::from)), list(&values)).unwrap();
        let chances: Vec<_> = (1..=states)
            .map(|id| b.state_probability(env, id))
            .collect();
        writeln!(out, "states {}", list(&chances)).unwrap();
        for id in 0..=ATTRIBUTES as i32 + 1 {
            let values = [
                b.base_attribute_rate(env, id),
                b.attribute_rate(env, id),
                b.attribute_rate_shift(id),
                b.can_shift_attribute_rate(env, id, 1),
                b.can_shift_attribute_rate(env, id, -1),
            ];
            writeln!(out, "attribute {}", list(&values)).unwrap();
        }
        let skills =
            |of: &dyn Fn(i32) -> i32| list(&(1..=SKILLS as i32).map(of).collect::<Vec<_>>());
        writeln!(
            out,
            "usable {}",
            skills(&|id| {
                let skill = b.can_use_skill(env, id);
                let is_usable = skill.is_some_and(|s| algo::is_skill_usable(&self.game, s, true));
                if env.is_battle_running {
                    assert_eq!(b.is_skill_usable(env, id), is_usable);
                }
                is_usable.into()
            })
        )
        .unwrap();
        writeln!(
            out,
            "costs {}",
            skills(&|id| b.calculate_skill_cost(env, id))
        )
        .unwrap();
        writeln!(
            out,
            "hp costs {}",
            skills(&|id| b.calculate_skill_hp_cost(env, id))
        )
        .unwrap();
        if let Battler::Actor(actor) = b {
            let slots = [1, 2, 3, 4, 5].map(|slot| actor.equipment_id(env, slot));
            let hits: Vec<_> = env.db.items[..8]
                .iter()
                .map(|item| algo::number_of_attacks(env, actor.data.id, item))
                .collect();
            let class = actor.class(env).map_or(0, |class| class.id);
            let level = [actor.level(), class, actor.exp()];
            let (slots, hits, level) = (list(&slots), list(&hits), list(&level));
            writeln!(out, "actor {slots} {hits} {level}").unwrap();
        }
        self.out += &out;
        self.warnings();
    }

    fn warnings(&mut self) {
        for message in output::take_messages() {
            for _ in 0..message.count {
                self.line(format_args!("log {}", message.text));
            }
        }
    }

    /// What a step can change
    fn state_of(&mut self, number: i32) {
        let b = self.game.battler(id(number));
        let d = b.data();
        let values = [
            b.id(),
            b.hp(),
            b.sp(),
            d.atk_modifier,
            d.def_modifier,
            d.spi_modifier,
            d.agi_modifier,
            d.atb_gauge(),
            d.battle_turn,
            d.last_battle_action,
            d.combo_command_id,
            d.battle_combo_times(),
            d.position.0,
            d.position.1,
            d.defending.into(),
            d.charged.into(),
            d.hidden.into(),
            d.direction_flipped.into(),
            d.frame_counter,
            d.shake.position,
            d.shake.time_left,
        ];
        let color = d.flash_color();
        let color = [color.red, color.green, color.blue, color.alpha];
        let (values, states) = (list(&values), list(&b.inflicted_states()));
        let color = list(&color.map(i64::from));
        self.line(format_args!(
            "battler {number} {values} states {states} flash {color}"
        ));
    }

    fn step(&mut self, step: Step) {
        let [kind, number, a, b, c, d] = step;
        let who = id(number);
        let game = &mut self.game;
        let actor_id = number % 4 + 1;
        let mut result = Vec::<i32>::new();
        let mut touched = number;
        let (mut battler, env) = game.battler_mut(who);
        match kind {
            0 => result.push(battler.change_hp(env, a, b % 2 == 0)),
            1 => result.push(battler.change_sp(env, a)),
            2 => result.extend([battler.set_hp(env, a), battler.set_sp(env, b)]),
            3 => {
                let get = battler.get();
                let (can, changed) = match a {
                    0 => (
                        get.can_change_atk_modifier(env, b),
                        battler.change_atk_modifier(env, b),
                    ),
                    1 => (
                        get.can_change_def_modifier(env, b),
                        battler.change_def_modifier(env, b),
                    ),
                    2 => (
                        get.can_change_spi_modifier(env, b),
                        battler.change_spi_modifier(env, b),
                    ),
                    _ => (
                        get.can_change_agi_modifier(env, b),
                        battler.change_agi_modifier(env, b),
                    ),
                };
                result.extend([can, changed]);
            }
            4 => result.push(battler.shift_attribute_rate(env, a, b)),
            5 => result.push(battler.add_state(env, a, b != 0).into()),
            6 => result.push(battler.remove_state(env, a, b != 0).into()),
            7 => battler.remove_battle_states(env),
            8 => battler.remove_all_states(env),
            9 => result.push(battler.apply_conditions(env)),
            10 => result = battler::battle_state_heal(game, who),
            11 => {
                touched = number % 4;
                let actor = game.actors.get_mut(actor_id).unwrap();
                result.extend(actor.set_equipment(&game.env, a, b));
            }
            12 => game.actors.get_mut(actor_id).unwrap().data.row = a & 1,
            13 => {
                battler.data().defending = a % 2 == 0;
                battler.data().charged = b % 2 == 0;
            }
            14 => {
                touched = number % 4 + 4;
                enemy::transform(game, number as usize % 4, a);
            }
            15 => {
                let mut battler = BattlerMut::of(&mut game.actors, &mut game.battle, who);
                battler.reset_battle(&mut game.rand);
            }
            16 => battler.kill(env),
            17 => result.push(battler::use_item(game, who, a, id(b)).into()),
            18 => {
                let db = game.env.db.clone();
                let skill = &db.skills[a as usize - 1];
                result.push(battler::use_skill(game, who, skill, id(b)).into());
            }
            19 => game.env.is_battle_running = a % 4 != 0,
            20..=22 => self.effects(step),
            25 => {
                touched = number % 4;
                let skills = [SkillMode::NoChange, SkillMode::Reset, SkillMode::Add][c as usize];
                let params = [
                    ParamMode::NoChange,
                    ParamMode::Half,
                    ParamMode::ResetLevel1,
                    ParamMode::Reset,
                ][d as usize];
                actors::change_class(game, actor_id, a, b, skills, params, None);
            }
            26 => {
                touched = number % 4;
                let actor = game.actors.get_mut(actor_id).unwrap();
                let parameter = Parameter::ALL[b as usize % 6];
                actor.set_base(&game.env, parameter, a);
                battler::update_battle(game, who);
                let data = game.battler_data_mut(who);
                data.shake_once(b, c, 5);
                data.flash([b * 3, c * 3, 31], 25, c);
                data.set_atb_gauge(a.wrapping_mul(1000));
                data.increment_atb_gauge(a);
                data.battle_turn = a;
                data.last_battle_action = b;
                (data.combo_command_id, data.combo_times) = (c, b);
                data.direction_flipped = b % 2 == 0;
                data.hidden = c % 2 == 0;
                data.position = (a, c);
            }
            _ => {}
        }
        let rng = self.game.rand.clone().next_u32();
        self.line(format_args!(
            "{} = {} {rng:08x}",
            list(&step),
            list(&result)
        ));
        self.state_of(touched);
        self.warnings();
    }

    fn effects(&mut self, [kind, number, a, b, cond, flags]: Step) {
        let Game {
            actors,
            battle,
            env,
            rand,
            ..
        } = &mut self.game;
        let (source, target) = (
            Battler::of(actors, battle, id(number)),
            Battler::of(actors, battle, id(a)),
        );
        let [critical, charged, bug, vary] = [1, 2, 4, 8].map(|flag| flags & flag != 0);
        let mut results = Vec::new();
        for vary in [false, vary] {
            let rand = vary.then_some(&mut *rand);
            results.push(match kind {
                20 => {
                    let blow = Blow {
                        weapon: WEAPONS[(b + 1) as usize],
                        is_critical_hit: critical,
                        is_charged: charged,
                    };
                    algo::calc_normal_attack_effect(env, rand, source, target, blow, cond, bug)
                }
                21 => {
                    let skill = &env.db.skills[b as usize - 1];
                    algo::calc_skill_effect_in_battle(
                        env, rand, source, target, skill, critical, cond, bug,
                    )
                }
                _ => {
                    let rand = rand.filter(|_| b != 0);
                    algo::calc_self_destruct_effect(env, rand, source, target)
                }
            });
        }
        let effect = results[0];
        results.push(algo::adjust_damage_for_defend(env, effect, target));
        match kind {
            20 => {
                let weapon = WEAPONS[(b + 1) as usize];
                results.extend([
                    algo::calc_normal_attack_to_hit(env, source, target, weapon, cond, bug),
                    algo::calc_critical_hit_chance(env, source, target, weapon, -1),
                ]);
            }
            21 => {
                let skill = &env.db.skills[b as usize - 1];
                let fixed = skill.easyrpg_critical_hit_chance;
                results.extend([
                    algo::calc_skill_to_hit(env, source, target, skill, cond, bug),
                    algo::calc_critical_hit_chance(env, source, target, Weapon::All, fixed),
                ]);
            }
            _ => {}
        }
        for offense in [false, true] {
            results.push(algo::is_row_adjusted(source, cond, offense, bug).into());
        }
        self.line(format_args!("effects {}", list(&results)));
    }
}

fn trace(seed: u64) -> String {
    let engines = [
        engine_type::RPG2K,
        engine_type::RPG2K3,
        engine_type::RPG2K3 | engine_type::MAJOR_UPDATED | engine_type::ENGLISH,
        engine_type::RPG2K | engine_type::MAJOR_UPDATED | engine_type::ENGLISH,
    ];
    let engine = engines[seed as usize % 4];
    let mut c = Choice(seed);
    let encoding = Encoding::for_name("1252").unwrap();
    let file = random_database(&mut c, engine & engine_type::RPG2K).write(encoding);
    let steps = random_steps(&mut c);
    let database = Database::read(&file, encoding).unwrap();
    let mut trace = Trace::new(database, engine, seed as i32);
    for (count, step) in steps.into_iter().enumerate() {
        if count % 10 == 0 {
            (0..8).for_each(|number| trace.all_of(number));
        }
        trace.step(step);
    }
    trace.out
}

/// The sum is that of the original, which got the same databases and steps.
#[test]
fn random_battlers() {
    let all: String = (0..60).map(trace).collect();
    assert_eq!(fnv1a(all.as_bytes()), 0xe836_06dc_a5a8_da24);
}
