//! `tests/game_battlealgorithm.cpp` of the original, and what is special about the texts.
//!
//! Actions look up their skill or item in the database when they run, so a test can change it
//! afterwards as those of the original do.

use std::rc::Rc;

use super::*;
use crate::engine::env::engine_type;
use crate::engine::{party, terms, testing};
use crate::lcf::{BattlerAnimation, Database, State, TroopMember};

const SOURCE: BattlerId = BattlerId::Actor(1);
const TARGET: BattlerId = BattlerId::Enemy(0);

/// `MockBattle`: 4 actors and `enemies` of the enemies 1, 2, ...
fn battle_with(enemies: i32) -> Game {
    let mut game = testing::game_with(database(), testing::map_with(vec![]));
    game.env.config.engine = engine_type::RPG2K3 | engine_type::ENGLISH;
    game.party.data.party.clear();
    for id in 1..=4 {
        party::add_actor(&mut game, id);
    }
    for id in 1..=enemies {
        let member = TroopMember {
            id,
            enemy_id: id,
            ..Default::default()
        };
        let enemy = enemy::Enemy::new(&game.env, &mut game.rand, &member);
        game.battle.enemies.push(enemy);
    }
    game.env.is_battle_running = true;
    game
}

fn battle() -> Game {
    battle_with(4)
}

/// `InitEmptyDB`
fn database() -> Database {
    let mut database = testing::database();
    let ranks = |rank| vec![rank; 20];
    macro_rules! fill {
        ($list:ident, $type:ident, $count:expr, { $($field:ident: $value:expr),* }) => {
            database.$list = (1..=$count)
                .map(|id| lcf::$type { id, $($field: $value,)* ..Default::default() })
                .collect();
        };
    }
    fill!(actors, Actor, 20, {
        initial_level: 1, final_level: 99, state_ranks: ranks(2), attribute_ranks: ranks(2)
    });
    for actor in &mut database.actors {
        actor.parameters.setup(99);
    }
    fill!(skills, Skill, 200, {
        attribute_effects: vec![false; 20], state_effects: vec![false; 20]
    });
    fill!(items, Item, 200, { attribute_set: vec![false; 20], state_set: vec![false; 20] });
    fill!(enemies, Enemy, 20, { state_ranks: ranks(1), attribute_ranks: ranks(2) });
    fill!(attributes, Attribute, 20, {});
    fill!(states, State, 20, {});
    database.states[0].priority = 100;
    database.states[0].restriction = State::RESTRICTION_DO_NOTHING;
    database
}

fn db(game: &mut Game) -> &mut Database {
    Rc::make_mut(&mut game.env.db)
}

/// `Setup`: HP, SP, attack, defense, spirit, agility
fn setup(game: &mut Game, id: BattlerId, values: [i32; 6]) {
    use crate::engine::actors::Parameter;
    match id {
        BattlerId::Actor(id) => {
            let actor = game.actors.get_mut(id).unwrap();
            for (parameter, value) in Parameter::ALL.into_iter().zip(values) {
                actor.set_base(&game.env, parameter, value);
            }
        }
        BattlerId::Enemy(index) => {
            let id = game.battle.enemies[index].enemy_id;
            let enemy = &mut db(game).enemies[id as usize - 1];
            [enemy.max_hp, enemy.max_sp] = [values[0], values[1]];
            [enemy.attack, enemy.defense] = [values[2], values[3]];
            [enemy.spirit, enemy.agility] = [values[4], values[5]];
        }
    }
    set_hp(game, id, values[0]);
    set_sp(game, id, values[1]);
}

fn set_hp(game: &mut Game, id: BattlerId, hp: i32) {
    let (mut battler, env) = game.battler_mut(id);
    battler.set_hp(env, hp);
}

fn set_sp(game: &mut Game, id: BattlerId, sp: i32) {
    let (mut battler, env) = game.battler_mut(id);
    battler.set_sp(env, sp);
}

fn kill(game: &mut Game, id: BattlerId) {
    let (mut battler, env) = game.battler_mut(id);
    let hp = battler.get().hp();
    battler.change_hp(env, -hp, true);
    assert!(game.battler(id).is_dead());
}

fn add_state(game: &mut Game, id: BattlerId, state_id: i32) {
    let (mut battler, env) = game.battler_mut(id);
    assert!(battler.add_state(env, state_id, true));
}

fn hp(game: &Game, id: BattlerId) -> i32 {
    game.battler(id).hp()
}

fn sp(game: &Game, id: BattlerId) -> i32 {
    game.battler(id).sp()
}

/// `TestAlgo` of the source with any targets
fn for_targets(targets: &[BattlerId]) -> Algorithm {
    let mut algorithm = Algorithm::none(SOURCE);
    algorithm.targets = targets.to_vec();
    algorithm.num_original_targets = targets.len();
    algorithm.current_target = targets.len();
    algorithm
}

fn for_party(side: Side) -> Algorithm {
    Algorithm::new(Kind::None, SOURCE, Target::Party(side))
}

fn started(game: &mut Game, mut algorithm: Algorithm) -> Algorithm {
    algorithm.start(game);
    algorithm
}

fn change(value: i32) -> Change {
    Change {
        value,
        is_set: true,
        is_absorbed: false,
    }
}

fn state_effect(state_id: i32, change: StateChange) -> StateEffect {
    StateEffect { state_id, change }
}

/// Skill 1 of the source for the target. All rates are 0.
fn skill_for(game: &mut Game, target: BattlerId) -> Algorithm {
    let skill = &mut db(game).skills[0];
    skill.r#type = Skill::TYPE_NORMAL;
    skill.hit = 100;
    [skill.physical_rate, skill.magical_rate, skill.variance] = [0; 3];
    let skill = game.env.db.skills[0].clone();
    Algorithm::skill(game, SOURCE, Target::One(target), &skill, None)
}

fn item_for(game: &Game, target: Target) -> Algorithm {
    Algorithm::item(game, SOURCE, target, &game.env.db.items[0].clone())
}

fn skill(game: &mut Game) -> &mut Skill {
    &mut db(game).skills[0]
}

/// Attribute 1 turns what the skill does into the opposite.
fn flip_attribute(game: &mut Game) {
    db(game).attributes[0].c_rate = -100;
    skill(game).attribute_effects = vec![true];
}

// The base of all actions

#[test]
fn new_action() {
    let algorithm = Algorithm::none(SOURCE);
    assert_eq!(algorithm.source, SOURCE);
    assert_eq!(algorithm.current_repeat(), 0);
    assert_eq!(algorithm.total_repetitions(), 1);
    assert_eq!(algorithm.effect, Effect::default());
    assert_eq!(algorithm.target(), None);
    assert_eq!(algorithm.original_single_target(), Some(SOURCE));
    assert_eq!(algorithm.original_party_target(), None);
}

#[test]
fn one_target() {
    let mut game = battle();
    let mut algorithm = for_targets(&[TARGET]);
    let check = |algorithm: &Algorithm, game: &Game, target: Option<BattlerId>| {
        assert_eq!(algorithm.reflect_target(), None);
        assert_eq!(algorithm.original_party_target(), None);
        assert_eq!(algorithm.original_targets(), [TARGET]);
        assert_eq!(algorithm.original_single_target(), Some(TARGET));
        assert_eq!(algorithm.is_current_target_valid(game), target.is_some());
        assert_eq!(algorithm.target(), target);
    };
    check(&algorithm, &game, None);
    algorithm.start(&mut game);
    check(&algorithm, &game, Some(TARGET));
    assert!(!algorithm.target_next(&mut game));
    check(&algorithm, &game, None);
}

#[test]
fn some_targets() {
    let mut game = battle();
    let targets = [BattlerId::Enemy(0), BattlerId::Enemy(1)];
    let mut algorithm = for_targets(&targets);
    let check = |algorithm: &Algorithm, target| {
        assert_eq!(algorithm.original_targets(), targets);
        assert_eq!(algorithm.original_single_target(), None);
        assert_eq!(algorithm.target(), target);
    };
    check(&algorithm, None);
    algorithm.start(&mut game);
    check(&algorithm, Some(targets[0]));
    assert!(algorithm.target_next(&mut game));
    check(&algorithm, Some(targets[1]));
    assert!(!algorithm.target_next(&mut game));
    check(&algorithm, None);
}

#[test]
fn party_as_target() {
    for enemies in [1, 4] {
        let mut game = battle_with(enemies);
        let mut algorithm = for_party(Side::Enemies);
        assert_eq!(algorithm.original_party_target(), Some(Side::Enemies));
        assert_eq!(algorithm.original_targets(), []);
        assert_eq!(algorithm.target(), None);

        algorithm.start(&mut game);
        for index in 0..enemies as usize {
            // Not even with one enemy
            assert_eq!(algorithm.original_single_target(), None);
            assert_eq!(algorithm.original_targets().len(), enemies as usize);
            assert_eq!(algorithm.target(), Some(BattlerId::Enemy(index)));
            let is_last = index + 1 == enemies as usize;
            assert_eq!(algorithm.target_next(&mut game), !is_last);
        }
        assert_eq!(algorithm.target(), None);
        assert_eq!(algorithm.original_targets().len(), enemies as usize);
    }
}

#[test]
fn more_targets() {
    let mut game = battle();
    let first = BattlerId::Enemy(3);
    let algorithm = started(&mut game, for_targets(&[first]));
    for set_current in [false, true] {
        let mut one = algorithm.clone();
        one.add_target(BattlerId::Enemy(1), set_current);
        let mut party = algorithm.clone();
        party.add_targets(&game, Side::Enemies, set_current);
        if !set_current {
            assert_eq!([one.target(), party.target()], [Some(first); 2]);
            assert!(one.target_next(&mut game) && party.target_next(&mut game));
        }
        assert_eq!(one.target(), Some(BattlerId::Enemy(1)));
        assert_eq!(one.original_single_target(), Some(first));
        for index in 0..4 {
            assert_eq!(party.target(), Some(BattlerId::Enemy(index)));
            assert_eq!(party.original_single_target(), Some(first));
            assert_eq!(party.target_next(&mut game), index < 3);
        }
    }
}

#[test]
fn reflection() {
    let mut game = battle();
    db(&mut game).states[2].reflect_magic = true;
    let skill = skill_for(&mut game, BattlerId::Enemy(3));

    let mut one = started(&mut game, skill.clone());
    assert!(!one.reflect_targets(&mut game));
    assert_eq!(one.target(), Some(BattlerId::Enemy(3)));
    assert_eq!(one.reflect_target(), None);
    add_state(&mut game, BattlerId::Enemy(3), 3);
    assert!(one.reflect_targets(&mut game));
    assert_eq!(one.target(), Some(SOURCE));
    assert_eq!(one.original_single_target(), Some(BattlerId::Enemy(3)));
    assert_eq!(one.reflect_target(), Some(BattlerId::Enemy(3)));
    assert!(!one.target_next(&mut game));

    // The next start forgets it.
    one.start(&mut game);
    assert_eq!(one.target(), Some(BattlerId::Enemy(3)));
    assert_eq!(one.reflect_target(), None);
    assert_eq!(one.targets.len(), 1);

    // One of several is enough for all of them.
    for targets in [[3, 1], [1, 3]] {
        let targets = targets.map(BattlerId::Enemy);
        let mut some = for_targets(&targets);
        some.kind = skill.kind.clone();
        some.start(&mut game);
        assert!(some.reflect_targets(&mut game));
        assert_eq!(some.reflect_target(), Some(BattlerId::Enemy(3)));
        assert_eq!(some.target(), Some(SOURCE));
        assert_eq!(some.original_targets(), targets);
        assert!(!some.target_next(&mut game));
    }

    let mut party = for_party(Side::Enemies);
    party.kind = skill.kind.clone();
    party.start(&mut game);
    assert!(party.reflect_targets(&mut game));
    assert_eq!(party.reflect_target(), Some(BattlerId::Enemy(3)));
    for id in 1..=4 {
        assert_eq!(party.target(), Some(BattlerId::Actor(id)));
        assert_eq!(party.original_targets().len(), 4);
        assert_eq!(party.target_next(&mut game), id < 4);
    }

    // Not from the own side, nor that of an item or with the extension
    let mut own = started(&mut game, skill.clone());
    own.source = BattlerId::Enemy(0);
    assert!(!own.reflect_targets(&mut game));
    let mut of_item = started(&mut game, skill.clone());
    of_item.kind = Kind::Skill {
        skill_id: 1,
        item_id: Some(1),
        treat_enemies_as_if_in_front_row: false,
    };
    assert!(!of_item.reflect_targets(&mut game));
    db(&mut game).skills[0].easyrpg_ignore_reflect = true;
    let mut ignoring = started(&mut game, skill);
    assert!(!ignoring.reflect_targets(&mut game));
}

#[test]
fn another_target_for_a_dead_one() {
    for (target, next) in [
        (BattlerId::Enemy(0), BattlerId::Enemy(1)),
        (BattlerId::Actor(1), BattlerId::Actor(2)),
    ] {
        let mut game = battle();
        kill(&mut game, target);
        let algorithm = started(&mut game, for_targets(&[target]));
        assert_eq!(algorithm.target(), Some(next));
    }
}

#[test]
fn repetitions() {
    let targets = [BattlerId::Enemy(1), BattlerId::Enemy(2)];
    let mut game = battle();
    let mut algorithm = for_targets(&targets);
    algorithm.set_repeat(3);

    let mut valid = algorithm.clone();
    assert!(!valid.repeat_next(&mut game, true));
    assert_eq!(valid.current_repeat(), 0);
    valid.start(&mut game);
    assert!(valid.repeat_next(&mut game, true));
    assert_eq!(valid.current_repeat(), 1);

    let mut any = algorithm.clone();
    assert!(any.repeat_next(&mut game, false));
    any.start(&mut game);
    assert_eq!(any.current_repeat(), 1);
    assert!(any.repeat_next(&mut game, true));
    assert_eq!(any.current_repeat(), 2);

    // 2000: all repetitions for one target after the other
    let mut in_2000 = algorithm.clone();
    in_2000.start(&mut game);
    for has_next in [true, false] {
        for repeat in 1..3 {
            assert!(in_2000.repeat_next(&mut game, true));
            assert_eq!(in_2000.current_repeat(), repeat);
        }
        assert!(!in_2000.repeat_next(&mut game, true));
        assert_eq!(in_2000.current_repeat(), 0);
        assert_eq!(in_2000.target_next(&mut game), has_next);
    }

    // 2003: all targets in each repetition
    let mut in_2003 = algorithm;
    for repeat in 0..3 {
        in_2003.start(&mut game);
        assert_eq!(in_2003.current_repeat(), repeat);
        assert!(in_2003.target_next(&mut game));
        assert!(!in_2003.target_next(&mut game));
        assert_eq!(in_2003.repeat_next(&mut game, false), repeat < 2);
    }
    assert_eq!(in_2003.current_repeat(), 0);
}

#[test]
fn combos() {
    let mut game = battle_with(0);
    let mut algorithm = Algorithm::none(SOURCE);
    algorithm.set_repeat(3);
    algorithm.apply_combo_hits_multiplier(2);
    for repeat in 0..5 {
        assert_eq!(algorithm.current_repeat(), repeat);
        assert!(algorithm.repeat_next(&mut game, false));
    }
    assert!(!algorithm.repeat_next(&mut game, false));
    assert_eq!(algorithm.current_repeat(), 0);
}

#[test]
fn switches() {
    let mut game = battle_with(0);
    db(&mut game).switches = vec![lcf::Switch::default(); 10];
    let mut algorithm = Algorithm::none(SOURCE);
    algorithm.effect.switch_id = 7;
    assert_eq!(algorithm.apply_switch_effect(&mut game), 7);
    assert!(game.switches.get(7));

    game.switches.set(4, true);
    algorithm.set_switch_enable(1);
    algorithm.set_switch_disable(4);
    algorithm.process_post_action_switches(&mut game);
    assert!(game.switches.get(1));
    assert!(!game.switches.get(4));
}

/// A change of 100 of 200 points, and how much of it is possible
const CHANGES: [(i32, i32); 5] = [(0, 0), (-50, -50), (50, 50), (-999, -100), (999, 100)];

#[test]
fn change_of_hp() {
    for (value, real) in CHANGES {
        for is_absorbed in [false, true] {
            let mut game = battle();
            for id in [SOURCE, TARGET] {
                setup(&mut game, id, [200, 0, 1, 1, 1, 1]);
                set_hp(&mut game, id, 100);
            }
            let mut algorithm = started(&mut game, for_targets(&[TARGET]));
            algorithm.effect.hp = Change {
                is_absorbed,
                ..change(value)
            };
            assert_eq!(algorithm.apply_hp_effect(&mut game), real);
            let absorbed = if is_absorbed { real } else { 0 };
            assert_eq!(hp(&game, SOURCE), 100 - absorbed);
            assert_eq!(hp(&game, TARGET), 100 + real);

            set_hp(&mut game, SOURCE, 100);
            if real != -100 {
                kill(&mut game, TARGET);
            }
            assert_eq!(algorithm.apply_hp_effect(&mut game), 0);
            assert_eq!([hp(&game, SOURCE), hp(&game, TARGET)], [100, 0]);
        }
    }
}

#[test]
fn change_of_sp() {
    for (value, real) in CHANGES {
        for is_absorbed in [false, true] {
            let mut game = battle();
            for id in [SOURCE, TARGET] {
                setup(&mut game, id, [1, 200, 1, 1, 1, 1]);
                set_sp(&mut game, id, 100);
            }
            let mut algorithm = started(&mut game, for_targets(&[TARGET]));
            algorithm.effect.sp = Change {
                is_absorbed,
                ..change(value)
            };
            assert_eq!(algorithm.apply_sp_effect(&mut game), real);
            let absorbed = if is_absorbed { real } else { 0 };
            assert_eq!(sp(&game, SOURCE), 100 - absorbed);
            assert_eq!(sp(&game, TARGET), 100 + real);
        }
    }
}

/// Attack, defense, spirit, agility
fn parameters(game: &Game, id: BattlerId) -> [i32; 4] {
    let (env, battler) = (&game.env, game.battler(id));
    let all = Weapon::All;
    [
        battler.atk(env, all),
        battler.def(env, all),
        battler.spi(env, all),
        battler.agi(env, all),
    ]
}

fn parameter_effects(effect: &Effect) -> [Change; 4] {
    [effect.atk, effect.def, effect.spi, effect.agi]
}

#[test]
fn change_of_parameters() {
    type Apply = fn(&mut Algorithm, &mut Game) -> i32;
    let functions: [Apply; 4] = [
        Algorithm::apply_atk_effect,
        Algorithm::apply_def_effect,
        Algorithm::apply_spi_effect,
        Algorithm::apply_agi_effect,
    ];
    // From half to twice the value
    for (value, real) in [(0, 0), (-50, -50), (50, 50), (-999, -100), (999, 200)] {
        for is_absorbed in [false, true] {
            let mut game = battle();
            for id in [SOURCE, TARGET] {
                setup(&mut game, id, [1, 0, 200, 200, 200, 200]);
            }
            let mut algorithm = started(&mut game, for_targets(&[TARGET]));
            let effect = &mut algorithm.effect;
            let changed = Change {
                is_absorbed,
                ..change(value)
            };
            (effect.atk, effect.def) = (changed, changed);
            (effect.spi, effect.agi) = (changed, changed);
            let results = functions.map(|apply| apply(&mut algorithm, &mut game));
            assert_eq!(results, [real; 4]);
            assert_eq!(parameters(&game, TARGET), [200 + real; 4]);
            // The source can lose only half of what it has.
            let absorbed = if is_absorbed { real.min(100) } else { 0 };
            assert_eq!(parameters(&game, SOURCE), [200 - absorbed; 4]);
        }
    }
}

#[test]
fn change_of_states() {
    use StateChange::*;
    let id = 3;
    // Whether it was there, whether it changes, whether it is there then
    for (change, before, is_changed, after) in [
        (Inflicted, true, true, true),
        (Inflicted, false, true, true),
        (AlreadyInflicted, true, false, true),
        (AlreadyInflicted, false, false, false),
        (Healed, true, true, false),
        (Healed, false, false, false),
        (HealedByAttack, true, true, false),
        (HealedByAttack, false, false, false),
    ] {
        for all in [false, true] {
            let mut game = battle();
            let mut algorithm = started(&mut game, for_targets(&[TARGET]));
            if before {
                add_state(&mut game, TARGET, id);
            }
            let effect = state_effect(id, change);
            algorithm.effect.states = vec![effect];
            if all {
                algorithm.apply_state_effects(&mut game);
            } else {
                assert_eq!(algorithm.apply_state_effect(&mut game, effect), is_changed);
            }
            assert_eq!(game.battler(TARGET).has_state(id), after, "{change:?}");
        }
    }

    let mut game = battle();
    let mut algorithm = started(&mut game, for_targets(&[TARGET]));
    algorithm.effect.states = [2, 3, 4].map(|id| state_effect(id, Inflicted)).to_vec();
    algorithm.effect.states.push(state_effect(3, Healed));
    algorithm.apply_state_effects(&mut game);
    let states = [2, 3, 4].map(|id| game.battler(TARGET).has_state(id));
    assert_eq!(states, [true, false, true]);
}

#[test]
fn death_and_revival() {
    use StateChange::*;
    for (change, is_dead, recovers, hp_after) in [
        (Inflicted, true, 0, 0),
        (Inflicted, false, 0, 0),
        (Healed, true, 0, 1),
        (Healed, true, 50, 50),
        (Healed, true, 999, 100),
        (Healed, true, -50, 1),
        (Healed, false, 0, 100),
        (HealedByAttack, true, 0, 1),
        (HealedByAttack, false, 0, 100),
    ] {
        let mut game = battle();
        setup(&mut game, TARGET, [100, 0, 1, 1, 1, 1]);
        let mut algorithm = started(&mut game, for_targets(&[TARGET]));
        if is_dead {
            kill(&mut game, TARGET);
        }
        algorithm.effect.hp.set(recovers);
        algorithm.effect.states = vec![state_effect(State::DEATH_ID, change)];
        algorithm.apply_state_effects(&mut game);
        assert_eq!(
            hp(&game, TARGET),
            hp_after,
            "{change:?} {is_dead} {recovers}"
        );
    }
}

#[test]
fn shift_of_attributes() {
    for shift in [1, -1] {
        let mut game = battle();
        let mut algorithm = started(&mut game, for_targets(&[TARGET]));
        assert_eq!(
            algorithm.apply_attribute_shift_effect(&mut game, (3, shift)),
            shift
        );
        assert_eq!(game.battler(TARGET).attribute_rate_shift(3), shift);
        assert_eq!(
            algorithm.apply_attribute_shift_effect(&mut game, (3, shift)),
            0
        );
        assert_eq!(game.battler(TARGET).attribute_rate_shift(3), shift);
        assert_eq!(game.battler(TARGET).attribute_rate_shift(5), 0);
        algorithm.effect.attributes = vec![(3, -shift), (5, shift)];
        algorithm.apply_attribute_shift_effects(&mut game);
        assert_eq!(game.battler(TARGET).attribute_rate_shift(3), 0);
        assert_eq!(game.battler(TARGET).attribute_rate_shift(5), shift);
    }
}

// The kinds

#[test]
fn simple_kinds() {
    type New = fn(BattlerId) -> Algorithm;
    let kinds: [(New, i32); 5] = [
        (Algorithm::none, BattlerAnimation::POSE_IDLE),
        (Algorithm::do_nothing, BattlerAnimation::POSE_IDLE),
        (Algorithm::defend, BattlerAnimation::POSE_DEFEND),
        (Algorithm::observe, BattlerAnimation::POSE_IDLE),
        (Algorithm::charge, BattlerAnimation::POSE_IDLE),
    ];
    for (new, pose) in kinds {
        let mut game = battle();
        let mut algorithm = new(SOURCE);
        let kind = algorithm.kind.clone();
        game.battler_data_mut(SOURCE).set_algorithm(new(SOURCE));
        assert_eq!(game.battler_data(SOURCE).defending, kind == Kind::Defend);
        assert_eq!(algorithm.source_pose(&game), pose);
        assert!(algorithm.action_is_possible(&game));
        // Only an enemy says something in 2003.
        assert_eq!(algorithm.start_message(&game, 0), "");
        algorithm.start(&mut game);
        assert_eq!(algorithm.target(), Some(SOURCE));
        assert!(algorithm.execute(&mut game));
        assert!(!game.battler_data(SOURCE).charged);
        algorithm.apply_all(&mut game);
        assert_eq!(game.battler_data(SOURCE).charged, kind == Kind::Charge);
        assert!(!algorithm.target_next(&mut game));
        assert_eq!(game.battler_data(SOURCE).defending, kind == Kind::Defend);
    }
}

#[test]
fn another_action_ends_the_defending() {
    let mut game = battle_with(0);
    let data = game.battler_data_mut(SOURCE);
    data.set_algorithm(Algorithm::defend(SOURCE));
    assert!(data.defending);
    data.set_algorithm(Algorithm::none(SOURCE));
    assert!(!data.defending);
}

#[test]
fn self_destruct() {
    let mut game = battle();
    db(&mut game).states[1].release_by_damage = 100;
    add_state(&mut game, SOURCE, 2);
    let mut algorithm = Algorithm::self_destruct(&game, TARGET, Side::Allies);
    assert_eq!(algorithm.source_pose(&game), BattlerAnimation::POSE_IDLE);
    assert!(algorithm.action_is_possible(&game));
    algorithm.start(&mut game);
    for id in 1..=4 {
        let target = BattlerId::Actor(id);
        assert_eq!(algorithm.target(), Some(target));
        assert!(algorithm.execute(&mut game));
        assert!(algorithm.effect.hp.is_set && algorithm.effect.hp.value < 0);
        assert_eq!(game.battler(TARGET).is_hidden(), id > 1);
        algorithm.apply_all(&mut game);
        assert!(game.battler(TARGET).is_hidden());
        assert!(!game.battler(target).has_state(2));
        // It explodes only once.
        let timer = &mut game.battle.enemies[0].explode_timer;
        assert_eq!(*timer, if id == 1 { enemy::EXPLODE_FRAMES } else { 5 });
        *timer = 5;
        assert_eq!(algorithm.target_next(&mut game), id < 4);
    }
}

#[test]
fn escape_and_transform() {
    let mut game = battle();
    let mut algorithm = Algorithm::escape(TARGET);
    assert_eq!(
        algorithm.source_pose(&game),
        BattlerAnimation::POSE_WALK_RIGHT
    );
    algorithm.start(&mut game);
    assert_eq!(algorithm.target(), Some(TARGET));
    assert!(algorithm.execute(&mut game));
    algorithm.apply_all(&mut game);
    assert!(game.battler(TARGET).is_hidden());
    assert_eq!(game.battle.enemies[0].death_timer, enemy::DEATH_FRAMES);
    assert!(!algorithm.target_next(&mut game));

    let mut game = battle();
    let mut algorithm = Algorithm::transform(TARGET, 10);
    algorithm.start(&mut game);
    assert_eq!(algorithm.target(), Some(TARGET));
    assert!(algorithm.execute(&mut game));
    assert_eq!(game.battle.enemies[0].enemy_id, 1);
    algorithm.apply_all(&mut game);
    assert_eq!(game.battle.enemies[0].enemy_id, 10);
    assert!(!algorithm.target_next(&mut game));
}

#[test]
fn items_that_can_be_used() {
    let mut game = battle_with(0);
    let algorithm = item_for(&game, Target::One(BattlerId::Actor(2)));
    assert_eq!(algorithm.source_pose(&game), BattlerAnimation::POSE_ITEM);
    assert!(!algorithm.action_is_possible(&game));
    game.party.add_item(&game.env, 1, 1);
    assert!(algorithm.action_is_possible(&game));
    for r#type in 0..20 {
        db(&mut game).items[0].r#type = r#type;
        let is_valid = [Item::TYPE_MEDICINE, Item::TYPE_SWITCH].contains(&r#type);
        assert_eq!(algorithm.is_target_valid(&game, SOURCE), is_valid);
        assert_eq!(algorithm.start_se(&game).is_some(), is_valid);
    }
}

#[test]
fn switch_by_an_item() {
    let mut game = battle_with(0);
    let item = &mut db(&mut game).items[0];
    (item.r#type, item.switch_id) = (Item::TYPE_SWITCH, 5);
    game.party.add_item(&game.env, 1, 1);
    let mut algorithm = item_for(&game, Target::None);
    algorithm.start(&mut game);
    assert_eq!(algorithm.target(), Some(SOURCE));
    assert_eq!(game.party.item_count(1), 0);
    assert!(algorithm.execute(&mut game));
    assert_eq!(algorithm.effect.switch_id, 5);
}

#[test]
fn medicine() {
    let target = BattlerId::Actor(2);
    let run = |edit: fn(&mut Item), prepare: fn(&mut Game)| {
        let mut game = battle();
        setup(&mut game, target, [200, 200, 1, 1, 1, 1]);
        set_hp(&mut game, target, 100);
        set_sp(&mut game, target, 100);
        let item = &mut db(&mut game).items[0];
        item.r#type = Item::TYPE_MEDICINE;
        edit(item);
        game.party.add_item(&game.env, 1, 1);
        let mut algorithm = item_for(&game, Target::One(target));
        algorithm.start(&mut game);
        assert_eq!(game.party.item_count(1), 0);
        prepare(&mut game);
        assert!(algorithm.execute(&mut game));
        assert!(algorithm.effect.positive);
        let effect = algorithm.effect.clone();
        algorithm.apply_all(&mut game);
        assert!(!algorithm.target_next(&mut game));
        (effect.hp.value, effect.sp.value, effect.states)
    };
    let alive = |_: &mut Game| {};
    let dead = |game: &mut Game| kill(game, BattlerId::Actor(2));
    let recover_hp = |item: &mut Item| (item.recover_hp, item.recover_hp_rate) = (20, 100);
    assert_eq!(run(recover_hp, alive), (220, 0, vec![]));
    assert_eq!(run(recover_hp, dead), (0, 0, vec![]));
    let recover_sp = |item: &mut Item| (item.recover_sp, item.recover_sp_rate) = (20, 100);
    assert_eq!(run(recover_sp, alive), (0, 220, vec![]));
    assert_eq!(run(recover_sp, dead), (0, 220, vec![]));
    let ko_only = |item: &mut Item| {
        item.ko_only = true;
        (item.recover_hp, item.recover_sp) = (20, 20);
    };
    assert_eq!(run(ko_only, alive), (0, 0, vec![]));
    assert_eq!(run(ko_only, dead), (0, 20, vec![]));

    let heals = |id| vec![state_effect(id, StateChange::Healed)];
    let heal = |item: &mut Item| item.state_set = vec![false, true];
    let ill = |game: &mut Game| add_state(game, BattlerId::Actor(2), 2);
    assert_eq!(run(heal, ill), (0, 0, heals(2)));
    let revive = |item: &mut Item| item.state_set = vec![true];
    assert_eq!(run(revive, dead), (0, 0, heals(1)));
    let revive_with_hp = |item: &mut Item| {
        item.state_set = vec![true];
        (item.recover_hp, item.recover_hp_rate) = (20, 100);
    };
    assert_eq!(run(revive_with_hp, dead), (220, 0, heals(1)));
}

#[test]
fn skills_that_can_be_used() {
    let mut game = battle();
    setup(&mut game, SOURCE, [200, 200, 1, 1, 1, 1]);
    skill(&mut game).sp_cost = 20;
    let algorithm = skill_for(&mut game, BattlerId::Actor(2));
    assert_eq!(algorithm.source_pose(&game), BattlerAnimation::POSE_SKILL);
    set_sp(&mut game, SOURCE, 0);
    assert!(!algorithm.action_is_possible(&game));
    set_sp(&mut game, SOURCE, 200);
    assert!(algorithm.action_is_possible(&game));

    let (skill, item) = (game.env.db.skills[0].clone(), game.env.db.items[0].clone());
    let target = Target::One(BattlerId::Actor(2));
    let of_item = Algorithm::skill(&game, SOURCE, target, &skill, Some(&item));
    assert!(!of_item.action_is_possible(&game));
    game.party.add_item(&game.env, 1, 1);
    assert!(of_item.action_is_possible(&game));
}

#[test]
fn targets_of_skills() {
    let target = BattlerId::Actor(2);
    let mut game = battle();
    setup(&mut game, target, [200, 200, 1, 1, 1, 1]);
    let algorithm = skill_for(&mut game, target);
    assert!(algorithm.is_target_valid(&game, target));
    game.battler_data_mut(target).hidden = true;
    assert!(!algorithm.is_target_valid(&game, target));
    game.battler_data_mut(target).hidden = false;
    kill(&mut game, target);
    assert!(!algorithm.is_target_valid(&game, target));
    skill(&mut game).state_effects = vec![true];
    for (scope, is_valid) in [(Skill::SCOPE_ENEMY, false), (Skill::SCOPE_ALLY, true)] {
        for is_reverse in [false, true] {
            skill(&mut game).scope = scope;
            skill(&mut game).reverse_state_effect = is_reverse;
            assert_eq!(algorithm.is_target_valid(&game, target), is_valid);
        }
    }
}

#[test]
fn costs_of_skills() {
    let mut game = battle();
    setup(&mut game, SOURCE, [200, 200, 1, 1, 1, 1]);
    skill(&mut game).sp_cost = 20;
    let mut algorithm = skill_for(&mut game, SOURCE);
    algorithm.start(&mut game);
    assert_eq!(sp(&game, SOURCE), 180);

    for (r#type, left) in [(Item::TYPE_SPECIAL, 0), (Item::TYPE_WEAPON, 1)] {
        db(&mut game).items[0].r#type = r#type;
        let (skill, item) = (game.env.db.skills[0].clone(), game.env.db.items[0].clone());
        game.party.add_item(&game.env, 1, 1);
        assert_eq!(game.party.item_count(1), 1);
        let mut of_item = Algorithm::skill(&game, SOURCE, Target::None, &skill, Some(&item));
        of_item.start(&mut game);
        assert_eq!(game.party.item_count(1), left);
        assert_eq!(sp(&game, SOURCE), 180);
    }
}

#[test]
fn kinds_of_skills() {
    let mut game = battle();
    skill(&mut game).switch_id = 7;
    let mut algorithm = skill_for(&mut game, SOURCE);
    algorithm.start(&mut game);
    for r#type in 0..10 {
        for scope in 0..10 {
            let skill = skill(&mut game);
            (skill.r#type, skill.scope) = (r#type, scope);
            let is_normal = algo::is_normal_or_subskill(skill);
            let is_positive = is_normal && !algo::skill_targets_enemies(skill);
            let is_success = algorithm.execute(&mut game);
            assert_eq!(algorithm.effect.positive, is_positive);
            // Teleport and escape do nothing, but that well.
            assert!(is_success || is_normal);
            let switch_id = if r#type == Skill::TYPE_SWITCH { 7 } else { 0 };
            assert_eq!(algorithm.effect.switch_id, switch_id);
        }
    }
}

fn affect_all(skill: &mut Skill) {
    (skill.affect_hp, skill.affect_sp) = (true, true);
    affect_parameters(skill);
}

fn affect_parameters(skill: &mut Skill) {
    (skill.affect_attack, skill.affect_defense) = (true, true);
    (skill.affect_spirit, skill.affect_agility) = (true, true);
    skill.state_effects = vec![false, true];
    skill.attribute_effects = vec![true];
    skill.affect_attr_defence = true;
}

const SCOPES: [(i32, bool); 2] = [(Skill::SCOPE_ALLY, true), (Skill::SCOPE_ENEMY, false)];

#[test]
fn skill_misses() {
    for (scope, positive) in SCOPES {
        for absorb in [false, true] {
            let mut game = battle();
            let mut algorithm = skill_for(&mut game, TARGET);
            let skill = skill(&mut game);
            affect_all(skill);
            (skill.scope, skill.absorb_damage) = (scope, absorb);
            (skill.power, skill.hit) = (1, 0);
            algorithm.start(&mut game);
            assert!(!algorithm.execute(&mut game));
            let nothing = Effect {
                positive,
                ..Default::default()
            };
            assert_eq!(algorithm.effect, nothing);
        }
    }
}

#[test]
fn hp_by_skills() {
    struct Case {
        scope: i32,
        flip: bool,
        absorb: bool,
        physical_rate: i32,
        power: i32,
    }
    let run = |case: Case| {
        let mut game = battle();
        setup(&mut game, TARGET, [200, 0, 1, 1, 1, 1]);
        db(&mut game).states[1].release_by_damage = 100;
        add_state(&mut game, TARGET, 2);
        let mut algorithm = skill_for(&mut game, TARGET);
        if case.flip {
            flip_attribute(&mut game);
        }
        let skill = skill(&mut game);
        (skill.affect_hp, skill.scope) = (true, case.scope);
        (skill.absorb_damage, skill.power) = (case.absorb, case.power);
        skill.physical_rate = case.physical_rate;
        algorithm.start(&mut game);
        let is_success = algorithm.execute(&mut game);
        let (hp, states) = (algorithm.effect.hp, algorithm.effect.states);
        assert_eq!(hp.is_set, is_success);
        let healed = state_effect(2, StateChange::HealedByAttack);
        assert!(states.is_empty() || states == [healed]);
        (hp.is_set, hp.value, hp.is_absorbed, !states.is_empty())
    };
    let (ally, enemy) = (Skill::SCOPE_ALLY, Skill::SCOPE_ENEMY);
    #[rustfmt::skip]
    let cases = [
        // scope, flip, absorb, physical rate, power; set, value, absorbed, state healed
        ((ally, false, false, 0, 1), (true, 1, false, false)),
        ((ally, false, true, 0, 1), (true, 1, false, false)),
        ((ally, false, false, 0, 999_999), (true, 9_999, false, false)),
        ((ally, true, false, 0, 1), (true, -1, false, false)),
        // Healing that hurts does not kill.
        ((ally, true, false, 0, 999_999), (true, -199, false, false)),
        ((ally, false, false, 0, 0), (false, 0, false, false)),
        ((ally, false, true, 0, 0), (false, 0, false, false)),
        ((enemy, false, false, 10, 1), (true, -1, false, true)),
        ((enemy, false, false, 0, 1), (true, -1, false, false)),
        ((enemy, false, true, 10, 1), (true, -1, true, false)),
        ((enemy, false, false, 0, 999_999), (true, -9_999, false, false)),
        ((enemy, false, true, 0, 999_999), (true, -200, true, false)),
        ((enemy, true, false, 10, 1), (true, 1, false, true)),
        ((enemy, true, false, 0, 1), (true, 1, false, false)),
        ((enemy, true, true, 10, 1), (true, 1, true, false)),
        ((enemy, true, false, 0, 999_999), (true, 9_999, false, false)),
        ((enemy, true, true, 0, 999_999), (true, 9_999, true, false)),
        ((enemy, false, false, 0, 0), (true, 0, false, false)),
        ((enemy, false, true, 0, 0), (false, 0, false, false)),
    ];
    for ((scope, flip, absorb, physical_rate, power), result) in cases {
        let case = Case {
            scope,
            flip,
            absorb,
            physical_rate,
            power,
        };
        // With a physical rate the attack of the source counts, too. Only the sign matters.
        let (is_set, value, is_absorbed, heals) = run(case);
        let value = if physical_rate > 0 {
            value.signum()
        } else {
            value
        };
        let name = (scope, flip, absorb, physical_rate, power);
        assert_eq!((is_set, value, is_absorbed, heals), result, "{name:?}");
    }
}

#[test]
fn sp_by_skills() {
    let (ally, enemy) = (Skill::SCOPE_ALLY, Skill::SCOPE_ENEMY);
    #[rustfmt::skip]
    let cases = [
        // scope, flip, absorb, SP, power; change
        ((ally, false, false, 100, 1), Some((1, false))),
        ((ally, false, true, 100, 1), Some((1, false))),
        ((ally, false, false, 200, 9_999), None),
        ((ally, true, false, 100, 1), Some((-1, false))),
        ((ally, true, true, 100, 1), Some((-1, false))),
        ((ally, true, false, 0, 9_999), None),
        ((ally, false, false, 100, 0), None),
        ((enemy, false, false, 100, 1), Some((-1, false))),
        ((enemy, false, true, 100, 1), Some((-1, true))),
        ((enemy, false, false, 0, 9_999), None),
        ((enemy, false, true, 0, 9_999), None),
        ((enemy, true, false, 100, 1), Some((1, false))),
        ((enemy, true, true, 100, 1), Some((1, true))),
        ((enemy, true, false, 200, 9_999), None),
        // More than the target can have
        ((enemy, true, true, 200, 9_999), Some((9_999, true))),
        ((enemy, false, false, 100, 0), None),
    ];
    for (case, result) in cases {
        let (scope, flip, absorb, target_sp, power) = case;
        let mut game = battle();
        setup(&mut game, TARGET, [200, 200, 1, 1, 1, 1]);
        set_sp(&mut game, TARGET, target_sp);
        let mut algorithm = skill_for(&mut game, TARGET);
        if flip {
            flip_attribute(&mut game);
        }
        let skill = skill(&mut game);
        (skill.affect_sp, skill.scope) = (true, scope);
        (skill.absorb_damage, skill.power) = (absorb, power);
        algorithm.start(&mut game);
        assert_eq!(algorithm.execute(&mut game), result.is_some());
        let sp = algorithm.effect.sp;
        assert_eq!(
            sp.is_set.then_some((sp.value, sp.is_absorbed)),
            result,
            "{case:?}"
        );
    }
}

#[test]
fn parameters_by_skills() {
    for index in 0..4 {
        for (scope, positive) in SCOPES {
            for (flip, absorb, enable) in [
                (false, false, false),
                (false, true, false),
                (false, true, true),
                (true, false, false),
                (true, true, false),
            ] {
                let mut game = battle();
                setup(&mut game, TARGET, [200, 200, 100, 100, 100, 100]);
                let mut algorithm = skill_for(&mut game, TARGET);
                if flip {
                    flip_attribute(&mut game);
                }
                let skill = skill(&mut game);
                *[
                    &mut skill.affect_attack,
                    &mut skill.affect_defense,
                    &mut skill.affect_spirit,
                    &mut skill.affect_agility,
                ][index] = true;
                (skill.scope, skill.power) = (scope, 1);
                skill.absorb_damage = absorb;
                skill.easyrpg_enable_stat_absorbing = enable;
                algorithm.start(&mut game);
                assert!(algorithm.execute(&mut game));
                let increases = positive != flip;
                let mut expected = [Change::default(); 4];
                expected[index] = Change {
                    value: if increases { 1 } else { -1 },
                    is_set: true,
                    is_absorbed: absorb && enable && !positive,
                };
                assert_eq!(parameter_effects(&algorithm.effect), expected);

                // Nothing without power or at the limit
                let (mut target, env) = game.battler_mut(TARGET);
                let limit = if increases { 9_999 } else { -9_999 };
                target.change_atk_modifier(env, limit);
                target.change_def_modifier(env, limit);
                target.change_spi_modifier(env, limit);
                target.change_agi_modifier(env, limit);
                for power in [999, 0] {
                    db(&mut game).skills[0].power = power;
                    assert!(!algorithm.execute(&mut game));
                    let nothing = [Change::default(); 4];
                    assert_eq!(parameter_effects(&algorithm.effect), nothing);
                }
            }
        }
    }
}

#[test]
fn states_by_skills() {
    for (scope, positive) in SCOPES {
        for reverse in [false, true] {
            for (has_state, rate) in [(true, 100), (false, 100), (false, 0)] {
                let mut game = battle();
                db(&mut game).states[1].b_rate = rate;
                let mut algorithm = skill_for(&mut game, TARGET);
                let skill = skill(&mut game);
                skill.state_effects = vec![false, true];
                (skill.scope, skill.reverse_state_effect) = (scope, reverse);
                algorithm.start(&mut game);
                if has_state {
                    add_state(&mut game, TARGET, 2);
                }
                let heals = positive != reverse;
                let change = match (heals, has_state) {
                    (true, true) => Some(StateChange::Healed),
                    (true, false) => None,
                    (false, true) => Some(StateChange::AlreadyInflicted),
                    (false, false) => (rate == 100).then_some(StateChange::Inflicted),
                };
                assert_eq!(algorithm.execute(&mut game), change.is_some());
                let expected: Vec<_> = change.map(|it| state_effect(2, it)).into_iter().collect();
                assert_eq!(algorithm.effect.states, expected);
            }
        }
    }
}

#[test]
fn revival_by_skills() {
    for (affect_hp, power, hp) in [
        (false, 0, 0),
        (false, 50, 100),
        (false, 100, 200),
        (true, 75, 75),
    ] {
        let mut game = battle();
        setup(&mut game, TARGET, [200, 0, 1, 1, 1, 1]);
        let mut algorithm = skill_for(&mut game, TARGET);
        let skill = skill(&mut game);
        skill.state_effects = vec![true];
        skill.scope = Skill::SCOPE_ALLY;
        (skill.affect_hp, skill.power) = (affect_hp, power);
        kill(&mut game, TARGET);
        algorithm.start(&mut game);
        assert_eq!(algorithm.target(), Some(TARGET));
        assert!(algorithm.execute(&mut game));
        let effect = &algorithm.effect;
        assert!(effect.revived);
        assert_eq!(effect.states, [state_effect(1, StateChange::Healed)]);
        assert_eq!((effect.hp.is_set, effect.hp.value), (hp > 0, hp));
    }
}

#[test]
fn attributes_by_skills() {
    for (scope, positive) in SCOPES {
        let shift = if positive { 1 } else { -1 };
        let mut game = battle();
        let mut algorithm = skill_for(&mut game, TARGET);
        let skill = skill(&mut game);
        skill.attribute_effects = vec![true];
        (skill.affect_attr_defence, skill.scope) = (true, scope);
        algorithm.start(&mut game);
        assert!(algorithm.execute(&mut game));
        assert_eq!(algorithm.effect.attributes, [(1, shift)]);
        // Only once
        algorithm.apply_all(&mut game);
        assert!(!algorithm.execute(&mut game));
        assert_eq!(algorithm.effect.attributes, []);
    }
}

#[test]
fn nothing_else_after_deadly_damage() {
    for absorb in [false, true] {
        let mut game = battle();
        setup(&mut game, TARGET, [200, 200, 1, 1, 1, 1]);
        set_hp(&mut game, TARGET, 1);
        let mut algorithm = skill_for(&mut game, TARGET);
        let skill = skill(&mut game);
        affect_all(skill);
        (skill.scope, skill.power) = (Skill::SCOPE_ENEMY, 999);
        skill.absorb_damage = absorb;
        algorithm.start(&mut game);
        assert!(algorithm.execute(&mut game));
        let hp = algorithm.effect.hp;
        assert!(hp.is_set && hp.value <= -1);
        let only_hp = Effect {
            hp: Change {
                is_absorbed: absorb,
                ..hp
            },
            ..Effect::succeeds()
        };
        assert_eq!(algorithm.effect, only_hp);
    }
}

#[test]
fn no_attributes_after_the_state_of_death() {
    for (scope, reverse) in [(Skill::SCOPE_ENEMY, false), (Skill::SCOPE_ALLY, true)] {
        let mut game = battle();
        db(&mut game).states[0].b_rate = 100;
        setup(&mut game, TARGET, [200, 200, 50, 50, 50, 50]);
        set_hp(&mut game, TARGET, 100);
        set_sp(&mut game, TARGET, 100);
        let mut algorithm = skill_for(&mut game, TARGET);
        let skill = skill(&mut game);
        affect_all(skill);
        skill.state_effects = vec![true];
        (skill.scope, skill.power) = (scope, 1);
        skill.reverse_state_effect = reverse;
        algorithm.start(&mut game);
        assert!(algorithm.execute(&mut game));
        let effect = &algorithm.effect;
        assert!(effect.hp.is_set && effect.sp.is_set);
        assert!(parameter_effects(effect).iter().all(|change| change.is_set));
        assert_eq!(effect.states, [state_effect(1, StateChange::Inflicted)]);
        assert_eq!(effect.attributes, []);
    }
}

/// Without its effect on HP or SP a skill fails, whatever else it could do.
#[test]
fn nothing_else_without_damage() {
    for by_hp in [true, false] {
        let mut game = battle();
        setup(&mut game, TARGET, [200, 200, 1, 1, 1, 1]);
        let mut algorithm = skill_for(&mut game, TARGET);
        let skill = skill(&mut game);
        affect_parameters(skill);
        (skill.affect_hp, skill.affect_sp) = (by_hp, !by_hp);
        (skill.scope, skill.absorb_damage) = (Skill::SCOPE_ENEMY, true);
        skill.power = if by_hp { 0 } else { 999 };
        algorithm.start(&mut game);
        if by_hp {
            kill(&mut game, TARGET);
        } else {
            set_sp(&mut game, TARGET, 0);
        }
        assert!(!algorithm.execute(&mut game));
        assert_eq!(algorithm.effect, Effect::default());
    }
}

/// The source with weapon 1, or two weapons
fn arm(game: &mut Game, two: bool) {
    for item in &mut db(game).items[..2] {
        item.r#type = Item::TYPE_WEAPON;
    }
    let actor = game.actors.get_mut(1).unwrap();
    actor.set_equipment(&game.env, 1, 1);
    if two {
        actor.set_equipment(&game.env, 2, 2);
    }
}

#[test]
fn weapons_of_an_actor() {
    let mut game = battle_with(0);
    arm(&mut game, true);
    let ids = |game: &Game, weapon| {
        weapons(&game.env, game.actors.get(1).unwrap(), weapon).map(|item| item.map(|item| item.id))
    };
    assert_eq!(ids(&game, Weapon::All), [Some(1), Some(2)]);
    assert_eq!(ids(&game, Weapon::Primary), [Some(1), None]);
    assert_eq!(ids(&game, Weapon::Secondary), [Some(2), None]);
    assert_eq!(ids(&game, Weapon::None), [None, None]);
    // The only one is the first, whatever hand holds it.
    db(&mut game).items[0].r#type = Item::TYPE_SHIELD;
    assert_eq!(ids(&game, Weapon::All), [Some(2), None]);
}

#[test]
fn blows_of_two_weapons() {
    for hits in 1..4 {
        for combo in 1..4 {
            for (first, second) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut game = battle();
                arm(&mut game, true);
                db(&mut game).items[0].dual_attack = first;
                db(&mut game).items[1].dual_attack = second;
                let target = Target::One(TARGET);
                let new = |game: &mut Game, style| {
                    let mut algorithm = Algorithm::normal_with(game, SOURCE, target, hits, style);
                    algorithm.apply_combo_hits_multiplier(combo);
                    algorithm.start(game);
                    algorithm
                };
                let times = hits * combo;
                let twice = |is_twice| times * if is_twice { 2 } else { 1 };

                let mut combined = new(&mut game, Style::Combined);
                assert_eq!(combined.total_repetitions(), twice(first || second));
                for _ in 0..twice(first || second) {
                    assert_eq!(combined.weapon(), Weapon::All);
                    combined.repeat_next(&mut game, false);
                }

                let mut multiple = new(&mut game, Style::MultiHit);
                assert_eq!(multiple.total_repetitions(), twice(first) + twice(second));
                for _ in 0..twice(first) {
                    assert_eq!(multiple.weapon(), Weapon::Primary);
                    let pose = multiple.source_pose(&game);
                    assert_eq!(pose, BattlerAnimation::POSE_ATTACK_RIGHT);
                    multiple.repeat_next(&mut game, false);
                }
                for _ in 0..twice(second) {
                    assert_eq!(multiple.weapon(), Weapon::Secondary);
                    let pose = multiple.source_pose(&game);
                    assert_eq!(pose, BattlerAnimation::POSE_ATTACK_LEFT);
                    multiple.repeat_next(&mut game, false);
                }
            }
        }
    }
}

#[test]
fn blow_misses() {
    let mut game = battle();
    arm(&mut game, false);
    db(&mut game).items[0].hit = 0;
    let mut algorithm = Algorithm::normal(&game, SOURCE, Target::One(TARGET));
    algorithm.start(&mut game);
    assert!(!algorithm.execute(&mut game));
    assert_eq!(algorithm.effect, Effect::default());
}

#[test]
fn hp_by_blows() {
    let run = |edit: fn(&mut Database)| {
        let mut game = battle();
        setup(&mut game, TARGET, [200, 0, 1, 1, 1, 1]);
        arm(&mut game, false);
        db(&mut game).items[0].hit = 100;
        db(&mut game).states[1].release_by_damage = 100;
        edit(db(&mut game));
        add_state(&mut game, TARGET, 2);
        let mut algorithm = Algorithm::normal(&game, SOURCE, Target::One(TARGET));
        algorithm.start(&mut game);
        assert!(algorithm.execute(&mut game));
        assert!(algorithm.effect.hp.is_set);
        let states = algorithm.effect.states.clone();
        let hp = algorithm.effect.hp.value;
        algorithm.apply_all(&mut game);
        (hp, states, game.battler(TARGET).is_dead())
    };
    let healed = [state_effect(2, StateChange::HealedByAttack)];
    let (hp, states, is_dead) = run(|_| {});
    assert!(hp <= 0 && !is_dead);
    assert_eq!(states, healed);
    let (hp, states, is_dead) = run(|db| {
        db.attributes[0].c_rate = -100;
        db.items[0].attribute_set = vec![true];
    });
    assert!(hp >= 0 && !is_dead);
    assert_eq!(states, healed);
    // Who dies keeps the states.
    let (hp, states, is_dead) = run(|db| db.items[0].atk_points1 = 99_999);
    assert!(hp <= -200 && is_dead);
    assert_eq!(states, []);
}

#[test]
fn states_by_blows() {
    for (reverse, has_state, change) in [
        // Unlike a skill
        (false, true, None),
        (false, false, Some(StateChange::Inflicted)),
        (true, true, Some(StateChange::Healed)),
        (true, false, None),
    ] {
        let mut game = battle();
        setup(&mut game, TARGET, [200, 0, 1, 1, 1, 1]);
        arm(&mut game, false);
        let item = &mut db(&mut game).items[0];
        (item.hit, item.state_chance) = (100, 100);
        item.state_set = vec![false, true];
        item.reverse_state_effect = reverse;
        db(&mut game).states[1].b_rate = 100;
        let mut algorithm = Algorithm::normal(&game, SOURCE, Target::One(TARGET));
        algorithm.start(&mut game);
        if has_state {
            add_state(&mut game, TARGET, 2);
        }
        assert!(algorithm.execute(&mut game));
        let expected: Vec<_> = change.map(|it| state_effect(2, it)).into_iter().collect();
        assert_eq!(algorithm.effect.states, expected);
    }
}

/// One weapon heals the state that the other one inflicts: in the order of the weapons.
#[test]
fn states_by_two_weapons() {
    use StateChange::*;
    for (first_heals, second_heals, has_state, changes) in [
        (true, false, true, vec![Healed, Inflicted]),
        (true, false, false, vec![Inflicted]),
        (false, true, true, vec![Healed]),
        (false, true, false, vec![Inflicted, Healed]),
        (true, true, true, vec![Healed]),
        (false, false, false, vec![Inflicted]),
    ] {
        let mut game = battle();
        setup(&mut game, TARGET, [200, 0, 1, 1, 1, 1]);
        arm(&mut game, true);
        for (item, heals) in { &mut db(&mut game).items }
            .iter_mut()
            .zip([first_heals, second_heals])
        {
            (item.hit, item.state_chance) = (100, 100);
            item.state_set = vec![false, true];
            item.reverse_state_effect = heals;
        }
        db(&mut game).states[1].b_rate = 100;
        if has_state {
            add_state(&mut game, TARGET, 2);
        }
        let target = Target::One(TARGET);
        let mut algorithm = Algorithm::normal_with(&game, SOURCE, target, 1, Style::Combined);
        algorithm.start(&mut game);
        assert!(algorithm.execute(&mut game));
        let found: Vec<_> = { algorithm.effect.states.iter() }
            .map(|state| state.change)
            .collect();
        assert_eq!(found, changes);
    }
}

#[test]
fn charged_only_once() {
    let mut game = battle();
    game.battler_data_mut(TARGET).charged = true;
    let mut algorithm = Algorithm::normal(&game, TARGET, Target::One(SOURCE));
    assert!(game.battler_data(TARGET).charged);
    algorithm.start(&mut game);
    assert!(!game.battler_data(TARGET).charged);
    let Kind::Normal(normal) = algorithm.kind else {
        panic!("another kind");
    };
    assert!(normal.charged_attack);

    // Other actions waste it.
    game.battler_data_mut(TARGET).charged = true;
    Algorithm::none(TARGET).start(&mut game);
    assert!(!game.battler_data(TARGET).charged);
}

/// IDs that the database does not have do nothing.
#[test]
fn missing_entries() {
    let mut game = battle();
    for kind in [
        Kind::Item { item_id: 999 },
        Kind::Skill {
            skill_id: 999,
            item_id: None,
            treat_enemies_as_if_in_front_row: false,
        },
        Kind::Skill {
            skill_id: 0,
            item_id: Some(-1),
            treat_enemies_as_if_in_front_row: false,
        },
        Kind::Transform { new_enemy_id: 999 },
    ] {
        for engine in [engine_type::RPG2K, engine_type::RPG2K3] {
            game.env.config.engine = engine;
            let mut algorithm = Algorithm::new(kind.clone(), TARGET, Target::One(SOURCE));
            algorithm.start(&mut game);
            algorithm.action_is_possible(&game);
            algorithm.is_reflected(&game, SOURCE);
            algorithm.start_message(&game, 0);
            algorithm.failure_message(&game);
            algorithm.animation_id(&game, 0);
            algorithm.cba_movement(&game);
            algorithm.cba_afterimage(&game);
            algorithm.start_se(&game);
            algorithm.execute(&mut game);
            // After the last target
            while algorithm.target_next(&mut game) {}
            algorithm.execute(&mut game);
            algorithm.failure_message(&game);
            algorithm.apply_all(&mut game);
        }
    }
}

// What is seen and heard

#[test]
fn animations_of_weapons() {
    let mut game = battle();
    let animations = |game: &Game, style| {
        let algorithm = Algorithm::normal_with(game, SOURCE, Target::One(TARGET), 1, style);
        [-1, 0, 1, 2].map(|index| algorithm.animation_id(game, index))
    };
    db(&mut game).actors[0].unarmed_animation = 5;
    assert_eq!(animations(&game, Style::Combined), [0, 5, 0, 0]);
    arm(&mut game, true);
    db(&mut game).items[0].animation_id = 6;
    db(&mut game).items[1].animation_id = 7;
    assert_eq!(animations(&game, Style::Combined), [0, 6, 7, 0]);
    assert_eq!(animations(&game, Style::MultiHit), [0, 6, 0, 0]);

    let item = lcf::BattlerAnimationItemSkill {
        movement: 3,
        after_image: 1,
        ..Default::default()
    };
    db(&mut game).items[0].animation_data = vec![item];
    let algorithm = Algorithm::normal(&game, SOURCE, Target::One(TARGET));
    assert_eq!(algorithm.cba_movement(&game), 3);
    assert_eq!(algorithm.cba_afterimage(&game), 1);
    assert_eq!(algorithm.weapon_data(&game).unwrap().id, 1);
    // Without an entry for the actor
    let other = Algorithm::normal(&game, BattlerId::Actor(2), Target::One(TARGET));
    assert!(other.weapon_animation_data(&game).is_none());
}

fn set_names(database: &mut Database) {
    database.actors[0].name = "Alex".into();
    database.actors[1].name = "Brian".into();
    database.enemies[0].name = "Slime".into();
    database.enemies[1].name = "Bat".into();
    database.skills[0].name = "Fire".into();
    database.items[0].name = "Potion".into();
}

/// A battle with an engine, names and terms
fn battle_of(engine: i32, ldb_id: i32, edit: impl Fn(&mut Database)) -> Game {
    let mut game = battle();
    game.env.config.engine = engine;
    let database = db(&mut game);
    database.system.ldb_id = ldb_id;
    set_names(database);
    edit(database);
    game
}

const JAPANESE: i32 = 932;

fn use_code_page(game: &mut Game, code_page: i32) {
    game.env.encoding = crate::text::Encoding::for_name(&code_page.to_string()).unwrap();
}

#[test]
fn start_messages_in_2003() {
    let mut game = battle_of(engine_type::RPG2K3, 2003, |_| {});
    let message = |game: &Game, algorithm: &Algorithm| {
        assert_eq!(algorithm.start_message(game, 1), "");
        algorithm.start_message(game, 0)
    };
    let normal = |game: &Game, source, hits| {
        let target = Target::One(BattlerId::Actor(2));
        Algorithm::normal_with(game, source, target, hits, Style::MultiHit)
    };
    assert_eq!(message(&game, &normal(&game, TARGET, 1)), "");
    assert_eq!(message(&game, &normal(&game, TARGET, 2)), "Double Attack");
    assert_eq!(message(&game, &normal(&game, SOURCE, 2)), "");
    assert_eq!(message(&game, &Algorithm::defend(TARGET)), "Defend");
    assert_eq!(message(&game, &Algorithm::defend(SOURCE)), "");
    assert_eq!(message(&game, &Algorithm::observe(TARGET)), "Observe");
    assert_eq!(message(&game, &Algorithm::charge(TARGET)), "Charge Up");
    let explosion = Algorithm::self_destruct(&game, TARGET, Side::Allies);
    assert_eq!(message(&game, &explosion), "Self-Destruct");
    assert_eq!(message(&game, &Algorithm::escape(TARGET)), "Escape");
    assert_eq!(message(&game, &Algorithm::transform(TARGET, 2)), "");
    let skill = skill_for(&mut game, TARGET);
    let item = item_for(&game, Target::None);
    assert_eq!(message(&game, &skill), "Fire");
    assert_eq!(message(&game, &item), "Potion");

    // Texts of the extension
    let database = db(&mut game);
    database.terms.easyrpg_battle2k3_defend = "%S waits".into();
    database.terms.easyrpg_battle2k3_skill = "%S %U %O".into();
    database.terms.easyrpg_battle2k3_item = "%S: %O".into();
    assert_eq!(message(&game, &Algorithm::defend(TARGET)), "Slime waits");
    assert_eq!(message(&game, &item), "Alex: Potion");
    for (scope, text) in [
        (Skill::SCOPE_ENEMY, "Alex Fire Slime"),
        (Skill::SCOPE_ENEMIES, "Alex Fire ???"),
    ] {
        self::skill(&mut game).scope = scope;
        assert_eq!(message(&game, &skill), text);
    }
    self::skill(&mut game).easyrpg_battle2k3_message = "%U!".into();
    assert_eq!(message(&game, &skill), "Fire!");
}

#[test]
fn start_messages_in_2000() {
    // Of the English version, and of the others with pieces
    for is_english in [true, false] {
        let engine = match is_english {
            true => engine_type::RPG2K | engine_type::ENGLISH | engine_type::MAJOR_UPDATED,
            false => engine_type::RPG2K,
        };
        let piece = |english: &str, other: &str| match is_english {
            true => english.to_owned(),
            false => other.to_owned(),
        };
        let mut game = battle_of(engine, 2000, |database| {
            let terms = &mut database.terms;
            terms.attacking = piece("%S attacks", " attacks");
            terms.enemy_transform = piece("%S is %O", " changes");
            terms.use_item = piece("%S uses %O", " used");
            let skill = &mut database.skills[0];
            skill.using_message1 = piece("%S casts %U on %O", " casts");
            skill.using_message2 = piece("%O burns", "burning");
        });
        let algorithm = Algorithm::normal(&game, TARGET, Target::One(SOURCE));
        assert_eq!(algorithm.start_message(&game, 0), "Slime attacks");
        assert_eq!(algorithm.start_message(&game, 1), "");
        let algorithm = Algorithm::transform(TARGET, 2);
        let text = piece("Slime is Bat", "Slime changes");
        assert_eq!(algorithm.start_message(&game, 0), text);
        let algorithm = item_for(&game, Target::None);
        let text = piece("Alex uses Potion", "Alex Potion used");
        assert_eq!(algorithm.start_message(&game, 0), text);

        let mut algorithm = skill_for(&mut game, TARGET);
        let text = piece("Alex casts Fire on Slime", "Alex casts");
        assert_eq!(algorithm.start_message(&game, 0), text);
        let second = piece("Slime burns", "burning");
        assert_eq!(algorithm.start_message(&game, 1), second);
        // Without the first text the second one comes at once and once more.
        skill(&mut game).using_message1.clear();
        assert_eq!(algorithm.start_message(&game, 0), second);
        assert_eq!(algorithm.start_message(&game, 1), second);
        assert_eq!(algorithm.start_message(&game, 2), "");

        // The skill of an item shows the item, unless that says otherwise.
        algorithm.kind = Kind::Skill {
            skill_id: 1,
            item_id: Some(1),
            treat_enemies_as_if_in_front_row: false,
        };
        let text = piece("Alex uses Potion", "Alex Potion used");
        assert_eq!(algorithm.start_message(&game, 0), text);
        assert_eq!(algorithm.start_message(&game, 1), "");
        db(&mut game).items[0].using_message = 1;
        assert_eq!(algorithm.start_message(&game, 0), second);
    }
}

#[test]
fn failure_messages() {
    let mut game = battle_of(engine_type::RPG2K, 2000, |database| {
        database.terms.dodge = " dodges".into();
        database.terms.skill_failure_a = " is safe".into();
    });
    let normal = Algorithm::normal(&game, SOURCE, Target::One(TARGET));
    let normal = started(&mut game, normal);
    assert_eq!(normal.failure_message(&game), "Slime dodges");
    assert!(normal.failure_se(&game).is_some());
    let skill = skill_for(&mut game, TARGET);
    let skill = started(&mut game, skill);
    for (kind, text, has_sound) in [
        (0, "Slime is safe", false),
        (3, "Slime dodges", true),
        (4, "Slime", false),
    ] {
        self::skill(&mut game).failure_message = kind;
        assert_eq!(skill.failure_message(&game), text);
        assert_eq!(skill.failure_se(&game).is_some(), has_sound);
    }
}

#[test]
fn result_messages() {
    let set_terms = |database: &mut Database| {
        let terms = &mut database.terms;
        terms.health_points = "HP".into();
        terms.attack = "Atk".into();
        terms.hp_recovery = "recovered".into();
        terms.actor_damaged = "hurt".into();
        terms.enemy_damaged = "hit".into();
        terms.actor_hp_absorbed = "taken".into();
        terms.enemy_hp_absorbed = "stolen".into();
        terms.parameter_increase = "up".into();
        terms.parameter_decrease = "down".into();
        terms.resistance_decrease = "weak".into();
        database.attributes[0].name = "Ice".into();
        database.states[0].message_actor = " falls".into();
        database.states[0].message_enemy = " dies".into();
    };
    let messages = |game: &Game| {
        let env = &game.env;
        let (actor, enemy) = (game.battler(SOURCE), game.battler(TARGET));
        let database = &env.db;
        [
            terms::recovered_message(env, actor, 5, &database.terms.health_points),
            terms::damaged_message(env, actor, 5),
            terms::damaged_message(env, enemy, 5),
            terms::parameter_absorbed_message(env, enemy, actor, 5, "HP"),
            terms::parameter_absorbed_message(env, actor, enemy, 5, "HP"),
            terms::parameter_change_message(env, enemy, 5, "Atk"),
            terms::parameter_change_message(env, enemy, -5, "Atk"),
            terms::attribute_shift_message(env, enemy, -1, &database.attributes[0]),
            terms::death_message(env, actor),
            terms::death_message(env, enemy),
        ]
    };
    let mut game = battle_of(engine_type::RPG2K, 2000, set_terms);
    assert_eq!(
        messages(&game),
        [
            "Alex HP 5recovered",
            "Alex 5hurt",
            "Slime 5hit",
            "Alex HP 5taken",
            "Slime HP 5stolen",
            "Slime Atk 5up",
            "Slime Atk 5down",
            "Slime Iceweak",
            "Alex falls",
            "Slime dies",
        ]
    );
    let (env, enemy) = (&game.env, game.battler(TARGET));
    assert_eq!(terms::parameter_change_message(env, enemy, 0, "Atk"), "");
    use_code_page(&mut game, JAPANESE);
    assert_eq!(
        messages(&game),
        [
            "Alex\u{306E}HP\u{304C} 5 recovered",
            "Alex\u{306F} 5 hurt",
            "Slime\u{306B} 5 hit",
            "Alex\u{306F}HP\u{3092} 5 taken",
            "Slime\u{306E}HP\u{3092} 5 stolen",
            "Slime\u{306E}Atk\u{304C} 5 up",
            "Slime\u{306E}Atk\u{304C} 5 down",
            "Slime\u{306F}Ice weak",
            "Alex falls",
            "Slime dies",
        ]
    );
}
