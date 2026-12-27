//! Commands for the party and its actors.

use super::command::Command;
use super::shared::*;
use super::{check_game_over, on_event_hp_changed, on_variable_changed};
use crate::engine::actors::{self, ParamMode, Parameter, SkillMode};
use crate::engine::battler::BattlerId;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::pending_message::PendingMessage;
use crate::engine::variables::Op;
use crate::engine::view::sprite_actor;
use crate::engine::{battle, message, output, party, player};
use crate::lcf::{self, Item};

/// `GetActors`: the IDs of the actors that a command is for.
fn target_actors(game: &Game, mode: i32, id: i32) -> Vec<i32> {
    let id = match mode {
        0 => return game.party.actor_ids().collect(),
        1 => id,
        2 => game.variables.get(id),
        _ => return Vec::new(),
    };
    if game.actors.get(id).is_none() {
        output::warning(format_args!("Invalid actor ID {id}"));
        return Vec::new();
    }
    vec![id]
}

/// The targets as the first two parameters say.
fn targets(game: &Game, com: &Command) -> Vec<i32> {
    target_actors(game, com.param(0), com.param(1))
}

/// `DetectStateChange` of the actor's picture, which only battles of 2003 have
fn detect_state_change(game: &mut Game, actor_id: i32) {
    if sprite_actor::sprite(game, actor_id).is_some() {
        sprite_actor::detect_state_change(game, actor_id);
    }
}

/// `OperateValue`: the operation 1 subtracts.
fn operate_value(game: &Game, operation: i32, operand_type: i32, operand: i32) -> i32 {
    let value = value_or_variable(game, operand_type, operand);
    if operation == 1 {
        value.wrapping_neg()
    } else {
        value
    }
}

/// A message about new levels and skills
fn actor_message(game: &Game, id: InterpreterId) -> PendingMessage {
    PendingMessage {
        enable_face: false,
        from_foreground_interpreter: game.interpreter(id).main_flag,
        ..Default::default()
    }
}

/// `ForegroundTextPush`: the foreground interpreter waits for it, whoever asked. In a battle
/// that is the one of the battle.
fn foreground_text_push(game: &mut Game, pending: PendingMessage) {
    let foreground = match game.is_battle_running() {
        true => InterpreterId::Battle,
        false => InterpreterId::Foreground,
    };
    game.interpreter_mut(foreground).state.show_message = true;
    message::set_pending_message(game, pending);
}

/// `CommandTimerOperation`
pub fn command_timer_operation(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let mut timer = 0;
    if com.param_count() > 5 && game.env.is_rpg2k3_commands() {
        timer = com.param(5);
    }
    // Other numbers than 0 and 1 do nothing
    let timer = usize::try_from(timer).unwrap_or(usize::MAX);
    match com.param(0) {
        0 => {
            let seconds = value_or_variable(game, com.param(1), com.param(2));
            party::set_timer(game, timer, seconds);
        }
        1 => game
            .party
            .start_timer(timer, com.param(3) != 0, com.param(4) != 0),
        2 => game.party.stop_timer(timer),
        _ => return false,
    }
    true
}

/// `CommandChangeGold`
pub fn command_change_gold(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let value = operate_value(game, com.param(0), com.param(1), com.param(2));
    game.party.gain_gold(&game.env, value);
    true
}

/// `CommandChangeItems`
pub fn command_change_items(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let value = operate_value(game, com.param(0), com.param(3), com.param(4));
    // Neither operation can do what the other does
    let wrong_way = if com.param(0) == 1 {
        value > 0
    } else {
        value < 0
    };
    if wrong_way {
        return true;
    }
    let item_id = if com.param(1) == 0 {
        com.param(2)
    } else {
        game.variables.get(com.param(2))
    };
    game.party.add_item(&game.env, item_id, value);
    game.map.set_need_refresh(true);
    true
}

/// `CommandChangePartyMember`
pub fn command_change_party_member(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let actor_id = value_or_variable(game, com.param(1), com.param(2));
    if game.actors.get(actor_id).is_none() {
        output::warning(format_args!(
            "ChangePartyMember: Invalid actor ID {actor_id}"
        ));
        return true;
    }
    if com.param(0) == 0 {
        party::add_actor(game, actor_id);
    } else {
        party::remove_actor(game, actor_id);
    }
    check_game_over(game);
    game.map.set_need_refresh(true);
    true
}

/// `CommandChangeExp`
pub fn command_change_exp(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let show = com.param(5) != 0;
    if show && !message::can_show_message(game, true) {
        return false;
    }
    let value = operate_value(game, com.param(2), com.param(3), com.param(4));
    let mut pending = actor_message(game, id);
    for actor_id in targets(game, com) {
        let Some(exp) = game.actors.get(actor_id).map(|actor| actor.exp()) else {
            continue;
        };
        let message = show.then_some(&mut pending);
        actors::change_exp(game, actor_id, exp.wrapping_add(value), message);
    }
    if check_game_over(game) {
        return true;
    }
    if show {
        foreground_text_push(game, pending);
    }
    true
}

/// `CommandChangeLevel`
pub fn command_change_level(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let show = com.param(5) != 0;
    if show && !message::can_show_message(game, true) {
        return false;
    }
    let value = operate_value(game, com.param(2), com.param(3), com.param(4));
    let mut pending = actor_message(game, id);
    for actor_id in targets(game, com) {
        let Some(level) = game.actors.get(actor_id).map(|actor| actor.level()) else {
            continue;
        };
        let message = show.then_some(&mut pending);
        actors::change_level(game, actor_id, level.wrapping_add(value), message);
    }
    if check_game_over(game) {
        return true;
    }
    if show && pending.is_active() {
        foreground_text_push(game, pending);
    }
    true
}

/// `CommandChangeParameters`
pub fn command_change_parameters(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let value = operate_value(game, com.param(2), com.param(4), com.param(5));
    let parameter = match com.param(3) {
        0 => Some(Parameter::MaxHp),
        1 => Some(Parameter::MaxSp),
        2 => Some(Parameter::Attack),
        3 => Some(Parameter::Defense),
        4 => Some(Parameter::Spirit),
        5 => Some(Parameter::Agility),
        _ => None,
    };
    for actor_id in targets(game, com) {
        if let Some(parameter) = parameter
            && let Some(actor) = game.actors.get_mut(actor_id)
        {
            let changed = actor.base(&game.env, parameter).wrapping_add(value);
            actor.set_base(&game.env, parameter, changed);
        }
    }
    check_game_over(game);
    true
}

/// `CommandChangeSkills`
pub fn command_change_skills(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let remove = com.param(2) != 0;
    let skill_id = value_or_variable(game, com.param(3), com.param(4));
    for actor_id in targets(game, com) {
        if !remove {
            actors::learn_skill(game, actor_id, skill_id, None);
        } else if let Some(actor) = game.actors.get_mut(actor_id) {
            actor.unlearn_skill(skill_id);
        }
    }
    check_game_over(game);
    true
}

/// `CommandChangeEquipment`
pub fn command_change_equipment(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    // Slot 1 is the weapon, 5 the accessory and 6 all of them
    let (item_id, slot) = match com.param(2) {
        0 => {
            let item_id = value_or_variable(game, com.param(3), com.param(4));
            let Some(item) = lcf::element(&game.env.db.items, item_id) else {
                output::warning(format_args!("ChangeEquipment: Invalid item ID {item_id}"));
                return true;
            };
            if !(Item::TYPE_WEAPON..=Item::TYPE_ACCESSORY).contains(&item.r#type) {
                return true;
            }
            (item_id, item.r#type)
        }
        1 => (0, com.param(3).wrapping_add(1)),
        _ => return false,
    };
    for actor_id in targets(game, com) {
        if slot == 6 {
            actors::remove_whole_equipment(game, actor_id);
            continue;
        }
        let Some(actor) = game.actors.get(actor_id) else {
            continue;
        };
        let mut slot = slot;
        if actor.has_two_weapons() && item_id != 0 {
            if slot == Item::TYPE_SHIELD {
                continue;
            }
            if slot == Item::TYPE_WEAPON {
                let items = &game.env.db.items;
                let worn = |slot| lcf::element(items, actor.equipment_id(&game.env, slot));
                let two_handed = |item: &Item| item.two_handed;
                // A second weapon goes into the free hand
                if let Some(first) = worn(Item::TYPE_WEAPON)
                    && worn(Item::TYPE_SHIELD).is_none()
                    && !two_handed(first)
                    && !lcf::element(items, item_id).is_some_and(two_handed)
                {
                    slot = Item::TYPE_SHIELD;
                }
            }
        }
        actors::change_equipment(game, actor_id, slot, item_id);
    }
    check_game_over(game);
    true
}

/// `CommandChangeHP`
pub fn command_change_hp(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let mut amount = value_or_variable(game, com.param(3), com.param(4));
    let lethal = com.param(5) != 0;
    if com.param(2) != 0 {
        amount = amount.wrapping_neg();
    }
    for actor_id in targets(game, com) {
        let Some(actor) = game.actors.get_mut(actor_id) else {
            continue;
        };
        actor.change_hp(&game.env, amount, lethal);
        battle::run_state_hooks(game, BattlerId::Actor(actor_id));
        on_event_hp_changed(game, BattlerId::Actor(actor_id), amount);
        if game
            .actors
            .get(actor_id)
            .is_some_and(|actor| actor.is_dead())
        {
            detect_state_change(game, actor_id);
        }
    }
    check_game_over(game);
    true
}

/// `CommandChangeSP`
pub fn command_change_sp(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let mut amount = value_or_variable(game, com.param(3), com.param(4));
    if com.param(2) != 0 {
        amount = amount.wrapping_neg();
    }
    for actor_id in targets(game, com) {
        if let Some(actor) = game.actors.get_mut(actor_id) {
            // Not below 0 before the limit is applied: a damaged limit can be below 0
            actor.set_sp(&game.env, actor.sp().wrapping_add(amount).max(0));
        }
    }
    check_game_over(game);
    true
}

/// `CommandChangeCondition`
pub fn command_change_condition(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let remove = com.param(2) != 0;
    let state_id = com.param(3);
    let in_battle = game.is_battle_running();
    for actor_id in targets(game, com) {
        let Some(actor) = game.actors.get_mut(actor_id) else {
            continue;
        };
        if remove {
            // On the map also battle states go that the equipment inflicts
            actor.remove_state(&game.env, state_id, !in_battle);
        } else {
            // Events can also add battle states
            actor.add_state(&game.env, state_id, true);
            battle::run_state_hooks(game, BattlerId::Actor(actor_id));
        }
        detect_state_change(game, actor_id);
    }
    check_game_over(game);
    true
}

/// `CommandFullHeal`
pub fn command_full_heal(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    for actor_id in targets(game, com) {
        if game.actors.get(actor_id).is_some() {
            actors::full_heal(game, actor_id);
            detect_state_change(game, actor_id);
        }
    }
    check_game_over(game);
    true
}

/// `CommandSimulatedAttack`
pub fn command_simulated_attack(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let [attack, defense, spirit, variance] = [2, 3, 4, 5].map(|i| com.param(i));
    for actor_id in targets(game, com) {
        let Some(actor) = game.actors.get_mut(actor_id) else {
            continue;
        };
        let env = &game.env;
        let mut damage = attack
            .wrapping_sub(actor.def(env).wrapping_mul(defense) / 400)
            .wrapping_sub(actor.spi(env).wrapping_mul(spirit) / 800)
            .max(0);
        // `Algo::VarianceAdjustEffect`
        if variance > 0 && (damage > 0 || env.is_legacy()) {
            let range = (variance.wrapping_mul(damage) / 10).max(1);
            let part = game.rand.number(0, range);
            damage = damage.wrapping_add(part).wrapping_sub(range / 2);
        }
        let damage = damage.max(0);
        actor.change_hp(env, -damage, true);
        battle::run_state_hooks(game, BattlerId::Actor(actor_id));
        if com.param(6) != 0 {
            game.variables.op(com.param(7), Op::Set, damage);
            on_variable_changed(game, com.param(7));
            game.map.set_need_refresh(true);
        }
    }
    check_game_over(game);
    true
}

/// `CommandChangeHeroName`
pub fn command_change_hero_name(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let actor_id = value_or_variable_bitfield(game, com, 1, 0, 0);
    let text = command_string_or_variable_bitfield(game, com, 1, 1, 2).to_owned();
    match game.actors.get_mut(actor_id) {
        Some(actor) => actor.set_name(&game.env, &text),
        None => output::warning(format_args!("ChangeHeroName: Invalid actor ID {actor_id}")),
    }
    true
}

/// `CommandChangeHeroTitle`
pub fn command_change_hero_title(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let actor_id = value_or_variable_bitfield(game, com, 1, 0, 0);
    let text = command_string_or_variable_bitfield(game, com, 1, 1, 2).to_owned();
    match game.actors.get_mut(actor_id) {
        Some(actor) => actor.set_title(&game.env, &text),
        None => output::warning(format_args!("ChangeHeroTitle: Invalid actor ID {actor_id}")),
    }
    true
}

/// `CommandChangeSpriteAssociation`
pub fn command_change_sprite_association(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    let actor_id = value_or_variable_bitfield(game, com, 3, 0, 0);
    if game.actors.get(actor_id).is_none() {
        output::warning(format_args!(
            "ChangeSpriteAssociation: Invalid actor ID {actor_id}"
        ));
        return true;
    }
    let name = command_string_or_variable_bitfield(game, com, 3, 1, 4).to_owned();
    let index = value_or_variable_bitfield(game, com, 3, 2, 1);
    if let Some(actor) = game.actors.get_mut(actor_id) {
        actor.set_sprite(&game.env, &name, index, com.param(2) != 0);
    }
    player::reset_graphic(game);
    true
}

/// `CommandChangeActorFace`
pub fn command_change_actor_face(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let actor_id = value_or_variable_bitfield(game, com, 2, 0, 0);
    let name = command_string_or_variable_bitfield(game, com, 2, 1, 3).to_owned();
    let index = value_or_variable_bitfield(game, com, 2, 2, 1);
    match game.actors.get_mut(actor_id) {
        Some(actor) => actor.set_face(&game.env, &name, index),
        None => output::warning(format_args!(
            "CommandChangeActorFace: Invalid actor ID {actor_id}"
        )),
    }
    true
}

/// `CommandChangeClass`
pub fn command_change_class(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_rpg2k3_commands() {
        return true;
    }
    let class_id = com.param(2); // 0 is no class
    let level_1 = com.param(3) > 0;
    let skills = match com.param(4) {
        0 => SkillMode::NoChange,
        1 => SkillMode::Reset,
        2 => SkillMode::Add,
        _ => SkillMode::Unknown,
    };
    let params = match com.param(5) {
        1 => ParamMode::Half,
        2 => ParamMode::ResetLevel1,
        3 => ParamMode::Reset,
        _ => ParamMode::NoChange,
    };
    let show = com.param(6) > 0;
    if show && !message::can_show_message(game, true) {
        return false;
    }
    let mut pending = actor_message(game, id);
    if class_id != 0 && lcf::element(&game.env.db.classes, class_id).is_none() {
        output::warning(format_args!(
            "ChangeClass: Can't change class. Class {class_id} is invalid"
        ));
        return true;
    }
    for actor_id in targets(game, com) {
        let level = match game.actors.get(actor_id) {
            Some(_) if level_1 => 1,
            Some(actor) => actor.level(),
            None => continue,
        };
        let message = show.then_some(&mut pending);
        actors::change_class(game, actor_id, class_id, level, skills, params, message);
    }
    if check_game_over(game) {
        return true;
    }
    if show && pending.is_active() {
        foreground_text_push(game, pending);
    }
    true
}

/// `CommandChangeBattleCommands`
pub fn command_change_battle_commands(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_rpg2k3_commands() {
        return true;
    }
    let command_id = com.param(2);
    let add = com.param(3) != 0;
    for actor_id in targets(game, com) {
        if let Some(actor) = game.actors.get_mut(actor_id) {
            actor.change_battle_commands(&game.env, add, command_id);
        }
    }
    true
}
