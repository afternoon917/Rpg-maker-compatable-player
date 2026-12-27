//! What somebody does in a battle: `src/game_battlealgorithm.cpp`. An action first is chosen
//! with its targets, and then runs step by step: `start`, and for each target `execute`, which
//! only calculates, and the `apply_...` functions, which change the target.
//!
//! The one who acts has the action that was chosen in `BattlerData::algorithm`; give it one with
//! [`BattlerData::set_algorithm`]. The scene takes a copy for the time in which it runs, so its
//! functions can get the whole game.
//!
//! `execute` has the calculations, `show` what is seen and heard.

mod execute;
mod show;
#[cfg(test)]
mod tests;

use super::actors::Actor;
use super::battler::{self, Battler, BattlerData, BattlerId, BattlerMut, Side, Weapon};
use super::env::Env;
use super::game::Game;
use super::interpreter::commands_maniac_battle::{self, Hook};
use super::{algo, battle, enemy, enemy_ai, party, runtime_patches};
use crate::lcf::{self, EnemyAction, Item, Skill};

/// An action of somebody
#[derive(Clone, Debug)]
pub struct Algorithm {
    pub kind: Kind,
    pub source: BattlerId,
    /// The first `num_original_targets` were chosen, the others came later: by reflection or
    /// because one was gone.
    targets: Vec<BattlerId>,
    /// Index in `targets`; their number if there is no target (any more)
    current_target: usize,
    party_target: Option<Side>,
    reflect_target: Option<BattlerId>,
    num_original_targets: usize,
    cur_repeat: i32,
    repeat: i32,
    pub effect: Effect,
    switch_on: Vec<i32>,
    switch_off: Vec<i32>,
    /// `SelfDestruct::animate`: the source has not exploded yet.
    animate: bool,
}

/// The classes that the original derives from `AlgorithmBase`
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    None,
    Normal(Normal),
    Skill {
        skill_id: i32,
        /// The item that has the skill
        item_id: Option<i32>,
        treat_enemies_as_if_in_front_row: bool,
    },
    Item {
        item_id: i32,
    },
    Defend,
    Observe,
    Charge,
    SelfDestruct,
    Escape,
    Transform {
        new_enemy_id: i32,
    },
    DoNothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Normal {
    pub hits_multiplier: i32,
    /// -1 or which of two weapons strikes with each repetition
    pub weapon_style: i32,
    pub charged_attack: bool,
    pub treat_enemies_as_if_in_front_row: bool,
}

/// `Normal::Style`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Combined,
    MultiHit,
}

/// Whom an action is for: the constructors of the original
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Of skills and items that turn a switch on
    None,
    One(BattlerId),
    Party(Side),
}

/// A value that the action changes
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub value: i32,
    /// `IsAffect...`
    pub is_set: bool,
    /// `IsAbsorb...`: the source gets what the target loses.
    pub is_absorbed: bool,
}

/// What `execute` has found out for the target
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effect {
    pub success: bool,
    pub positive: bool,
    pub critical_hit: bool,
    pub revived: bool,
    pub hp: Change,
    pub sp: Change,
    pub atk: Change,
    pub def: Change,
    pub spi: Change,
    pub agi: Change,
    /// 0 for none
    pub switch_id: i32,
    pub states: Vec<StateEffect>,
    /// `GetShiftedAttributes`: ID and shift
    pub attributes: Vec<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateEffect {
    pub state_id: i32,
    pub change: StateChange,
}

/// `StateEffect::Effect`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateChange {
    None,
    Inflicted,
    AlreadyInflicted,
    Healed,
    HealedByAttack,
}

impl BattlerData {
    /// `SetBattleAlgorithm` with a new action. The constructors of the original end the defending
    /// or, for `Defend`, start it. That is here because they do not change the source otherwise.
    pub fn set_algorithm(&mut self, algorithm: Algorithm) {
        self.defending = algorithm.kind == Kind::Defend;
        self.algorithm = Some(algorithm);
    }
}

impl Effect {
    fn succeeds() -> Self {
        Self {
            success: true,
            ..Default::default()
        }
    }
}

impl Change {
    fn set(&mut self, value: i32) {
        self.value = value;
        self.is_set = true;
    }
}

impl Algorithm {
    fn new(kind: Kind, source: BattlerId, target: Target) -> Self {
        let (targets, party_target) = match target {
            Target::None => (vec![source], None),
            Target::One(target) => (vec![target], None),
            Target::Party(side) => (Vec::new(), Some(side)),
        };
        Self {
            kind,
            source,
            current_target: targets.len(),
            num_original_targets: targets.len(),
            targets,
            party_target,
            reflect_target: None,
            cur_repeat: 0,
            repeat: 1,
            effect: Effect::default(),
            switch_on: Vec::new(),
            switch_off: Vec::new(),
            animate: true,
        }
    }

    /// `None`: the turn passes.
    pub fn none(source: BattlerId) -> Self {
        Self::new(Kind::None, source, Target::None)
    }

    /// `Normal(source, target)`
    pub fn normal(game: &Game, source: BattlerId, target: Target) -> Self {
        Self::normal_with(game, source, target, 1, default_style(&game.env))
    }

    pub fn normal_with(
        game: &Game,
        source: BattlerId,
        target: Target,
        hits_multiplier: i32,
        style: Style,
    ) -> Self {
        let env = &game.env;
        let battler = game.battler(source);
        let hits = |weapon| hits_multiplier.wrapping_mul(battler.number_of_attacks(env, weapon));
        let mut weapon_style = -1;
        let repeat = match battler {
            Battler::Actor(actor)
                if style == Style::MultiHit
                    && let [Some(_), Some(_)] = weapons(env, actor, Weapon::All) =>
            {
                weapon_style = hits(Weapon::Primary);
                weapon_style.wrapping_add(hits(Weapon::Secondary))
            }
            _ => hits(Weapon::All),
        };
        let kind = Kind::Normal(Normal {
            hits_multiplier,
            weapon_style,
            charged_attack: battler.data().charged,
            treat_enemies_as_if_in_front_row: false,
        });
        let mut algorithm = Self::new(kind, source, target);
        algorithm.set_repeat(repeat);
        algorithm
    }

    /// `Skill`. `item` has the skill.
    pub fn skill(
        _game: &Game,
        source: BattlerId,
        target: Target,
        skill: &Skill,
        item: Option<&Item>,
    ) -> Self {
        let kind = Kind::Skill {
            skill_id: skill.id,
            item_id: item.map(|item| item.id),
            treat_enemies_as_if_in_front_row: false,
        };
        Self::new(kind, source, target)
    }

    pub fn item(_game: &Game, source: BattlerId, target: Target, item: &Item) -> Self {
        Self::new(Kind::Item { item_id: item.id }, source, target)
    }

    pub fn defend(source: BattlerId) -> Self {
        Self::new(Kind::Defend, source, Target::None)
    }

    pub fn observe(source: BattlerId) -> Self {
        Self::new(Kind::Observe, source, Target::None)
    }

    pub fn charge(source: BattlerId) -> Self {
        Self::new(Kind::Charge, source, Target::None)
    }

    pub fn self_destruct(_game: &Game, source: BattlerId, target: Side) -> Self {
        Self::new(Kind::SelfDestruct, source, Target::Party(target))
    }

    pub fn escape(source: BattlerId) -> Self {
        Self::new(Kind::Escape, source, Target::None)
    }

    pub fn transform(source: BattlerId, new_enemy_id: i32) -> Self {
        Self::new(Kind::Transform { new_enemy_id }, source, Target::None)
    }

    /// An enemy that does nothing by its own choice, unlike [`Algorithm::none`]
    pub fn do_nothing(source: BattlerId) -> Self {
        Self::new(Kind::DoNothing, source, Target::None)
    }

    /// `GetType`, as the number of the original for its messages in the log
    pub fn type_number(&self) -> i32 {
        match self.kind {
            Kind::None => 0,
            Kind::Normal(_) => 1,
            Kind::Skill { .. } => 2,
            Kind::Item { .. } => 3,
            Kind::Defend => 4,
            Kind::Observe => 5,
            Kind::Charge => 6,
            Kind::SelfDestruct => 7,
            Kind::Escape => 8,
            Kind::Transform { .. } => 9,
            Kind::DoNothing => 10,
        }
    }

    /// `GetTarget`
    pub fn target(&self) -> Option<BattlerId> {
        self.targets.get(self.current_target).copied()
    }

    pub fn reflect_target(&self) -> Option<BattlerId> {
        self.reflect_target
    }

    /// `GetOriginalPartyTarget`
    pub fn original_party_target(&self) -> Option<Side> {
        self.party_target
    }

    /// `GetOriginalTargets`
    pub fn original_targets(&self) -> &[BattlerId] {
        &self.targets[..self.num_original_targets]
    }

    /// `GetOriginalSingleTarget`
    pub fn original_single_target(&self) -> Option<BattlerId> {
        match self.original_targets() {
            [target] if self.party_target.is_none() => Some(*target),
            _ => None,
        }
    }

    /// `GetActionType` and `GetActionId`: how the Maniac patch names the action
    pub fn action_type_and_id(&self) -> (i32, i32) {
        let basic = |id| (EnemyAction::KIND_BASIC, id);
        match self.kind {
            Kind::None | Kind::DoNothing => basic(EnemyAction::BASIC_NOTHING),
            Kind::Normal(normal) if self.source.is_enemy() && normal.hits_multiplier == 2 => {
                basic(EnemyAction::BASIC_DUAL_ATTACK)
            }
            Kind::Normal(_) => basic(EnemyAction::BASIC_ATTACK),
            Kind::Skill { skill_id, .. } => (EnemyAction::KIND_SKILL, skill_id),
            Kind::Item { item_id } => (3, item_id),
            Kind::Defend => basic(EnemyAction::BASIC_DEFENSE),
            Kind::Observe => basic(EnemyAction::BASIC_OBSERVE),
            Kind::Charge => basic(EnemyAction::BASIC_CHARGE),
            Kind::SelfDestruct => basic(EnemyAction::BASIC_AUTODESTRUCTION),
            Kind::Escape => basic(EnemyAction::BASIC_ESCAPE),
            Kind::Transform { new_enemy_id } => (EnemyAction::KIND_TRANSFORMATION, new_enemy_id),
        }
    }

    pub fn current_repeat(&self) -> i32 {
        self.cur_repeat
    }

    pub fn total_repetitions(&self) -> i32 {
        self.repeat
    }

    fn set_repeat(&mut self, repeat: i32) {
        self.repeat = repeat.max(1);
    }

    /// Finds the first target and takes what the action costs. In 2003 it runs once for each
    /// repetition.
    pub fn start(&mut self, game: &mut Game) {
        self.reflect_target = None;
        if let Some(party) = self.party_target {
            self.targets = battle::battlers(game, party);
            self.num_original_targets = self.targets.len();
        } else {
            self.targets.truncate(self.num_original_targets);
        }
        self.current_target = 0;

        self.start_kind(game);

        if !self.is_current_target_valid(game)
            && !self.target_next(game)
            && self.party_target.is_none()
            && let Some(&last) = self.targets.last()
        {
            if let Some(next) = battle::next_active_battler(game, last) {
                self.add_target(next, true);
            }
            if !self.is_current_target_valid(game) {
                self.target_next(game);
            }
        }
        game.battler_data_mut(self.source).charged = false;
    }

    /// `vStart`. All of them allow another target if the chosen one is gone.
    fn start_kind(&mut self, game: &mut Game) {
        match self.kind {
            Kind::Normal(_) => {
                let weapon = self.weapon();
                let source = game.battler(self.source);
                // Hits all enemies, whoever was chosen
                if self.party_target.is_none()
                    && source.has_attack_all(&game.env, weapon)
                    && let Some(target) = self.original_targets().last()
                {
                    self.add_targets(game, target.side(), true);
                }
                let (mut source, env) = game.battler_mut(self.source);
                let cost = source.get().calculate_weapon_sp_cost(env, weapon);
                source.change_sp(env, cost.wrapping_neg());
            }
            Kind::Skill {
                item_id: Some(item_id),
                ..
            }
            | Kind::Item { item_id } => game.party.consume_item_use(&game.env, item_id),
            Kind::Skill { skill_id, .. } => {
                let (mut source, env) = game.battler_mut(self.source);
                let sp = source.get().calculate_skill_cost(env, skill_id);
                source.change_sp(env, sp.wrapping_neg());
                let hp = source.get().calculate_skill_hp_cost(env, skill_id);
                source.change_hp(env, hp.wrapping_neg(), false);
            }
            _ => {}
        }
    }

    /// `ReflectTargets`: if one of the targets that are left reflects the action, the source or
    /// its party is hit instead of all of them.
    pub fn reflect_targets(&mut self, game: &mut Game) -> bool {
        let mut left = self.targets.iter().skip(self.current_target);
        match left.find(|target| self.is_reflected(game, **target)) {
            Some(&target) => {
                self.reflect_from(game, target);
                true
            }
            None => false,
        }
    }

    fn reflect_from(&mut self, game: &mut Game, target: BattlerId) {
        self.reflect_target = Some(target);
        if self.party_target.is_some() {
            self.add_targets(game, self.source.side(), true);
        } else {
            self.add_target(self.source, true);
        }
        if !self.is_current_target_valid(game) {
            self.target_next(game);
        }
    }

    pub fn add_target(&mut self, target: BattlerId, set_current: bool) {
        if set_current {
            self.current_target = self.targets.len();
        }
        self.targets.push(target);
    }

    /// `AddTargets`: everybody of a party
    pub fn add_targets(&mut self, game: &Game, party: Side, set_current: bool) {
        if set_current {
            self.current_target = self.targets.len();
        }
        self.targets.extend(battle::battlers(game, party));
    }

    /// `TargetNext`
    pub fn target_next(&mut self, game: &mut Game) -> bool {
        while self.current_target < self.targets.len() {
            self.current_target += 1;
            if self.is_current_target_valid(game) {
                return true;
            }
        }
        false
    }

    /// `RepeatNext`
    pub fn repeat_next(&mut self, game: &mut Game, require_valid_target: bool) -> bool {
        self.cur_repeat = self.cur_repeat.wrapping_add(1);
        if self.cur_repeat >= self.repeat
            || (require_valid_target && !self.is_current_target_valid(game))
        {
            self.cur_repeat = 0;
            return false;
        }
        true
    }

    /// `SetSwitchEnable`: turned on after the action
    pub fn set_switch_enable(&mut self, switch_id: i32) {
        self.switch_on.push(switch_id);
    }

    pub fn set_switch_disable(&mut self, switch_id: i32) {
        self.switch_off.push(switch_id);
    }

    // The effect on the target. Without a target, where the original crashes, nothing happens.

    /// `ApplyCustomEffect`
    pub fn apply_custom_effect(&mut self, game: &mut Game) {
        match (&self.kind, self.source) {
            (Kind::Charge, _) => {
                if let Some(target) = self.target() {
                    game.battler_data_mut(target).charged = true;
                }
            }
            (Kind::SelfDestruct, source) => {
                if self.animate
                    && let BattlerId::Enemy(index) = source
                {
                    let enemy = &mut game.battle.enemies[index];
                    enemy.battle.hidden = true;
                    enemy.explode_timer = enemy::EXPLODE_FRAMES;
                }
                self.animate = false;
            }
            (Kind::Escape, BattlerId::Enemy(index)) => {
                let enemy = &mut game.battle.enemies[index];
                enemy.battle.hidden = true;
                enemy.death_timer = enemy::DEATH_FRAMES;
            }
            (Kind::Transform { new_enemy_id }, BattlerId::Enemy(index)) => {
                enemy::transform(game, index, *new_enemy_id);
                game.battle.enemies[index].battle.flash([31; 3], 31, 20);
            }
            _ => {}
        }
    }

    pub fn apply_switch_effect(&mut self, game: &mut Game) -> i32 {
        let switch_id = self.effect.switch_id;
        if switch_id > 0 {
            game.switches.set(switch_id, true);
            runtime_patches::update_scaling(game);
        }
        switch_id
    }

    /// Returns the change of the target.
    pub fn apply_hp_effect(&mut self, game: &mut Game) -> i32 {
        let is_dead = |target| game.battler(target).is_dead();
        if self.target().is_none_or(is_dead) {
            return 0;
        }
        self.apply_change(game, self.effect.hp, None, |battler, env, value| {
            battler.change_hp(env, value, true)
        })
    }

    pub fn apply_sp_effect(&mut self, game: &mut Game) -> i32 {
        self.apply_change(game, self.effect.sp, Some(3), |battler, env, value| {
            battler.change_sp(env, value)
        })
    }

    pub fn apply_atk_effect(&mut self, game: &mut Game) -> i32 {
        self.apply_change(game, self.effect.atk, Some(4), |battler, env, value| {
            battler.change_atk_modifier(env, value)
        })
    }

    pub fn apply_def_effect(&mut self, game: &mut Game) -> i32 {
        self.apply_change(game, self.effect.def, Some(5), |battler, env, value| {
            battler.change_def_modifier(env, value)
        })
    }

    pub fn apply_spi_effect(&mut self, game: &mut Game) -> i32 {
        self.apply_change(game, self.effect.spi, Some(6), |battler, env, value| {
            battler.change_spi_modifier(env, value)
        })
    }

    pub fn apply_agi_effect(&mut self, game: &mut Game) -> i32 {
        self.apply_change(game, self.effect.agi, Some(7), |battler, env, value| {
            battler.change_agi_modifier(env, value)
        })
    }

    /// Changes the target, and the source by what was possible if it absorbs. `kind` is the
    /// number of the value for the Maniac patch, which does not want to know changes of HP.
    fn apply_change(
        &self,
        game: &mut Game,
        change: Change,
        kind: Option<i32>,
        apply: impl Fn(&mut BattlerMut, &Env, i32) -> i32,
    ) -> i32 {
        let Some(target_id) = self.target().filter(|_| change.value != 0) else {
            return 0;
        };
        let (mut target, env) = game.battler_mut(target_id);
        let value = apply(&mut target, env, change.value);
        battle::run_state_hooks(game, target_id);
        if change.is_absorbed {
            let (mut source, env) = game.battler_mut(self.source);
            apply(&mut source, env, value.wrapping_neg());
            battle::run_state_hooks(game, self.source);
        }
        if let Some(kind) = kind
            && game.env.is_patch_maniac()
        {
            let (x, y) = (game.battler(target_id)).display_position(&game.env, &game.screen);
            commands_maniac_battle::run_hook(
                game,
                Hook::StatChange,
                target_id,
                &[x, y, kind, value],
            );
        }
        value
    }

    pub fn apply_state_effect(&mut self, game: &mut Game, effect: StateEffect) -> bool {
        let Some(target_id) = self.target() else {
            return false;
        };
        let (mut target, env) = game.battler_mut(target_id);
        let was_dead = target.get().is_dead();
        let is_changed = match effect.change {
            StateChange::Inflicted => target.add_state(env, effect.state_id, true),
            StateChange::Healed | StateChange::HealedByAttack => {
                target.remove_state(env, effect.state_id, false)
            }
            StateChange::None | StateChange::AlreadyInflicted => false,
        };
        battle::run_state_hooks(game, target_id);
        let (mut target, env) = game.battler_mut(target_id);
        // Who comes back to life has 1 HP.
        if was_dead && !target.get().is_dead() {
            target.change_hp(env, self.effect.hp.value.wrapping_sub(1), false);
        }
        is_changed
    }

    pub fn apply_state_effects(&mut self, game: &mut Game) {
        for index in 0..self.effect.states.len() {
            self.apply_state_effect(game, self.effect.states[index]);
        }
    }

    /// For ID and shift of an attribute
    pub fn apply_attribute_shift_effect(&mut self, game: &mut Game, shift: (i32, i32)) -> i32 {
        let Some(target) = self.target() else {
            return 0;
        };
        let (mut target, env) = game.battler_mut(target);
        target.shift_attribute_rate(env, shift.0, shift.1)
    }

    pub fn apply_attribute_shift_effects(&mut self, game: &mut Game) {
        for index in 0..self.effect.attributes.len() {
            self.apply_attribute_shift_effect(game, self.effect.attributes[index]);
        }
    }

    pub fn apply_all(&mut self, game: &mut Game) {
        self.apply_custom_effect(game);
        self.apply_switch_effect(game);
        self.apply_hp_effect(game);
        self.apply_sp_effect(game);
        self.apply_atk_effect(game);
        self.apply_def_effect(game);
        self.apply_spi_effect(game);
        self.apply_agi_effect(game);
        self.apply_state_effects(game);
        self.apply_attribute_shift_effects(game);
    }

    pub fn process_post_action_switches(&mut self, game: &mut Game) {
        for &switch_id in &self.switch_on {
            game.switches.set(switch_id, true);
        }
        for &switch_id in &self.switch_off {
            game.switches.set(switch_id, false);
        }
        runtime_patches::update_scaling(game);
    }

    pub fn is_target_valid(&self, game: &Game, target: BattlerId) -> bool {
        match self.kind {
            Kind::Skill { skill_id, .. } => {
                let target = game.battler(target);
                if target.is_hidden() || !target.is_dead() {
                    return !target.is_hidden();
                }
                // Those that bring back to life, also if 2003 turns the effect around
                lcf::element(&game.env.db.skills, skill_id).is_some_and(|skill| {
                    !algo::skill_targets_enemies(skill)
                        && skill.state_effects.first() == Some(&true)
                })
            }
            Kind::Item { item_id } => {
                lcf::element(&game.env.db.items, item_id).is_some_and(|item| {
                    [Item::TYPE_MEDICINE, Item::TYPE_SWITCH].contains(&item.r#type)
                })
            }
            _ => battler::exists(game, target),
        }
    }

    pub fn is_current_target_valid(&self, game: &Game) -> bool {
        (self.target()).is_some_and(|target| self.is_target_valid(game, target))
    }

    /// `ActionIsPossible`: enough SP, the item is still there, ...
    pub fn action_is_possible(&self, game: &Game) -> bool {
        // `GetItemTotalCount`
        let has_item = |id| {
            let equipped = party::equipped_item_count(game, id);
            game.party.item_count(id).wrapping_add(equipped) > 0
        };
        match self.kind {
            Kind::Skill {
                item_id: Some(item_id),
                ..
            }
            | Kind::Item { item_id } => has_item(item_id),
            Kind::Skill { skill_id, .. } => {
                let env = &game.env;
                if !game.battler(self.source).is_skill_usable(env, skill_id) {
                    return false;
                }
                // RPG_RT asks this only for enemies with a skill for one of them.
                match (
                    self.original_single_target(),
                    lcf::element(&env.db.skills, skill_id),
                ) {
                    (Some(target), Some(skill)) if self.source.is_enemy() && target.is_enemy() => {
                        enemy_ai::is_skill_effective_on(game, skill, target, true)
                    }
                    _ => true,
                }
            }
            _ => true,
        }
    }

    pub fn is_reflected(&self, game: &Game, target: BattlerId) -> bool {
        let Kind::Skill {
            skill_id,
            item_id: None,
            ..
        } = self.kind
        else {
            return false;
        };
        let env = &game.env;
        let ignores = |skill: &Skill| skill.easyrpg_ignore_reflect;
        !lcf::element(&env.db.skills, skill_id).is_some_and(ignores)
            && self.is_target_valid(game, target)
            && game.battler(target).has_reflect_state(env)
            && target.side() != self.source.side()
    }

    /// `ApplyComboHitsMultiplier`
    pub fn apply_combo_hits_multiplier(&mut self, hits: i32) {
        self.repeat = self.repeat.wrapping_mul(hits);
        // First all blows of the one weapon, then those of the other
        if let Kind::Normal(normal) = &mut self.kind
            && normal.weapon_style > 0
        {
            normal.weapon_style = normal.weapon_style.wrapping_mul(hits);
        }
    }

    /// `SetTreatEnemiesAsIfInFrontRow` of normal attacks and skills, nothing for others
    pub fn set_treat_enemies_as_if_in_front_row(&mut self, value: bool) {
        match &mut self.kind {
            Kind::Normal(Normal {
                treat_enemies_as_if_in_front_row,
                ..
            })
            | Kind::Skill {
                treat_enemies_as_if_in_front_row,
                ..
            } => *treat_enemies_as_if_in_front_row = value,
            _ => {}
        }
    }

    /// `Normal::GetWeapon`: the one of this repetition
    pub fn weapon(&self) -> Weapon {
        match &self.kind {
            Kind::Normal(normal) if normal.weapon_style >= 0 => {
                if self.cur_repeat >= normal.weapon_style {
                    Weapon::Secondary
                } else {
                    Weapon::Primary
                }
            }
            _ => Weapon::All,
        }
    }
}

/// `Normal::GetDefaultStyle`
pub fn default_style(env: &Env) -> Style {
    if env.has_rpg2k_battle_system() {
        Style::Combined
    } else {
        Style::MultiHit
    }
}

/// `Game_Actor::GetWeapons`: those of `weapon` that the actor has, the first place filled first
fn weapons<'a>(env: &'a Env, actor: &Actor, weapon: Weapon) -> [Option<&'a Item>; 2] {
    let in_slot = |slot, wanted| {
        let item = actor.equipment(env, slot);
        item.filter(|item| {
            (weapon == wanted || weapon == Weapon::All) && item.r#type == Item::TYPE_WEAPON
        })
    };
    let second = in_slot(Item::TYPE_SHIELD, Weapon::Secondary);
    match in_slot(Item::TYPE_WEAPON, Weapon::Primary) {
        None => [second, None],
        first => [first, second],
    }
}
