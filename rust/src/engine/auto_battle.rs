//! What actors do when nobody chooses: `src/autobattle.cpp`.

use super::algorithm::{Algorithm, Target};
use super::battler::{self, Battler, BattlerId, Side, Weapon};
use super::game::Game;
use super::{algo, battle};
use crate::lcf::{self, Skill};

/// `AutoBattle::AlgorithmBase`, with the numbers of the database
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutoBattle {
    #[default]
    RpgRtCompat = 0,
    RpgRtImproved = 1,
    AttackOnly = 2,
}

impl AutoBattle {
    pub const ALL: [AutoBattle; 3] = [
        AutoBattle::RpgRtCompat,
        AutoBattle::RpgRtImproved,
        AutoBattle::AttackOnly,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AutoBattle::RpgRtCompat => "RPG_RT",
            AutoBattle::RpgRtImproved => "RPG_RT+",
            AutoBattle::AttackOnly => "ATTACK",
        }
    }
}

/// How the choice is made: the flags that the functions of the original get
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub do_skills: bool,
    pub attack_variance: bool,
    pub skill_variance: bool,
    pub emulate_bugs: bool,
}

/// `SetAutoBattleAction`: gives the actor an algorithm. Takes random numbers.
pub fn set_auto_battle_action(game: &mut Game, actor_id: i32, ai: AutoBattle) {
    let rules = |do_skills, skill_variance, emulate_bugs| Rules {
        do_skills,
        attack_variance: false,
        skill_variance,
        emulate_bugs,
    };
    let rules = match ai {
        AutoBattle::RpgRtCompat => rules(true, true, true),
        AutoBattle::RpgRtImproved => rules(true, false, false),
        AutoBattle::AttackOnly => rules(false, false, false),
    };
    select_auto_battle_action(game, actor_id, Weapon::All, rules);
    let id = BattlerId::Actor(actor_id);
    if game.actors.get(actor_id).is_some() && game.battler_data(id).algorithm.is_none() {
        game.battler_data_mut(id).set_algorithm(Algorithm::none(id));
    }
}

/// `std::max` and `std::min`, which return the first one if the two cannot be compared
fn larger(a: f64, b: f64) -> f64 {
    if a < b { b } else { a }
}

fn smaller(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// `SelectAutoBattleAction`
pub fn select_auto_battle_action(game: &mut Game, actor_id: i32, weapon: Weapon, rules: Rules) {
    let Some(actor) = game.actors.get(actor_id) else {
        return;
    };
    let id = BattlerId::Actor(actor_id);
    let db = game.env.db.clone();
    let emulate = rules.emulate_bugs;

    // The skill with the highest rank
    let mut skill_rank = 0.0;
    let mut skill = None;
    if rules.do_skills {
        for skill_id in actor.data.skills.clone() {
            let Some(candidate) = lcf::element(&db.skills, i32::from(skill_id)) else {
                continue;
            };
            let rank = calc_skill_rank(game, actor_id, candidate, rules.skill_variance, emulate);
            if rank > skill_rank {
                skill_rank = rank;
                skill = Some(candidate);
            }
        }
    }

    let attack_rank =
        calc_normal_attack_rank(game, actor_id, weapon, rules.attack_variance, emulate);

    let mut best_rank = 0.0;
    let mut best = None;

    if let Some(skill) = skill.filter(|_| attack_rank < skill_rank) {
        let variance = rules.skill_variance;
        let target = match skill.scope {
            Skill::SCOPE_ENEMIES => Some(Target::Party(Side::Enemies)),
            Skill::SCOPE_PARTY => Some(Target::Party(Side::Allies)),
            Skill::SCOPE_ENEMY => {
                for target in battle::battlers(game, Side::Enemies) {
                    let rank = calc_skill_damage_target_rank(
                        game, actor_id, target, skill, variance, emulate,
                    );
                    if rank > best_rank {
                        best_rank = rank;
                        best = Some(target);
                    }
                }
                best.map(Target::One)
            }
            Skill::SCOPE_ALLY => {
                for target in battle::battlers(game, Side::Allies) {
                    let rank = calc_skill_heal_target_rank(
                        game, actor_id, target, skill, variance, emulate,
                    );
                    if rank > best_rank {
                        best_rank = rank;
                        best = Some(target);
                    }
                }
                best.map(Target::One)
            }
            Skill::SCOPE_SELF => Some(Target::One(id)),
            _ => None,
        };
        if let Some(target) = target {
            let algorithm = Algorithm::skill(game, id, target, skill, None);
            game.battler_data_mut(id).set_algorithm(algorithm);
        }
        return;
    }

    if game.battler(id).has_attack_all(&game.env, weapon) {
        let algorithm = Algorithm::normal(game, id, Target::Party(Side::Enemies));
        game.battler_data_mut(id).set_algorithm(algorithm);
        return;
    }

    for target in battle::battlers(game, Side::Enemies) {
        let rank = calc_normal_attack_target_rank(
            game,
            actor_id,
            target,
            weapon,
            rules.attack_variance,
            emulate,
        );
        // With equal ranks the first enemy
        if rank > best_rank {
            best_rank = rank;
            best = Some(target);
        }
    }
    if let Some(target) = best {
        let algorithm = Algorithm::normal(game, id, Target::One(target));
        game.battler_data_mut(id).set_algorithm(algorithm);
    }
}

/// `CalcSkillCostAutoBattle`
fn skill_cost(game: &Game, actor_id: i32, skill: &Skill, emulate_bugs: bool) -> i32 {
    let source = game.battler(BattlerId::Actor(actor_id));
    if emulate_bugs {
        // RPG_RT ignores the equipment that halves the cost
        algo::calc_skill_cost(&game.env, skill, source.max_sp(&game.env), false)
    } else {
        source.calculate_skill_cost(&game.env, skill.id)
    }
}

/// `Algo::CalcSkillEffect` as the ranks ask for it: no critical hit, no row of enemies
fn skill_effect(
    game: &mut Game,
    actor_id: i32,
    target: BattlerId,
    skill: &Skill,
    apply_variance: bool,
) -> f64 {
    let Game {
        actors,
        battle,
        env,
        rand,
        ..
    } = game;
    let source = Battler::of(actors, battle, BattlerId::Actor(actor_id));
    let target = Battler::of(actors, battle, target);
    let rand = apply_variance.then_some(rand);
    let cond = battle.condition;
    f64::from(algo::calc_skill_effect_in_battle(
        env, rand, source, target, skill, false, cond, false,
    ))
}

/// `CalcSkillHealAutoBattleTargetRank`
pub fn calc_skill_heal_target_rank(
    game: &mut Game,
    actor_id: i32,
    target: BattlerId,
    skill: &Skill,
    apply_variance: bool,
    emulate_bugs: bool,
) -> f64 {
    let source = game.battler(BattlerId::Actor(actor_id));
    let battler = game.battler(target);
    let source_max_sp = f64::from(source.max_sp(&game.env));
    let max_hp = f64::from(battler.max_hp(&game.env));
    let hp = battler.hp();

    if hp > 0 {
        if !skill.affect_hp {
            return 0.0;
        }
        let effect = skill_effect(game, actor_id, target, skill, apply_variance);
        let mut rank = smaller(effect, max_hp - f64::from(hp)) / max_hp;
        if source_max_sp > 0.0 {
            let cost = f64::from(skill_cost(game, actor_id, skill, emulate_bugs));
            rank -= cost / source_max_sp / 8.0;
            rank = larger(rank, 0.0);
        }
        return rank;
    }

    // Can the skill revive? RPG_RT bug: also if it would inflict the state
    if skill.state_effects.len() > 1
        && skill.state_effects[0]
        && (emulate_bugs || !skill.reverse_state_effect)
    {
        return f64::from(skill.power) / 1000.0 + 1.0;
    }
    0.0
}

/// The bonus for the first enemy that is there
fn prefer_first_enemy(game: &Game, target: BattlerId, rank: f64) -> f64 {
    let first = battle::battlers(game, Side::Enemies)
        .into_iter()
        .find(|&enemy| battler::exists(game, enemy));
    if first == Some(target) {
        rank * 1.5 + 0.5
    } else {
        rank
    }
}

/// `CalcSkillDmgAutoBattleTargetRank`
pub fn calc_skill_damage_target_rank(
    game: &mut Game,
    actor_id: i32,
    target: BattlerId,
    skill: &Skill,
    apply_variance: bool,
    emulate_bugs: bool,
) -> f64 {
    if !(skill.affect_hp && battler::exists(game, target)) {
        return 0.0;
    }
    let source = game.battler(BattlerId::Actor(actor_id));
    let source_max_sp = f64::from(source.max_sp(&game.env));
    let hp = f64::from(game.battler(target).hp());

    let effect = skill_effect(game, actor_id, target, skill, apply_variance);
    let mut rank = smaller(effect, hp) / hp;
    if rank == 1.0 {
        rank = 1.5;
    }
    if source_max_sp > 0.0 {
        let cost = f64::from(skill_cost(game, actor_id, skill, emulate_bugs));
        rank -= cost / source_max_sp / 4.0;
        rank = larger(rank, 0.0);
    }
    prefer_first_enemy(game, target, rank)
}

/// `CalcSkillAutoBattleRank`
pub fn calc_skill_rank(
    game: &mut Game,
    actor_id: i32,
    skill: &Skill,
    apply_variance: bool,
    emulate_bugs: bool,
) -> f64 {
    let id = BattlerId::Actor(actor_id);
    if !game.battler(id).is_skill_usable(&game.env, skill.id) {
        return 0.0;
    }
    if !algo::is_normal_or_subskill(skill) {
        return 0.0;
    }

    let heal = |game: &mut Game, target| {
        calc_skill_heal_target_rank(game, actor_id, target, skill, apply_variance, emulate_bugs)
    };
    let damage = |game: &mut Game, target| {
        calc_skill_damage_target_rank(game, actor_id, target, skill, apply_variance, emulate_bugs)
    };
    let mut rank = 0.0;
    match skill.scope {
        Skill::SCOPE_ALLY => {
            for target in battle::battlers(game, Side::Allies) {
                rank = larger(rank, heal(game, target));
            }
        }
        Skill::SCOPE_PARTY => {
            for target in battle::battlers(game, Side::Allies) {
                rank += heal(game, target);
            }
        }
        Skill::SCOPE_ENEMY => {
            for target in battle::battlers(game, Side::Enemies) {
                rank = larger(rank, damage(game, target));
            }
        }
        Skill::SCOPE_ENEMIES => {
            for target in battle::battlers(game, Side::Enemies) {
                rank += damage(game, target);
            }
        }
        Skill::SCOPE_SELF => rank = heal(game, id),
        _ => {}
    }
    if rank > 0.0 {
        rank += f64::from(game.rand.number(0, 99)) / 100.0;
    }
    rank
}

/// `CalcNormalAttackAutoBattleTargetRank`
pub fn calc_normal_attack_target_rank(
    game: &mut Game,
    actor_id: i32,
    target: BattlerId,
    weapon: Weapon,
    apply_variance: bool,
    emulate_bugs: bool,
) -> f64 {
    if !battler::exists(game, target) {
        return 0.0;
    }
    let id = BattlerId::Actor(actor_id);

    // RPG_RT bugs: the variance of normal attacks is not used, and enemies have no row
    let mut effect = {
        let Game {
            actors,
            battle,
            env,
            rand,
            ..
        } = game;
        let source = Battler::of(actors, battle, id);
        let target = Battler::of(actors, battle, target);
        let rand = apply_variance.then_some(rand);
        let blow = algo::Blow {
            weapon,
            is_critical_hit: false,
            is_charged: false,
        };
        let cond = battle.condition;
        f64::from(algo::calc_normal_attack_effect(
            env, rand, source, target, blow, cond, false,
        ))
    };
    let source = game.battler(id);
    // RPG_RT bug: a second attack is ignored
    if !emulate_bugs {
        effect *= f64::from(source.number_of_attacks(&game.env, weapon));
    }
    let hp = f64::from(game.battler(target).hp());

    let mut rank = smaller(effect, hp) / hp;
    if rank == 1.0 {
        rank = 1.5;
    }
    if !emulate_bugs {
        // Of EasyRPG: the SP that the weapon takes, as with skills
        let cost = source
            .calculate_weapon_sp_cost(&game.env, weapon)
            .min(source.sp());
        if cost > 0 {
            let source_max_sp = f64::from(source.max_sp(&game.env));
            rank -= f64::from(cost) / source_max_sp / 4.0;
            rank = larger(rank, 0.0);
        }
    }

    rank = prefer_first_enemy(game, target, rank);
    if rank > 0.0 {
        rank = f64::from(game.rand.number(0, 99)) / 100.0 + rank * 1.5;
    }
    rank
}

/// `CalcNormalAttackAutoBattleRank`
pub fn calc_normal_attack_rank(
    game: &mut Game,
    actor_id: i32,
    weapon: Weapon,
    apply_variance: bool,
    emulate_bugs: bool,
) -> f64 {
    let targets = battle::battlers(game, Side::Enemies);
    let source = game.battler(BattlerId::Actor(actor_id));
    let sums = !emulate_bugs && source.has_attack_all(&game.env, weapon);

    let mut rank = 0.0;
    for target in targets {
        let of_target = calc_normal_attack_target_rank(
            game,
            actor_id,
            target,
            weapon,
            apply_variance,
            emulate_bugs,
        );
        if sums {
            rank += of_target;
        } else {
            rank = larger(rank, of_target);
        }
    }
    rank
}

#[cfg(test)]
mod tests {
    //! `tests/autobattle.cpp`

    use super::*;
    use crate::engine::actors::Parameter;
    use crate::engine::enemy_ai::tests::{mock_database, mock_game};

    #[test]
    fn rank_of_a_normal_attack() {
        let mut db = mock_database();
        let enemy = &mut db.enemies[1];
        enemy.max_hp = 500;
        enemy.max_sp = 500;
        enemy.defense = 90;
        let mut game = mock_game(db);
        let actor = &mut game.actors.list[0];
        for (parameter, value) in [
            (Parameter::MaxHp, 500),
            (Parameter::MaxSp, 500),
            (Parameter::Attack, 120),
            (Parameter::Defense, 0),
            (Parameter::Spirit, 0),
            (Parameter::Agility, 0),
        ] {
            actor.set_base(&game.env, parameter, value);
        }
        actor.set_hp(&game.env, 500);
        actor.set_sp(&game.env, 500);

        let target = BattlerId::Enemy(1);
        for (number, ranks) in [
            (i32::MAX, [1.131, 1.131, 1.158, 1.158]),
            (i32::MIN, [0.141, 0.141, 0.114, 0.114]),
        ] {
            game.rand.lock(number);
            let cases = [(false, true), (false, false), (true, true), (true, false)];
            for ((variance, bugs), expected) in cases.into_iter().zip(ranks) {
                let rank = calc_normal_attack_target_rank(
                    &mut game,
                    1,
                    target,
                    Weapon::All,
                    variance,
                    bugs,
                );
                assert!((rank - expected).abs() < 1e-5, "{rank} {expected}");
            }
        }
    }

    #[test]
    fn maximum_of_ranks_as_in_cpp() {
        assert_eq!(larger(1.0, f64::NAN), 1.0);
        assert!(larger(f64::NAN, 1.0).is_nan());
        assert_eq!(smaller(1.0, f64::NAN), 1.0);
    }
}
