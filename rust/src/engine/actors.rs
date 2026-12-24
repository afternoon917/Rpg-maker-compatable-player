//! The actors of the database with their state: `src/game_actors.cpp` and `src/game_actor.cpp`.
//!
//! `Game_Battler` is not a type here. What an actor needs of it on the map is a method of
//! `Actor`; M5 moves what enemies share to a common place and adds the state of a battle.

use super::algo;
use super::env::Env;
use super::game::Game;
use super::output;
use super::pending_message::PendingMessage;
use super::state::{self, PermanentStates};
use super::system;
use super::terms;
use crate::lcf::{self, Item, SaveActor, Skill, State};

/// More than any game has; see [`Actor::max_level`].
const LEVELS: i32 = 9999;

/// All actors, made at the start of a game. The index is the ID minus 1.
#[derive(Default)]
pub struct Actors {
    pub list: Vec<Actor>,
    /// RPG Maker 2000 does not save the flags of the actors
    rpg2k: bool,
}

pub struct Actor {
    /// Names, graphics and other values that are empty or 0 stand for those of the database.
    pub data: SaveActor,
    /// Experience needed for each level
    pub exp_list: Vec<i32>,
}

impl Actors {
    pub fn new(env: &Env) -> Self {
        let count = env.db.actors.len() as i32;
        Self {
            list: (1..=count).map(|id| Actor::new(env, id)).collect(),
            rpg2k: env.is_rpg2k(),
        }
    }

    pub fn get(&self, actor_id: i32) -> Option<&Actor> {
        lcf::element(&self.list, actor_id)
    }

    pub fn get_mut(&mut self, actor_id: i32) -> Option<&mut Actor> {
        let index = usize::try_from(actor_id).ok()?.checked_sub(1)?;
        self.list.get_mut(index)
    }

    /// `GetSaveData`
    pub fn save_data(&self) -> Vec<SaveActor> {
        let save = |actor: &Actor| {
            let mut data = actor.data.clone();
            if self.rpg2k {
                data.two_weapon = false;
                data.lock_equipment = false;
                data.auto_battle = false;
                data.super_guard = false;
            }
            data
        };
        self.list.iter().map(save).collect()
    }

    /// `SetSaveData`. Actors that are not in the saved game stay as they are.
    pub fn set_save_data(&mut self, env: &Env, save: Vec<SaveActor>) {
        let (saved, count) = (save.len(), self.list.len());
        if saved > count {
            output::warning(format_args!(
                "Game_Actors: Save game array size {saved} is larger than number of LDB actors \
                {count} : Dropping extras ..."
            ));
        }
        for (actor, save) in self.list.iter_mut().zip(save) {
            actor.set_save_data(env, save);
        }
    }
}

/// `Game_Actor::...Type` for changes of the parameters
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    MaxHp,
    MaxSp,
    Attack,
    Defense,
    Spirit,
    Agility,
}

impl Parameter {
    pub const ALL: [Parameter; 6] = {
        use Parameter::*;
        [MaxHp, MaxSp, Attack, Defense, Spirit, Agility]
    };
}

/// `ClassChangeSkillMode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillMode {
    NoChange,
    Reset,
    Add,
    /// A number no editor writes: the skills stay, but the level-up is told
    Unknown,
}

/// `ClassChangeParamMode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamMode {
    NoChange,
    Half,
    ResetLevel1,
    Reset,
}

/// What a change of level or skills has to tell: lines and, as `None`, the end of a page.
type Lines = Vec<Option<String>>;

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

fn reset_modifiers(data: &mut SaveActor) {
    data.hp_mod = 0;
    data.sp_mod = 0;
    data.attack_mod = 0;
    data.defense_mod = 0;
    data.spirit_mod = 0;
    data.agility_mod = 0;
}

fn is_armor(item: &Item) -> bool {
    (Item::TYPE_SHIELD..=Item::TYPE_ACCESSORY).contains(&item.r#type)
}

fn base_limit(env: &Env, parameter: Parameter) -> i32 {
    match parameter {
        Parameter::MaxHp => env.max_actor_hp_value(),
        Parameter::MaxSp => env.max_actor_sp_value(),
        _ => env.max_stat_base_value(),
    }
}

impl Actor {
    pub fn new(env: &Env, actor_id: i32) -> Self {
        let mut actor = Self {
            data: SaveActor {
                id: actor_id,
                ..Default::default()
            },
            exp_list: Vec::new(),
        };
        let Some(db) = lcf::element(&env.db.actors, actor_id) else {
            return actor;
        };
        let data = &mut actor.data;
        data.two_weapon = db.two_weapon;
        data.lock_equipment = db.lock_equipment;
        data.auto_battle = db.auto_battle;
        data.super_guard = db.super_guard;
        reset_modifiers(data);

        actor.make_exp_list(env);

        // Level 0 stays; a change of level would make it 1
        actor.data.level = 0;
        if db.initial_level > 0 {
            actor.change_level_with(env, db.initial_level, None);
        }
        actor.set_hp(env, actor.max_hp(env));
        actor.set_sp(env, actor.max_sp(env));

        let initial = &db.initial_equipment;
        let ids = [
            initial.weapon_id,
            initial.shield_id,
            initial.armor_id,
            initial.helmet_id,
            initial.accessory_id,
        ];
        for (equip_type, id) in (1..).zip(ids) {
            let id = i32::from(id);
            let exists = lcf::element(&env.db.items, id).is_some();
            actor.set_equipment(env, equip_type, if exists { id } else { 0 });
        }

        actor.data.status.resize(env.db.states.len(), 0);
        actor.fixup(env);
        actor
    }

    fn db_actor<'a>(&self, env: &'a Env) -> Option<&'a lcf::Actor> {
        lcf::element(&env.db.actors, self.data.id)
    }

    /// `GetClass`: the class of the database until an event changes it.
    pub fn class<'a>(&self, env: &'a Env) -> Option<&'a lcf::Class> {
        let mut id = self.data.class_id;
        if id < 0 {
            id = self.db_actor(env).map_or(0, |actor| actor.class_id);
        }
        lcf::element(&env.db.classes, id)
    }

    /// The class whose curves and skills count: only one that an event has set.
    fn changed_class<'a>(&self, env: &'a Env) -> Option<&'a lcf::Class> {
        lcf::element(&env.db.classes, self.data.class_id)
    }

    pub fn sprite_name<'a>(&'a self, env: &'a Env) -> &'a str {
        if !self.data.sprite_name.is_empty() {
            return &self.data.sprite_name;
        }
        self.db_actor(env)
            .map_or("", |actor| actor.character_name.as_str())
    }

    pub fn sprite_index(&self, env: &Env) -> i32 {
        if !self.data.sprite_name.is_empty() {
            return self.data.sprite_id;
        }
        self.db_actor(env).map_or(0, |actor| actor.character_index)
    }

    pub fn sprite_transparency(&self, env: &Env) -> i32 {
        if !self.data.sprite_name.is_empty() {
            return self.data.transparency;
        }
        let transparent = self.db_actor(env).is_some_and(|actor| actor.transparent);
        if transparent { 3 } else { 0 }
    }

    pub fn set_sprite(&mut self, env: &Env, name: &str, index: i32, transparent: bool) {
        let is_db = self.db_actor(env).is_some_and(|actor| {
            name == actor.character_name
                && index == actor.character_index
                && transparent == actor.transparent
        });
        if is_db {
            self.data.sprite_name.clear();
            self.data.sprite_id = 0;
            self.data.transparency = 0;
        } else {
            self.data.sprite_name = name.into();
            self.data.sprite_id = index;
            self.data.transparency = if transparent { 3 } else { 0 };
        }
    }

    pub fn set_face(&mut self, env: &Env, name: &str, index: i32) {
        let is_db = self
            .db_actor(env)
            .is_some_and(|actor| name == actor.face_name && index == actor.face_index);
        if is_db {
            self.data.face_name.clear();
            self.data.face_id = 0;
        } else {
            self.data.face_name = name.into();
            self.data.face_id = index;
        }
    }

    /// `GetFaceName` and `GetFaceIndex`
    pub fn face<'a>(&'a self, env: &'a Env) -> (&'a str, i32) {
        if !self.data.face_name.is_empty() {
            return (&self.data.face_name, self.data.face_id);
        }
        self.db_actor(env)
            .map_or(("", 0), |actor| (&actor.face_name, actor.face_index))
    }

    pub fn name<'a>(&'a self, env: &'a Env) -> &'a str {
        if self.data.name != SaveActor::EMPTY_NAME {
            return &self.data.name;
        }
        self.db_actor(env).map_or("", |actor| actor.name.as_str())
    }

    pub fn set_name(&mut self, env: &Env, name: &str) {
        let is_db = self.db_actor(env).is_some_and(|actor| name == actor.name);
        self.data.name = if is_db { SaveActor::EMPTY_NAME } else { name }.into();
    }

    pub fn title<'a>(&'a self, env: &'a Env) -> &'a str {
        if self.data.title != SaveActor::EMPTY_NAME {
            return &self.data.title;
        }
        self.db_actor(env).map_or("", |actor| actor.title.as_str())
    }

    pub fn set_title(&mut self, env: &Env, title: &str) {
        let is_db = self.db_actor(env).is_some_and(|actor| title == actor.title);
        self.data.title = if is_db { SaveActor::EMPTY_NAME } else { title }.into();
    }

    pub fn level(&self) -> i32 {
        self.data.level
    }

    pub fn exp(&self) -> i32 {
        self.data.exp
    }

    pub fn hp(&self) -> i32 {
        self.data.current_hp
    }

    pub fn sp(&self) -> i32 {
        self.data.current_sp
    }

    /// The item in a slot, 1 for the weapon to 5 for the accessory.
    pub fn equipment<'a>(&self, env: &'a Env, equip_type: i32) -> Option<&'a Item> {
        let index = usize::try_from(equip_type).ok()?.checked_sub(1)?;
        let id = *self.data.equipped.get(index)?;
        lcf::element(&env.db.items, i32::from(id))
    }

    /// `GetWeaponId` and so on: 0 for an ID that the database does not have.
    pub fn equipment_id(&self, env: &Env, equip_type: i32) -> i32 {
        let index = usize::try_from(equip_type - 1).unwrap_or(usize::MAX);
        let id = self.data.equipped.get(index).copied().unwrap_or(0);
        let id = i32::from(id);
        if id <= env.db.items.len() as i32 {
            id
        } else {
            0
        }
    }

    /// The item in a slot if it is of the type that the slot is for.
    fn equipment_of_type<'a>(&self, env: &'a Env, slot: i32, item_type: i32) -> Option<&'a Item> {
        let item = self.equipment(env, slot);
        item.filter(|item| item.r#type == item_type)
    }

    /// The weapons and armor that are worn (`ForEachEquipment`).
    fn equipped_items<'a>(&'a self, env: &'a Env) -> impl Iterator<Item = &'a Item> {
        (self.data.equipped.iter())
            .filter_map(|id| lcf::element(&env.db.items, i32::from(*id)))
            .filter(|item| item.r#type == Item::TYPE_WEAPON || is_armor(item))
    }

    /// The value of the level with the changes of events, not yet limited.
    fn natural(&self, env: &Env, parameter: Parameter) -> i32 {
        use Parameter as P;
        let mut value = 0;
        let level = self.level();
        if level > 0 {
            let parameters = match self.changed_class(env) {
                Some(class) => Some(&class.parameters),
                None => self.db_actor(env).map(|actor| &actor.parameters),
            };
            let curve = parameters.map(|p| match parameter {
                P::MaxHp => &p.maxhp,
                P::MaxSp => &p.maxsp,
                P::Attack => &p.attack,
                P::Defense => &p.defense,
                P::Spirit => &p.spirit,
                P::Agility => &p.agility,
            });
            // The original crashes if the curve is too short
            let at_level = curve.and_then(|curve| lcf::element(curve, level));
            value = at_level.map_or(0, |value| i32::from(*value));
        }
        let data = &self.data;
        value.wrapping_add(match parameter {
            P::MaxHp => data.hp_mod,
            P::MaxSp => data.sp_mod,
            P::Attack => data.attack_mod,
            P::Defense => data.defense_mod,
            P::Spirit => data.spirit_mod,
            P::Agility => data.agility_mod,
        })
    }

    fn limited(env: &Env, parameter: Parameter, value: i32) -> i32 {
        let least = i32::from(parameter != Parameter::MaxSp);
        clamp(value, least, base_limit(env, parameter))
    }

    /// `GetBaseMaxHp`, `GetBaseAtk` and so on: with the changes of events and, for the four
    /// battle values, the equipment.
    pub fn base(&self, env: &Env, parameter: Parameter) -> i32 {
        use Parameter as P;
        let mut value = self.natural(env, parameter);
        if !matches!(parameter, P::MaxHp | P::MaxSp) {
            for item in self.equipped_items(env) {
                value = value.wrapping_add(match parameter {
                    P::Attack => item.atk_points1,
                    P::Defense => item.def_points1,
                    P::Spirit => item.spi_points1,
                    _ => item.agi_points1,
                });
            }
        }
        Self::limited(env, parameter, value)
    }

    /// `GetBaseAtk` and so on without the equipment
    pub fn base_without_equipment(&self, env: &Env, parameter: Parameter) -> i32 {
        Self::limited(env, parameter, self.natural(env, parameter))
    }

    /// `SetBaseMaxHp`, `SetBaseAtk` and so on: changes the difference to the database.
    pub fn set_base(&mut self, env: &Env, parameter: Parameter, value: i32) {
        use Parameter as P;
        let difference = value.wrapping_sub(self.base(env, parameter));
        let limit = base_limit(env, parameter);
        let data = &mut self.data;
        let modifier = match parameter {
            P::MaxHp => &mut data.hp_mod,
            P::MaxSp => &mut data.sp_mod,
            P::Attack => &mut data.attack_mod,
            P::Defense => &mut data.defense_mod,
            P::Spirit => &mut data.spirit_mod,
            P::Agility => &mut data.agility_mod,
        };
        let changed = modifier.wrapping_add(difference);
        *modifier = clamp(changed, limit.wrapping_neg(), limit);
        match parameter {
            P::MaxHp => self.set_hp(env, self.hp()),
            P::MaxSp => self.set_sp(env, self.sp()),
            _ => {}
        }
    }

    pub fn max_hp(&self, env: &Env) -> i32 {
        self.base(env, Parameter::MaxHp)
    }

    pub fn max_sp(&self, env: &Env) -> i32 {
        self.base(env, Parameter::MaxSp)
    }

    /// A battle value as the states change it (`AdjustParam`), also one that the actor does not
    /// have (`CalcValueAfterAtkStates` and so on).
    pub fn after_states(&self, env: &Env, parameter: Parameter, value: i32) -> i32 {
        let affects: fn(&State) -> bool = match parameter {
            Parameter::Attack => |state| state.affect_attack,
            Parameter::Defense => |state| state.affect_defense,
            Parameter::Spirit => |state| state.affect_spirit,
            Parameter::Agility => |state| state.affect_agility,
            Parameter::MaxHp | Parameter::MaxSp => |_| false,
        };
        let value = clamp(value, 1, env.max_stat_battle_value());
        let mut half = false;
        let mut double = false;
        for (state, turns) in env.db.states.iter().zip(&self.data.status) {
            if *turns > 0 && affects(state) {
                half |= state.affect_type == State::AFFECT_TYPE_HALF;
                double |= state.affect_type == State::AFFECT_TYPE_DOUBLE;
            }
        }
        // Not limited again, as in RPG_RT
        match (double, half) {
            (true, false) => value.saturating_mul(2),
            (false, true) => (value / 2).max(1),
            _ => value,
        }
    }

    fn adjusted(&self, env: &Env, parameter: Parameter) -> i32 {
        self.after_states(env, parameter, self.base(env, parameter))
    }

    pub fn atk(&self, env: &Env) -> i32 {
        self.adjusted(env, Parameter::Attack)
    }

    pub fn def(&self, env: &Env) -> i32 {
        self.adjusted(env, Parameter::Defense)
    }

    pub fn spi(&self, env: &Env) -> i32 {
        self.adjusted(env, Parameter::Spirit)
    }

    pub fn agi(&self, env: &Env) -> i32 {
        self.adjusted(env, Parameter::Agility)
    }

    pub fn set_hp(&mut self, env: &Env, hp: i32) {
        self.data.current_hp = clamp(hp, 0, self.max_hp(env));
    }

    pub fn set_sp(&mut self, env: &Env, sp: i32) {
        self.data.current_sp = clamp(sp, 0, self.max_sp(env));
    }

    /// Without HP, which is what RPG_RT asks instead of the state.
    pub fn is_dead(&self) -> bool {
        self.hp() == 0
    }

    /// `GetBattleRow`, only in games with [`Env::has_row`]
    pub fn is_in_back_row(&self) -> bool {
        self.data.row == SaveActor::ROW_TYPE_BACK
    }

    /// `CanAct`: no state keeps the actor from doing anything.
    pub fn can_act(&self, env: &Env) -> bool {
        let states = self.data.status.iter().zip(&env.db.states);
        !{ states }
            .any(|(turns, state)| *turns > 0 && state.restriction == State::RESTRICTION_DO_NOTHING)
    }

    pub fn has_state(&self, state_id: i32) -> bool {
        lcf::element(&self.data.status, state_id).is_some_and(|turns| *turns > 0)
    }

    /// `ChangeHp`: the real change. `lethal` allows 0.
    pub fn change_hp(&mut self, env: &Env, hp: i32, lethal: bool) -> i32 {
        if self.is_dead() {
            return 0;
        }
        let old = self.hp();
        let mut new = old.wrapping_add(hp);
        if !lethal {
            new = new.max(1);
        }
        self.set_hp(env, new);
        let new = self.hp();
        if new <= 0 {
            self.add_state(env, State::DEATH_ID, true);
        }
        new - old
    }

    pub fn change_sp(&mut self, env: &Env, sp: i32) {
        self.set_sp(env, self.sp().wrapping_add(sp));
    }

    pub fn add_state(&mut self, env: &Env, state_id: i32, allow_battle_states: bool) -> bool {
        let permanent = self.permanent_states(env);
        let status = &mut self.data.status;
        let added = state::add(env, state_id, status, &permanent, allow_battle_states);
        if added && state_id == State::DEATH_ID {
            self.set_hp(env, 0);
        }
        added
    }

    /// `RemoveStates`: who loses the state of death comes back with 1 HP.
    fn remove_states(&mut self, env: &Env, remove: impl FnOnce(&mut [i16]) -> bool) -> bool {
        let was_dead = self.has_state(State::DEATH_ID);
        let removed = remove(&mut self.data.status);
        if removed && was_dead != self.has_state(State::DEATH_ID) {
            self.set_hp(env, 1);
        }
        removed
    }

    pub fn remove_state(&mut self, env: &Env, state_id: i32, always_remove: bool) -> bool {
        let ends = lcf::element(&env.db.states, state_id)
            .is_some_and(|state| state.r#type == State::PERSISTENCE_ENDS);
        let permanent = if always_remove && ends {
            PermanentStates::new()
        } else {
            self.permanent_states(env)
        };
        self.remove_states(env, |states| {
            state::remove(env, state_id, states, &permanent)
        })
    }

    pub fn remove_all_states(&mut self, env: &Env) {
        let permanent = self.permanent_states(env);
        self.remove_states(env, |states| state::remove_all(env, states, &permanent));
    }

    pub fn full_heal(&mut self, env: &Env) {
        self.remove_all_states(env);
        self.set_hp(env, self.max_hp(env));
        self.set_sp(env, self.max_sp(env));
        // RPG_RT also brings back the states of the equipment that only last a battle
        self.reset_equipment_states(env, true);
    }

    /// The armor in the four slots that can carry states.
    fn worn_armor<'a>(&self, env: &'a Env) -> [Option<&'a Item>; 4] {
        [
            Item::TYPE_SHIELD,
            Item::TYPE_ARMOR,
            Item::TYPE_HELMET,
            Item::TYPE_ACCESSORY,
        ]
        .map(|slot| self.equipment_of_type(env, slot, slot))
    }

    /// `GetPermanentStates`: from armor of RPG Maker 2003.
    pub fn permanent_states(&self, env: &Env) -> PermanentStates {
        let mut states = PermanentStates::new();
        if !env.is_rpg2k3() {
            return states;
        }
        for item in self.worn_armor(env).into_iter().flatten() {
            if !item.reverse_state_effect {
                continue;
            }
            for (id, set) in (1..).zip(item.state_set.iter().take(env.db.states.len())) {
                if *set {
                    states.push(id);
                }
            }
        }
        states
    }

    /// `AdjustEquipmentStates`: armor of 2003 can inflict states instead of preventing them.
    fn adjust_equipment_states(
        &mut self,
        env: &Env,
        item: Option<&Item>,
        add: bool,
        allow_battle_states: bool,
    ) {
        let Some(item) = item else {
            return;
        };
        if !(env.is_rpg2k3() && is_armor(item) && item.reverse_state_effect) {
            return;
        }
        for (id, set) in (1..).zip(&item.state_set) {
            if !*set {
                continue;
            }
            if add {
                self.add_state(env, id, allow_battle_states);
            } else {
                self.remove_state(env, id, false);
            }
        }
    }

    pub fn reset_equipment_states(&mut self, env: &Env, allow_battle_states: bool) {
        for item in self.worn_armor(env) {
            self.adjust_equipment_states(env, item, true, allow_battle_states);
        }
    }

    /// `SetEquipment`: the item that was there before, without a look at the inventory.
    pub fn set_equipment(&mut self, env: &Env, equip_type: i32, item_id: i32) -> Option<i32> {
        let index = usize::try_from(equip_type).ok()?.checked_sub(1)?;
        let old_id = i32::from(*self.data.equipped.get(index)?);
        let old = lcf::element(&env.db.items, old_id);
        let new = lcf::element(&env.db.items, item_id);
        let mut item_id = item_id;
        if item_id != 0 && new.is_none() {
            output::warning(format_args!(
                "SetEquipment: Can't equip item with invalid ID {item_id}"
            ));
            item_id = 0;
        }
        self.data.equipped[index] = item_id as i16;
        self.adjust_equipment_states(env, old, false, false);
        self.adjust_equipment_states(env, new, true, false);
        Some(old_id)
    }

    /// `IsItemUsable`: whether the actor, or in 2003 possibly the class, can equip it.
    pub fn is_item_usable(&self, env: &Env, item_id: i32) -> bool {
        let Some(item) = lcf::element(&env.db.items, item_id) else {
            output::warning(format_args!("IsItemUsable: Invalid item ID {item_id}"));
            return false;
        };
        let by_class = env.is_rpg2k3()
            && env.db.system.equipment_setting == lcf::System::EQUIPMENT_SETTING_CLASS;
        let (index, set) = if by_class {
            let class = self.class(env).map_or(0, |class| class.id);
            (class, &item.class_set)
        } else {
            (self.data.id - 1, &item.actor_set)
        };
        // Missing entries at the end mean that they can
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        set.get(index).copied().unwrap_or(true)
    }

    /// `HasTwoWeapons`
    pub fn has_two_weapons(&self) -> bool {
        self.data.two_weapon
    }

    /// `IsEquippable`: usable, and no shield for two weapons.
    pub fn is_equippable(&self, env: &Env, item_id: i32) -> bool {
        let Some(item) = lcf::element(&env.db.items, item_id) else {
            output::warning(format_args!("IsEquippable: Invalid item ID {item_id}"));
            return false;
        };
        if self.has_two_weapons() && item.r#type == Item::TYPE_SHIELD {
            return false;
        }
        self.is_item_usable(env, item_id)
    }

    /// `IsEquipmentFixed`: nothing can be changed, with `check_states` also because of a
    /// cursing state.
    pub fn is_equipment_fixed(&self, env: &Env, check_states: bool) -> bool {
        let states = self.data.status.iter().zip(&env.db.states);
        self.data.lock_equipment
            || (check_states && { states }.any(|(turns, state)| *turns > 0 && state.cursed))
    }

    /// `GetItemCount`: how often the item is equipped.
    pub fn equipped_item_count(&self, item_id: i32) -> i32 {
        let equipped = self.data.equipped.iter();
        equipped.filter(|id| i32::from(**id) == item_id).count() as i32
    }

    pub fn is_skill_learned(&self, skill_id: i32) -> bool {
        self.data.skills.iter().any(|id| i32::from(*id) == skill_id)
    }

    /// `LearnSkill` without a message; false if it does not exist or was there already.
    fn add_skill(&mut self, env: &Env, skill_id: i32, lines: Option<&mut Lines>) -> bool {
        if skill_id <= 0 || self.is_skill_learned(skill_id) {
            return false;
        }
        let Some(skill) = lcf::element(&env.db.skills, skill_id) else {
            output::warning(format_args!(
                "Actor {}: Can't learn invalid skill {skill_id}",
                self.data.id
            ));
            return false;
        };
        self.data.skills.push(skill_id as i16);
        self.data.skills.sort_unstable();
        if let Some(lines) = lines {
            let message = terms::learning_message(env, self.name(env), &skill.name);
            lines.push(Some(message));
        }
        true
    }

    fn learn_level_skills(
        &mut self,
        env: &Env,
        min_level: i32,
        max_level: i32,
        mut lines: Option<&mut Lines>,
    ) {
        let skills = match self.changed_class(env) {
            Some(class) => &class.skills,
            None => match self.db_actor(env) {
                Some(actor) => &actor.skills,
                None => return,
            },
        };
        for learn in skills {
            if !(min_level..=max_level).contains(&learn.level) {
                continue;
            }
            if lcf::element(&env.db.skills, learn.skill_id).is_none() {
                output::debug(format_args!(
                    "Actor {}: Level up (level={}). Ignoring invalid skill {}",
                    self.data.id, learn.level, learn.skill_id
                ));
                continue;
            }
            self.add_skill(env, learn.skill_id, lines.as_deref_mut());
        }
    }

    pub fn unlearn_skill(&mut self, skill_id: i32) -> bool {
        let skills = &mut self.data.skills;
        let found = skills.iter().position(|id| i32::from(*id) == skill_id);
        found.map(|index| skills.remove(index)).is_some()
    }

    /// `HasHalfSpCost`: by armor.
    pub fn has_half_sp_cost(&self, env: &Env) -> bool {
        self.equipped_items(env)
            .any(|item| is_armor(item) && item.half_sp_cost)
    }

    /// `CalculateSkillCost`: 0 for a skill that does not exist.
    pub fn calculate_skill_cost(&self, env: &Env, skill_id: i32) -> i32 {
        let Some(skill) = lcf::element(&env.db.skills, skill_id) else {
            output::warning(format_args!(
                "CalculateSkillCost: Invalid skill ID {skill_id}"
            ));
            return 0;
        };
        algo::calc_skill_cost(env, skill, self.max_sp(env), self.has_half_sp_cost(env))
    }

    /// `CalculateSkillHpCost`
    pub fn calculate_skill_hp_cost(&self, env: &Env, skill_id: i32) -> i32 {
        let Some(skill) = lcf::element(&env.db.skills, skill_id) else {
            output::warning(format_args!(
                "CalculateSkillHpCost: Invalid skill ID {skill_id}"
            ));
            return 0;
        };
        algo::calc_skill_hp_cost(env, skill, self.max_hp(env))
    }

    /// `GetAttributeRate` outside of a battle: the rank from 0 (A) to 4 (E), one worse or
    /// better with armor that has the attribute.
    pub fn attribute_rate(&self, env: &Env, attribute_id: i32) -> i32 {
        let ranks = self.db_actor(env).map(|actor| &actor.attribute_ranks);
        let rank = ranks.and_then(|ranks| lcf::element(ranks, attribute_id));
        let index = usize::try_from(attribute_id - 1).unwrap_or(usize::MAX);
        let boost = self
            .equipped_items(env)
            .any(|item| is_armor(item) && item.attribute_set.get(index) == Some(&true));
        clamp(
            rank.map_or(2, |rank| i32::from(*rank)) + i32::from(boost),
            0,
            4,
        )
    }

    /// The weapons have all physical attributes that the skill has, or it needs none.
    fn has_weapons_for(&self, env: &Env, skill: &Skill) -> bool {
        if skill.affect_attr_defence {
            return true;
        }
        let weapons = [Item::TYPE_WEAPON, Item::TYPE_WEAPON + 1]
            .map(|slot| self.equipment_of_type(env, slot, Item::TYPE_WEAPON));
        let attributes = skill.attribute_effects.iter().zip(&env.db.attributes);
        (0..).zip(attributes).all(|(index, (set, attribute))| {
            let is_needed = *set && attribute.r#type == lcf::Attribute::TYPE_PHYSICAL;
            let has_it = |weapon: &Item| weapon.attribute_set.get(index) == Some(&true);
            !is_needed || weapons.iter().flatten().any(|weapon| has_it(weapon))
        })
    }

    /// `PreventsTerrainDamage`: by armor.
    pub fn prevents_terrain_damage(&self, env: &Env) -> bool {
        self.equipped_items(env)
            .any(|item| is_armor(item) && item.no_terrain_damage)
    }

    /// At most [`LEVELS`]: every level has its experience in a list, and the time to make it
    /// grows with the square of its length. The original takes all memory or hangs.
    pub fn max_level(&self, env: &Env) -> i32 {
        let final_level = self.db_actor(env).map_or(1, |actor| actor.final_level);
        clamp(env.max_level(), 1, final_level).min(LEVELS)
    }

    /// `CalculateExp`: the experience needed to leave a level.
    pub fn calculate_exp(&self, env: &Env, level: i32) -> i32 {
        let custom = env.db.system.easyrpg_alternative_exp;
        let curve = match custom {
            1.. => custom,
            _ if env.is_rpg2k() => 1,
            _ => 2,
        };
        let numbers = match self.changed_class(env) {
            Some(class) => [class.exp_base, class.exp_inflation, class.exp_correction],
            None => self.db_actor(env).map_or([0; 3], |actor| {
                [actor.exp_base, actor.exp_inflation, actor.exp_correction]
            }),
        };
        let [mut base, mut inflation, correction] = numbers.map(f64::from);

        let level = level.max(0);
        let mut result = 0i32;
        if curve == 1 {
            inflation = 1.5 + (inflation * 0.01);
            for _ in 0..level {
                result = result.wrapping_add((correction + base) as i32);
                base *= inflation;
                inflation = (f64::from(level + 1) * 0.002 + 0.8) * (inflation - 1.0) + 1.0;
            }
        } else {
            // The original adds up `base + i * inflation + correction` for i from 1 to the level
            let sum = i64::from(level) * (i64::from(level) + 1) / 2;
            result = (base as i32)
                .wrapping_add(correction as i32)
                .wrapping_mul(level)
                .wrapping_add((inflation as i32).wrapping_mul(sum as i32));
        }
        result.min(env.max_exp_value())
    }

    /// `MakeExpList`
    fn make_exp_list(&mut self, env: &Env) {
        let count = self.max_level(env).max(0);
        self.exp_list = (0..count)
            .map(|level| match level {
                0 => 0,
                _ => self.calculate_exp(env, level),
            })
            .collect();
    }

    /// `GetNextExp(level)`: -1 at the last level.
    pub fn next_exp(&self, env: &Env, level: i32) -> i32 {
        if level >= self.max_level(env) || level <= -1 {
            return -1;
        }
        lcf::element(&self.exp_list, level.wrapping_add(1))
            .copied()
            .unwrap_or(0)
    }

    /// `GetBaseExp()`: the experience at which the level begins.
    fn base_exp(&self, env: &Env) -> i32 {
        self.next_exp(env, self.level().wrapping_sub(1))
    }

    pub fn set_exp(&mut self, env: &Env, exp: i32) {
        self.data.exp = clamp(exp, 0, env.max_exp_value());
    }

    pub fn set_level(&mut self, env: &Env, level: i32) {
        self.data.level = clamp(level, 1, self.max_level(env));
        self.set_hp(env, self.hp());
        self.set_sp(env, self.sp());
    }

    /// `ChangeLevel`
    fn change_level_with(&mut self, env: &Env, level: i32, mut lines: Option<&mut Lines>) {
        let old_level = self.level();
        self.set_level(env, level);
        let level = self.level();
        if level > old_level {
            if let Some(lines) = lines.as_deref_mut() {
                lines.push(Some(terms::level_up_message(env, self.name(env), level)));
            }
            self.learn_level_skills(env, old_level.wrapping_add(1), level, lines.as_deref_mut());
            if let Some(lines) = lines {
                lines.push(None);
            }
            self.set_exp(env, self.base_exp(env).max(self.exp()));
        } else if level < old_level && self.exp() >= self.next_exp(env, self.level()) {
            self.set_exp(env, self.base_exp(env));
        }
    }

    /// `ChangeExp`
    fn change_exp_with(&mut self, env: &Env, exp: i32, lines: Option<&mut Lines>) {
        let mut level = self.level();
        let exp = clamp(exp, 0, env.max_exp_value());
        if exp > self.exp() {
            for _ in self.level() + 1..=self.max_level(env) {
                let next = self.next_exp(env, level);
                if next != -1 && next > exp {
                    break;
                }
                level += 1;
            }
        } else if exp < self.exp() {
            for i in (2..=self.level()).rev() {
                if exp >= self.next_exp(env, i - 1) {
                    break;
                }
                level -= 1;
            }
        }
        self.set_exp(env, exp);
        if level != self.level() {
            self.change_level_with(env, level, lines);
        }
    }

    /// `ChangeBattleCommands`
    pub fn change_battle_commands(&mut self, env: &Env, add: bool, command_id: i32) {
        // The first change replaces the "as in the database" list
        if !self.data.changed_battle_commands {
            if let Some(actor) = self.db_actor(env) {
                self.data.battle_commands.clone_from(&actor.battle_commands);
            }
            self.data.changed_battle_commands = true;
        }
        // 7 entries, padded with -1. The 0 in front of them is the row command.
        let commands = &mut self.data.battle_commands;
        if add {
            if lcf::element(&env.db.battlecommands.commands, command_id).is_none() {
                output::warning(format_args!(
                    "ChangeBattleCommands: Can't add invalid battle command {command_id}"
                ));
                return;
            }
            if !commands.contains(&command_id) {
                let mut new: Vec<i32> = (commands.iter())
                    .copied()
                    .filter(|id| *id != 0 && *id != -1)
                    .collect();
                if new.len() >= 6 {
                    return;
                }
                new.push(command_id);
                new.push(0);
                *commands = new;
            }
        } else if command_id == 0 {
            *commands = vec![0];
        } else if let Some(index) = commands.iter().position(|id| *id == command_id) {
            commands.remove(index);
        }
        commands.resize(7, -1);
    }

    fn set_save_data(&mut self, env: &Env, save: SaveActor) {
        let id = self.data.id;
        if save.id != id {
            output::debug(format_args!(
                "Game_Actor: Fixing actor ID mismatch {} != {id}",
                save.id
            ));
        }
        self.data = SaveActor { id, ..save };
        // Saved games of RPG Maker 2000 do not have these settings
        if let Some(actor) = self.db_actor(env).filter(|_| env.is_rpg2k()) {
            self.data.two_weapon = actor.two_weapon;
            self.data.lock_equipment = actor.lock_equipment;
            self.data.auto_battle = actor.auto_battle;
            self.data.super_guard = actor.super_guard;
        }
        self.make_exp_list(env);
        self.fixup(env);
    }

    /// `Fixup`: `RemoveInvalidData` and the states of the equipment.
    fn fixup(&mut self, env: &Env) {
        let types = [
            Item::TYPE_WEAPON,
            if self.has_two_weapons() {
                Item::TYPE_WEAPON
            } else {
                Item::TYPE_SHIELD
            },
            Item::TYPE_ARMOR,
            Item::TYPE_HELMET,
            Item::TYPE_ACCESSORY,
        ];
        for (slot, index) in (1..).zip(0..self.data.equipped.len()) {
            let id = i32::from(self.data.equipped[index]);
            let valid = match lcf::element(&env.db.items, id) {
                // The original asks for the number of the item, not for its place. There are
                // more slots only in a damaged file, and nothing fits into them
                Some(item) => {
                    types.get(index) == Some(&item.r#type) && self.is_item_usable(env, item.id)
                }
                None => id == 0,
            };
            if !valid {
                output::debug(format_args!(
                    "Actor {}: Removing item {id} from equipment slot {slot}",
                    self.data.id
                ));
                self.set_equipment(env, slot, 0);
            }
        }
        // Only a saved game can have a class that does not exist
        let class_id = self.data.class_id;
        if class_id > 0 && lcf::element(&env.db.classes, class_id).is_none() {
            output::warning(format_args!(
                "Actor {}: Removing invalid class {class_id}",
                self.data.id
            ));
            // The original asks the missing class for the parameters and crashes
            for slot in 1..=5 {
                self.set_equipment(env, slot, 0);
            }
            let (skills, params) = (SkillMode::NoChange, ParamMode::NoChange);
            self.set_class(env, 0, self.level(), skills, params, None);
        }

        // The original walks through the skills while they move to the front, and over what they
        // leave behind the new end. So one of two invalid ones in a row can stay
        let mut skills = self.data.skills.clone();
        for index in 0..skills.len() {
            let id = i32::from(skills[index]);
            if lcf::element(&env.db.skills, id).is_none() {
                output::warning(format_args!(
                    "Actor {}: Removing invalid skill {id}",
                    self.data.id
                ));
                self.unlearn_skill(id);
                let rest = &self.data.skills;
                skills[..rest.len()].copy_from_slice(rest);
            }
        }
        let (count, limit) = (self.data.status.len(), env.db.states.len());
        if count > limit {
            output::warning(format_args!(
                "Actor {}: State array contains invalid states ({count} > {limit})",
                self.data.id
            ));
            self.data.status.truncate(limit);
        }
        let (level, limit) = (self.level(), self.max_level(env));
        // Some games have the level 0 on purpose
        if level < 0 || level > limit {
            let valid = if level < 0 { 1 } else { limit };
            output::warning(format_args!(
                "Actor {}: Invalid level {level}, changed to {valid}",
                self.data.id
            ));
            self.set_level(env, valid);
        }
        self.reset_equipment_states(env, false);
    }
}

/// `Game_Actor::IsSkillUsable`: whether the actor can use it now. Also with what it costs.
pub fn is_skill_usable(game: &Game, actor_id: i32, skill_id: i32) -> bool {
    let env = &game.env;
    let Some(actor) = game.actors.get(actor_id) else {
        return false;
    };
    let Some(skill) = lcf::element(&env.db.skills, skill_id) else {
        output::warning(format_args!("IsSkillUsable: Invalid skill ID {skill_id}"));
        return false;
    };
    if !actor.has_weapons_for(env, skill)
        || actor.calculate_skill_cost(env, skill_id) > actor.sp()
        || actor.calculate_skill_hp_cost(env, skill_id) >= actor.hp()
    {
        return false;
    }
    let is_forbidden = { actor.data.status.iter().zip(&env.db.states) }.any(|(turns, state)| {
        let restricts_skill = state.restrict_skill
            && skill.physical_rate >= state.restrict_skill_level
            && !skill.easyrpg_ignore_restrict_skill;
        let restricts_magic = state.restrict_magic
            && skill.magical_rate >= state.restrict_magic_level
            && !skill.easyrpg_ignore_restrict_magic;
        *turns > 0 && (restricts_skill || restricts_magic)
    });
    !is_forbidden && algo::is_skill_usable(game, skill, true)
}

/// `Game_Actor::UseItem`: what the item does to one actor. `source_id` is who invokes the
/// skill of the item. False if it did nothing.
pub fn use_item(game: &mut Game, actor_id: i32, item_id: i32, source_id: i32) -> bool {
    let db = game.env.db.clone();
    let Some(item) = lcf::element(&db.items, item_id) else {
        output::warning(format_args!("UseItem: Can't use invalid item {item_id}"));
        return false;
    };
    let env = &game.env;
    let Some(actor) = game.actors.get_mut(actor_id) else {
        return false;
    };
    if !actor.is_dead() {
        if item.r#type == Item::TYPE_BOOK {
            return learn_skill(game, actor_id, item.skill_id, None);
        }
        if item.r#type == Item::TYPE_MATERIAL {
            use Parameter as P;
            let points = [
                (P::MaxHp, item.max_hp_points),
                (P::MaxSp, item.max_sp_points),
                (P::Attack, item.atk_points2),
                (P::Defense, item.def_points2),
                (P::Agility, item.agi_points2),
                (P::Spirit, item.spi_points2),
            ];
            for (parameter, points) in points {
                let value = actor.base(env, parameter).wrapping_add(points);
                actor.set_base(env, parameter, value);
            }
            return true;
        }
    }
    if item.r#type == Item::TYPE_MEDICINE {
        return actor.use_medicine(env, item);
    }
    if item.r#type == Item::TYPE_SWITCH {
        return true;
    }
    let is_equipment = item.r#type == Item::TYPE_WEAPON || is_armor(item);
    if item.r#type != Item::TYPE_SPECIAL && !(item.use_skill && is_equipment) {
        return false;
    }
    if lcf::element(&db.skills, item.skill_id).is_none() {
        output::warning(format_args!(
            "UseItem: Can't use item {} skill with invalid ID {}",
            item.id, item.skill_id
        ));
        return false;
    }
    use_skill(game, actor_id, item.skill_id, source_id)
}

/// `Game_Battler::UseSkill` outside of a battle, on one actor. It pays nothing, see
/// [`party::use_skill`](super::party::use_skill). False if it did nothing.
pub fn use_skill(game: &mut Game, actor_id: i32, skill_id: i32, source_id: i32) -> bool {
    let db = game.env.db.clone();
    let Some(skill) = lcf::element(&db.skills, skill_id) else {
        output::warning(format_args!(
            "UseSkill: Can't use skill with invalid ID {skill_id}"
        ));
        return false;
    };
    if algo::is_normal_or_subskill(skill) {
        return heal_with_skill(game, actor_id, skill, source_id);
    }
    match skill.r#type {
        Skill::TYPE_TELEPORT | Skill::TYPE_ESCAPE => {
            system::se_play(game, &skill.sound_effect, false);
            true
        }
        Skill::TYPE_SWITCH => {
            system::se_play(game, &skill.sound_effect, false);
            game.switches.set(skill.switch_id, true);
            true
        }
        _ => false,
    }
}

/// The part of `UseSkill` for normal skills: they only heal outside of battles.
fn heal_with_skill(game: &mut Game, actor_id: i32, skill: &Skill, source_id: i32) -> bool {
    let for_party = [Skill::SCOPE_ALLY, Skill::SCOPE_PARTY, Skill::SCOPE_SELF];
    if !for_party.contains(&skill.scope) {
        return false;
    }
    let Game {
        actors, env, rand, ..
    } = game;
    let (Some(source), Some(target)) = (actors.get(source_id), actors.get(actor_id)) else {
        return false;
    };
    let effect = algo::calc_skill_effect(env, rand, source, target, skill);
    let Some(actor) = actors.get_mut(actor_id) else {
        return false;
    };
    // Negative attributes do damage, which cannot kill
    let is_damage = effect < 0;
    let effect = effect.saturating_abs();

    let mut was_used = false;
    let mut revived = 0;
    let mut cures_hp_percentage = false;
    let state_ids = (1..=env.db.states.len() as i32).zip(&skill.state_effects);
    for (state_id, _) in state_ids.filter(|(_, set)| **set) {
        if skill.reverse_state_effect {
            was_used |= !actor.has_state(state_id);
            actor.add_state(env, state_id, true);
            continue;
        }
        if state_id == State::DEATH_ID && actor.is_dead() {
            revived = 1;
        }
        was_used |= actor.has_state(state_id);
        actor.remove_state(env, state_id, false);
        // Who is revived by a skill without HP gets a share of them
        if state_id == State::DEATH_ID && !skill.affect_hp && revived > 0 {
            cures_hp_percentage = true;
        }
    }
    if effect <= 0 {
        return was_used;
    }
    if !is_damage {
        if skill.affect_hp && actor.hp() != actor.max_hp(env) && !actor.is_dead() {
            was_used = true;
            actor.change_hp(env, effect - revived, false);
        } else if cures_hp_percentage {
            was_used = true;
            let points = actor.max_hp(env).wrapping_mul(effect) / 100;
            actor.change_hp(env, points - revived, false);
        }
        if skill.affect_sp && actor.sp() != actor.max_sp(env) && !actor.is_dead() {
            was_used = true;
            actor.change_sp(env, effect);
        }
    } else {
        if skill.affect_hp && !actor.is_dead() {
            was_used = true;
            actor.change_hp(env, -effect, false);
        }
        if skill.affect_sp && !actor.is_dead() {
            was_used = true;
            actor.change_sp(env, -effect);
        }
    }
    was_used
}

impl Actor {
    /// The part of `UseItem` for medicine.
    fn use_medicine(&mut self, env: &Env, item: &Item) -> bool {
        let of_max =
            |rate: i32, max: i32, points: i32| (rate.wrapping_mul(max) / 100).wrapping_add(points);
        let hp = of_max(item.recover_hp_rate, self.max_hp(env), item.recover_hp);
        let sp = of_max(item.recover_sp_rate, self.max_sp(env), item.recover_sp);
        let revives = item.state_set.first() == Some(&true);
        if self.is_dead() {
            if !revives {
                return false;
            }
        } else if item.ko_only {
            return false;
        }

        let mut was_used = false;
        let mut revived = 0;
        let state_ids = (1..=env.db.states.len() as i32).zip(&item.state_set);
        for (state_id, _) in state_ids.filter(|(_, set)| **set) {
            was_used |= self.has_state(state_id);
            if state_id == State::DEATH_ID && self.has_state(state_id) {
                revived = 1;
            }
            self.remove_state(env, state_id, false);
        }
        if hp > 0 && self.hp() != self.max_hp(env) {
            self.change_hp(env, hp - revived, false);
            was_used = true;
        }
        if sp > 0 && self.sp() != self.max_sp(env) {
            self.change_sp(env, sp);
            was_used = true;
        }
        was_used
    }
}

fn push_lines(game: &Game, message: &mut PendingMessage, lines: Lines) {
    for line in lines {
        match line {
            Some(line) => message.push_line(game, &line),
            None => message.push_page_end(),
        }
    }
}

/// Runs a change of an actor and puts what it tells into the message.
fn tell(
    game: &mut Game,
    actor_id: i32,
    message: Option<&mut PendingMessage>,
    change: impl FnOnce(&mut Actor, &Env, Option<&mut Lines>),
) {
    let Some(actor) = game.actors.get_mut(actor_id) else {
        return;
    };
    let mut lines = Lines::new();
    change(actor, &game.env, message.is_some().then_some(&mut lines));
    if let Some(message) = message {
        push_lines(game, message, lines);
    }
}

/// `ChangeExp`. The caller has the message where the new levels and skills are told; it
/// gives it to the window when all actors are done.
pub fn change_exp(game: &mut Game, actor_id: i32, exp: i32, message: Option<&mut PendingMessage>) {
    tell(game, actor_id, message, |actor, env, lines| {
        actor.change_exp_with(env, exp, lines);
    });
}

pub fn change_level(
    game: &mut Game,
    actor_id: i32,
    level: i32,
    message: Option<&mut PendingMessage>,
) {
    tell(game, actor_id, message, |actor, env, lines| {
        actor.change_level_with(env, level, lines);
    });
}

/// False if the skill does not exist or was there already.
pub fn learn_skill(
    game: &mut Game,
    actor_id: i32,
    skill_id: i32,
    message: Option<&mut PendingMessage>,
) -> bool {
    let mut learned = false;
    tell(game, actor_id, message, |actor, env, lines| {
        learned = actor.add_skill(env, skill_id, lines);
    });
    learned
}

/// `ChangeEquipment`: takes the item out of the inventory and puts the old one back.
pub fn change_equipment(game: &mut Game, actor_id: i32, equip_type: i32, item_id: i32) {
    let Game {
        actors, party, env, ..
    } = game;
    let Some(actor) = actors.get_mut(actor_id) else {
        return;
    };
    if item_id != 0 && !actor.is_item_usable(env, item_id) {
        return;
    }
    let old = actor.set_equipment(env, equip_type, item_id).unwrap_or(-1);
    if old != 0 {
        party.add_item(env, old, 1);
    }
    if item_id != 0 {
        party.remove_item(env, item_id, 1);
    }

    // With a weapon for two hands the other hand is emptied
    let weapon = actor.equipment_of_type(env, Item::TYPE_WEAPON, Item::TYPE_WEAPON);
    let other = actor
        .equipment_of_type(env, Item::TYPE_SHIELD, Item::TYPE_WEAPON)
        .or_else(|| actor.equipment_of_type(env, Item::TYPE_SHIELD, Item::TYPE_SHIELD));
    let (Some(weapon), Some(other)) = (weapon, other) else {
        return;
    };
    let two_handed = |item: &Item| item.r#type == Item::TYPE_WEAPON && item.two_handed;
    // The original calls itself for ever for a slot below 1
    if (two_handed(weapon) || two_handed(other)) && equip_type >= 1 {
        let next = if equip_type == Item::TYPE_WEAPON {
            equip_type + 1
        } else {
            equip_type - 1
        };
        change_equipment(game, actor_id, next, 0);
    }
}

/// `RemoveWholeEquipment`
pub fn remove_whole_equipment(game: &mut Game, actor_id: i32) {
    for slot in 1..=5 {
        change_equipment(game, actor_id, slot, 0);
    }
}

/// `ChangeClass`; 0 is no class.
pub fn change_class(
    game: &mut Game,
    actor_id: i32,
    class_id: i32,
    level: i32,
    skills: SkillMode,
    params: ParamMode,
    message: Option<&mut PendingMessage>,
) {
    if game.actors.get(actor_id).is_none() {
        return;
    }
    if class_id != 0 && lcf::element(&game.env.db.classes, class_id).is_none() {
        output::warning(format_args!(
            "Actor {actor_id}: Can't change to invalid class {class_id}"
        ));
        return;
    }
    remove_whole_equipment(game, actor_id);
    tell(game, actor_id, message, |actor, env, lines| {
        actor.set_class(env, class_id, level, skills, params, lines);
    });
}

impl Actor {
    /// What `ChangeClass` does after the equipment is gone.
    fn set_class(
        &mut self,
        env: &Env,
        class_id: i32,
        level: i32,
        skills: SkillMode,
        params: ParamMode,
        mut lines: Option<&mut Lines>,
    ) {
        let old_level = self.level();
        let (hp, sp) = (self.hp(), self.sp());
        let mut values = Parameter::ALL.map(|p| self.base(env, p));

        self.set_level(env, 1);
        let data = &mut self.data;
        reset_modifiers(data);
        data.class_id = class_id;
        data.changed_battle_commands = true;

        // These settings of a class only count after this command, not for a class that
        // the database gives the actor
        if let Some(class) = lcf::element(&env.db.classes, class_id) {
            data.super_guard = class.super_guard;
            data.lock_equipment = class.lock_equipment;
            data.two_weapon = class.two_weapon;
            data.auto_battle = class.auto_battle;
            data.battler_animation = class.battler_animation;
            data.battle_commands.clone_from(&class.battle_commands);
        } else if let Some(actor) = lcf::element(&env.db.actors, data.id) {
            data.super_guard = actor.super_guard;
            data.lock_equipment = actor.lock_equipment;
            data.two_weapon = actor.two_weapon;
            data.auto_battle = actor.auto_battle;
            data.battler_animation = 0;
            data.battle_commands.clone_from(&actor.battle_commands);
        }

        self.make_exp_list(env);

        match params {
            ParamMode::NoChange | ParamMode::Reset => {}
            ParamMode::Half => values = values.map(|value| value / 2),
            ParamMode::ResetLevel1 => values = Parameter::ALL.map(|p| self.base(env, p)),
        }

        self.set_level(env, level);
        if level > 1
            && (level > old_level || skills != SkillMode::NoChange)
            && let Some(lines) = lines.as_deref_mut()
        {
            lines.push(Some(terms::level_up_message(env, self.name(env), level)));
        }

        // The experience is reset even if the level stays
        self.set_exp(env, self.base_exp(env));

        if params != ParamMode::Reset {
            for (parameter, value) in Parameter::ALL.into_iter().zip(values) {
                self.set_base(env, parameter, value);
            }
        }
        self.set_hp(env, hp);
        self.set_sp(env, sp);

        if matches!(skills, SkillMode::Reset | SkillMode::Add) {
            if skills == SkillMode::Reset {
                self.data.skills.clear();
            }
            self.learn_level_skills(env, 1, level, lines);
        }
    }
}

/// After `tests/game_actor.cpp` of the original, the parts that exist here
#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::env::engine_type;
    use crate::engine::game::Game;
    use crate::engine::testing::{database, game_with, map_with};
    use crate::lcf::{Database, Engine, Parameters};

    /// A game with one actor whose values are the same at all levels
    fn game(values: [i16; 6], change: impl FnOnce(&mut Database)) -> Game {
        let mut database = database();
        let curve = |value: i16| vec![value; 99];
        let [maxhp, maxsp, attack, defense, spirit, agility] = values.map(curve);
        let mut actor = lcf::Actor {
            id: 1,
            initial_level: 1,
            parameters: Parameters {
                maxhp,
                maxsp,
                attack,
                defense,
                spirit,
                agility,
            },
            ..Default::default()
        };
        actor.setup(Engine::Rm2k3);
        database.actors = vec![actor];
        change(&mut database);
        game_with(database, map_with(vec![]))
    }

    fn equip(id: i32, kind: i32, points: i32) -> Item {
        Item {
            id,
            r#type: kind,
            atk_points1: points,
            def_points1: points + 10,
            spi_points1: points + 20,
            agi_points1: points + 30,
            ..Default::default()
        }
    }

    fn values(actor: &Actor, env: &Env) -> [i32; 6] {
        Parameter::ALL.map(|parameter| actor.base(env, parameter))
    }

    #[test]
    fn a_new_actor_has_the_values_of_the_database() {
        let game = game([100, 10, 11, 12, 13, 14], |_| {});
        let (env, actor) = (&game.env, game.actors.get(1).unwrap());
        assert_eq!((actor.level(), actor.max_level(env)), (1, 99));
        assert_eq!((actor.exp(), actor.next_exp(env, 0)), (0, 0));
        assert_eq!(actor.next_exp(env, 1), 600);
        assert!(actor.class(env).is_none());
        assert_eq!(values(actor, env), [100, 10, 11, 12, 13, 14]);
        assert_eq!((actor.hp(), actor.sp()), (100, 10));
        assert_eq!((actor.atk(env), actor.def(env)), (11, 12));
        assert_eq!((actor.spi(env), actor.agi(env)), (13, 14));
        assert_eq!(actor.data.equipped, [0; 5]);
        assert!(!actor.prevents_terrain_damage(env));
    }

    #[test]
    fn values_stay_in_their_limits() {
        for (engine, hp) in [(engine_type::RPG2K, 999), (engine_type::RPG2K3, 9999)] {
            let mut game = game([1; 6], |_| {});
            game.env.config.engine = engine;
            let env = &game.env;
            let actor = game.actors.get_mut(1).unwrap();
            for parameter in Parameter::ALL {
                actor.set_base(env, parameter, 999_999);
            }
            assert_eq!(values(actor, env), [hp, 999, 999, 999, 999, 999]);
            assert_eq!((actor.data.hp_mod, actor.data.attack_mod), (hp, 999));
            for parameter in Parameter::ALL {
                actor.set_base(env, parameter, -999_999);
            }
            assert_eq!(values(actor, env), [1, 0, 1, 1, 1, 1]);
            assert_eq!((actor.data.hp_mod, actor.data.attack_mod), (-hp, -999));
        }
    }

    #[test]
    fn equipment_adds_to_the_values() {
        let mut game = game([100, 10, 11, 12, 13, 14], |database| {
            database.items = (1..=5).map(|id| equip(id, id, 1)).collect();
            database.items[1].no_terrain_damage = true;
        });
        let env = &game.env;
        let actor = game.actors.get_mut(1).unwrap();
        for slot in 1..=5 {
            actor.set_equipment(env, slot, slot);
            assert_eq!(actor.equipment_id(env, slot), slot);
            assert_eq!(actor.atk(env), 11 + slot);
            assert_eq!(actor.def(env), 12 + 11 * slot);
            assert_eq!(actor.spi(env), 13 + 21 * slot);
            assert_eq!(actor.agi(env), 14 + 31 * slot);
            assert_eq!(actor.prevents_terrain_damage(env), slot >= 2);
        }
    }

    #[test]
    fn a_weapon_does_not_protect_from_terrain() {
        let mut game = game([100; 6], |database| {
            database.items = vec![Item {
                no_terrain_damage: true,
                ..equip(1, Item::TYPE_WEAPON, 0)
            }];
        });
        let env = &game.env;
        let actor = game.actors.get_mut(1).unwrap();
        actor.set_equipment(env, 1, 1);
        assert!(!actor.prevents_terrain_damage(env));
    }

    #[test]
    fn hp_and_sp_change_by_what_is_possible() {
        let mut game = game([500; 6], |database| {
            database.states = vec![State {
                id: 1,
                priority: 100,
                ..Default::default()
            }];
        });
        let env = &game.env;
        let actor = game.actors.get_mut(1).unwrap();
        assert_eq!(actor.change_hp(env, -9999, false), -499);
        assert!(!actor.is_dead());
        assert_eq!(actor.change_hp(env, 9999, true), 499);
        assert_eq!(actor.change_hp(env, -9999, true), -500);
        assert!(actor.is_dead() && actor.has_state(State::DEATH_ID));
        assert_eq!(actor.change_hp(env, 9999, true), 0);
        assert!(actor.remove_state(env, State::DEATH_ID, false));
        assert_eq!(actor.hp(), 1);
        actor.change_sp(env, -9999);
        assert_eq!(actor.sp(), 0);
        actor.change_sp(env, 9999);
        assert_eq!(actor.sp(), 500);
    }

    /// The English releases have their own sentences, which a game in a test folder is not
    /// taken for.
    #[test]
    fn messages_of_the_versions() {
        let mut game = game([1; 6], |database| {
            database.terms.level = "Lv".into();
            database.terms.level_up = "up".into();
            database.terms.skill_learned = " learned".into();
        });
        let messages = |game: &Game| {
            (
                terms::level_up_message(&game.env, "A", 3),
                terms::learning_message(&game.env, "A", "Fire"),
            )
        };
        let expect = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(messages(&game), expect("A Lv 3up", "Fire learned"));
        game.env.config.engine |= engine_type::ENGLISH;
        assert_eq!(messages(&game), expect("A up  Lv 3", "Fire  learned"));
        game.env.config.engine = engine_type::RPG2K | engine_type::ENGLISH;
        let db = std::rc::Rc::make_mut(&mut game.env.db);
        db.terms.level_up = "%S is %U %V".into();
        db.terms.skill_learned = "%S: %O".into();
        assert_eq!(messages(&game), expect("A is Lv 3", "A: Fire"));
    }
}
