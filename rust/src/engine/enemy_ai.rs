//! What enemies do: `src/enemyai.cpp`.

use super::algorithm::{Algorithm, Target, default_style};
use super::battler::{self, BattlerId, Side};
use super::game::Game;
use super::{algo, battle, output};
use crate::lcf::{self, EnemyAction, Skill, State};

/// `EnemyAi::AlgorithmBase`, with the numbers of the database
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EnemyAi {
    #[default]
    RpgRtCompat = 0,
    RpgRtImproved = 1,
}

impl EnemyAi {
    pub const ALL: [EnemyAi; 2] = [EnemyAi::RpgRtCompat, EnemyAi::RpgRtImproved];

    pub fn name(self) -> &'static str {
        match self {
            EnemyAi::RpgRtCompat => "RPG_RT",
            EnemyAi::RpgRtImproved => "RPG_RT+",
        }
    }
}

/// `SetEnemyAiAction`: gives the enemy an algorithm. Takes random numbers.
pub fn set_enemy_ai_action(game: &mut Game, index: usize, ai: EnemyAi) {
    select_action(game, index, ai == EnemyAi::RpgRtCompat);
    let id = BattlerId::Enemy(index);
    if game.battler_data(id).algorithm.is_none() {
        game.battler_data_mut(id).set_algorithm(Algorithm::none(id));
    }
}

fn target_of(battler: Option<BattlerId>) -> Target {
    battler.map_or(Target::None, Target::One)
}

/// `MakeAttack` and `MakeAttackAllies`: at somebody of `side`
fn make_attack(game: &mut Game, id: BattlerId, side: Side, hits: i32) -> Algorithm {
    let target = target_of(battle::random_active_battler(game, side));
    let style = default_style(&game.env);
    Algorithm::normal_with(game, id, target, hits, style)
}

fn make_basic_action(game: &mut Game, id: BattlerId, action: &EnemyAction) -> Option<Algorithm> {
    Some(match action.basic {
        EnemyAction::BASIC_ATTACK => make_attack(game, id, Side::Allies, 1),
        EnemyAction::BASIC_DUAL_ATTACK => make_attack(game, id, Side::Allies, 2),
        EnemyAction::BASIC_DEFENSE => Algorithm::defend(id),
        EnemyAction::BASIC_OBSERVE => Algorithm::observe(id),
        EnemyAction::BASIC_CHARGE => Algorithm::charge(id),
        EnemyAction::BASIC_AUTODESTRUCTION => Algorithm::self_destruct(game, id, Side::Allies),
        EnemyAction::BASIC_ESCAPE => Algorithm::escape(id),
        EnemyAction::BASIC_NOTHING => Algorithm::do_nothing(id),
        _ => return None,
    })
}

/// `GetRandomSkillTarget`: one of the enemies on which the skill does something. The original
/// reads beside its list if there is none, after it has taken the random number.
fn random_skill_target(game: &mut Game, skill: &Skill, emulate_bugs: bool) -> Option<BattlerId> {
    let mut list = battle::battlers(game, Side::Enemies);
    list.retain(|&target| is_skill_effective_on(game, skill, target, emulate_bugs));
    let choice = game.rand.number(0, list.len() as i32 - 1);
    list.get(usize::try_from(choice).ok()?).copied()
}

fn make_skill_action(
    game: &mut Game,
    id: BattlerId,
    action: &EnemyAction,
    emulate_bugs: bool,
) -> Option<Algorithm> {
    let db = game.env.db.clone();
    let Some(skill) = lcf::element(&db.skills, action.skill_id) else {
        output::warning(format_args!(
            "EnemyAi::MakeSkillAction: Enemy can't use invalid skill {}",
            action.skill_id
        ));
        return None;
    };

    let target = match skill.scope {
        Skill::SCOPE_ENEMY => target_of(battle::random_active_battler(game, Side::Allies)),
        Skill::SCOPE_ALLY => target_of(random_skill_target(game, skill, emulate_bugs)),
        Skill::SCOPE_ENEMIES => Target::Party(Side::Allies),
        Skill::SCOPE_SELF => Target::One(id),
        Skill::SCOPE_PARTY => Target::Party(Side::Enemies),
        _ => return None,
    };
    Some(Algorithm::skill(game, id, target, skill, None))
}

/// `SetEnemyAction` with `MakeAction`
fn set_enemy_action(game: &mut Game, id: BattlerId, action: &EnemyAction, emulate_bugs: bool) {
    let mut algorithm = match action.kind {
        EnemyAction::KIND_BASIC => make_basic_action(game, id, action),
        EnemyAction::KIND_SKILL => make_skill_action(game, id, action, emulate_bugs),
        EnemyAction::KIND_TRANSFORMATION => Some(Algorithm::transform(id, action.enemy_id)),
        _ => None,
    };
    if let Some(algorithm) = &mut algorithm {
        if action.switch_on {
            algorithm.set_switch_enable(action.switch_on_id);
        }
        if action.switch_off {
            algorithm.set_switch_disable(action.switch_off_id);
        }
    }
    let data = game.battler_data_mut(id);
    match algorithm {
        Some(algorithm) => data.set_algorithm(algorithm),
        None => data.algorithm = None,
    }
}

/// `SetStateRestrictedAction`: true if a state decides what the enemy does.
pub fn set_state_restricted_action(game: &mut Game, index: usize) -> bool {
    let id = BattlerId::Enemy(index);
    let enemy = game.battler(id);
    let algorithm = if !enemy.can_act(&game.env) {
        Algorithm::none(id)
    } else {
        let restriction = enemy.significant_restriction(&game.env);
        let charged = enemy.data().charged;
        if restriction == State::RESTRICTION_ATTACK_ALLY {
            make_attack(game, id, Side::Enemies, 1)
        } else if restriction == State::RESTRICTION_ATTACK_ENEMY || charged {
            make_attack(game, id, Side::Allies, 1)
        } else {
            return false;
        }
    };
    game.battler_data_mut(id).set_algorithm(algorithm);
    true
}

/// `IsSkillEffectiveOn`
pub fn is_skill_effective_on(
    game: &Game,
    skill: &Skill,
    target: BattlerId,
    emulate_bugs: bool,
) -> bool {
    if skill.r#type == Skill::TYPE_SWITCH {
        return true;
    }
    if !algo::is_normal_or_subskill(skill) {
        return false;
    }
    let exists = battler::exists(game, target);
    if algo::skill_targets_enemies(skill) {
        return exists;
    }

    let battler = game.battler(target);
    if !exists {
        // RPG_RT bugs: the flag of reversed states is ignored, and hidden enemies can be revived
        return skill.state_effects.first() == Some(&true)
            && (emulate_bugs || (!skill.reverse_state_effect && battler.is_dead()));
    }

    if skill.affect_hp
        || skill.affect_sp
        || skill.affect_attack
        || skill.affect_defense
        || skill.affect_spirit
        || skill.affect_agility
    {
        return true;
    }

    for (state_id, set) in (1..).zip(&skill.state_effects) {
        // RPG_RT bug: the flag of reversed states is ignored
        if *set && (battler.has_state(state_id) || (skill.reverse_state_effect && !emulate_bugs)) {
            return true;
        }
    }

    skill.affect_attr_defence && skill.attribute_effects.contains(&true)
}

/// `IsActionValid`
fn is_action_valid(game: &Game, id: BattlerId, action: &EnemyAction) -> bool {
    let source = game.battler(id);
    if action.kind == EnemyAction::KIND_SKILL && !source.is_skill_usable(&game.env, action.skill_id)
    {
        return false;
    }
    let between = |value: i32| value >= action.condition_param1 && value <= action.condition_param2;
    // The original would end with a division by zero where this gives 0
    let percent = |value: i32, max: i32| value.wrapping_mul(100).checked_div(max).unwrap_or(0);
    match action.condition_type {
        EnemyAction::CONDITION_TYPE_SWITCH => game.switches.get(action.switch_id),
        EnemyAction::CONDITION_TYPE_TURN => battle::check_turns(
            battle::turn(game),
            action.condition_param2,
            action.condition_param1,
        ),
        EnemyAction::CONDITION_TYPE_ACTORS => {
            between(battle::active_battlers(game, Side::Enemies).len() as i32)
        }
        EnemyAction::CONDITION_TYPE_HP => between(percent(source.hp(), source.max_hp(&game.env))),
        EnemyAction::CONDITION_TYPE_SP => between(percent(source.sp(), source.max_sp(&game.env))),
        EnemyAction::CONDITION_TYPE_PARTY_LVL => between(battle::average_level(game)),
        EnemyAction::CONDITION_TYPE_PARTY_FATIGUE => between(battle::fatigue(game)),
        _ => true,
    }
}

fn is_skill_effective_on_any_target(
    game: &Game,
    id: BattlerId,
    skill_id: i32,
    emulate_bugs: bool,
) -> bool {
    // There is one: otherwise the action was not valid
    let Some(skill) = lcf::element(&game.env.db.skills, skill_id) else {
        return true;
    };
    if !algo::is_normal_or_subskill(skill) {
        return true;
    }
    match skill.scope {
        Skill::SCOPE_SELF => is_skill_effective_on(game, skill, id, emulate_bugs),
        Skill::SCOPE_ALLY | Skill::SCOPE_PARTY => battle::battlers(game, Side::Enemies)
            .into_iter()
            .any(|enemy| is_skill_effective_on(game, skill, enemy, emulate_bugs)),
        _ => true,
    }
}

/// `SelectEnemyAiActionRpgRtCompat`. Leaves the algorithm as it is if no action is chosen.
fn select_action(game: &mut Game, index: usize, emulate_bugs: bool) {
    let id = BattlerId::Enemy(index);
    let Some(enemy) = game.battle.enemies.get(index) else {
        return;
    };
    let db = game.env.db.clone();
    // As in `Enemy::db`: an enemy that the database does not have has no actions
    let actions = lcf::element(&db.enemies, enemy.enemy_id)
        .filter(|_| !enemy.is_dummy)
        .map_or(&[][..], |e| &e.actions);

    let mut priorities: Vec<i32> = actions
        .iter()
        .map(|action| {
            if is_action_valid(game, id, action) {
                action.rating
            } else {
                0
            }
        })
        .collect();
    let max = priorities.iter().copied().fold(0, i32::max);
    if max != 0 {
        for priority in priorities.iter_mut().filter(|p| **p > 0) {
            *priority = priority.wrapping_sub(max).wrapping_add(10).max(0);
        }
    }

    for (priority, action) in priorities.iter_mut().zip(actions) {
        if action.kind == EnemyAction::KIND_SKILL
            && *priority > 0
            && !is_skill_effective_on_any_target(game, id, action.skill_id, emulate_bugs)
        {
            *priority = 0;
        }
    }

    let sum = priorities.iter().fold(0i32, |sum, p| sum.wrapping_add(*p));
    if sum == 0 {
        return;
    }

    let mut which = game.rand.number(0, sum.wrapping_sub(1));
    let mut selected = None;
    for (action, priority) in actions.iter().zip(&priorities) {
        selected = Some(action);
        which = which.wrapping_sub(*priority);
        if which < 0 {
            break;
        }
    }
    if let Some(action) = selected {
        set_enemy_action(game, id, action, emulate_bugs);
    }
}

#[cfg(test)]
pub(super) mod tests {
    //! `tests/enemyai.cpp`, and the database of its mock

    use std::rc::Rc;

    use super::*;
    use crate::engine::algorithm::Kind;
    use crate::engine::testing::{database, game_with, map_with};
    use crate::lcf::{Database, TroopMember};

    /// `InitEmptyDB` as far as these tests need it, with a troop of the eight first enemies
    pub fn mock_database() -> Database {
        let mut db = database();
        db.actors = (1..=20)
            .map(|id| {
                let mut actor = lcf::Actor {
                    id,
                    initial_level: 1,
                    final_level: 99,
                    state_ranks: vec![2; 20],
                    attribute_ranks: vec![2; 20],
                    ..Default::default()
                };
                let values = vec![1; 99];
                actor.parameters.maxhp = values.clone();
                actor.parameters.maxsp = values.clone();
                actor.parameters.attack = values.clone();
                actor.parameters.defense = values.clone();
                actor.parameters.spirit = values.clone();
                actor.parameters.agility = values;
                actor
            })
            .collect();
        db.skills = (1..=200)
            .map(|id| Skill {
                id,
                ..Default::default()
            })
            .collect();
        db.enemies = (1..=20)
            .map(|id| lcf::Enemy {
                id,
                state_ranks: vec![1; 20],
                attribute_ranks: vec![2; 20],
                ..Default::default()
            })
            .collect();
        db.states = (1..=20)
            .map(|id| State {
                id,
                ..Default::default()
            })
            .collect();
        db.states[0].priority = 100;
        db.states[0].restriction = State::RESTRICTION_DO_NOTHING;
        let members = (1..=8)
            .map(|id| TroopMember {
                id,
                enemy_id: id,
                ..Default::default()
            })
            .collect();
        db.troops = vec![lcf::Troop {
            id: 1,
            members,
            ..Default::default()
        }];
        db
    }

    pub fn mock_game(db: Database) -> Game {
        let mut game = game_with(db, map_with(vec![]));
        battle::reset_enemies(&mut game, 1);
        game
    }

    /// Eight enemies with 100 HP and SP
    fn game() -> Game {
        let mut db = mock_database();
        for enemy in &mut db.enemies {
            enemy.max_hp = 100;
            enemy.max_sp = 100;
            enemy.attack = 1;
            enemy.defense = 1;
            enemy.spirit = 1;
            enemy.agility = 1;
        }
        mock_game(db)
    }

    fn db(game: &mut Game) -> &mut Database {
        Rc::make_mut(&mut game.env.db)
    }

    fn set_hidden(game: &mut Game, index: usize, hidden: bool) {
        game.battler_data_mut(BattlerId::Enemy(index)).hidden = hidden;
    }

    fn kill(game: &mut Game, index: usize) {
        let (mut enemy, env) = game.battler_mut(BattlerId::Enemy(index));
        enemy.add_state(env, 1, true);
    }

    fn add_state(game: &mut Game, index: usize, state_id: i32) {
        let (mut enemy, env) = game.battler_mut(BattlerId::Enemy(index));
        enemy.add_state(env, state_id, true);
    }

    const SCOPES: [i32; 5] = [
        Skill::SCOPE_ENEMY,
        Skill::SCOPE_ENEMIES,
        Skill::SCOPE_SELF,
        Skill::SCOPE_ALLY,
        Skill::SCOPE_PARTY,
    ];

    /// The five targets of the test: alive, dead, hidden, both, with state 2
    fn targets() -> Game {
        let mut game = game();
        kill(&mut game, 1);
        set_hidden(&mut game, 2, true);
        kill(&mut game, 3);
        set_hidden(&mut game, 3, true);
        add_state(&mut game, 4, 2);
        game
    }

    #[test]
    fn skills_which_are_not_normal() {
        let game = targets();
        for (kind, expected) in [
            (Skill::TYPE_SWITCH, true),
            (Skill::TYPE_ESCAPE, false),
            (Skill::TYPE_TELEPORT, false),
        ] {
            for scope in SCOPES {
                let skill = Skill {
                    r#type: kind,
                    scope,
                    ..Default::default()
                };
                for index in 0..5 {
                    for bugs in [true, false] {
                        let target = BattlerId::Enemy(index);
                        let got = is_skill_effective_on(&game, &skill, target, bugs);
                        assert_eq!(got, expected, "{kind} {scope} {index}");
                    }
                }
            }
        }
    }

    #[test]
    fn effect_of_normal_skills() {
        let game = targets();
        let exists = |i: usize| battler::exists(&game, BattlerId::Enemy(i));
        let dead = |i: usize| game.battler(BattlerId::Enemy(i)).is_dead();
        let has_2 = |i: usize| game.battler(BattlerId::Enemy(i)).has_state(2);
        type Expected<'a> = &'a dyn Fn(usize, bool) -> bool;
        let check = |skill: &Skill, ally: Expected| {
            for index in 0..5 {
                for bugs in [true, false] {
                    for scope in SCOPES {
                        let mut skill = skill.clone();
                        skill.scope = scope;
                        let against = scope == Skill::SCOPE_ENEMY || scope == Skill::SCOPE_ENEMIES;
                        let expected = if against {
                            exists(index)
                        } else {
                            ally(index, bugs)
                        };
                        let target = BattlerId::Enemy(index);
                        let got = is_skill_effective_on(&game, &skill, target, bugs);
                        assert_eq!(got, expected, "{index} {bugs} {skill:?}");
                    }
                }
            }
        };
        let none = Skill::default;
        check(&none(), &|_, _| false);
        let affects: [fn(&mut Skill); 6] = [
            |s| s.affect_hp = true,
            |s| s.affect_sp = true,
            |s| s.affect_attack = true,
            |s| s.affect_defense = true,
            |s| s.affect_spirit = true,
            |s| s.affect_agility = true,
        ];
        for affect in affects {
            let mut skill = none();
            affect(&mut skill);
            check(&skill, &|i, _| exists(i));
        }
        let mut skill = none();
        skill.state_effects = vec![true];
        check(&skill, &|i, bugs| {
            if bugs { !exists(i) } else { dead(i) }
        });
        skill.reverse_state_effect = true;
        check(&skill, &|i, bugs| {
            if bugs {
                !exists(i)
            } else {
                !dead(i) && exists(i)
            }
        });
        let mut skill = none();
        skill.state_effects = vec![false, true];
        check(&skill, &|i, _| exists(i) && has_2(i));
        skill.reverse_state_effect = true;
        check(&skill, &|i, bugs| exists(i) && (bugs && has_2(i) || !bugs));
        let mut skill = none();
        skill.attribute_effects = vec![true];
        check(&skill, &|_, _| false);
        skill.affect_attr_defence = true;
        check(&skill, &|i, _| exists(i));
    }

    fn action(rating: i32, kind: i32, basic: i32) -> EnemyAction {
        EnemyAction {
            rating,
            kind,
            basic,
            ..Default::default()
        }
    }

    fn attack(rating: i32) -> EnemyAction {
        action(rating, EnemyAction::KIND_BASIC, EnemyAction::BASIC_ATTACK)
    }

    fn defend(rating: i32) -> EnemyAction {
        action(rating, EnemyAction::KIND_BASIC, EnemyAction::BASIC_DEFENSE)
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Chosen {
        Nothing,
        Attack,
        Defend,
        Observe,
        Skill,
    }

    fn chosen(game: &Game) -> Chosen {
        let data = game.battler_data(BattlerId::Enemy(0));
        match data.algorithm.as_ref().map(|algorithm| &algorithm.kind) {
            None => Chosen::Nothing,
            Some(Kind::Normal(_)) => Chosen::Attack,
            Some(Kind::Defend) => Chosen::Defend,
            Some(Kind::Observe) => Chosen::Observe,
            Some(Kind::Skill { .. }) => Chosen::Skill,
            Some(other) => panic!("{other:?}"),
        }
    }

    /// `testActionType` and `testActionNullptr`
    fn check(game: &mut Game, numbers: std::ops::Range<i32>, expected: Chosen) {
        for number in numbers {
            game.rand.lock(number);
            for bugs in [true, false] {
                game.battler_data_mut(BattlerId::Enemy(0)).algorithm = None;
                select_action(game, 0, bugs);
                assert_eq!(chosen(game), expected, "{number} {bugs}");
            }
            game.rand.unlock();
        }
    }

    #[test]
    fn no_actions() {
        let mut game = game();
        check(&mut game, 0..1, Chosen::Nothing);
    }

    /// It has the number of the first enemy, but not its actions.
    #[test]
    fn an_enemy_that_does_not_exist_does_nothing() {
        let mut game = game();
        db(&mut game).enemies[0].actions = vec![attack(50)];
        crate::engine::enemy::transform(&mut game, 0, 999);
        let mut untouched = game.rand.clone();
        select_action(&mut game, 0, true);
        assert_eq!(chosen(&game), Chosen::Nothing);
        assert_eq!(game.rand.next_u32(), untouched.next_u32());
        crate::engine::enemy::transform(&mut game, 0, 1);
        check(&mut game, 0..1, Chosen::Attack);
    }

    #[test]
    fn ratings() {
        let observe = action(50, EnemyAction::KIND_BASIC, EnemyAction::BASIC_OBSERVE);
        // Actions, and up to which number the first one is taken
        let cases = [
            (vec![attack(40), defend(50)], 0, Chosen::Defend),
            (vec![attack(50), defend(40)], 100, Chosen::Defend),
            (vec![attack(41), defend(50)], 1, Chosen::Defend),
            (vec![attack(45), defend(50)], 5, Chosen::Defend),
            (vec![attack(49), defend(50)], 9, Chosen::Defend),
            (vec![attack(50), defend(50)], 10, Chosen::Defend),
            (vec![attack(50), defend(30), observe], 10, Chosen::Observe),
        ];
        for (actions, first, other) in cases {
            let mut game = game();
            db(&mut game).enemies[0].actions = actions;
            check(&mut game, 0..first, Chosen::Attack);
            check(&mut game, first..100, other);
        }
    }

    fn skill_game(rating: i32, change: impl FnOnce(&mut Skill)) -> Game {
        let mut game = game();
        let skill = &mut db(&mut game).skills[0];
        skill.scope = Skill::SCOPE_SELF;
        change(skill);
        let mut first = action(rating, EnemyAction::KIND_SKILL, 0);
        first.skill_id = 1;
        db(&mut game).enemies[0].actions = vec![first, attack(50)];
        game
    }

    fn set_sp(game: &mut Game, sp: i32) {
        let (mut enemy, env) = game.battler_mut(BattlerId::Enemy(0));
        enemy.set_sp(env, sp);
    }

    #[test]
    fn skill_effective_but_not_usable() {
        let mut game = skill_game(50, |skill| {
            skill.affect_hp = true;
            skill.sp_cost = 10;
        });
        set_sp(&mut game, 100);
        check(&mut game, 0..10, Chosen::Skill);
        check(&mut game, 10..100, Chosen::Attack);
        set_sp(&mut game, 0);
        check(&mut game, 0..100, Chosen::Attack);
    }

    #[test]
    fn skill_usable_but_not_effective() {
        for (rating, expected) in [(50, Chosen::Attack), (70, Chosen::Nothing)] {
            let mut game = skill_game(rating, |skill| skill.state_effects = vec![false, true]);
            db(&mut game).states[1].r#type = State::PERSISTENCE_PERSISTS;
            check(&mut game, 0..100, expected);
        }
    }

    /// An attack of rating 90 with a condition, and a defense of 50
    fn conditional(game: &mut Game, condition_type: i32, param1: i32, param2: i32) {
        let mut first = attack(90);
        first.condition_type = condition_type;
        first.condition_param1 = param1;
        first.condition_param2 = param2;
        first.switch_id = 1;
        db(game).enemies[0].actions = vec![first, defend(50)];
    }

    fn check_condition(game: &mut Game, holds: bool) {
        let expected = if holds {
            Chosen::Attack
        } else {
            Chosen::Defend
        };
        check(game, 0..100, expected);
    }

    #[test]
    fn conditions_of_switch_turns_and_monsters() {
        let mut game = game();
        conditional(&mut game, EnemyAction::CONDITION_TYPE_SWITCH, 0, 0);
        check_condition(&mut game, false);
        game.switches.set(1, true);
        check_condition(&mut game, true);
        conditional(&mut game, EnemyAction::CONDITION_TYPE_TURN, 0, 0);
        check_condition(&mut game, true);
        conditional(&mut game, EnemyAction::CONDITION_TYPE_TURN, 1, 1);
        check_condition(&mut game, false);
        for (low, high, holds) in [(1, 1, false), (1, 8, true), (1, 7, false), (9, 10, false)] {
            conditional(&mut game, EnemyAction::CONDITION_TYPE_ACTORS, low, high);
            check_condition(&mut game, holds);
        }
    }

    #[test]
    fn conditions_of_hp_and_sp() {
        let mut game = game();
        let (mut enemy, env) = game.battler_mut(BattlerId::Enemy(0));
        enemy.set_hp(env, 50);
        enemy.set_sp(env, 50);
        for kind in [
            EnemyAction::CONDITION_TYPE_HP,
            EnemyAction::CONDITION_TYPE_SP,
        ] {
            for (low, high, holds) in [
                (0, 100, true),
                (50, 50, true),
                (51, 100, false),
                (0, 49, false),
            ] {
                conditional(&mut game, kind, low, high);
                check_condition(&mut game, holds);
            }
        }
    }

    #[test]
    fn conditions_of_level_and_fatigue() {
        let mut game = game();
        game.party.data.party = vec![1, 2];
        game.actors.list[0].data.level = 20;
        game.actors.list[1].data.level = 10;
        assert_eq!(battle::average_level(&game), 15);
        for (low, high, holds) in [
            (0, 50, true),
            (15, 15, true),
            (16, 50, false),
            (0, 14, false),
        ] {
            conditional(&mut game, EnemyAction::CONDITION_TYPE_PARTY_LVL, low, high);
            check_condition(&mut game, holds);
        }
        for (index, hp) in [(0, 50), (1, 80)] {
            use crate::engine::actors::Parameter;
            let actor = &mut game.actors.list[index];
            actor.set_base(&game.env, Parameter::MaxHp, 100);
            actor.set_hp(&game.env, hp);
            actor.set_base(&game.env, Parameter::MaxSp, 0);
            actor.set_sp(&game.env, 0);
        }
        assert_eq!(battle::fatigue(&game), 57);
        for (low, high, holds) in [
            (0, 100, true),
            (57, 57, true),
            (58, 100, false),
            (0, 56, false),
        ] {
            conditional(
                &mut game,
                EnemyAction::CONDITION_TYPE_PARTY_FATIGUE,
                low,
                high,
            );
            check_condition(&mut game, holds);
        }
    }

    #[test]
    fn restricted_actions() {
        let restricted = |state: Option<i32>, charged: bool| {
            let mut game = game();
            game.party.data.party = vec![1];
            let states = &mut db(&mut game).states;
            states[1].restriction = State::RESTRICTION_DO_NOTHING;
            states[2].restriction = State::RESTRICTION_ATTACK_ALLY;
            states[3].restriction = State::RESTRICTION_ATTACK_ENEMY;
            if let Some(state) = state {
                add_state(&mut game, 0, state);
            }
            game.battler_data_mut(BattlerId::Enemy(0)).charged = charged;
            let done = set_state_restricted_action(&mut game, 0);
            let data = game.battler_data(BattlerId::Enemy(0));
            let algorithm = data.algorithm.as_ref();
            assert_eq!(done, algorithm.is_some());
            algorithm.map(|a| {
                (
                    matches!(a.kind, Kind::Normal(_)),
                    a.original_single_target().map(BattlerId::side),
                )
            })
        };
        assert_eq!(restricted(None, false), None);
        assert!(restricted(None, true).unwrap().0);
        assert!(!restricted(Some(2), false).unwrap().0);
        assert_eq!(
            restricted(Some(3), false),
            Some((true, Some(Side::Enemies)))
        );
        assert_eq!(restricted(Some(4), false), Some((true, Some(Side::Allies))));
    }

    /// Without a state or any other part
    #[test]
    fn turns() {
        assert!(battle::check_turns(3, 3, 0));
        assert!(!battle::check_turns(4, 3, 0));
        assert!(!battle::check_turns(2, 3, 1));
        assert!(battle::check_turns(7, 3, 2));
        assert!(!battle::check_turns(6, 3, 2));
        assert!(battle::check_turns(i32::MAX, i32::MIN, -1));
    }
}
