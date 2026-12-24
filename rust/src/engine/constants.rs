//! Limits of values: `src/game_constants.cpp`.
//!
//! A limit comes from the program of the game (`ConstantOverrides`), else from the
//! database, else from the engine.

use super::env::Env;

/// Limits found in RPG_RT.exe (`constant_overrides`).
#[derive(Clone, Debug, Default)]
pub struct ConstantOverrides {
    pub min_var_limit: Option<i32>,
    pub max_var_limit: Option<i32>,
    pub max_actor_hp: Option<i32>,
    pub max_actor_sp: Option<i32>,
    pub max_stat_base_value: Option<i32>,
    pub max_stat_battle_value: Option<i32>,
    pub max_damage_value: Option<i32>,
    pub max_exp_value: Option<i32>,
    pub max_level: Option<i32>,
    pub max_gold_value: Option<i32>,
    pub max_item_count: Option<i32>,
    pub max_save_files: Option<i32>,
}

impl ConstantOverrides {
    /// Names and values of the limits that were found
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, i32)> {
        let limits = [
            ("MinVarLimit", self.min_var_limit),
            ("MaxVarLimit", self.max_var_limit),
            ("MaxActorHP", self.max_actor_hp),
            ("MaxActorSP", self.max_actor_sp),
            ("MaxStatBaseValue", self.max_stat_base_value),
            ("MaxStatBattleValue", self.max_stat_battle_value),
            ("MaxDamageValue", self.max_damage_value),
            ("MaxExpValue", self.max_exp_value),
            ("MaxLevel", self.max_level),
            ("MaxGoldValue", self.max_gold_value),
            ("MaxItemCount", self.max_item_count),
            ("MaxSaveFiles", self.max_save_files),
        ];
        limits
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?)))
    }
}

/// The value from the program or the database unless it is `unset`.
fn limit(from_program: Option<i32>, from_database: i32, unset: i32, default: i32) -> i32 {
    match from_program.unwrap_or(from_database) {
        value if value == unset => default,
        value => value,
    }
}

impl Env {
    fn by_engine(&self, rpg2k: i32, rpg2k3: i32) -> i32 {
        if self.is_rpg2k() { rpg2k } else { rpg2k3 }
    }

    /// The smallest and the largest value of a variable.
    pub fn variable_limits(&self) -> (i32, i32) {
        let (min, max) = if self.is_patch_maniac() && self.config.patch_maniac != 2 {
            (i32::MIN, i32::MAX)
        } else if self.is_rpg2k3() {
            (-9_999_999, 9_999_999)
        } else {
            (-999_999, 999_999)
        };
        let system = &self.db.system;
        let constants = &self.constants;
        (
            limit(
                constants.min_var_limit,
                system.easyrpg_variable_min_value,
                0,
                min,
            ),
            limit(
                constants.max_var_limit,
                system.easyrpg_variable_max_value,
                0,
                max,
            ),
        )
    }

    pub fn max_actor_hp_value(&self) -> i32 {
        let default = self.by_engine(999, 9_999);
        let value = self.db.system.easyrpg_max_actor_hp;
        limit(self.constants.max_actor_hp, value, -1, default)
    }

    pub fn max_actor_sp_value(&self) -> i32 {
        let value = self.db.system.easyrpg_max_actor_sp;
        limit(self.constants.max_actor_sp, value, -1, 999)
    }

    pub fn max_stat_base_value(&self) -> i32 {
        let value = self.db.system.easyrpg_max_stat_base_value;
        limit(self.constants.max_stat_base_value, value, -1, 999)
    }

    pub fn max_stat_battle_value(&self) -> i32 {
        let value = self.db.system.easyrpg_max_stat_battle_value;
        limit(self.constants.max_stat_battle_value, value, -1, 9_999)
    }

    pub fn max_exp_value(&self) -> i32 {
        let default = self.by_engine(999_999, 9_999_999);
        let value = self.db.system.easyrpg_max_exp;
        limit(self.constants.max_exp_value, value, -1, default)
    }

    pub fn max_level(&self) -> i32 {
        let level = self.db.system.easyrpg_max_level;
        match self.constants.max_level {
            Some(level) => level,
            None if level > -1 => level,
            None => self.by_engine(50, 99),
        }
    }

    pub fn max_gold_value(&self) -> i32 {
        self.constants.max_gold_value.unwrap_or(999_999)
    }

    pub fn max_save_files(&self) -> i32 {
        let value = self.db.system.easyrpg_max_savefiles.clamp(3, 99);
        self.constants.max_save_files.unwrap_or(value)
    }

    pub fn max_item_count(&self) -> i32 {
        let value = self.db.system.easyrpg_max_item_count;
        limit(self.constants.max_item_count, value, -1, 99)
    }
}
