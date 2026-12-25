//! Actions without the scene around them. What is expected here is what
//! `Scene_Battle_Rpg2k::ProcessBattleAction` does with the same game, troop, action and random
//! numbers.

use std::fmt::Write;

use super::*;
use crate::engine::algorithm::Target;
use crate::engine::env::engine_type;
use crate::engine::party;
use crate::engine::scene_battle::BattleArgs;
use crate::engine::testing::{database_of, game_with, map_with};
use crate::lcf::{
    Actor, Animation, AnimationFrame, Attribute, Database, Enemy, Item, Parameters, Skill,
    State as Condition, Troop, TroopMember,
};
use crate::text::Encoding;

/// Which RPG Maker it is, and the encoding, which tells the language
type Version = (i32, &'static str);

const PLAIN: Version = (engine_type::RPG2K, "1252");
const JAPANESE: Version = (engine_type::RPG2K, "932");
const ENGLISH: Version = (engine_type::RPG2K | engine_type::ENGLISH, "1252");
const RPG_MAKER_2003: Version = (engine_type::RPG2K3, "1252");

// Numbers of the skills of `fight_database`
const FIRE: i32 = 1;
const CURE: i32 = 2;
const CURSE: i32 = 3;
const DRAIN: i32 = 4;
const WEAKEN: i32 = 5;
const BLESS: i32 = 6;
const ANTIDOTE: i32 = 7;
const PLAGUE: i32 = 8;
const DOOM: i32 = 9;
const LIGHTS: i32 = 10;
const ABSORB_ALL: i32 = 11;
const NO_CHANCE: i32 = 12;

fn flags(ids: &[usize]) -> Vec<bool> {
    (1..=8).map(|id| ids.contains(&id)).collect()
}

fn skills() -> Vec<Skill> {
    let new = |id, name: &str, scope| Skill {
        id,
        name: name.into(),
        scope,
        using_message1: format!(" uses {name}."),
        occasion_battle: true,
        power: 50,
        hit: 100,
        variance: 4,
        ..Default::default()
    };
    vec![
        Skill {
            using_message2: "It is hot.".into(),
            affect_hp: true,
            animation_id: 2,
            ..new(FIRE, "fire", Skill::SCOPE_ENEMY)
        },
        Skill {
            affect_hp: true,
            affect_sp: true,
            ..new(CURE, "cure", Skill::SCOPE_ALLY)
        },
        Skill {
            affect_hp: true,
            affect_sp: true,
            affect_attack: true,
            affect_defense: true,
            affect_spirit: true,
            affect_agility: true,
            ..new(CURSE, "curse", Skill::SCOPE_ENEMY)
        },
        Skill {
            affect_hp: true,
            affect_sp: true,
            absorb_damage: true,
            ..new(DRAIN, "drain", Skill::SCOPE_ENEMY)
        },
        Skill {
            affect_attr_defence: true,
            attribute_effects: flags(&[1, 2]),
            ..new(WEAKEN, "weaken", Skill::SCOPE_ENEMY)
        },
        Skill {
            affect_attack: true,
            affect_defense: true,
            affect_attr_defence: true,
            attribute_effects: flags(&[2]),
            ..new(BLESS, "bless", Skill::SCOPE_ALLY)
        },
        Skill {
            state_effects: flags(&[1, 2, 3, 4, 5]),
            ..new(ANTIDOTE, "antidote", Skill::SCOPE_ALLY)
        },
        Skill {
            state_effects: flags(&[2, 4, 3]),
            ..new(PLAGUE, "plague", Skill::SCOPE_ENEMY)
        },
        Skill {
            state_effects: flags(&[1]),
            using_message1: String::new(),
            using_message2: "The end is near.".into(),
            failure_message: 2,
            ..new(DOOM, "doom", Skill::SCOPE_ENEMY)
        },
        Skill {
            r#type: Skill::TYPE_SWITCH,
            switch_id: 7,
            ..new(LIGHTS, "lights", Skill::SCOPE_SELF)
        },
        Skill {
            affect_attack: true,
            affect_agility: true,
            absorb_damage: true,
            easyrpg_enable_stat_absorbing: true,
            ..new(ABSORB_ALL, "envy", Skill::SCOPE_ENEMY)
        },
        Skill {
            affect_hp: true,
            hit: 0,
            failure_message: 3,
            ..new(NO_CHANCE, "no chance", Skill::SCOPE_ENEMY)
        },
    ]
}

fn states() -> Vec<Condition> {
    let new = |id, name: &str, priority| Condition {
        id,
        name: name.into(),
        priority,
        a_rate: 100,
        b_rate: 100,
        c_rate: 100,
        d_rate: 100,
        e_rate: 100,
        message_actor: format!(" has got {name}."),
        message_enemy: format!(" gets {name}."),
        message_already: format!(" has {name} already."),
        message_affected: format!(" has {name}."),
        message_recovery: format!(" has no {name} now."),
        ..Default::default()
    };
    vec![
        Condition {
            message_actor: " falls.".into(),
            message_enemy: " is beaten.".into(),
            restriction: Condition::RESTRICTION_DO_NOTHING,
            e_rate: 0,
            ..new(1, "death", 100)
        },
        Condition {
            hold_turn: 100,
            hp_change_val: 9,
            ..new(2, "poison", 40)
        },
        // It ends by a blow.
        Condition {
            hold_turn: 100,
            release_by_damage: 100,
            restriction: Condition::RESTRICTION_DO_NOTHING,
            ..new(3, "sleep", 60)
        },
        // Nobody is told about it.
        Condition {
            hold_turn: 100,
            message_actor: String::new(),
            message_enemy: String::new(),
            message_already: String::new(),
            message_affected: String::new(),
            message_recovery: String::new(),
            ..new(4, "secret", 70)
        },
        // It ends with the next turn.
        Condition {
            auto_release_prob: 100,
            ..new(5, "fear", 50)
        },
        // The same without a message
        Condition {
            auto_release_prob: 100,
            message_recovery: String::new(),
            ..new(6, "surprise", 80)
        },
    ]
}

fn items() -> Vec<Item> {
    let new = |id, name: &str, r#type| Item {
        id,
        name: name.into(),
        r#type,
        ..Default::default()
    };
    vec![
        Item {
            hit: 100,
            animation_id: 1,
            ..new(1, "Sword", Item::TYPE_WEAPON)
        },
        Item {
            hit: 100,
            critical_hit: 100,
            dual_attack: true,
            animation_id: 2,
            ..new(2, "Twin blade", Item::TYPE_WEAPON)
        },
        Item {
            recover_hp: 40,
            recover_sp: 30,
            state_set: flags(&[2]),
            occasion_battle: true,
            ..new(3, "Potion", Item::TYPE_MEDICINE)
        },
        // The message of the item, not of the skill
        Item {
            skill_id: FIRE,
            occasion_battle: true,
            ..new(4, "Scroll", Item::TYPE_SPECIAL)
        },
        Item {
            skill_id: FIRE,
            using_message: 1,
            occasion_battle: true,
            ..new(5, "Book", Item::TYPE_SPECIAL)
        },
        Item {
            switch_id: 8,
            occasion_battle: true,
            ..new(6, "Lamp", Item::TYPE_SWITCH)
        },
    ]
}

fn terms(terms: &mut lcf::Terms) {
    let texts = [
        (&mut terms.attacking, " attacks!"),
        (&mut terms.actor_critical, " hits hard!"),
        (&mut terms.enemy_critical, " hits you hard!"),
        (&mut terms.defending, " defends."),
        (&mut terms.observing, " watches."),
        (&mut terms.focus, " waits for a chance."),
        (&mut terms.autodestruction, " explodes!"),
        (&mut terms.enemy_escape, " runs away."),
        (&mut terms.enemy_transform, " changes."),
        (&mut terms.enemy_damaged, " damage done!"),
        (&mut terms.enemy_undamaged, " takes no damage!"),
        (&mut terms.actor_damaged, " damage taken!"),
        (&mut terms.actor_undamaged, " is not hurt!"),
        (&mut terms.skill_failure_a, " is not touched."),
        (&mut terms.skill_failure_b, " does not mind."),
        (&mut terms.skill_failure_c, " laughs."),
        (&mut terms.dodge, " steps aside!"),
        (&mut terms.use_item, " used!"),
        (&mut terms.hp_recovery, " back!"),
        (&mut terms.parameter_increase, " up!"),
        (&mut terms.parameter_decrease, " down!"),
        (&mut terms.enemy_hp_absorbed, " stolen!"),
        (&mut terms.actor_hp_absorbed, " lost!"),
        (&mut terms.resistance_increase, " cannot hurt so much!"),
        (&mut terms.resistance_decrease, " hurts more!"),
        (&mut terms.health_points, "HP"),
        (&mut terms.spirit_points, "SP"),
        (&mut terms.attack, "Attack"),
        (&mut terms.defense, "Defense"),
        (&mut terms.spirit, "Mind"),
        (&mut terms.agility, "Speed"),
    ];
    for (term, text) in texts {
        *term = text.into();
    }
}

/// The two actors `a1` and `a2` against the enemies `e0`, `e1` and `e2`
fn fight_database() -> Database {
    let mut database = database_of(2000);
    database.system.party = vec![1, 2];
    terms(&mut database.terms);
    database.skills = skills();
    database.states = states();
    database.items = items();
    database.attributes = [(1, "Fire"), (2, "Ice")]
        .map(|(id, name)| Attribute {
            id,
            name: name.into(),
            ..Default::default()
        })
        .into();
    database.animations = [(1, 3), (2, 12)]
        .map(|(id, frames)| Animation {
            id,
            frames: vec![AnimationFrame::default(); frames],
            ..Default::default()
        })
        .into();

    let curve = |value| vec![value; 50];
    database.actors = [(1, "Ann"), (2, "Bob")]
        .map(|(id, name)| {
            let mut actor = Actor {
                id,
                name: name.into(),
                ..Default::default()
            };
            actor.setup(lcf::Engine::Rm2k);
            actor.parameters = Parameters {
                maxhp: curve(300),
                maxsp: curve(200),
                attack: curve(80),
                defense: curve(20),
                spirit: curve(40),
                agility: curve(50),
            };
            actor.initial_equipment.weapon_id = id as i16;
            actor
        })
        .into();
    let enemy = |id, name: &str, max_hp| Enemy {
        id,
        name: name.into(),
        max_hp,
        max_sp: 25,
        attack: 60,
        defense: 40,
        spirit: 30,
        agility: 50,
        ..Default::default()
    };
    database.enemies = vec![
        enemy(1, "Slime", 100),
        Enemy {
            miss: true,
            ..enemy(2, "Bat", 8)
        },
        // It cannot be hurt or killed.
        Enemy {
            defense: 999,
            state_ranks: vec![4],
            ..enemy(3, "Dragon", 500)
        },
    ];
    let members = (1..=3).map(|id| TroopMember {
        id,
        enemy_id: id,
        x: 80 * id,
        y: 80,
        ..Default::default()
    });
    database.troops = vec![Troop {
        id: 1,
        members: members.collect(),
        ..Default::default()
    }];
    database
}

fn battler(word: &str) -> Option<BattlerId> {
    let (side, number) = word.split_at_checked(1)?;
    match side {
        "a" => Some(BattlerId::Actor(number.parse().ok()?)),
        "e" => Some(BattlerId::Enemy(number.parse().ok()?)),
        _ => None,
    }
}

/// The battle as it begins
fn scene(game: &mut Game) -> SceneBattle2k {
    let args = BattleArgs {
        troop_id: 1,
        ..Default::default()
    };
    SceneBattle2k::start(game, args).unwrap()
}

/// The action of a script: `skill a1 1 e0` is the first skill of `a1` for `e0`. A side is `allies`
/// or `enemies`.
fn action(game: &Game, words: &[&str]) -> Algorithm {
    let source = battler(words[1]).unwrap();
    let target = match words[words.len() - 1] {
        "allies" => Target::Party(Side::Allies),
        "enemies" => Target::Party(Side::Enemies),
        word => battler(word).map_or(Target::None, Target::One),
    };
    let db = &game.env.db;
    let number = || words[2].parse::<i32>().unwrap();
    let item = || lcf::element(&db.items, number()).unwrap();
    let skill = |id| lcf::element(&db.skills, id).unwrap();
    match words[0] {
        "none" => Algorithm::none(source),
        "normal" => Algorithm::normal(game, source, target),
        "skill" => Algorithm::skill(game, source, target, skill(number()), None),
        "scroll" => {
            let skill = skill(item().skill_id);
            Algorithm::skill(game, source, target, skill, Some(item()))
        }
        "item" => Algorithm::item(game, source, target, item()),
        "defend" => Algorithm::defend(source),
        "observe" => Algorithm::observe(source),
        "charge" => Algorithm::charge(source),
        "destruct" => Algorithm::self_destruct(game, source, Side::Allies),
        "escape" => Algorithm::escape(source),
        "transform" => Algorithm::transform(source, number()),
        "nothing" => Algorithm::do_nothing(source),
        _ => panic!("{words:?}"),
    }
}

/// Runs an action and returns every wait, from and to how many frames, with the lines in the
/// window. `script` has what happens before, for example `seed 2; state e0 3; hp a1 20`, and the
/// action at last.
fn run(database: Database, (engine, encoding): Version, script: &str) -> Vec<String> {
    let mut game = game_with(database, map_with(vec![]));
    game.env.config.engine = engine;
    game.env.encoding = Encoding::for_name(encoding).unwrap();
    party::setup_new_game(&mut game);
    let mut scene = scene(&mut game);
    game.rand.seed(1);
    let mut commands: Vec<Vec<_>> = script.split("; ").map(|c| c.split(' ').collect()).collect();
    let last = commands.pop().unwrap();
    for words in commands {
        let number: i32 = words[words.len() - 1].parse().unwrap();
        if words[0] == "seed" {
            game.rand.seed(number);
            continue;
        }
        let (mut battler, env) = game.battler_mut(battler(words[1]).unwrap());
        match words[0] {
            "hp" => _ = battler.set_hp(env, number),
            "sp" => _ = battler.set_sp(env, number),
            "state" => _ = battler.add_state(env, number, true),
            _ => panic!("{words:?}"),
        }
    }
    let mut action = action(&game, &last);

    // Left over from before: it goes away with the first step.
    scene.message_window.push(&game, "old");
    let mut log = Vec::new();
    loop {
        // No wait
        scene.set_wait(0, -1);
        let result = scene.process_battle_action(&mut game, &mut action);
        let max = scene.base.wait;
        let is_finished = result == ActionReturn::Finished;
        if max >= 0 || is_finished {
            let mut line = if is_finished {
                "end".to_owned()
            } else {
                format!("{}-{max}", max - scene.base.min_wait)
            };
            for text in &scene.message_window.lines {
                write!(line, "|{text}").unwrap();
            }
            log.push(line);
        }
        if is_finished {
            return log;
        }
        assert!(log.len() < 200, "{log:#?}");
    }
}

/// Compares cases with what the original does. Each begins with `> ` and its script.
fn check(version: Version, database: impl Fn() -> Database, cases: &str) {
    for case in cases.trim().split("> ").skip(1) {
        let mut lines = case.lines();
        let script = lines.next().unwrap();
        let expected: Vec<_> = lines.filter(|line| !line.is_empty()).collect();
        assert_eq!(run(database(), version, script), expected, "{script}");
    }
}

/// The states of the one whose turn begins. Only the most important one has a message.
#[test]
fn turns_begin_with_the_states() {
    let cases = "
> none e0
end
> none a1
end
> state e0 3; none e0
4-4
20-60|Slime has sleep.
end
> state a1 2; none a1
4-4
20-60|Ann has poison.
end
> state a1 2; state a1 3; none a1
4-4
20-60|Ann has sleep.
end
> state a1 5; defend a1
4-4
20-60|Ann has no fear now.
4-4
20-60|Ann defends.
end
> state a1 5; state a1 3; none a1
4-4
20-60|Ann has sleep.
end
> state a1 6; none a1
4-4
20-60|Ann
end
> state e0 6; observe e0
4-4
20-60|Slime
4-4
20-60|Slime watches.
end
> state e0 4; state e0 2; observe e0
4-4
20-60|Slime watches.
end
> hp e1 1; state e1 2; observe e1
4-4
20-60|Bat has poison.
4-4
20-60|Bat watches.
end
";
    check(PLAIN, fight_database, cases);
}

#[test]
fn actions_without_results() {
    let cases = "
> defend a1
4-4
20-60|Ann defends.
end
> observe e0
4-4
20-60|Slime watches.
end
> charge e1
4-4
20-60|Bat waits for a chance.
end
> escape e1
4-4
36-60|Bat runs away.
end
> transform e0 3
4-4
20-60|Slime changes.
end
> transform e0 99
4-4
20-60|Slime changes.
end
> nothing e2
4-4
0-0
end
";
    check(PLAIN, fight_database, cases);
}

#[test]
fn attacks() {
    let cases = "
> normal a1 e0
4-4
20-40|Ann attacks!
4-4|Ann attacks!
4-4|Ann attacks!
20-40|Ann attacks!|Slime 27 damage done!
0-10|Ann attacks!|Slime 27 damage done!
end
> normal a1 e2
4-4
20-40|Ann attacks!
4-4|Ann attacks!
4-4|Ann attacks!
20-40|Ann attacks!|Dragon takes no damage!
0-10|Ann attacks!|Dragon takes no damage!
end
> normal a1 e1
4-4
20-40|Ann attacks!
4-4|Ann attacks!
4-4|Ann attacks!
20-40|Ann attacks!|Bat 27 damage done!
36-60|Ann attacks!|Bat 27 damage done!|Bat is beaten.
0-10|Ann attacks!|Bat 27 damage done!|Bat is beaten.
end
> normal a2 e0
4-4
24-40|Bob attacks!
4-4|Bob attacks!
10-30|Bob attacks!| hits you hard!
4-4|Bob attacks!| hits you hard!
20-40|Bob attacks!| hits you hard!|Slime 100 damage done!
36-60|Bob attacks!| hits you hard!|Slime 100 damage done!|Slime is beaten.
0-10|Bob attacks!| hits you hard!|Slime 100 damage done!|Slime is beaten.
end
> normal a2 e2
4-4
24-40|Bob attacks!
4-4|Bob attacks!
10-30|Bob attacks!| hits you hard!
4-4|Bob attacks!| hits you hard!
20-40|Bob attacks!| hits you hard!|Dragon takes no damage!
0-10|Bob attacks!| hits you hard!|Dragon takes no damage!
4-4|Bob attacks!
10-30|Bob attacks!| hits you hard!
4-4|Bob attacks!| hits you hard!
20-40|Bob attacks!| hits you hard!|Dragon 1 damage done!
0-10|Bob attacks!| hits you hard!|Dragon 1 damage done!
end
> normal a1 enemies
4-4
20-40|Ann attacks!
4-4|Ann attacks!
4-4|Ann attacks!
20-40|Ann attacks!|Slime 27 damage done!
0-10|Ann attacks!|Slime 27 damage done!
4-4|Ann attacks!
4-4|Ann attacks!
20-40|Ann attacks!|Bat 25 damage done!
36-60|Ann attacks!|Bat 25 damage done!|Bat is beaten.
0-10|Ann attacks!|Bat 25 damage done!|Bat is beaten.
4-4|Ann attacks!
4-4|Ann attacks!
20-40|Ann attacks!|Dragon 1 damage done!
0-10|Ann attacks!|Dragon 1 damage done!
end
> normal e0 a1
4-4
20-40|Slime attacks!
4-4|Slime attacks!
4-4|Slime attacks!
20-40|Slime attacks!|Ann 25 damage taken!
0-10|Slime attacks!|Ann 25 damage taken!
end
> hp a1 5; normal e0 a1
4-4
20-40|Slime attacks!
4-4|Slime attacks!
4-4|Slime attacks!
20-40|Slime attacks!|Ann 25 damage taken!
36-60|Slime attacks!|Ann 25 damage taken!|Ann falls.
0-10|Slime attacks!|Ann 25 damage taken!|Ann falls.
end
> normal e1 e2
4-4
20-40|Bat attacks!
4-4|Bat attacks!
4-4|Bat attacks!
20-40|Bat attacks!|Dragon takes no damage!
0-10|Bat attacks!|Dragon takes no damage!
end
> seed 3; normal e1 a1
4-4
20-40|Bat attacks!
4-4|Bat attacks!
4-4|Bat attacks!
20-60|Bat attacks!|Ann steps aside!
end
> normal e0 allies
4-4
20-40|Slime attacks!
4-4|Slime attacks!
4-4|Slime attacks!
20-40|Slime attacks!|Ann 25 damage taken!
0-10|Slime attacks!|Ann 25 damage taken!
4-4|Slime attacks!
4-4|Slime attacks!
20-40|Slime attacks!|Bob 21 damage taken!
0-10|Slime attacks!|Bob 21 damage taken!
end
> state e0 3; normal a1 e0
4-4
20-40|Ann attacks!
4-4|Ann attacks!
4-4|Ann attacks!
20-40|Ann attacks!|Slime 27 damage done!
4-4|Ann attacks!|Slime 27 damage done!
20-40|Ann attacks!|Slime 27 damage done!|Slime has no sleep now.
0-10|Ann attacks!|Slime 27 damage done!|Slime has no sleep now.
end
> state a1 3; state a1 2; normal e0 a1
4-4
20-40|Slime attacks!
4-4|Slime attacks!
4-4|Slime attacks!
20-40|Slime attacks!|Ann 25 damage taken!
4-4|Slime attacks!|Ann 25 damage taken!
20-40|Slime attacks!|Ann 25 damage taken!|Ann has no sleep now.
0-10|Slime attacks!|Ann 25 damage taken!|Ann has no sleep now.
end
> state a1 1; normal e0 a1
4-4
20-40|Slime attacks!
4-4|Slime attacks!
4-4|Slime attacks!
20-40|Slime attacks!|Bob 25 damage taken!
0-10|Slime attacks!|Bob 25 damage taken!
end
";
    check(PLAIN, fight_database, cases);
}

#[test]
fn self_destruction() {
    let cases = "
> destruct e0
4-4
20-60|Slime explodes!
4-4|Slime explodes!
4-4|Slime explodes!
20-40|Slime explodes!|Ann 47 damage taken!
0-10|Slime explodes!|Ann 47 damage taken!
4-4|Slime explodes!
4-4|Slime explodes!
20-40|Slime explodes!|Bob 57 damage taken!
0-10|Slime explodes!|Bob 57 damage taken!
end
> hp a1 10; destruct e2
4-4
20-60|Dragon explodes!
4-4|Dragon explodes!
4-4|Dragon explodes!
20-40|Dragon explodes!|Ann 47 damage taken!
36-60|Dragon explodes!|Ann 47 damage taken!|Ann falls.
0-10|Dragon explodes!|Ann 47 damage taken!|Ann falls.
4-4|Dragon explodes!
4-4|Dragon explodes!
20-40|Dragon explodes!|Bob 57 damage taken!
0-10|Dragon explodes!|Bob 57 damage taken!
end
";
    check(PLAIN, fight_database, cases);
}

#[test]
fn skills_that_change_values() {
    let cases = "
> skill a1 1 e0
4-4
20-60|Ann uses fire.
24-60|Ann uses fire.|It is hot.
4-4|Ann uses fire.|It is hot.
20-40|Ann uses fire.|It is hot.|Slime 59 damage done!
0-10|Ann uses fire.|It is hot.|Slime 59 damage done!
end
> skill a1 1 enemies
4-4
20-60|Ann uses fire.
24-60|Ann uses fire.|It is hot.
4-4|Ann uses fire.|It is hot.
20-40|Ann uses fire.|It is hot.|Slime 59 damage done!
0-10|Ann uses fire.|It is hot.|Slime 59 damage done!
4-4|Ann uses fire.|It is hot.
20-40|Ann uses fire.|It is hot.|Bat 52 damage done!
36-60|Ann uses fire.|It is hot.|Bat 52 damage done!|Bat is beaten.
0-10|Ann uses fire.|It is hot.|Bat 52 damage done!|Bat is beaten.
4-4|Ann uses fire.|It is hot.
20-40|Ann uses fire.|It is hot.|Dragon 47 damage done!
0-10|Ann uses fire.|It is hot.|Dragon 47 damage done!
end
> skill e0 1 a1
4-4
20-60|Slime uses fire.
24-60|Slime uses fire.|It is hot.
4-4|Slime uses fire.|It is hot.
20-40|Slime uses fire.|It is hot.|Ann 58 damage taken!
0-10|Slime uses fire.|It is hot.|Ann 58 damage taken!
end
> hp a1 100; sp a1 100; skill a1 2 a1
4-4
20-60|Ann uses cure.
4-4|Ann uses cure.
20-60|Ann uses cure.|Ann HP 46 back!
4-4|Ann uses cure.
20-60|Ann uses cure.|Ann SP 46 back!
end
> skill a1 2 a1
4-4
20-60|Ann uses cure.
4-4|Ann uses cure.
20-60|Ann uses cure.|Ann HP 0 back!
end
> hp a1 280; skill a1 2 allies
4-4
20-60|Ann uses cure.
4-4|Ann uses cure.
20-60|Ann uses cure.|Ann HP 20 back!
4-4|Ann uses cure.
20-60|Ann uses cure.|Bob HP 0 back!
end
> skill a1 3 e0
4-4
20-60|Ann uses curse.
4-4|Ann uses curse.
20-40|Ann uses curse.|Slime 59 damage done!
0-10|Ann uses curse.|Slime 59 damage done!
4-4|Ann uses curse.
20-60|Ann uses curse.|Slime SP 25 down!
4-4|Ann uses curse.
20-60|Ann uses curse.|Slime Attack 30 down!
4-4|Ann uses curse.
20-60|Ann uses curse.|Slime Defense 20 down!
4-4|Ann uses curse.
20-60|Ann uses curse.|Slime Mind 15 down!
4-4|Ann uses curse.
20-60|Ann uses curse.|Slime Speed 25 down!
end
> skill e0 3 a1
4-4
20-60|Slime uses curse.
4-4|Slime uses curse.
20-40|Slime uses curse.|Ann 58 damage taken!
0-10|Slime uses curse.|Ann 58 damage taken!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann SP 58 down!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann Attack 40 down!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann Defense 10 down!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann Mind 20 down!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann Speed 25 down!
end
> sp a1 3; skill e0 3 a1
4-4
20-60|Slime uses curse.
4-4|Slime uses curse.
20-40|Slime uses curse.|Ann 58 damage taken!
0-10|Slime uses curse.|Ann 58 damage taken!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann SP 3 down!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann Attack 40 down!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann Defense 10 down!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann Mind 20 down!
4-4|Slime uses curse.
20-60|Slime uses curse.|Ann Speed 25 down!
end
> hp a1 100; skill a1 4 e0
4-4
20-60|Ann uses drain.
4-4|Ann uses drain.
20-60|Ann uses drain.|Slime HP 59 stolen!
0-10|Ann uses drain.|Slime HP 59 stolen!
4-4|Ann uses drain.
20-60|Ann uses drain.|Slime SP 25 stolen!
end
> sp e0 0; skill a1 4 e0
4-4
20-60|Ann uses drain.
4-4|Ann uses drain.
20-60|Ann uses drain.|Slime HP 59 stolen!
0-10|Ann uses drain.|Slime HP 59 stolen!
end
> skill e0 4 a1
4-4
20-60|Slime uses drain.
4-4|Slime uses drain.
20-60|Slime uses drain.|Ann HP 58 lost!
0-10|Slime uses drain.|Ann HP 58 lost!
4-4|Slime uses drain.
20-60|Slime uses drain.|Ann SP 58 lost!
end
> skill a1 4 e1
4-4
20-60|Ann uses drain.
4-4|Ann uses drain.
20-60|Ann uses drain.|Bat HP 8 stolen!
36-60|Ann uses drain.|Bat HP 8 stolen!|Bat is beaten.
0-10|Ann uses drain.|Bat HP 8 stolen!|Bat is beaten.
end
> skill a1 6 a1
4-4
20-60|Ann uses bless.
4-4|Ann uses bless.
20-60|Ann uses bless.|Ann Attack 46 up!
4-4|Ann uses bless.
20-60|Ann uses bless.|Ann Defense 20 up!
4-4|Ann uses bless.
20-60|Ann uses bless.|Ann Ice cannot hurt so much!
end
> skill a1 6 e0
4-4
20-60|Ann uses bless.
4-4|Ann uses bless.
20-60|Ann uses bless.|Slime Attack 46 up!
4-4|Ann uses bless.
20-60|Ann uses bless.|Slime Defense 40 up!
4-4|Ann uses bless.
20-60|Ann uses bless.|Slime Ice cannot hurt so much!
end
> skill a1 11 e0
4-4
20-60|Ann uses envy.
4-4|Ann uses envy.
20-60|Ann uses envy.|Slime Attack 30 stolen!
4-4|Ann uses envy.
20-60|Ann uses envy.|Slime Speed 25 stolen!
end
> skill e0 11 a2
4-4
20-60|Slime uses envy.
4-4|Slime uses envy.
20-60|Slime uses envy.|Bob Attack 40 lost!
4-4|Slime uses envy.
20-60|Slime uses envy.|Bob Speed 25 lost!
end
";
    check(PLAIN, fight_database, cases);
}

#[test]
fn shifted_attributes() {
    let cases = "
> skill a1 5 e0
4-4
20-60|Ann uses weaken.
4-4|Ann uses weaken.
20-60|Ann uses weaken.|Slime Fire hurts more!
4-4|Ann uses weaken.
20-60|Ann uses weaken.|Slime Ice hurts more!
end
> skill e0 5 a1
4-4
20-60|Slime uses weaken.
4-4|Slime uses weaken.
20-60|Slime uses weaken.|Ann Fire hurts more!
4-4|Slime uses weaken.
20-60|Slime uses weaken.|Ann Ice hurts more!
end
> skill a1 5 enemies
4-4
20-60|Ann uses weaken.
4-4|Ann uses weaken.
20-60|Ann uses weaken.|Slime Fire hurts more!
4-4|Ann uses weaken.
20-60|Ann uses weaken.|Slime Ice hurts more!
4-4|Ann uses weaken.
20-60|Ann uses weaken.|Bat Fire hurts more!
4-4|Ann uses weaken.
20-60|Ann uses weaken.|Bat Ice hurts more!
4-4|Ann uses weaken.
20-60|Ann uses weaken.|Dragon Fire hurts more!
4-4|Ann uses weaken.
20-60|Ann uses weaken.|Dragon Ice hurts more!
end
";
    check(PLAIN, fight_database, cases);
}

#[test]
fn skills_with_states() {
    let cases = "
> skill a1 8 e0
4-4
20-60|Ann uses plague.
4-4|Ann uses plague.
20-60|Ann uses plague.|Slime gets poison.
4-4|Ann uses plague.
20-60|Ann uses plague.|Slime gets sleep.
4-4|Ann uses plague.
20-60|Ann uses plague.|Slime
end
> skill e0 8 a1
4-4
20-60|Slime uses plague.
4-4|Slime uses plague.
20-60|Slime uses plague.|Ann has got poison.
4-4|Slime uses plague.
20-60|Slime uses plague.|Ann has got sleep.
4-4|Slime uses plague.
20-60|Slime uses plague.|Ann
end
> state e0 2; state e0 3; skill a1 8 e0
4-4
20-60|Ann uses plague.
4-4|Ann uses plague.
20-60|Ann uses plague.|Slime has sleep already.
4-4|Ann uses plague.
20-60|Ann uses plague.|Slime
end
> state e0 4; skill a1 8 e0
4-4
20-60|Ann uses plague.
4-4|Ann uses plague.
20-60|Ann uses plague.|Slime
end
> state a1 2; state a1 3; skill a2 7 a1
4-4
20-60|Bob uses antidote.
4-4|Bob uses antidote.
20-60|Bob uses antidote.|Ann has no sleep now.
end
> state a1 4; state a1 5; skill a2 7 a1
4-4
20-60|Bob uses antidote.
4-4|Bob uses antidote.
20-60|Bob uses antidote.|Ann
end
> skill a2 7 a1
4-4
20-60|Bob uses antidote.
4-4|Bob uses antidote.
20-60|Bob uses antidote.|Ann is not touched.
end
> state a1 1; skill a2 7 a1
4-4
20-60|Bob uses antidote.
4-4|Bob uses antidote.
20-60|Bob uses antidote.|Ann has no death now.
end
> skill a1 9 e0
4-4
20-60|The end is near.
20-60|The end is near.|The end is near.
36-60|The end is near.|The end is near.|Slime is beaten.
end
> skill e0 9 a1
4-4
20-60|The end is near.
20-60|The end is near.|The end is near.
36-60|The end is near.|The end is near.|Ann falls.
end
> skill a1 9 enemies
4-4
20-60|The end is near.
20-60|The end is near.|The end is near.
36-60|The end is near.|The end is near.|Slime is beaten.
36-60|The end is near.|The end is near.|Bat is beaten.
4-4|The end is near.|The end is near.
20-60|The end is near.|The end is near.|Dragon laughs.
end
";
    check(PLAIN, fight_database, cases);
}

#[test]
fn failures() {
    let cases = "
> skill a1 12 e0
4-4
20-60|Ann uses no chance.
4-4|Ann uses no chance.
20-60|Ann uses no chance.|Slime steps aside!
end
> skill a1 9 e2
4-4
20-60|The end is near.
20-60|The end is near.|The end is near.
4-4|The end is near.|The end is near.
20-60|The end is near.|The end is near.|Dragon laughs.
end
> skill a1 7 e0
4-4
20-60|Ann uses antidote.
4-4|Ann uses antidote.
20-60|Ann uses antidote.|Slime is not touched.
end
> skill a1 10
4-4
20-60|Ann uses lights.
end
";
    check(PLAIN, fight_database, cases);
}

/// A game of 2003 with battles of 2000. Only there states send skills back, here poison.
fn mirror_database() -> Database {
    let mut database = fight_database();
    database.system.ldb_id = 2003;
    database.system.easyrpg_use_rpg2k_battle_system = true;
    database.states[1].reflect_magic = true;
    database
}

#[test]
fn reflected_skills() {
    let cases = "
> state e0 2; skill a1 1 e0
4-4
20-60|Ann uses fire.
24-60|Ann uses fire.|It is hot.
24-24|Ann uses fire.|It is hot.
4-4|Ann uses fire.|It is hot.
20-40|Ann uses fire.|It is hot.|Ann 59 damage taken!
0-10|Ann uses fire.|It is hot.|Ann 59 damage taken!
end
> state a1 2; skill e0 1 a1
4-4
20-60|Slime uses fire.
24-60|Slime uses fire.|It is hot.
24-24|Slime uses fire.|It is hot.
4-4|Slime uses fire.|It is hot.
20-40|Slime uses fire.|It is hot.|Slime 58 damage done!
0-10|Slime uses fire.|It is hot.|Slime 58 damage done!
end
> state e0 2; skill a1 1 enemies
4-4
20-60|Ann uses fire.
24-60|Ann uses fire.|It is hot.
24-24|Ann uses fire.|It is hot.
4-4|Ann uses fire.|It is hot.
20-40|Ann uses fire.|It is hot.|Ann 59 damage taken!
0-10|Ann uses fire.|It is hot.|Ann 59 damage taken!
4-4|Ann uses fire.|It is hot.
20-40|Ann uses fire.|It is hot.|Bob 52 damage taken!
0-10|Ann uses fire.|It is hot.|Bob 52 damage taken!
end
";
    check(RPG_MAKER_2003, mirror_database, cases);
}

#[test]
fn used_items() {
    let cases = "
> hp a1 100; sp a1 50; item a1 3 a1
4-4
20-60|Ann Potion used!
4-4|Ann Potion used!
20-60|Ann Potion used!|Ann HP 40 back!
4-4|Ann Potion used!
20-60|Ann Potion used!|Ann SP 30 back!
end
> state a1 2; item a2 3 a1
4-4
20-60|Bob Potion used!
4-4|Bob Potion used!
20-60|Bob Potion used!|Ann HP 0 back!
4-4|Bob Potion used!
20-60|Bob Potion used!|Ann has no poison now.
end
> item a1 3 a1
4-4
20-60|Ann Potion used!
4-4|Ann Potion used!
20-60|Ann Potion used!|Ann HP 0 back!
end
> hp a1 200; item a1 3 allies
4-4
20-60|Ann Potion used!
4-4|Ann Potion used!
20-60|Ann Potion used!|Ann HP 40 back!
4-4|Ann Potion used!
20-60|Ann Potion used!|Bob HP 0 back!
end
> scroll a1 4 e0
4-4
24-60|Ann Scroll used!
4-4|Ann Scroll used!
20-40|Ann Scroll used!|Slime 59 damage done!
0-10|Ann Scroll used!|Slime 59 damage done!
end
> scroll a1 5 e0
4-4
20-60|Ann uses fire.
24-60|Ann uses fire.|It is hot.
4-4|Ann uses fire.|It is hot.
20-40|Ann uses fire.|It is hot.|Slime 59 damage done!
0-10|Ann uses fire.|It is hot.|Slime 59 damage done!
end
> item a1 6
4-4
20-60|Ann Lamp used!
end
";
    check(PLAIN, fight_database, cases);
}

/// The English RPG Maker 2000 has whole sentences with places for names and values.
fn sentences() -> Database {
    let mut database = fight_database();
    let sentence = |text: &mut String| {
        if !text.is_empty() {
            *text = format!("%S{text} (%O, %V %U)");
        }
    };
    let terms = &mut database.terms;
    for text in [
        &mut terms.attacking,
        &mut terms.actor_critical,
        &mut terms.enemy_critical,
        &mut terms.defending,
        &mut terms.enemy_transform,
        &mut terms.enemy_damaged,
        &mut terms.enemy_undamaged,
        &mut terms.actor_damaged,
        &mut terms.actor_undamaged,
        &mut terms.skill_failure_b,
        &mut terms.dodge,
        &mut terms.use_item,
        &mut terms.hp_recovery,
        &mut terms.parameter_increase,
        &mut terms.parameter_decrease,
        &mut terms.enemy_hp_absorbed,
        &mut terms.actor_hp_absorbed,
        &mut terms.resistance_decrease,
    ] {
        sentence(text);
    }
    for state in &mut database.states {
        sentence(&mut state.message_actor);
        sentence(&mut state.message_enemy);
        sentence(&mut state.message_already);
        sentence(&mut state.message_affected);
        sentence(&mut state.message_recovery);
    }
    for skill in &mut database.skills {
        sentence(&mut skill.using_message1);
        sentence(&mut skill.using_message2);
    }
    database
}

#[test]
fn whole_sentences() {
    let cases = "
> normal a1 e0
4-4
20-40|Ann attacks! (%O, %V %U)
4-4|Ann attacks! (%O, %V %U)
4-4|Ann attacks! (%O, %V %U)
20-40|Ann attacks! (%O, %V %U)|Slime damage done! (%O, 27 HP)
0-10|Ann attacks! (%O, %V %U)|Slime damage done! (%O, 27 HP)
end
> normal a2 e0
4-4
24-40|Bob attacks! (%O, %V %U)
4-4|Bob attacks! (%O, %V %U)
10-30|Bob attacks! (%O, %V %U)|Bob hits you hard! (Slime, %V %U)
4-4|Bob attacks! (%O, %V %U)|Bob hits you hard! (Slime, %V %U)
20-40|Bob attacks! (%O, %V %U)|Bob hits you hard! (Slime, %V %U)|Slime damage done! (%O, 100 HP)
36-60|Bob attacks! (%O, %V %U)|Bob hits you hard! (Slime, %V %U)|Slime damage done! (%O, 100 HP)|Slime is beaten. (%O, %V %U)
0-10|Bob attacks! (%O, %V %U)|Bob hits you hard! (Slime, %V %U)|Slime damage done! (%O, 100 HP)|Slime is beaten. (%O, %V %U)
end
> normal e0 a1
4-4
20-40|Slime attacks! (%O, %V %U)
4-4|Slime attacks! (%O, %V %U)
4-4|Slime attacks! (%O, %V %U)
20-40|Slime attacks! (%O, %V %U)|Ann damage taken! (%O, 25 HP)
0-10|Slime attacks! (%O, %V %U)|Ann damage taken! (%O, 25 HP)
end
> normal a1 e2
4-4
20-40|Ann attacks! (%O, %V %U)
4-4|Ann attacks! (%O, %V %U)
4-4|Ann attacks! (%O, %V %U)
20-40|Ann attacks! (%O, %V %U)|Dragon takes no damage! (%O, %V %U)
0-10|Ann attacks! (%O, %V %U)|Dragon takes no damage! (%O, %V %U)
end
> hp a1 100; sp a1 100; skill a1 2 a1
4-4
20-60|Ann uses cure. (Ann, %V cure)
4-4|Ann uses cure. (Ann, %V cure)
20-60|Ann uses cure. (Ann, %V cure)|Ann back! (%O, 46 HP)
4-4|Ann uses cure. (Ann, %V cure)
20-60|Ann uses cure. (Ann, %V cure)|Ann back! (%O, 46 SP)
end
> skill a1 3 e0
4-4
20-60|Ann uses curse. (Slime, %V curse)
4-4|Ann uses curse. (Slime, %V curse)
20-40|Ann uses curse. (Slime, %V curse)|Slime damage done! (%O, 59 HP)
0-10|Ann uses curse. (Slime, %V curse)|Slime damage done! (%O, 59 HP)
4-4|Ann uses curse. (Slime, %V curse)
20-60|Ann uses curse. (Slime, %V curse)|Slime down! (%O, 25 SP)
4-4|Ann uses curse. (Slime, %V curse)
20-60|Ann uses curse. (Slime, %V curse)|Slime down! (%O, 30 Attack)
4-4|Ann uses curse. (Slime, %V curse)
20-60|Ann uses curse. (Slime, %V curse)|Slime down! (%O, 20 Defense)
4-4|Ann uses curse. (Slime, %V curse)
20-60|Ann uses curse. (Slime, %V curse)|Slime down! (%O, 15 Mind)
4-4|Ann uses curse. (Slime, %V curse)
20-60|Ann uses curse. (Slime, %V curse)|Slime down! (%O, 25 Speed)
end
> skill a1 4 e0
4-4
20-60|Ann uses drain. (Slime, %V drain)
4-4|Ann uses drain. (Slime, %V drain)
20-60|Ann uses drain. (Slime, %V drain)|Slime stolen! (Slime, 59 HP)
0-10|Ann uses drain. (Slime, %V drain)|Slime stolen! (Slime, 59 HP)
4-4|Ann uses drain. (Slime, %V drain)
20-60|Ann uses drain. (Slime, %V drain)|Ann stolen! (Slime, 25 SP)
end
> skill e0 4 a1
4-4
20-60|Slime uses drain. (Ann, %V drain)
4-4|Slime uses drain. (Ann, %V drain)
20-60|Slime uses drain. (Ann, %V drain)|Ann lost! (Ann, 58 HP)
0-10|Slime uses drain. (Ann, %V drain)|Ann lost! (Ann, 58 HP)
4-4|Slime uses drain. (Ann, %V drain)
20-60|Slime uses drain. (Ann, %V drain)|Slime lost! (Ann, 58 SP)
end
> skill a1 5 e0
4-4
20-60|Ann uses weaken. (Slime, %V weaken)
4-4|Ann uses weaken. (Slime, %V weaken)
20-60|Ann uses weaken. (Slime, %V weaken)|Slime hurts more! (Fire, %V %U)
4-4|Ann uses weaken. (Slime, %V weaken)
20-60|Ann uses weaken. (Slime, %V weaken)|Slime hurts more! (Ice, %V %U)
end
> skill a1 8 e0
4-4
20-60|Ann uses plague. (Slime, %V plague)
4-4|Ann uses plague. (Slime, %V plague)
20-60|Ann uses plague. (Slime, %V plague)|Slime gets poison. (%O, %V %U)
4-4|Ann uses plague. (Slime, %V plague)
20-60|Ann uses plague. (Slime, %V plague)|Slime gets sleep. (%O, %V %U)
4-4|Ann uses plague. (Slime, %V plague)
20-60|Ann uses plague. (Slime, %V plague)
end
> state e0 2; skill a1 8 e0
4-4
20-60|Ann uses plague. (Slime, %V plague)
4-4|Ann uses plague. (Slime, %V plague)
20-60|Ann uses plague. (Slime, %V plague)|Slime has poison already. (%O, %V %U)
4-4|Ann uses plague. (Slime, %V plague)
20-60|Ann uses plague. (Slime, %V plague)|Slime gets sleep. (%O, %V %U)
4-4|Ann uses plague. (Slime, %V plague)
20-60|Ann uses plague. (Slime, %V plague)
end
> skill a1 9 e0
4-4
20-60|AnnThe end is near. (Slime, %V doom)
20-60|AnnThe end is near. (Slime, %V doom)|AnnThe end is near. (Slime, %V doom)
36-60|AnnThe end is near. (Slime, %V doom)|AnnThe end is near. (Slime, %V doom)|Slime is beaten. (%O, %V %U)
end
> skill e0 9 a1
4-4
20-60|SlimeThe end is near. (Ann, %V doom)
20-60|SlimeThe end is near. (Ann, %V doom)|SlimeThe end is near. (Ann, %V doom)
36-60|SlimeThe end is near. (Ann, %V doom)|SlimeThe end is near. (Ann, %V doom)|Ann falls. (%O, %V %U)
end
> skill a1 12 e0
4-4
20-60|Ann uses no chance. (Slime, %V no chance)
4-4|Ann uses no chance. (Slime, %V no chance)
20-60|Ann uses no chance. (Slime, %V no chance)|Ann steps aside! (Slime, %V %U)
end
> item a1 3 a1
4-4
20-60|Ann used! (Potion, %V %U)
4-4|Ann used! (Potion, %V %U)
20-60|Ann used! (Potion, %V %U)|Ann back! (%O, 0 HP)
end
> state a1 5; defend a1
4-4
20-60|Ann has no fear now. (%O, %V %U)
4-4
20-60|Ann defends. (%O, %V %U)
end
> state a1 2; none a1
4-4
20-60|Ann has poison. (%O, %V %U)
end
> transform e0 3
4-4
20-60|Slime changes. (Dragon, %V %U)
end
> skill a1 11 e0
4-4
20-60|Ann uses envy. (Slime, %V envy)
4-4|Ann uses envy. (Slime, %V envy)
20-60|Ann uses envy. (Slime, %V envy)|Ann stolen! (Slime, 30 Attack)
4-4|Ann uses envy. (Slime, %V envy)
20-60|Ann uses envy. (Slime, %V envy)|Ann stolen! (Slime, 25 Speed)
end
";
    check(ENGLISH, sentences, cases);
}

/// In Japanese there are particles between the words.
#[test]
fn japanese_particles() {
    let cases = "
> normal a1 e0
4-4
20-40|Ann attacks!
4-4|Ann attacks!
4-4|Ann attacks!
20-40|Ann attacks!|Slimeに 27  damage done!
0-10|Ann attacks!|Slimeに 27  damage done!
end
> normal e0 a1
4-4
20-40|Slime attacks!
4-4|Slime attacks!
4-4|Slime attacks!
20-40|Slime attacks!|Annは 25  damage taken!
0-10|Slime attacks!|Annは 25  damage taken!
end
> normal e1 e2
4-4
20-40|Bat attacks!
4-4|Bat attacks!
4-4|Bat attacks!
20-40|Bat attacks!|Dragon takes no damage!
0-10|Bat attacks!|Dragon takes no damage!
end
> hp a1 100; sp a1 100; skill a1 2 a1
4-4
20-60|Ann uses cure.
4-4|Ann uses cure.
20-60|Ann uses cure.|AnnのHPが 46  back!
4-4|Ann uses cure.
20-60|Ann uses cure.|AnnのSPが 46  back!
end
> skill a1 3 e0
4-4
20-60|Ann uses curse.
4-4|Ann uses curse.
20-40|Ann uses curse.|Slimeに 59  damage done!
0-10|Ann uses curse.|Slimeに 59  damage done!
4-4|Ann uses curse.
20-60|Ann uses curse.|SlimeのSPが 25  down!
4-4|Ann uses curse.
20-60|Ann uses curse.|SlimeのAttackが 30  down!
4-4|Ann uses curse.
20-60|Ann uses curse.|SlimeのDefenseが 20  down!
4-4|Ann uses curse.
20-60|Ann uses curse.|SlimeのMindが 15  down!
4-4|Ann uses curse.
20-60|Ann uses curse.|SlimeのSpeedが 25  down!
end
> skill a1 4 e0
4-4
20-60|Ann uses drain.
4-4|Ann uses drain.
20-60|Ann uses drain.|SlimeのHPを 59  stolen!
0-10|Ann uses drain.|SlimeのHPを 59  stolen!
4-4|Ann uses drain.
20-60|Ann uses drain.|SlimeのSPを 25  stolen!
end
> skill e0 4 a1
4-4
20-60|Slime uses drain.
4-4|Slime uses drain.
20-60|Slime uses drain.|AnnはHPを 58  lost!
0-10|Slime uses drain.|AnnはHPを 58  lost!
4-4|Slime uses drain.
20-60|Slime uses drain.|AnnはSPを 58  lost!
end
> skill a1 5 e0
4-4
20-60|Ann uses weaken.
4-4|Ann uses weaken.
20-60|Ann uses weaken.|SlimeはFire  hurts more!
4-4|Ann uses weaken.
20-60|Ann uses weaken.|SlimeはIce  hurts more!
end
> skill a1 6 a1
4-4
20-60|Ann uses bless.
4-4|Ann uses bless.
20-60|Ann uses bless.|AnnのAttackが 46  up!
4-4|Ann uses bless.
20-60|Ann uses bless.|AnnのDefenseが 20  up!
4-4|Ann uses bless.
20-60|Ann uses bless.|AnnはIce  cannot hurt so much!
end
> skill a1 8 e0
4-4
20-60|Ann uses plague.
4-4|Ann uses plague.
20-60|Ann uses plague.|Slime gets poison.
4-4|Ann uses plague.
20-60|Ann uses plague.|Slime gets sleep.
4-4|Ann uses plague.
20-60|Ann uses plague.|Slime
end
> skill a1 9 e2
4-4
20-60|The end is near.
20-60|The end is near.|The end is near.
4-4|The end is near.|The end is near.
20-60|The end is near.|The end is near.|Dragon laughs.
end
> skill e0 11 a1
4-4
20-60|Slime uses envy.
4-4|Slime uses envy.
20-60|Slime uses envy.|AnnはAttackを 40  lost!
4-4|Slime uses envy.
20-60|Slime uses envy.|AnnはSpeedを 25  lost!
end
> state a1 5; item a1 3 a1
4-4
20-60|Ann has no fear now.
4-4
20-60|AnnはPotion used!
4-4|AnnはPotion used!
20-60|AnnはPotion used!|AnnのHPが 0  back!
end
";
    check(JAPANESE, fight_database, cases);
}
