//! The rules of battlers without a scene, after `tests/algo.cpp`, `attribute.cpp`,
//! `game_actor.cpp` and `game_enemy.cpp` of the original.

use std::rc::Rc;

use crate::engine::actors::{self, Actor, Actors, Parameter};
use crate::engine::algo::{self, Blow};
use crate::engine::algorithm::{Algorithm, Target};
use crate::engine::battler::{self, Battler, BattlerId, BattlerMut, MAX_ATB_GAUGE, Weapon};
use crate::engine::enemy::{self, Enemy};
use crate::engine::env::{Env, engine_type};
use crate::engine::game::Game;
use crate::engine::testing::{database, game_with, map_with};
use crate::gfx::color::Color;
use crate::lcf::{
    Attribute, BattlerAnimation, BattlerAnimationItemSkill, Class, Database, Item, Parameters,
    SaveActor, Skill, State, System, TroopMember,
};

const RPG2K: i32 = engine_type::RPG2K;
const RPG2K3: i32 = engine_type::RPG2K3;
const RPG2K3_E: i32 = engine_type::RPG2K3 | engine_type::ENGLISH;

const WEAPONS: [Weapon; 4] = [
    Weapon::All,
    Weapon::None,
    Weapon::Primary,
    Weapon::Secondary,
];

const NONE: i32 = System::BATTLE_CONDITION_NONE;
/// Without a condition, initiative, back, surround and pincers
const CONDITIONS: [i32; 5] = [
    NONE,
    System::BATTLE_CONDITION_INITIATIVE,
    System::BATTLE_CONDITION_BACK,
    System::BATTLE_CONDITION_SURROUND,
    System::BATTLE_CONDITION_PINCERS,
];

const FRONT: i32 = SaveActor::ROW_TYPE_FRONT;
const BACK: i32 = SaveActor::ROW_TYPE_BACK;

/// `Rand::LockGuard` of the highest and of the lowest number
const HIGH: i32 = i32::MAX;
const LOW: i32 = i32::MIN;

fn actor(id: i32) -> BattlerId {
    BattlerId::Actor(id)
}

fn enemy(index: usize) -> BattlerId {
    BattlerId::Enemy(index)
}

/// `InitEmptyDB`: 20 of everything
fn empty_database() -> Database {
    let mut parameters = Parameters::default();
    parameters.setup(99);
    let actor = |id| crate::lcf::Actor {
        id,
        initial_level: 1,
        final_level: 99,
        parameters: parameters.clone(),
        state_ranks: vec![2; 20],
        attribute_ranks: vec![2; 20],
        exp_base: 1,
        exp_inflation: 677,
        exp_correction: 40,
        ..Default::default()
    };
    let enemy = |id| crate::lcf::Enemy {
        id,
        state_ranks: vec![1; 20],
        attribute_ranks: vec![2; 20],
        ..Default::default()
    };
    let item = |id| Item {
        id,
        attribute_set: vec![false; 20],
        state_set: vec![false; 20],
        ..Default::default()
    };
    let skill = |id| Skill {
        id,
        attribute_effects: vec![false; 20],
        state_effects: vec![false; 20],
        ..Default::default()
    };
    let mut database = Database {
        actors: (1..=20).map(actor).collect(),
        enemies: (1..=20).map(enemy).collect(),
        items: (1..=20).map(item).collect(),
        skills: (1..=20).map(skill).collect(),
        attributes: (1..=20)
            .map(|id| Attribute {
                id,
                ..Default::default()
            })
            .collect(),
        states: (1..=20)
            .map(|id| State {
                id,
                ..Default::default()
            })
            .collect(),
        ..database()
    };
    let death = &mut database.states[0];
    death.priority = 100;
    death.restriction = State::RESTRICTION_DO_NOTHING;
    database
}

/// `MockBattle`: a battle of the actors 1 to 4 with the enemies 1 to 4
fn battle_with(engine: i32, change: impl FnOnce(&mut Database)) -> Game {
    let mut database = empty_database();
    change(&mut database);
    let mut game = game_with(database, map_with(vec![]));
    game.env.config.engine = engine;
    game.actors = Actors::new(&game.env);
    game.party.data.party = vec![1, 2, 3, 4];
    for id in 1..=4 {
        let member = TroopMember {
            id,
            enemy_id: id,
            ..Default::default()
        };
        let enemy = Enemy::new(&game.env, &mut game.rand, &member);
        game.battle.enemies.push(enemy);
    }
    game.env.is_battle_running = true;
    game
}

fn battle(engine: i32) -> Game {
    battle_with(engine, |_| {})
}

fn db(game: &mut Game) -> &mut Database {
    Rc::make_mut(&mut game.env.db)
}

/// `Setup`: HP, SP and the four values
fn setup(game: &mut Game, id: BattlerId, values: [i32; 6]) {
    let [hp, sp, atk, def, spi, agi] = values;
    match id {
        BattlerId::Actor(id) => {
            let actor = game.actors.get_mut(id).unwrap();
            for (parameter, value) in Parameter::ALL.into_iter().zip(values) {
                actor.set_base(&game.env, parameter, value);
            }
        }
        BattlerId::Enemy(index) => {
            let db = &mut db(game).enemies[index];
            (db.max_hp, db.max_sp, db.attack) = (hp, sp, atk);
            (db.defense, db.spirit, db.agility) = (def, spi, agi);
        }
    }
    let (mut battler, env) = game.battler_mut(id);
    battler.set_hp(env, hp);
    battler.set_sp(env, sp);
}

fn stats(game: &mut Game, id: BattlerId, atk: i32, def: i32, spi: i32) {
    setup(game, id, [1, 1, atk, def, spi, 1]);
}

fn equip(game: &mut Game, id: BattlerId, slot: i32, item_id: i32) {
    let BattlerId::Actor(id) = id else {
        panic!("an enemy has no equipment");
    };
    let actor = game.actors.get_mut(id).unwrap();
    actor.set_equipment(&game.env, slot, item_id);
}

fn set_row(game: &mut Game, id: i32, row: i32) {
    game.actors.get_mut(id).unwrap().data.row = row;
}

/// `MakeDBEquip`, with the values for attack, defense, spirit and agility
fn equipment(id: i32, kind: i32, [atk, def, spi, agi]: [i32; 4]) -> Item {
    Item {
        id,
        r#type: kind,
        atk_points1: atk,
        def_points1: def,
        spi_points1: spi,
        agi_points1: agi,
        hit: 100,
        critical_hit: 0,
        attribute_set: vec![false; 20],
        state_set: vec![false; 20],
        ..Default::default()
    }
}

fn set_equipment(database: &mut Database, item: Item) {
    let index = item.id as usize - 1;
    database.items[index] = item;
}

fn attribute(id: i32, kind: i32, rates: [i32; 5]) -> Attribute {
    let [a_rate, b_rate, c_rate, d_rate, e_rate] = rates;
    Attribute {
        id,
        r#type: kind,
        a_rate,
        b_rate,
        c_rate,
        d_rate,
        e_rate,
        ..Default::default()
    }
}

fn set_of(ids: &[usize]) -> Vec<bool> {
    let mut set = vec![false; 20];
    for id in ids {
        set[id - 1] = true;
    }
    set
}

#[test]
fn rows() {
    // Without a condition or with initiative, back, surround, pincers
    let table = [
        (FRONT, true, [true, false, true, false]),
        (FRONT, false, [false, true, true, false]),
        (BACK, true, [false, true, true, false]),
        (BACK, false, [true, false, true, false]),
    ];
    let mut game = battle(RPG2K3_E);
    let adjusted = |game: &Game, id, offense, bug| {
        let battler = game.battler(id);
        let [none, initiative, back, surround, pincers] =
            CONDITIONS.map(|cond| algo::is_row_adjusted(battler, cond, offense, bug));
        assert_eq!(none, initiative);
        [none, back, surround, pincers]
    };
    for (row, offense, expected) in table {
        set_row(&mut game, 1, row);
        for bug in [true, false] {
            assert_eq!(adjusted(&game, actor(1), offense, bug), expected);
        }
        if row == FRONT {
            assert_eq!(adjusted(&game, enemy(0), offense, true), expected);
            assert_eq!(adjusted(&game, enemy(0), offense, false), [false; 4]);
        }
    }
}

#[test]
fn variance() {
    let mut game = battle(RPG2K3_E);
    let vary = |game: &mut Game, lock: i32, base: i32, variance: i32| {
        game.rand.lock(lock);
        algo::variance_adjust_effect(&game.env, &mut game.rand, base, variance)
    };
    assert_eq!(vary(&mut game, HIGH, 100, 0), 100);
    for variance in 1..=10 {
        let range = 5 * variance;
        assert_eq!(vary(&mut game, HIGH, 100, variance), 100 + range);
        assert_eq!(vary(&mut game, LOW, 100, variance), 100 - range);
    }
    assert_eq!(vary(&mut game, HIGH, 1, 10), 2);
    assert_eq!(vary(&mut game, LOW, 1, 10), 1);
    assert_eq!(vary(&mut game, HIGH, -100, 0), -100);
    // Nothing only varies in the old versions
    assert_eq!(vary(&mut game, HIGH, 0, 1), 0);
    game.env.config.engine = RPG2K;
    assert_eq!(vary(&mut game, HIGH, 0, 0), 0);
    assert_eq!(vary(&mut game, HIGH, 0, 1), 1);
    assert_eq!(vary(&mut game, LOW, 0, 1), 0);
}

/// Skills with physical evasion for one enemy and for all; the others do not look at it: for
/// the source, an ally, the party, and one with another message.
fn agility_skills(database: &mut Database) {
    let scopes = [
        (Skill::SCOPE_ENEMY, 3),
        (Skill::SCOPE_ENEMIES, 3),
        (Skill::SCOPE_SELF, 3),
        (Skill::SCOPE_ALLY, 3),
        (Skill::SCOPE_PARTY, 3),
        (Skill::SCOPE_ENEMY, 0),
    ];
    for (skill, (scope, message)) in database.skills.iter_mut().zip(scopes) {
        skill.hit = 90;
        skill.scope = scope;
        skill.failure_message = message;
    }
}

fn agility(game: &mut Game, id: BattlerId, agi: i32) {
    setup(game, id, [1, 1, 1, 1, 1, agi]);
}

fn attack_to_hit(game: &Game, ids: (BattlerId, BattlerId), cond: i32, bug: bool) -> i32 {
    let (source, target) = (game.battler(ids.0), game.battler(ids.1));
    algo::calc_normal_attack_to_hit(&game.env, source, target, Weapon::All, cond, bug)
}

fn skill_to_hit(game: &Game, ids: (BattlerId, BattlerId), skill: usize) -> i32 {
    let (source, target) = (game.battler(ids.0), game.battler(ids.1));
    let skill = &game.env.db.skills[skill];
    algo::calc_skill_to_hit(&game.env, source, target, skill, NONE, false)
}

#[test]
fn agility_changes_the_chance_to_hit() {
    let ids = (actor(1), enemy(0));
    for (source, target, expected) in [
        (100, 100, 90),
        (100, 50, 92),
        (50, 100, 85),
        (10, 1, 94),
        (10, 0, 94),
        (0, 1, 90),
    ] {
        let mut game = battle_with(RPG2K3_E, agility_skills);
        agility(&mut game, ids.0, source);
        agility(&mut game, ids.1, target);
        assert_eq!(attack_to_hit(&game, ids, NONE, true), expected);
        assert_eq!(
            [0, 1, 2, 3, 4, 5].map(|skill| skill_to_hit(&game, ids, skill)),
            [expected, expected, 90, 90, 90, 90]
        );
    }
}

#[test]
fn states_change_the_chance_to_hit() {
    let ids = (actor(1), enemy(0));
    for (blind, base) in [(false, 90), (true, 45)] {
        // The target cannot act, avoids attacks, or both. Skills do not look at the latter,
        // as in RPG_RT
        for (states, attack, skill) in [
            (&[][..], base, base),
            (&[2], 100, 100),
            (&[3], 0, base),
            (&[2, 3], 0, 100),
        ] {
            let mut game = battle_with(RPG2K3_E, |database| {
                agility_skills(database);
                database.states[1].restriction = State::RESTRICTION_DO_NOTHING;
                database.states[2].avoid_attacks = true;
                database.states[3].reduce_hit_ratio = 50;
            });
            agility(&mut game, ids.0, 100);
            agility(&mut game, ids.1, 100);
            if blind {
                let (mut source, env) = game.battler_mut(ids.0);
                source.add_state(env, 4, true);
            }
            for state_id in states {
                let (mut target, env) = game.battler_mut(ids.1);
                target.add_state(env, *state_id, true);
            }
            assert_eq!(attack_to_hit(&game, ids, NONE, true), attack);
            assert_eq!(skill_to_hit(&game, ids, 0), skill);
        }
    }
}

/// The chances without a condition, for back, surround and pincers, and for back and surround
/// without the bug
fn rates(game: &Game, ids: (BattlerId, BattlerId)) -> [i32; 6] {
    let [with_bug, without] =
        [true, false].map(|bug| CONDITIONS.map(|cond| attack_to_hit(game, ids, cond, bug)));
    let [none, initiative, back, surround, pincers] = with_bug;
    assert_eq!(
        [none, initiative, pincers],
        [without[0], without[1], without[4]]
    );
    assert_eq!(none, initiative);
    [none, back, surround, pincers, without[2], without[3]]
}

#[test]
fn rows_and_armor_change_the_chance_to_hit() {
    let front = [90, 65, 65, 90, 65, 65];
    let back = [65, 90, 65, 90, 90, 65];
    let nothing = [90; 6];
    for (engine, row, expected) in [
        (RPG2K3, FRONT, front),
        (RPG2K3, BACK, back),
        (RPG2K, FRONT, nothing),
        (RPG2K, BACK, nothing),
    ] {
        let mut game = battle_with(engine, |database| {
            agility_skills(database);
            database.items[0].r#type = Item::TYPE_ARMOR;
            database.items[0].raise_evasion = true;
        });
        for id in [actor(2), actor(3), enemy(2)] {
            agility(&mut game, id, 100);
        }
        set_row(&mut game, 3, row);
        let ids = (actor(2), actor(3));
        assert_eq!(rates(&game, ids), expected);
        assert_eq!(skill_to_hit(&game, ids, 0), 90);
        equip(&mut game, actor(3), 3, 1);
        assert!(game.battler(actor(3)).has_physical_evasion_up(&game.env));
        assert_eq!(rates(&game, ids), expected.map(|rate| rate - 25));
        assert_eq!(skill_to_hit(&game, ids, 0), 65);

        let ids = (actor(2), enemy(2));
        let with_bug = [90, 65, 65, 90, 90, 90];
        let expected = if engine == RPG2K { nothing } else { with_bug };
        assert_eq!(rates(&game, ids), expected);
        assert_eq!(skill_to_hit(&game, ids, 0), 90);
    }
}

#[test]
fn skills_can_look_at_rows_and_at_evasion() {
    let mut game = battle_with(RPG2K3, |database| {
        agility_skills(database);
        database.skills[0].easyrpg_affected_by_row_modifiers = true;
        database.skills[1].easyrpg_affected_by_evade_all_physical_attacks = true;
        database.states[2].avoid_attacks = true;
        database.skills[6].hit = -1;
        database.enemies[0].easyrpg_hit = 55;
    });
    agility(&mut game, actor(1), 100);
    agility(&mut game, enemy(0), 100);
    let to_hit = |game: &Game, skill: usize, cond, bug| {
        let (source, target) = (game.battler(actor(1)), game.battler(enemy(0)));
        let skill = &game.env.db.skills[skill];
        algo::calc_skill_to_hit(&game.env, source, target, skill, cond, bug)
    };
    let back = System::BATTLE_CONDITION_BACK;
    assert_eq!(to_hit(&game, 0, back, true), 65);
    assert_eq!(to_hit(&game, 0, back, false), 90);
    assert_eq!(to_hit(&game, 1, back, true), 90);
    let (mut target, env) = game.battler_mut(enemy(0));
    target.add_state(env, 3, true);
    assert_eq!(to_hit(&game, 0, NONE, false), 90);
    assert_eq!(to_hit(&game, 1, NONE, false), 0);
    // -1 stands for the chance of the source
    assert_eq!(skill_to_hit(&game, (actor(1), enemy(0)), 6), 90);
    assert_eq!(skill_to_hit(&game, (enemy(0), actor(1)), 6), 55);
}

#[test]
fn weapons_change_the_chance_to_hit() {
    let mut game = battle_with(RPG2K3, |database| {
        for (id, agi) in [(1, 0), (2, 50)] {
            set_equipment(
                database,
                Item {
                    hit: 90,
                    ignore_evasion: id == 1,
                    ..equipment(id, Item::TYPE_WEAPON, [0, 0, 0, agi])
                },
            );
        }
    });
    let ids = (actor(2), enemy(1));
    agility(&mut game, ids.0, 100);
    agility(&mut game, ids.1, 200);
    equip(&mut game, ids.0, 1, 1);
    equip(&mut game, ids.0, 2, 2);
    let (env, source, target) = (&game.env, game.battler(ids.0), game.battler(ids.1));
    let found = WEAPONS.map(|weapon| {
        (
            source.agi(env, weapon),
            source.attack_ignores_evasion(env, weapon),
            algo::calc_normal_attack_to_hit(env, source, target, weapon, NONE, true),
        )
    });
    let expected = [(150, true, 90), (100, false, 85), (100, true, 90)];
    assert_eq!(found[..3], expected);
    assert_eq!(found[3], (150, false, 88));
    assert_eq!(skill_to_hit(&game, ids, 0), 100);
}

#[test]
fn critical_hits() {
    let mut game = battle_with(RPG2K3, |database| {
        for enemy in &mut database.enemies[..2] {
            enemy.critical_hit = true;
            enemy.critical_hit_chance = 30;
        }
        let (weapon, armor) = (Item::TYPE_WEAPON, Item::TYPE_ARMOR);
        for (id, kind, critical_hit) in [(1, weapon, 50), (2, weapon, 80), (3, armor, 0)] {
            set_equipment(
                database,
                Item {
                    critical_hit,
                    prevent_critical: id == 3,
                    ..equipment(id, kind, [1; 4])
                },
            );
        }
    });
    let chances = |game: &Game, source, target| {
        let (source, target) = (game.battler(source), game.battler(target));
        assert!(source.critical_hit_chance(&game.env, Weapon::All) > 0.0);
        WEAPONS.map(|weapon| algo::calc_critical_hit_chance(&game.env, source, target, weapon, -1))
    };
    assert_eq!(chances(&game, actor(1), actor(2)), [0; 4]);
    assert_eq!(chances(&game, enemy(0), enemy(1)), [0; 4]);
    assert_eq!(chances(&game, actor(1), enemy(0)), [3; 4]);
    assert_eq!(chances(&game, enemy(0), actor(1)), [3; 4]);
    equip(&mut game, actor(1), 1, 1);
    equip(&mut game, actor(1), 2, 2);
    assert_eq!(chances(&game, actor(1), enemy(0)), [83, 3, 53, 83]);
    equip(&mut game, actor(1), 3, 3);
    assert_eq!(chances(&game, enemy(0), actor(1)), [0; 4]);

    let fixed = |source, target, chance| {
        let (source, target) = (game.battler(source), game.battler(target));
        algo::calc_critical_hit_chance(&game.env, source, target, Weapon::All, chance)
    };
    assert_eq!(fixed(actor(1), enemy(0), 44), 44);
    assert_eq!(fixed(actor(1), actor(2), 44), 0);
    assert_eq!(fixed(enemy(0), actor(1), 44), 0);
}

/// One of 0 blows is critical: that is infinity, and the original makes a very small number of
/// it.
#[test]
fn a_critical_hit_of_zero_never_comes() {
    let game = battle_with(RPG2K3, |database| {
        database.enemies[0].critical_hit = true;
        database.enemies[0].critical_hit_chance = 0;
    });
    let (source, target) = (game.battler(enemy(0)), game.battler(actor(1)));
    let all = Weapon::All;
    assert_eq!(source.critical_hit_chance(&game.env, all), f32::INFINITY);
    let chance = algo::calc_critical_hit_chance(&game.env, source, target, all, -1);
    assert_eq!(chance, i32::MIN);
}

#[test]
fn defending() {
    for (strong, expected) in [(false, 50), (true, 25)] {
        let mut game = battle(RPG2K3_E);
        game.actors.get_mut(1).unwrap().data.super_guard = strong;
        db(&mut game).enemies[0].easyrpg_super_guard = strong;
        for id in [actor(1), enemy(0)] {
            let damage =
                |game: &Game| algo::adjust_damage_for_defend(&game.env, 100, game.battler(id));
            assert_eq!(damage(&game), 100);
            game.battler_data_mut(id).defending = true;
            assert_eq!(damage(&game), expected);
        }
    }
}

#[test]
fn self_destruction() {
    let mut game = battle(RPG2K3_E);
    let (source, target) = (enemy(1), actor(2));
    stats(&mut game, target, 0, 100, 0);
    for (atk, expected) in [(100, 50), (200, 150), (1, 0), (150, 100)] {
        stats(&mut game, source, atk, 0, 0);
        let (source, target) = (game.battler(source), game.battler(target));
        let effect = algo::calc_self_destruct_effect(&game.env, None, source, target);
        assert_eq!(effect, expected);
    }
    for (lock, expected) in [(HIGH, 120), (LOW, 80)] {
        game.rand.lock(lock);
        let (env, rand) = (&game.env, Some(&mut game.rand));
        let source = Battler::of(&game.actors, &game.battle, source);
        let target = Battler::of(&game.actors, &game.battle, target);
        let effect = algo::calc_self_destruct_effect(env, rand, source, target);
        assert_eq!(effect, expected);
    }
}

/// `CalcSkillEffect` between the actors 1 and 2
fn skill_effect(game: &mut Game, skill: &Skill, vary: bool) -> i32 {
    let source = Battler::of(&game.actors, &game.battle, actor(1));
    let target = Battler::of(&game.actors, &game.battle, actor(2));
    let rand = vary.then_some(&mut game.rand);
    let env = &game.env;
    algo::calc_skill_effect_in_battle(env, rand, source, target, skill, false, NONE, false)
}

#[test]
fn skills() {
    let strong = [(100, 0, 120), (0, 100, 90)];
    let weak = [(10, 0, 10), (0, 100, 100)];
    // Power, physical and magical rate, damage, and what the target gets without its defense
    for (values, [power, physical_rate, magical_rate], damage, full) in [
        (strong, [10, 10, 10], 54, 90),
        (strong, [0, 10, 10], 44, 80),
        (strong, [10, 0, 10], 29, 40),
        (strong, [10, 10, 0], 35, 60),
        (strong, [0, 0, 0], 0, 0),
        (weak, [0, 10, 10], 0, 7),
    ] {
        let mut game = battle(RPG2K3_E);
        db(&mut game).attributes[0] = attribute(1, Attribute::TYPE_MAGICAL, [200; 5]);
        for (id, (atk, def, spi)) in (1..).zip(values) {
            stats(&mut game, actor(id), atk, def, spi);
        }
        for scope in Skill::SCOPE_ENEMY..=Skill::SCOPE_PARTY {
            for ignore_defense in [false, true] {
                for factor in [1, 2] {
                    let skill = Skill {
                        scope,
                        power,
                        physical_rate,
                        magical_rate,
                        ignore_defense,
                        attribute_effects: set_of(&[1][..factor - 1]),
                        ..Default::default()
                    };
                    let is_defended = algo::skill_targets_enemies(&skill) && !ignore_defense;
                    let expected = if is_defended { damage } else { full };
                    let effect = skill_effect(&mut game, &skill, false);
                    assert_eq!(effect, expected * factor as i32);
                }
            }
        }
    }
}

#[test]
fn skills_vary() {
    let mut game = battle(RPG2K3_E);
    stats(&mut game, actor(1), 100, 0, 120);
    stats(&mut game, actor(2), 0, 100, 90);
    for (variance, damage, healing) in [
        (0, [54, 54], [90, 90]),
        (1, [52, 57], [86, 95]),
        (2, [49, 59], [81, 99]),
        (10, [27, 81], [45, 135]),
    ] {
        for (scope, expected) in [(Skill::SCOPE_ENEMY, damage), (Skill::SCOPE_ALLY, healing)] {
            let skill = Skill {
                scope,
                power: 10,
                physical_rate: 10,
                magical_rate: 10,
                variance,
                ..Default::default()
            };
            let effects = [LOW, HIGH].map(|lock| {
                game.rand.lock(lock);
                skill_effect(&mut game, &skill, true)
            });
            assert_eq!(effects, expected);
        }
    }
}

fn blow(weapon: Weapon, is_critical_hit: bool, is_charged: bool) -> Blow {
    Blow {
        weapon,
        is_critical_hit,
        is_charged,
    }
}

fn attack(game: &Game, ids: (BattlerId, BattlerId), blow: Blow, cond: i32, bug: bool) -> i32 {
    let (source, target) = (game.battler(ids.0), game.battler(ids.1));
    algo::calc_normal_attack_effect(&game.env, None, source, target, blow, cond, bug)
}

#[test]
fn enemies_attack_each_other() {
    for engine in [RPG2K | engine_type::ENGLISH, RPG2K3_E] {
        let mut game = battle(engine);
        let ids = (enemy(0), enemy(1));
        stats(&mut game, ids.0, 120, 0, 0);
        stats(&mut game, ids.1, 0, 90, 0);
        assert_eq!(game.battler(ids.0).atk(&game.env, Weapon::All), 120);
        assert_eq!(game.battler(ids.1).def(&game.env, Weapon::All), 90);
        for weapon in WEAPONS {
            for cond in CONDITIONS {
                for (critical, charged, factor) in [
                    (false, false, 1),
                    (true, false, 3),
                    (false, true, 2),
                    (true, true, 3),
                ] {
                    let adjusted = engine != RPG2K | engine_type::ENGLISH
                        && [
                            System::BATTLE_CONDITION_BACK,
                            System::BATTLE_CONDITION_SURROUND,
                        ]
                        .contains(&cond);
                    let with_bug = if adjusted { 75 * 38 / 100 } else { 38 };
                    let blow = blow(weapon, critical, charged);
                    assert_eq!(attack(&game, ids, blow, cond, true), with_bug * factor);
                    assert_eq!(attack(&game, ids, blow, cond, false), 38 * factor);
                }
            }
        }
        for (atk, def, expected) in [(0, 100, 0), (9999, 0, 4999)] {
            stats(&mut game, ids.0, atk, 0, 0);
            stats(&mut game, ids.1, 0, def, 0);
            let blow = blow(Weapon::All, false, false);
            assert_eq!(attack(&game, ids, blow, NONE, true), expected);
        }
    }
}

/// The damage without a condition, for back, surround and pincers, and for back and surround
/// without the bug
fn damages(game: &Game, ids: (BattlerId, BattlerId)) -> [i32; 6] {
    let blow = blow(Weapon::All, false, false);
    let [with_bug, without] =
        [true, false].map(|bug| CONDITIONS.map(|cond| attack(game, ids, blow, cond, bug)));
    let [none, initiative, back, surround, pincers] = with_bug;
    assert_eq!(
        [none, initiative, pincers],
        [without[0], without[1], without[4]]
    );
    assert_eq!(none, initiative);
    [none, back, surround, pincers, without[2], without[3]]
}

#[test]
fn rows_change_the_damage() {
    use BattlerId as B;
    for engine in [RPG2K | engine_type::ENGLISH, RPG2K3_E] {
        for (source, target, rows, expected) in [
            (
                B::Actor(1),
                B::Enemy(0),
                [FRONT, FRONT],
                [47, 28, 35, 38, 38, 47],
            ),
            (
                B::Actor(1),
                B::Enemy(0),
                [BACK, FRONT],
                [38, 35, 35, 38, 47, 47],
            ),
            (
                B::Actor(1),
                B::Actor(2),
                [FRONT, FRONT],
                [47, 28, 35, 38, 28, 35],
            ),
            (
                B::Actor(1),
                B::Actor(2),
                [FRONT, BACK],
                [35, 38, 35, 38, 38, 35],
            ),
            (
                B::Actor(1),
                B::Actor(2),
                [BACK, FRONT],
                [38, 35, 35, 38, 35, 35],
            ),
            (
                B::Actor(1),
                B::Actor(2),
                [BACK, BACK],
                [28, 47, 35, 38, 47, 35],
            ),
            (
                B::Enemy(0),
                B::Actor(2),
                [FRONT, FRONT],
                [38, 28, 28, 38, 28, 28],
            ),
            (
                B::Enemy(0),
                B::Actor(2),
                [FRONT, BACK],
                [28, 38, 28, 38, 38, 28],
            ),
        ] {
            let mut game = battle(engine);
            stats(&mut game, source, 120, 0, 0);
            stats(&mut game, target, 0, 90, 0);
            set_row(&mut game, 1, rows[0]);
            set_row(&mut game, 2, rows[1]);
            let has_rows = engine == RPG2K3_E;
            let expected = if has_rows { expected } else { [38; 6] };
            assert_eq!(damages(&game, (source, target)), expected);
        }
    }
}

#[test]
fn two_weapons() {
    for (engine, expected) in [
        (RPG2K | engine_type::ENGLISH, [96, 38, 48, 76]),
        (RPG2K3_E, [120, 47, 60, 94]),
    ] {
        let mut game = battle_with(engine, |database| {
            database.attributes[0] = attribute(1, Attribute::TYPE_PHYSICAL, [200; 5]);
            set_equipment(database, equipment(1, Item::TYPE_WEAPON, [20, 0, 0, 0]));
            set_equipment(
                database,
                Item {
                    attribute_set: set_of(&[1]),
                    ..equipment(2, Item::TYPE_WEAPON, [0; 4])
                },
            );
        });
        let ids = (actor(1), enemy(0));
        stats(&mut game, ids.0, 120, 0, 0);
        stats(&mut game, ids.1, 0, 90, 0);
        equip(&mut game, ids.0, 1, 1);
        equip(&mut game, ids.0, 2, 2);
        assert_eq!(game.battler(ids.0).atk(&game.env, Weapon::All), 140);
        let found =
            WEAPONS.map(|weapon| attack(&game, ids, blow(weapon, false, false), NONE, true));
        assert_eq!(found, expected);
    }
}

#[test]
fn attacks_vary() {
    let mut game = battle(RPG2K3_E);
    stats(&mut game, enemy(0), 120, 0, 0);
    stats(&mut game, enemy(1), 0, 90, 0);
    for (lock, expected) in [(HIGH, 46), (LOW, 31)] {
        game.rand.lock(lock);
        let source = Battler::of(&game.actors, &game.battle, enemy(0));
        let target = Battler::of(&game.actors, &game.battle, enemy(1));
        let (env, rand) = (&game.env, Some(&mut game.rand));
        let blow = blow(Weapon::All, false, false);
        let damage = algo::calc_normal_attack_effect(env, rand, source, target, blow, NONE, false);
        assert_eq!(damage, expected);
    }
}

#[test]
fn costs_of_skills() {
    let game = battle(RPG2K3_E);
    let cost = |skill: &Skill| {
        [false, true].map(|half| algo::calc_skill_cost(&game.env, skill, 100, half))
    };
    let fixed = |sp_cost| Skill {
        sp_cost,
        ..Default::default()
    };
    let percent = |sp_percent| Skill {
        sp_percent,
        sp_type: Skill::SP_TYPE_PERCENT,
        ..Default::default()
    };
    assert_eq!(cost(&fixed(9)), [9, 5]);
    assert_eq!(cost(&fixed(10)), [10, 5]);
    assert_eq!(cost(&percent(49)), [49, 24]);
    assert_eq!(cost(&percent(50)), [50, 25]);
}

#[test]
fn kinds_of_skills() {
    let of = |r#type, scope| Skill {
        r#type,
        scope,
        ..Default::default()
    };
    let targets = (0..5).map(|scope| algo::skill_targets_enemies(&of(0, scope)));
    assert!(targets.eq([true, true, false, false, false]));
    let normal = (0..6).map(|kind| algo::is_normal_or_subskill(&of(kind, 0)));
    assert!(normal.eq([true, false, false, false, true, true]));
}

/// What 100 becomes with these attributes of the skill and ranks of actor 1
fn with_attributes(
    engine: i32,
    attributes: &[(i32, [i32; 5])],
    ranks: &[u8],
    sets: &[&[usize]],
) -> i32 {
    let game = battle_with(engine, |database| {
        for (id, (kind, rates)) in (1..).zip(attributes) {
            database.attributes[id as usize - 1] = attribute(id, *kind, *rates);
        }
        database.actors[0].attribute_ranks[..ranks.len()].copy_from_slice(ranks);
    });
    let sets: Vec<_> = sets.iter().map(|ids| set_of(ids)).collect();
    let sets: Vec<_> = sets.iter().map(|set| &set[..]).collect();
    algo::apply_attribute_multiplier(&game.env, 100, game.battler(actor(1)), &sets)
}

#[test]
fn attributes() {
    let (physical, magical) = (Attribute::TYPE_PHYSICAL, Attribute::TYPE_MAGICAL);
    let rates = [-100, 200, 100, 50, 0];
    for sets in 0..3 {
        let sets = vec![&[][..]; sets];
        assert_eq!(with_attributes(RPG2K3_E, &[], &[], &sets), 100);
    }
    for kind in [physical, magical] {
        for (rank, expected) in (0..).zip(rates) {
            let found = with_attributes(RPG2K3_E, &[(kind, rates)], &[rank], &[&[1]]);
            assert_eq!(found, expected);
        }
        // The highest one counts, also of several sets
        let all = [(kind, rates); 5];
        let of = |ranks: &[u8], sets: &[&[usize]]| with_attributes(RPG2K3_E, &all, ranks, sets);
        assert_eq!(of(&[0, 1, 2, 3, 4], &[&[1, 2, 3, 4, 5]]), 200);
        assert_eq!(of(&[0, 1, 2, 3, 4], &[&[1, 3], &[2, 4]]), 200);
        assert_eq!(of(&[0, 4], &[&[1, 2]]), 0);
        assert_eq!(of(&[2, 2, 0], &[&[3]]), -100);
    }
}

#[test]
fn physical_and_magical_attributes_together() {
    let (physical, magical) = (Attribute::TYPE_PHYSICAL, Attribute::TYPE_MAGICAL);
    let both = |engine, rates, ranks: [u8; 2]| {
        let attributes = [(physical, rates), (magical, rates)];
        with_attributes(engine, &attributes, &ranks, &[&[1, 2]])
    };
    let rates = [-100, 200, 100, 50, 0];
    for (ranks, expected) in [
        ([2, 2], 100),
        ([1, 2], 200),
        ([3, 2], 50),
        ([3, 4], 0),
        ([1, 3], 100),
    ] {
        assert_eq!(both(RPG2K3_E, rates, ranks), expected);
    }
    // 2000 does not know negative ones
    let rates = [-100, -50, 100, 50, 0];
    for (ranks, rpg2k3, rpg2k) in [([0, 1], -50, 100), ([0, 3], 50, 50), ([0, 4], 0, 0)] {
        assert_eq!(both(RPG2K3, rates, ranks), rpg2k3);
        assert_eq!(both(RPG2K, rates, ranks), rpg2k);
    }
}

#[test]
fn attributes_of_weapons() {
    let make = || {
        battle_with(RPG2K, |database| {
            database.attributes[0] = attribute(1, Attribute::TYPE_PHYSICAL, [300; 5]);
            database.attributes[1] = attribute(2, Attribute::TYPE_PHYSICAL, [200; 5]);
            for (id, kind, set) in [
                (1, Item::TYPE_WEAPON, &[1][..]),
                (2, Item::TYPE_WEAPON, &[2]),
                (3, Item::TYPE_WEAPON, &[]),
                (4, Item::TYPE_SHIELD, &[1]),
            ] {
                set_equipment(
                    database,
                    Item {
                        attribute_set: set_of(set),
                        ..equipment(id, kind, [1; 4])
                    },
                );
            }
            database.actors[1].two_weapon = true;
        })
    };
    let effects = |game: &Game, source| {
        let (source, target) = (game.battler(source), game.battler(actor(1)));
        WEAPONS.map(|weapon| {
            let env = &game.env;
            algo::apply_attribute_normal_attack_multiplier(env, 100, source, target, weapon)
        })
    };
    for (equipped, expected) in [
        (&[][..], [100; 4]),
        (&[(1, 1)], [300, 100, 300, 100]),
        (&[(2, 2)], [200, 100, 100, 200]),
        (&[(1, 1), (2, 2)], [300, 100, 300, 200]),
        (&[(2, 4)], [100; 4]),
    ] {
        let mut game = make();
        for (slot, item_id) in equipped {
            equip(&mut game, actor(2), *slot, *item_id);
        }
        assert_eq!(effects(&game, actor(2)), expected);
    }
    // Bare hands and enemies can have some, too
    let mut game = make();
    db(&mut game).actors[1].easyrpg_unarmed_attribute_set = set_of(&[2]);
    db(&mut game).enemies[0].easyrpg_attribute_set = set_of(&[1]);
    assert_eq!(effects(&game, actor(2)), [200; 4]);
    assert_eq!(effects(&game, enemy(0)), [300; 4]);
    equip(&mut game, actor(2), 1, 3);
    assert_eq!(effects(&game, actor(2)), [100; 4]);
}

/// Actor 1 has these values at level 1.
fn actor_with(database: &mut Database, values: [i16; 6]) {
    let actor = &mut database.actors[0];
    let p = &mut actor.parameters;
    let curves = [
        &mut p.maxhp,
        &mut p.maxsp,
        &mut p.attack,
        &mut p.defense,
        &mut p.spirit,
        &mut p.agility,
    ];
    for (curve, value) in curves.into_iter().zip(values) {
        curve[0] = value;
    }
}

fn base_values(battler: Battler, env: &Env, weapon: Weapon) -> [i32; 4] {
    [
        battler.base_atk(env, weapon),
        battler.base_def(env, weapon),
        battler.base_spi(env, weapon),
        battler.base_agi(env, weapon),
    ]
}

fn battle_values(battler: Battler, env: &Env, weapon: Weapon) -> [i32; 4] {
    [
        battler.atk(env, weapon),
        battler.def(env, weapon),
        battler.spi(env, weapon),
        battler.agi(env, weapon),
    ]
}

#[test]
fn a_new_actor() {
    let game = battle_with(RPG2K3_E, |database| {
        actor_with(database, [100, 10, 11, 12, 13, 14]);
        database.actors[0].critical_hit = true;
        database.actors[0].critical_hit_chance = 30;
        (database.actors[0].battle_x, database.actors[0].battle_y) = (200, 111);
    });
    let (env, battler) = (&game.env, game.battler(actor(1)));
    let Battler::Actor(data) = battler else {
        unreachable!();
    };
    assert_eq!((battler.id(), battler.side() as i32), (1, 0));
    assert_eq!((data.level(), data.max_level(env)), (1, 99));
    assert_eq!((data.exp(), data.next_exp(env, 1)), (0, 718));
    assert_eq!((battler.hp(), battler.sp()), (100, 10));
    assert!(battler.has_full_hp(env) && battler.has_full_sp(env));
    for weapon in WEAPONS {
        assert_eq!(base_values(battler, env, weapon), [11, 12, 13, 14]);
        assert_eq!(battle_values(battler, env, weapon), [11, 12, 13, 14]);
        assert!(!battler.has_preemptive_attack(env, weapon));
        assert_eq!(battler.number_of_attacks(env, weapon), 1);
        assert!(!battler.has_attack_all(env, weapon));
        assert!(!battler.attack_ignores_evasion(env, weapon));
        assert_eq!(battler.hit_chance(env, weapon), 90);
        assert_eq!(battler.critical_hit_chance(env, weapon), 1.0 / 30.0);
        assert_eq!(battler.calculate_weapon_sp_cost(env, weapon), 0);
    }
    assert!(!battler.prevents_critical(env) && !battler.has_physical_evasion_up(env));
    assert!(!battler.has_strong_defense(env) && !data.has_half_sp_cost(env));
    assert!(data.weapon(env).is_none() && data.second_weapon(env).is_none());
    assert!(!data.is_equipment_fixed(env, true) && data.is_controllable(env));
    assert_eq!(battler.data().position, (200, 111));
    assert_eq!(battler.original_position(env), (200, 111));
}

#[test]
fn limits_of_battle_values() {
    for engine in [RPG2K, RPG2K3] {
        let mut game = battle(engine);
        for id in [actor(1), enemy(0)] {
            for (modifier, expected) in [(999_999, 9999), (-999_999, 1)] {
                let data = game.battler_data_mut(id);
                data.atk_modifier = modifier;
                data.def_modifier = modifier;
                data.spi_modifier = modifier;
                data.agi_modifier = modifier;
                let values = battle_values(game.battler(id), &game.env, Weapon::All);
                assert_eq!(values, [expected; 4]);
            }
        }
    }
}

#[test]
fn modifiers_do_not_change_the_base() {
    let mut game = battle(RPG2K3_E);
    setup(&mut game, actor(1), [501, 502, 503, 504, 505, 506]);
    let data = game.battler_data_mut(actor(1));
    (data.atk_modifier, data.def_modifier) = (10, 20);
    (data.spi_modifier, data.agi_modifier) = (30, 40);
    let (env, battler) = (&game.env, game.battler(actor(1)));
    for weapon in WEAPONS {
        assert_eq!(base_values(battler, env, weapon), [503, 504, 505, 506]);
        assert_eq!(battle_values(battler, env, weapon), [513, 524, 535, 546]);
    }
}

/// Everything that depends on the equipment, for a weapon
fn check_weapons(actor: &Actor, env: &Env, weapon: Weapon) {
    let battler = Battler::Actor(actor);
    let items: Vec<Option<&Item>> = (1..=5).map(|slot| actor.equipment(env, slot)).collect();
    let is_weapon = |item: &&Item| item.r#type == Item::TYPE_WEAPON;
    let counts = |slot: usize| match weapon {
        Weapon::All => true,
        Weapon::None => false,
        Weapon::Primary => slot == 0,
        Weapon::Secondary => slot == 1,
    };
    let (mut weapons, mut armor) = (Vec::new(), Vec::new());
    for (slot, item) in items.into_iter().enumerate() {
        match item {
            Some(item) if !is_weapon(&item) => armor.push(item),
            Some(item) if counts(slot) => weapons.push(item),
            _ => {}
        }
    }
    let mut sums = [11, 12, 13, 14];
    for item in weapons.iter().chain(&armor) {
        sums[0] += item.atk_points1;
        sums[1] += item.def_points1;
        sums[2] += item.spi_points1;
        sums[3] += item.agi_points1;
    }
    assert_eq!(base_values(battler, env, weapon), sums);
    assert_eq!(battle_values(battler, env, weapon), sums);
    let any = |has: fn(&Item) -> bool| weapons.iter().any(|item| has(item));
    assert_eq!(
        battler.has_preemptive_attack(env, weapon),
        any(|item| item.preemptive)
    );
    let attacks = 1 + i32::from(any(|item| item.dual_attack));
    assert_eq!(battler.number_of_attacks(env, weapon), attacks);
    assert_eq!(
        battler.has_attack_all(env, weapon),
        any(|item| item.attack_all)
    );
    let ignores = any(|item| item.ignore_evasion);
    assert_eq!(battler.attack_ignores_evasion(env, weapon), ignores);
    let hit = weapons.iter().map(|item| item.hit).max();
    assert_eq!(battler.hit_chance(env, weapon), hit.unwrap_or(90));
    let critical = weapons.iter().map(|item| item.critical_hit).max();
    let critical = critical.unwrap_or(0) as f32 / 100.0;
    assert_eq!(
        battler.critical_hit_chance(env, weapon),
        1.0 / 30.0 + critical
    );
    let any = |has: fn(&Item) -> bool| armor.iter().any(|item| has(item));
    assert_eq!(
        battler.prevents_critical(env),
        any(|item| item.prevent_critical)
    );
    assert_eq!(
        battler.has_physical_evasion_up(env),
        any(|item| item.raise_evasion)
    );
    assert_eq!(actor.has_half_sp_cost(env), any(|item| item.half_sp_cost));
    let is_protected = any(|item| item.no_terrain_damage);
    assert_eq!(actor.prevents_terrain_damage(env), is_protected);
}

#[test]
fn weapons_and_armor() {
    let (weapon, shield) = (Item::TYPE_WEAPON, Item::TYPE_SHIELD);
    let game = battle_with(RPG2K3_E, |database| {
        actor_with(database, [100, 10, 11, 12, 13, 14]);
        database.actors[0].critical_hit = true;
        database.actors[0].critical_hit_chance = 30;
        for (id, kind, values, hit, critical_hit) in [
            (1, weapon, [1, 2, 3, 4], 20, 40),
            (2, weapon, [5, 6, 7, 8], 75, 20),
            (3, weapon, [0; 4], 100, 0),
            (4, weapon, [0; 4], 100, 0),
            (5, shield, [11, 12, 13, 14], 0, 0),
            (6, Item::TYPE_ARMOR, [1; 4], 0, 0),
            (7, Item::TYPE_HELMET, [2; 4], 0, 0),
            (8, Item::TYPE_ACCESSORY, [3; 4], 0, 0),
            // Everything, but the kind of the item only allows a half of it
            (9, weapon, [0; 4], 100, 100),
            (10, Item::TYPE_ARMOR, [0; 4], 100, 100),
        ] {
            let has = |other: i32| id == other || id >= 9;
            set_equipment(
                database,
                Item {
                    hit,
                    critical_hit,
                    preemptive: has(1),
                    dual_attack: has(2),
                    attack_all: has(3),
                    ignore_evasion: has(4),
                    prevent_critical: has(5),
                    raise_evasion: has(6),
                    half_sp_cost: has(7),
                    no_terrain_damage: has(8),
                    ..equipment(id, kind, values)
                },
            );
        }
    });
    let env = &game.env;
    let mut actor = Actor::new(env, 1);
    for first in [0, 1, 2, 3, 4, 9] {
        for second in [0, 1, 2, 3, 4, 5, 9] {
            for armor in [[0, 0, 0], [6, 0, 0], [6, 7, 0], [6, 7, 8], [10, 0, 0]] {
                for (slot, item_id) in (1..).zip([[first, second].as_slice(), &armor].concat()) {
                    actor.set_equipment(env, slot, item_id);
                }
                for weapon in WEAPONS {
                    check_weapons(&actor, env, weapon);
                }
            }
        }
    }
}

#[test]
fn bare_hands_can_be_special() {
    let mut game = battle_with(RPG2K3_E, |database| {
        let actor = &mut database.actors[0];
        actor.easyrpg_unarmed_hit = 77;
        actor.easyrpg_dual_attack = true;
        actor.easyrpg_attack_all = true;
        actor.easyrpg_ignore_evasion = true;
        actor.easyrpg_prevent_critical = true;
        actor.easyrpg_raise_evasion = true;
        set_equipment(database, equipment(1, Item::TYPE_WEAPON, [0; 4]));
    });
    let found = |game: &Game, weapon| {
        let (env, battler) = (&game.env, game.battler(actor(1)));
        (
            battler.hit_chance(env, weapon),
            battler.number_of_attacks(env, weapon),
            battler.has_attack_all(env, weapon),
            battler.attack_ignores_evasion(env, weapon),
        )
    };
    for weapon in WEAPONS {
        assert_eq!(found(&game, weapon), (77, 2, true, true));
    }
    equip(&mut game, actor(1), 1, 1);
    assert_eq!(found(&game, Weapon::Primary), (100, 1, false, false));
    // The other hand is empty, but only the chance asks for that
    assert_eq!(found(&game, Weapon::Secondary), (77, 1, false, false));
    let battler = game.battler(actor(1));
    assert!(battler.prevents_critical(&game.env) && battler.has_physical_evasion_up(&game.env));
}

/// The original begins its search for the best weapon with this number.
#[test]
fn a_weapon_with_the_lowest_chance_counts_as_none() {
    let mut game = battle_with(RPG2K3_E, |database| {
        database.actors[0].two_weapon = true;
        for (id, hit) in [(1, i32::MIN), (2, i32::MIN + 1)] {
            let mut item = equipment(id, Item::TYPE_WEAPON, [0; 4]);
            item.hit = hit;
            set_equipment(database, item);
        }
    });
    let chance = |game: &Game| game.battler(actor(1)).hit_chance(&game.env, Weapon::All);
    equip(&mut game, actor(1), 1, 1);
    assert_eq!(chance(&game), 90);
    db(&mut game).actors[0].easyrpg_unarmed_hit = 77;
    assert_eq!(chance(&game), 77);
    equip(&mut game, actor(1), 2, 2);
    assert_eq!(chance(&game), i32::MIN + 1);
}

#[test]
fn numbers_of_attacks() {
    let mut game = battle_with(RPG2K3_E, |database| {
        let of = |attacks| BattlerAnimationItemSkill {
            attacks,
            ..Default::default()
        };
        let mut item = equipment(1, Item::TYPE_WEAPON, [0; 4]);
        item.dual_attack = true;
        item.animation_data = vec![of(2)];
        set_equipment(database, item);
    });
    let hits = |game: &Game, id| algo::number_of_attacks(&game.env, id, &game.env.db.items[0]);
    assert_eq!([0, 1, 2].map(|id| hits(&game, id)), [2, 6, 2]);
    equip(&mut game, actor(1), 1, 1);
    assert_eq!(
        game.battler(actor(1))
            .number_of_attacks(&game.env, Weapon::All),
        6
    );
    game.env.config.engine = RPG2K;
    assert_eq!(hits(&game, 1), 2);
}

#[test]
fn weapons_cost_sp() {
    let mut game = battle_with(RPG2K3_E, |database| {
        for (id, sp_cost) in [(1, 0), (2, 5)] {
            set_equipment(
                database,
                Item {
                    sp_cost,
                    ..equipment(id, Item::TYPE_WEAPON, [1; 4])
                },
            );
        }
        set_equipment(
            database,
            Item {
                half_sp_cost: true,
                ..equipment(3, Item::TYPE_ARMOR, [1; 4])
            },
        );
    });
    equip(&mut game, actor(1), 1, 1);
    equip(&mut game, actor(1), 2, 2);
    let costs = |game: &Game, id| {
        WEAPONS.map(|weapon| game.battler(id).calculate_weapon_sp_cost(&game.env, weapon))
    };
    assert_eq!(costs(&game, actor(1)), [5, 0, 0, 5]);
    equip(&mut game, actor(1), 3, 3);
    assert_eq!(costs(&game, actor(1)), [3, 0, 0, 3]);
    assert_eq!(costs(&game, enemy(0)), [0; 4]);
}

/// The rank of attribute 1: of the battler alone and in this battle
fn ranks(game: &Game, id: BattlerId) -> [i32; 3] {
    let (env, battler) = (&game.env, game.battler(id));
    [
        battler.attribute_rate_shift(1),
        battler.base_attribute_rate(env, 1),
        battler.attribute_rate(env, 1),
    ]
}

/// Shifts attribute 1 and returns the ranks.
fn shift(game: &mut Game, id: BattlerId, shift: i32) -> [i32; 3] {
    let (mut battler, env) = game.battler_mut(id);
    let possible = battler.get().can_shift_attribute_rate(env, 1, shift);
    assert_eq!(battler.shift_attribute_rate(env, 1, shift), possible);
    ranks(game, id)
}

fn with_rank(rank: u8) -> Game {
    battle_with(RPG2K3_E, |database| {
        database.actors[0].attribute_ranks[0] = rank;
        database.enemies[0].attribute_ranks[0] = rank;
        for (id, kind) in (1..).zip(Item::TYPE_WEAPON..=Item::TYPE_ACCESSORY) {
            set_equipment(
                database,
                Item {
                    attribute_set: set_of(&[1]),
                    ..equipment(id, kind, [1; 4])
                },
            );
        }
    })
}

#[test]
fn ranks_of_attributes() {
    for id in [actor(1), enemy(0)] {
        for rank in 0..=4 {
            assert_eq!(ranks(&with_rank(rank), id), [0, rank.into(), rank.into()]);
        }
        let mut game = with_rank(2);
        let (env, battler) = (&game.env, game.battler(id));
        let can = [2, 1, -1, -2].map(|shift| battler.can_shift_attribute_rate(env, 1, shift));
        assert_eq!(can, [1, 1, -1, -1]);
        assert_eq!(shift(&mut game, id, 1), [1, 2, 3]);
        assert_eq!(shift(&mut game, id, -1), [0, 2, 2]);
        assert_eq!(shift(&mut game, id, -1), [-1, 2, 1]);
        assert_eq!(shift(&mut game, id, 100), [1, 2, 3]);
        assert_eq!(shift(&mut game, id, -100), [-1, 2, 1]);
        assert_eq!(shift(&mut with_rank(4), id, 1), [1, 4, 4]);
        assert_eq!(shift(&mut with_rank(0), id, -1), [-1, 0, 0]);
    }
    // Only the ranks of an enemy have no limits of their own
    assert_eq!(ranks(&with_rank(100), actor(1)), [0, 4, 4]);
    assert_eq!(ranks(&with_rank(100), enemy(0)), [0, 100, 4]);
}

#[test]
fn attributes_that_do_not_exist() {
    let mut game = with_rank(1);
    for id in [actor(1), enemy(0)] {
        for attribute_id in [0, -1, 21, i32::MAX, i32::MIN] {
            let (mut battler, env) = game.battler_mut(id);
            assert_eq!(battler.get().attribute_rate(env, attribute_id), 2);
            for change in [1, -1] {
                assert_eq!(battler.shift_attribute_rate(env, attribute_id, change), 0);
            }
            assert_eq!(battler.get().attribute_rate_shift(attribute_id), 0);
        }
        assert!(game.battler_data(id).attribute_shift.is_empty());
    }
}

#[test]
fn armor_with_attributes_makes_them_worse() {
    let id = actor(1);
    for (slot, expected) in [(1, 2), (2, 3), (3, 3), (4, 3), (5, 3)] {
        let mut game = with_rank(2);
        equip(&mut game, id, slot, slot);
        assert_eq!(ranks(&game, id), [0, expected, expected]);
    }
    for (rank, expected) in [(2, 3), (4, 4)] {
        let mut game = with_rank(rank);
        for slot in 1..=5 {
            equip(&mut game, id, slot, slot);
        }
        assert_eq!(ranks(&game, id), [0, expected, expected]);
    }
    let mut game = with_rank(1);
    equip(&mut game, id, 2, 2);
    assert_eq!(shift(&mut game, id, 1), [1, 2, 3]);
    assert_eq!(shift(&mut game, id, -2), [-1, 2, 1]);
    let mut game = with_rank(4);
    equip(&mut game, id, 2, 2);
    assert_eq!(shift(&mut game, id, 1), [1, 4, 4]);
}

#[test]
fn hp_and_sp() {
    for id in [actor(1), enemy(0)] {
        let mut game = battle(RPG2K3_E);
        setup(&mut game, id, [500, 500, 1, 1, 1, 1]);
        let (mut battler, env) = game.battler_mut(id);
        assert_eq!(battler.change_hp(env, -9999, false), -499);
        assert_eq!((battler.get().hp(), battler.get().is_dead()), (1, false));
        assert_eq!(battler.change_hp(env, 9999, true), 499);
        assert_eq!(battler.change_hp(env, -9999, true), -500);
        assert_eq!((battler.get().hp(), battler.get().is_dead()), (0, true));
        assert!(battler.get().has_state(State::DEATH_ID));
        assert_eq!(battler.change_hp(env, 9999, true), 0);

        assert_eq!(battler.change_sp(env, -9999), -500);
        assert_eq!(battler.get().sp(), 0);
        assert_eq!(battler.change_sp(env, 9999), 500);

        battler.remove_all_states(env);
        assert_eq!(battler.get().hp(), 1);
        battler.kill(env);
        assert!(battler.get().is_dead());
    }
}

/// With limits that make no sense the original wraps around.
#[test]
fn hp_and_sp_below_every_limit() {
    let mut game = battle(RPG2K3_E);
    setup(&mut game, actor(1), [50, 50, 1, 1, 1, 1]);
    let system = &mut db(&mut game).system;
    system.easyrpg_max_actor_hp = i32::MIN;
    system.easyrpg_max_actor_sp = i32::MIN;
    let (mut battler, env) = game.battler_mut(actor(1));
    assert_eq!(battler.change_sp(env, 1), i32::MAX - 49);
    assert_eq!(battler.change_hp(env, 1, true), i32::MAX - 49);
    assert!(battler.get().has_state(State::DEATH_ID));
}

#[test]
fn changes_of_values_have_limits() {
    for id in [actor(1), enemy(0)] {
        let mut game = battle(RPG2K3_E);
        setup(&mut game, id, [500, 500, 200, 300, 400, 500]);
        let (mut battler, env) = game.battler_mut(id);
        let changes = [-9999, 9999].map(|change| {
            let changes = [
                battler.change_atk_modifier(env, change),
                battler.change_def_modifier(env, change),
                battler.change_spi_modifier(env, change),
                battler.change_agi_modifier(env, change),
            ];
            (changes, battle_values(battler.get(), env, Weapon::All))
        });
        assert_eq!(changes[0], ([-100, -150, -200, -250], [100, 150, 200, 250]));
        assert_eq!(changes[1], ([300, 450, 600, 750], [400, 600, 800, 1000]));
        let battler = battler.get();
        assert_eq!(battler.can_change_atk_modifier(env, 1), 0);
        assert_eq!(battler.can_change_agi_modifier(env, -1), -1);
    }
}

#[test]
fn a_new_enemy() {
    let mut game = battle(RPG2K3_E);
    setup(&mut game, enemy(0), [100, 10, 11, 12, 13, 14]);
    let member = TroopMember {
        id: 1,
        enemy_id: 1,
        x: 150,
        y: 80,
        invisible: true,
    };
    game.rand.lock(HIGH);
    game.battle.enemies = vec![Enemy::new(&game.env, &mut game.rand, &member)];
    let (env, battler) = (&game.env, game.battler(enemy(0)));
    assert_eq!((battler.id(), battler.side() as i32), (1, 1));
    assert!(battler.states().is_empty() && battler.name(env).is_empty());
    assert_eq!((battler.hp(), battler.sp()), (100, 10));
    assert_eq!((battler.max_hp(env), battler.max_sp(env)), (100, 10));
    assert_eq!(base_values(battler, env, Weapon::All), [11, 12, 13, 14]);
    assert_eq!(battler.battle_animation_id(env), 0);
    assert_eq!(battler.flying_offset(env), 0);
    assert_eq!(battler.original_position(env), (150, 80));
    assert_eq!(battler.data().position, (150, 80));
    assert!(battler.is_hidden());
    assert_eq!(battler.data().frame_counter, 63);
    assert_eq!(battler.number_of_attacks(env, Weapon::All), 1);
}

#[test]
fn chances_of_enemies() {
    let game = battle_with(RPG2K3_E, |database| {
        database.enemies[1].miss = true;
        database.enemies[2].easyrpg_hit = 15;
        for (enemy, chance) in database.enemies.iter_mut().zip([0, 0, 1, 30]) {
            enemy.critical_hit = enemy.id > 1;
            enemy.critical_hit_chance = chance;
        }
    });
    let battlers = [0, 1, 2, 3].map(|index| game.battler(enemy(index)));
    let hits = battlers.map(|battler| battler.hit_chance(&game.env, Weapon::All));
    assert_eq!(hits, [90, 70, 15, 90]);
    let critical = battlers.map(|battler| battler.critical_hit_chance(&game.env, Weapon::All));
    assert_eq!(critical, [0.0, f32::INFINITY, 1.0, 1.0 / 30.0]);
}

#[test]
fn enemies_can_fly() {
    let mut game = battle_with(RPG2K3_E, |database| database.enemies[0].levitate = true);
    let offsets = |game: &mut Game| {
        [0, 5, 6, 20, 64, 128, 192, 256 + 64].map(|frame| {
            game.battler_data_mut(enemy(0)).frame_counter = frame;
            game.battler(enemy(0)).flying_offset(&game.env)
        })
    };
    assert_eq!(offsets(&mut game), [0, 0, 1, 2, 4, 0, -4, 4]);
    game.env.config.engine = RPG2K;
    assert_eq!(offsets(&mut game), [0; 8]);
}

#[test]
fn enemies_that_do_not_exist() {
    let mut game = battle_with(RPG2K3_E, |database| {
        database.enemies[0].name = "first".into();
        database.enemies[0].max_sp = 77;
    });
    enemy::transform(&mut game, 0, 99);
    let (env, battler) = (&game.env, game.battler(enemy(0)));
    // It has the number of the first one, but not its values
    assert_eq!((battler.id(), battler.name(env)), (1, ""));
    assert_eq!((battler.max_hp(env), battler.max_sp(env)), (10, 10));
    assert_eq!((battler.hp(), battler.sp()), (10, 10));
    assert_eq!(battler.state_probability(env, 1), 80);
    enemy::transform(&mut game, 0, 1);
    assert_eq!(game.battler(enemy(0)).name(&game.env), "first");
    assert_eq!(game.battler(enemy(0)).sp(), 77);
}

#[test]
fn an_enemy_becomes_another_one() {
    let mut game = battle_with(RPG2K3_E, |database| {
        for (enemy, (hp, sp)) in database
            .enemies
            .iter_mut()
            .zip([(100, 50), (70, 20), (300, 90)])
        {
            (enemy.max_hp, enemy.max_sp) = (hp, sp);
        }
    });
    let mut values = Vec::new();
    for new_id in [2, 3, 1] {
        enemy::transform(&mut game, 0, new_id);
        let battler = game.battler(enemy(0));
        values.push((battler.id(), battler.hp(), battler.sp()));
    }
    // Neither healed nor without the SP of the new one
    assert_eq!(values, [(2, 70, 20), (3, 70, 90), (1, 70, 50)]);
}

fn states_database(database: &mut Database) {
    let state = |database: &mut Database, id: usize, change: fn(&mut State)| {
        change(&mut database.states[id - 1]);
    };
    state(database, 2, |s| {
        s.restriction = State::RESTRICTION_ATTACK_ALLY
    });
    state(database, 3, |s| {
        s.restriction = State::RESTRICTION_ATTACK_ENEMY
    });
    state(database, 4, |s| {
        s.restriction = State::RESTRICTION_DO_NOTHING;
        s.auto_release_prob = 100;
        s.hold_turn = 1;
    });
    state(database, 5, |s| {
        s.r#type = State::PERSISTENCE_PERSISTS;
        s.restrict_skill = true;
        s.restrict_skill_level = 5;
    });
    state(database, 6, |s| {
        s.r#type = State::PERSISTENCE_PERSISTS;
        s.auto_release_prob = 30;
        s.reflect_magic = true;
    });
    for state in &mut database.states[1..] {
        state.priority = 50 + state.id;
    }
}

/// Everything that a battle gives a battler
fn fill(game: &mut Game, id: BattlerId) {
    let data = game.battler_data_mut(id);
    data.set_atb_gauge(MAX_ATB_GAUGE + 5);
    (data.atk_modifier, data.def_modifier) = (1, 2);
    (data.spi_modifier, data.agi_modifier) = (3, 4);
    data.attribute_shift = vec![1, -1];
    (data.battle_turn, data.last_battle_action) = (5, 2);
    (data.combo_command_id, data.combo_times) = (3, 3);
    data.position = (7, 8);
    data.defending = true;
    data.charged = true;
    data.hidden = true;
    data.direction_flipped = true;
}

#[test]
fn the_dead_lose_what_the_battle_gave_them() {
    for (id, in_battle) in [(actor(1), true), (enemy(0), true), (actor(1), false)] {
        let mut game = battle_with(RPG2K3_E, states_database);
        game.env.is_battle_running = in_battle;
        fill(&mut game, id);
        assert_eq!(game.battler_data(id).atb_gauge(), MAX_ATB_GAUGE);
        let (mut battler, env) = game.battler_mut(id);
        // Another state only ends defending and charging, and that only in battles
        battler.add_state(env, 2, true);
        let data = battler.data();
        assert_eq!((data.defending, data.charged), (!in_battle, !in_battle));
        assert_eq!((data.atb_gauge(), data.atk_modifier), (MAX_ATB_GAUGE, 1));
        battler.kill(env);
        let data = battler.data();
        assert_eq!((data.defending, data.charged), (false, false));
        assert_eq!((data.atb_gauge(), data.attribute_shift.len()), (0, 0));
        assert_eq!([data.atk_modifier, data.def_modifier], [0; 2]);
        assert_eq!([data.spi_modifier, data.agi_modifier], [0; 2]);
        assert_eq!((data.battle_turn, data.hidden), (5, true));
        assert_eq!(battler.get().inflicted_states(), [1]);
        assert!(battler.remove_state(env, State::DEATH_ID, false));
        assert_eq!(battler.get().hp(), 1);
    }
}

#[test]
fn a_reset_keeps_the_gauge_and_the_place() {
    let mut game = battle(RPG2K3_E);
    for id in [actor(1), enemy(0)] {
        fill(&mut game, id);
        game.battler_data_mut(id).shake_once(1, 2, 3);
        game.battler_data_mut(id).flash([31, 0, 0], 31, 9);
    }
    game.battle.enemies[0].blink_timer = 1;
    game.battle.enemies[0].death_timer = 2;
    game.battle.enemies[0].explode_timer = 3;
    game.rand.lock(40);
    for id in [actor(1), enemy(0)] {
        let mut battler = BattlerMut::of(&mut game.actors, &mut game.battle, id);
        battler.reset_battle(&mut game.rand);
        let data = battler.data();
        assert_eq!((data.atb_gauge(), data.position), (MAX_ATB_GAUGE, (7, 8)));
        assert_eq!((data.shake.time_left, data.flash.time_left), (3, 9));
        assert_eq!((data.battle_turn, data.last_battle_action), (0, -1));
        assert_eq!((data.combo_command_id, data.battle_combo_times()), (-1, 1));
        assert_eq!((data.atk_modifier, data.def_modifier), (0, 0));
        assert_eq!((data.spi_modifier, data.agi_modifier), (0, 0));
        assert!(!data.defending && !data.charged && !data.hidden && !data.direction_flipped);
        assert_eq!((data.frame_counter, data.attribute_shift.len()), (40, 0));
    }
    let enemy = &game.battle.enemies[0];
    let timers = [enemy.blink_timer, enemy.death_timer, enemy.explode_timer];
    assert_eq!(timers, [0; 3]);
}

#[test]
fn questions_about_states() {
    let mut game = battle_with(RPG2K3_E, states_database);
    let (mut battler, env) = game.battler_mut(enemy(0));
    let ask = |battler: Battler, env: &Env| {
        (
            battler.significant_restriction(env),
            battler.can_act(env),
            battler.can_act_or_recoverable(env),
        )
    };
    let normal = State::RESTRICTION_NORMAL;
    assert_eq!(ask(battler.get(), env), (normal, true, true));
    for (state_id, restriction, can_act) in [
        (2, State::RESTRICTION_ATTACK_ALLY, true),
        (3, State::RESTRICTION_ATTACK_ENEMY, true),
        (4, State::RESTRICTION_DO_NOTHING, false),
    ] {
        battler.add_state(env, state_id, true);
        assert_eq!(ask(battler.get(), env), (restriction, can_act, true));
    }
    assert!(!battler.get().has_reflect_state(env));
    battler.add_state(env, 6, true);
    assert!(battler.get().has_reflect_state(env));
    assert_eq!(battler.get().inflicted_states(), [2, 3, 4, 6]);
    let ids = |states: Vec<&State>| states.iter().map(|state| state.id).collect::<Vec<_>>();
    assert_eq!(ids(battler.get().states_by_priority(env)), [6, 4, 3, 2]);
    assert_eq!(battler.get().significant_state(env).unwrap().id, 6);
    // The dead cannot recover
    battler.kill(env);
    assert!(!battler.get().can_act_or_recoverable(env));
}

#[test]
fn states_end_with_the_battle() {
    let mut game = battle_with(RPG2K3_E, |database| {
        states_database(database);
        database.states[6].r#type = State::PERSISTENCE_PERSISTS;
        database.states[6].auto_release_prob = 10;
        // Gives the states 4 and 7
        set_equipment(
            database,
            Item {
                reverse_state_effect: true,
                state_set: set_of(&[4, 7]),
                ..equipment(1, Item::TYPE_ARMOR, [0; 4])
            },
        );
    });
    equip(&mut game, actor(1), 3, 1);
    let (mut battler, env) = game.battler_mut(actor(1));
    // Without a battle its states that end with one are left out
    assert_eq!(battler.get().inflicted_states(), [7]);
    for state_id in [2, 4, 5, 6] {
        battler.add_state(env, state_id, true);
    }
    // Armor holds a state, but not against the end of a battle
    assert!(!battler.remove_state(env, 4, false));
    assert!(!battler.remove_state(env, 7, true));
    assert!(battler.remove_state(env, 4, true));
    battler.add_state(env, 4, true);
    battler.remove_battle_states(env);
    assert_eq!(battler.get().inflicted_states(), [5, 7]);
}

#[test]
fn states_heal_by_themselves() {
    let make = || {
        battle_with(RPG2K3_E, |database| {
            states_database(database);
            database.states[6].auto_release_prob = 50;
            database.states[6].hold_turn = 0;
        })
    };
    for id in [actor(1), enemy(0)] {
        let mut game = make();
        let (mut battler, env) = game.battler_mut(id);
        for state_id in [4, 5, 7] {
            battler.add_state(env, state_id, true);
        }
        // 60 of 100 is too much for state 7. A random number is only taken for states that
        // are there long enough
        game.rand.lock(60);
        assert_eq!(battler::battle_state_heal(&mut game, id), []);
        assert_eq!(game.battler(id).states()[3..7], [2, 2, 0, 2]);
        assert_eq!(battler::battle_state_heal(&mut game, id), [4]);
        game.rand.lock(50);
        assert_eq!(battler::battle_state_heal(&mut game, id), [7]);
        assert_eq!(game.battler(id).states()[3..7], [0, 4, 0, 0]);
    }
    let mut game = make();
    let (mut battler, env) = game.battler_mut(actor(1));
    battler.add_state(env, 4, true);
    let mut rand = game.rand.clone();
    battler::battle_state_heal(&mut game, actor(1));
    assert_eq!(game.rand.clone().next_u32(), rand.clone().next_u32());
    battler::battle_state_heal(&mut game, actor(1));
    rand.number(1, 100);
    assert_eq!(game.rand.clone().next_u32(), rand.next_u32());
}

#[test]
fn poison() {
    let mut game = battle_with(RPG2K3_E, |database| {
        let kinds = [
            (
                State::CHANGE_TYPE_LOSE,
                10,
                10,
                State::CHANGE_TYPE_GAIN,
                5,
                0,
            ),
            (
                State::CHANGE_TYPE_GAIN,
                30,
                0,
                State::CHANGE_TYPE_LOSE,
                0,
                50,
            ),
            // Neither poison that heals nor a change of nothing
            (
                State::CHANGE_TYPE_LOSE,
                -50,
                0,
                State::CHANGE_TYPE_NOTHING,
                9,
                9,
            ),
            (
                State::CHANGE_TYPE_LOSE,
                0,
                500,
                State::CHANGE_TYPE_GAIN,
                -9,
                0,
            ),
        ];
        for (state, kind) in database.states[1..].iter_mut().zip(kinds) {
            (
                state.hp_change_type,
                state.hp_change_val,
                state.hp_change_max,
            ) = (kind.0, kind.1, kind.2);
            (
                state.sp_change_type,
                state.sp_change_val,
                state.sp_change_max,
            ) = (kind.3, kind.4, kind.5);
        }
    });
    for id in [actor(1), enemy(0)] {
        setup(&mut game, id, [200, 100, 1, 1, 1, 1]);
        let (mut battler, env) = game.battler_mut(id);
        battler.set_sp(env, 90);
        let mut results = Vec::new();
        for state_id in 2..=5 {
            battler.remove_all_states(env);
            battler.add_state(env, state_id, true);
            let sum = battler.apply_conditions(env);
            results.push((sum, battler.get().hp(), battler.get().sp()));
        }
        // The sum is what the states want, also if there are fewer HP
        let expected = [(-30, 170, 95), (30, 200, 45), (0, 200, 45), (-1000, 1, 45)];
        assert_eq!(results, expected);
    }
}

#[test]
fn chances_of_states() {
    let state = |database: &mut Database, id: usize, ranks: [i32; 5]| {
        let state = &mut database.states[id - 1];
        [state.a_rate, state.b_rate, state.c_rate] = [ranks[0], ranks[1], ranks[2]];
        [state.d_rate, state.e_rate] = [ranks[3], ranks[4]];
    };
    let make = |engine| {
        battle_with(engine, |database| {
            state(database, 2, [100, 80, 60, 30, 0]);
            state(database, 3, [90, 70, 50, 25, 5]);
            database.actors[0].state_ranks = vec![2, 1];
            database.enemies[0].state_ranks = vec![2, 3];
            for (id, state_chance, reverse) in [(1, 20, false), (2, 35, false), (3, 90, true)] {
                set_equipment(
                    database,
                    Item {
                        state_chance,
                        state_set: set_of(&[2]),
                        reverse_state_effect: reverse,
                        ..equipment(id, Item::TYPE_SHIELD + id - 1, [0; 4])
                    },
                );
            }
        })
    };
    let chances = |game: &Game, id| {
        [2, 3, 0, 21].map(|state_id| game.battler(id).state_probability(&game.env, state_id))
    };
    // C for actors and B for enemies if the database has no rank
    assert_eq!(chances(&make(RPG2K3), actor(1)), [80, 50, 0, 0]);
    assert_eq!(chances(&make(RPG2K3), enemy(0)), [30, 70, 0, 0]);
    let expected = [(1, 64, 64), (2, 52, 52), (3, 52, 8)];
    for (engine, last) in [(RPG2K3, 2), (RPG2K, 3)] {
        let mut game = make(engine);
        for (slot, rpg2k3, rpg2k) in expected {
            equip(&mut game, actor(1), slot + 1, slot);
            let chance = if last == 2 { rpg2k3 } else { rpg2k };
            assert_eq!(chances(&game, actor(1))[0], chance);
        }
    }
}

#[test]
fn skills_that_can_be_used_in_battles() {
    let mut game = battle_with(RPG2K3_E, |database| {
        states_database(database);
        database.states[6].restrict_magic = true;
        database.states[6].restrict_magic_level = 3;
        let skill = |skill: &mut Skill, r#type, sp_cost, physical_rate, magical_rate| {
            (skill.r#type, skill.sp_cost) = (r#type, sp_cost);
            (skill.physical_rate, skill.magical_rate) = (physical_rate, magical_rate);
        };
        let skills = &mut database.skills;
        skill(&mut skills[0], Skill::TYPE_NORMAL, 10, 4, 2);
        skill(&mut skills[1], Skill::TYPE_NORMAL, 11, 0, 0);
        skill(&mut skills[2], Skill::TYPE_ESCAPE, 0, 0, 0);
        skill(&mut skills[3], Skill::TYPE_SWITCH, 0, 0, 0);
        skill(&mut skills[4], Skill::TYPE_SWITCH, 0, 0, 0);
        skills[4].occasion_battle = true;
        skill(&mut skills[5], Skill::TYPE_NORMAL, 0, 5, 0);
        skill(&mut skills[6], Skill::TYPE_NORMAL, 0, 0, 3);
        skills[7].easyrpg_hp_cost = 20;
        skill(&mut skills[8], Skill::TYPE_NORMAL, 0, 9, 9);
        skills[8].easyrpg_ignore_restrict_skill = true;
        skills[8].easyrpg_ignore_restrict_magic = true;
        // Needs a weapon with attribute 1
        skills[9].attribute_effects = set_of(&[1, 2]);
        database.attributes[1].r#type = Attribute::TYPE_MAGICAL;
        set_equipment(
            database,
            Item {
                attribute_set: set_of(&[1]),
                ..equipment(1, Item::TYPE_WEAPON, [0; 4])
            },
        );
    });
    let usable = |game: &Game, id| -> Vec<i32> {
        let battler = game.battler(id);
        (0..=10)
            .filter(|skill_id| battler.is_skill_usable(&game.env, *skill_id))
            .collect()
    };
    for id in [actor(1), enemy(0)] {
        setup(&mut game, id, [20, 10, 1, 1, 1, 1]);
    }
    assert_eq!(usable(&game, actor(1)), [1, 5, 6, 7, 9]);
    assert_eq!(usable(&game, enemy(0)), [1, 5, 6, 7, 9, 10]);
    assert!((0..=10).all(|skill_id| {
        actors::is_skill_usable(&game, 1, skill_id) == usable(&game, actor(1)).contains(&skill_id)
    }));
    equip(&mut game, actor(1), 2, 1);
    assert_eq!(usable(&game, actor(1)), [1, 5, 6, 7, 9, 10]);
    for id in [actor(1), enemy(0)] {
        let (mut battler, env) = game.battler_mut(id);
        battler.add_state(env, 5, true);
        assert_eq!(usable(&game, id), [1, 5, 7, 9, 10]);
        let (mut battler, env) = game.battler_mut(id);
        battler.add_state(env, 7, true);
        // The magical rate of a skill is 3 if nobody changes it
        assert_eq!(usable(&game, id), [1, 5, 9]);
    }
}

#[test]
fn states_stop_what_somebody_was_going_to_do() {
    let make = || {
        let mut game = battle_with(RPG2K3_E, |database| {
            states_database(database);
            database.skills[0].physical_rate = 5;
            database.skills[0].sp_cost = 0;
        });
        for id in [actor(1), enemy(0)] {
            setup(&mut game, id, [20, 10, 1, 1, 1, 1]);
        }
        game
    };
    const TYPE_NONE: i32 = 0;
    let kind = |game: &Game, id| {
        let action = game.battler_data(id).algorithm.as_ref();
        action.map(|action| (action.type_number(), action.source))
    };
    for id in [actor(1), enemy(0)] {
        let target = Target::One(enemy(1));
        let attack = |game: &Game| Algorithm::normal(game, id, target);
        // Not to be able to use skills does not matter for an attack
        let mut game = make();
        game.battler_data_mut(id).algorithm = Some(attack(&game));
        game.battler_data_mut(id).charged = true;
        let before = kind(&game, id);
        assert_ne!(before.unwrap().0, TYPE_NONE);
        let (mut battler, env) = game.battler_mut(id);
        battler.add_state(env, 5, true);
        assert_eq!(kind(&game, id), before);
        assert!(game.battler_data(id).charged);
        // Confusion does
        let (mut battler, env) = game.battler_mut(id);
        battler.add_state(env, 2, true);
        assert_eq!(kind(&game, id), Some((TYPE_NONE, id)));
        assert!(!game.battler_data(id).charged);
        // So does its end
        game.battler_data_mut(id).algorithm = Some(attack(&game));
        let (mut battler, env) = game.battler_mut(id);
        battler.remove_state(env, 5, true);
        assert_eq!(kind(&game, id), before);
        let (mut battler, env) = game.battler_mut(id);
        battler.remove_state(env, 2, true);
        assert_eq!(kind(&game, id), Some((TYPE_NONE, id)));

        // A skill that cannot be used any more, but not that of an item
        for (item_id, is_dropped) in [(None, true), (Some(1), false)] {
            let mut game = make();
            let item = item_id.map(|id: usize| game.env.db.items[id - 1].clone());
            let skill = game.env.db.skills[0].clone();
            let action = Algorithm::skill(&game, id, target, &skill, item.as_ref());
            game.battler_data_mut(id).algorithm = Some(action);
            game.battler_data_mut(id).charged = true;
            let (mut battler, env) = game.battler_mut(id);
            battler.add_state(env, 5, true);
            assert_eq!(kind(&game, id).unwrap().0 == TYPE_NONE, is_dropped);
            assert_eq!(game.battler_data(id).charged, !is_dropped);
        }
        // Without anything to do there is nothing to stop
        let mut game = make();
        let (mut battler, env) = game.battler_mut(id);
        battler.add_state(env, 2, true);
        assert_eq!(kind(&game, id), None);
    }
}

#[test]
fn medicine_and_skills_work_on_everybody() {
    let mut game = battle_with(RPG2K3_E, |database| {
        let item = &mut database.items[0];
        item.r#type = Item::TYPE_MEDICINE;
        (item.recover_hp_rate, item.recover_hp) = (10, 5);
        item.state_set = set_of(&[1]);
        let item = &mut database.items[1];
        (item.r#type, item.skill_id) = (Item::TYPE_SPECIAL, 1);
        let item = &mut database.items[2];
        (item.r#type, item.atk_points2) = (Item::TYPE_MATERIAL, 3);
        let item = &mut database.items[3];
        (item.r#type, item.skill_id) = (Item::TYPE_BOOK, 2);
        let skill = &mut database.skills[0];
        skill.scope = Skill::SCOPE_ALLY;
        (skill.power, skill.affect_hp) = (30, true);
        skill.variance = 0;
    });
    for (id, permanent) in [(actor(1), true), (enemy(0), false)] {
        setup(&mut game, id, [200, 100, 1, 1, 1, 1]);
        let use_item = |game: &mut Game, item_id| battler::use_item(game, id, item_id, actor(2));
        assert_eq!([1, 2, 99].map(|item| use_item(&mut game, item)), [false; 3]);
        assert_eq!([3, 4].map(|item| use_item(&mut game, item)), [permanent; 2]);
        let (mut battler, env) = game.battler_mut(id);
        let atk = battler.get().atk(env, Weapon::All);
        assert_eq!(atk, if permanent { 4 } else { 1 });
        battler.kill(env);
        // The first point is that of the revival
        assert!(use_item(&mut game, 1));
        assert_eq!(game.battler(id).hp(), 25);
        assert!(use_item(&mut game, 2));
        assert_eq!(game.battler(id).hp(), 55);
    }
    assert!(game.actors.get(1).unwrap().is_skill_learned(2));
}

#[test]
fn frames_of_a_battle() {
    let mut game = battle(RPG2K3_E);
    game.battle.enemies[0].blink_timer = 2;
    game.battle.enemies[0].death_timer = 1;
    for id in [actor(1), enemy(0)] {
        let data = game.battler_data_mut(id);
        data.frame_counter = 10;
        data.shake_once(5, 5, 3);
        data.flash([31, 16, 0], 20, 2);
        let mut positions = Vec::new();
        let mut colors = vec![data.flash_color()];
        for _ in 0..3 {
            battler::update_battle(&mut game, id);
            let data = game.battler_data(id);
            positions.push(data.shake.position);
            colors.push(data.flash_color());
        }
        assert_eq!(game.battler_data(id).frame_counter, 13);
        assert_eq!(positions[2], 0);
        assert_ne!(positions[0], 0);
        let color = |alpha| Color::new(248, 128, 0, alpha);
        assert_eq!(colors[..2], [color(160), color(80)]);
        assert_eq!(colors[2..], [Color::default(); 2]);
    }
    let enemy = &game.battle.enemies[0];
    let timers = [enemy.blink_timer, enemy.death_timer, enemy.explode_timer];
    assert_eq!(timers, [0; 3]);
}

#[test]
fn places_on_the_screen() {
    let mut game = battle_with(RPG2K3_E, |database| database.enemies[0].levitate = true);
    game.env.menu_offset = (40, 20);
    game.screen.data.shake_position = 3;
    game.screen.data.shake_position_y = 5;
    for (id, expected) in [(actor(1), (153, 75)), (enemy(0), (153, 79))] {
        let data = game.battler_data_mut(id);
        data.position = (100, 50);
        data.shake.position = 10;
        data.frame_counter = 64;
        let place = game.battler(id).display_position(&game.env, &game.screen);
        assert_eq!(place, expected);
    }
}

#[test]
fn directions() {
    let mut game = battle(RPG2K3_E);
    for flipped in [false, true] {
        game.battler_data_mut(actor(1)).direction_flipped = flipped;
        let battler = game.battler(actor(1));
        let found = [0, 1, 2].map(|facing| battler.is_sprite_direction_flipped(facing));
        assert_eq!(found, [flipped, true, false]);
    }
}

#[test]
fn figures_of_actors() {
    let mut game = battle_with(RPG2K3_E, |database| {
        let animation = |id| BattlerAnimation {
            id,
            ..Default::default()
        };
        database.battleranimations = (1..=5).map(animation).collect();
        database.actors[0].battler_animation = 3;
        database.actors[1].battler_animation = 6;
        database.classes = vec![
            Class {
                id: 1,
                battler_animation: 4,
                ..Default::default()
            },
            Class {
                id: 2,
                battler_animation: 0,
                ..Default::default()
            },
        ];
    });
    let figure = |game: &Game, id| game.battler(actor(id)).battle_animation_id(&game.env);
    assert_eq!([1, 2].map(|id| figure(&game, id)), [3, 0]);
    // The class first, then what an event has saved. 0 stands for the first one
    let data = |game: &mut Game, class_id, battler_animation| {
        let data = &mut game.actors.get_mut(1).unwrap().data;
        (data.class_id, data.battler_animation) = (class_id, battler_animation);
        figure(game, 1)
    };
    assert_eq!(data(&mut game, 1, 0), 4);
    assert_eq!(data(&mut game, 2, 0), 1);
    assert_eq!(data(&mut game, 2, 5), 5);
    game.env.config.engine = RPG2K;
    assert_eq!(figure(&game, 1), 0);
}
