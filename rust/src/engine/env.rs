//! What a running game reads but does not change: configuration, database, sizes.
//!
//! These are the inline functions of `src/player.h` and `lcf::Data` of the original.
//! `Env` is one field of [`Game`](super::game::Game), so that a function of another
//! field can get it: `game.actors.get_mut(id)?.change_hp(&game.env, 5, true)`.

use std::rc::Rc;

use super::command_list::CommandList;
use super::constants::ConstantOverrides;
use super::font::FontAssets;
use super::game::InterpreterId;
use crate::lcf::{self, Database, EasyRpgStateRuntimeFlags, TreeMap};
use crate::text::Encoding;

/// Frames in a second (`DEFAULT_FPS`)
pub const FPS: i32 = 60;

/// Width and height of the screen in RPG Maker, `SCREEN_TARGET_WIDTH` and `HEIGHT`
pub const SCREEN_SIZE: (i32, i32) = (320, 240);

/// Bits of `GameConfig::engine` (`Player::EngineType`).
pub mod engine_type {
    pub const NONE: i32 = 0;
    pub const RPG2K: i32 = 1;
    pub const RPG2K3: i32 = 2;
    /// 2000 1.50 or newer, 2003 1.05 or newer
    pub const MAJOR_UPDATED: i32 = 4;
    /// 2000 1.61 or newer, 2003 1.10 or newer
    pub const ENGLISH: i32 = 8;
}

/// Settings of one game (`src/game_config_game.h`). Numbers are IDs of switches and
/// variables where the original has them; 0 means off.
#[derive(Clone, Debug)]
pub struct GameConfig {
    /// See [`engine_type`]
    pub engine: i32,
    pub new_game: bool,
    pub engine_str: String,
    pub engine_path: String,
    pub fake_resolution: bool,
    pub patch_easyrpg: bool,
    pub patch_destiny: bool,
    pub patch_dynrpg: bool,
    pub patch_maniac: i32,
    pub patch_common_this_event: bool,
    pub patch_unlock_pics: bool,
    pub patch_key_patch: bool,
    pub patch_rpg2k3_commands: bool,
    pub patch_anti_lag_switch: i32,
    pub patch_direct_menu: i32,
    pub patch_better_aep: i32,
    pub patch_encounter_random_alert_sw: i32,
    pub patch_encounter_random_alert_var: i32,
    pub patch_monsca_maxhp: i32,
    pub patch_monsca_maxsp: i32,
    pub patch_monsca_atk: i32,
    pub patch_monsca_def: i32,
    pub patch_monsca_spi: i32,
    pub patch_monsca_agi: i32,
    pub patch_monsca_exp: i32,
    pub patch_monsca_gold: i32,
    pub patch_monsca_item: i32,
    pub patch_monsca_droprate: i32,
    pub patch_monsca_levelscaling: i32,
    pub patch_monsca_plus: i32,
    pub patch_explus_var: i32,
    pub patch_explusplus_var: i32,
    pub patch_guardrevamp_normal: i32,
    pub patch_guardrevamp_strong: i32,
    pub patch_powermode: i32,
    /// `--no-patch` clears it
    pub patch_support: bool,
    /// A patch was set by hand, so none is searched for
    pub patch_override: bool,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            engine: engine_type::NONE,
            new_game: false,
            engine_str: String::new(),
            engine_path: String::new(),
            fake_resolution: false,
            patch_easyrpg: false,
            patch_destiny: false,
            patch_dynrpg: false,
            patch_maniac: 0,
            patch_common_this_event: false,
            patch_unlock_pics: false,
            patch_key_patch: false,
            patch_rpg2k3_commands: false,
            patch_anti_lag_switch: 0,
            patch_direct_menu: 0,
            patch_better_aep: 0,
            patch_encounter_random_alert_sw: 0,
            patch_encounter_random_alert_var: 0,
            patch_monsca_maxhp: 0,
            patch_monsca_maxsp: 0,
            patch_monsca_atk: 0,
            patch_monsca_def: 0,
            patch_monsca_spi: 0,
            patch_monsca_agi: 0,
            patch_monsca_exp: 0,
            patch_monsca_gold: 0,
            patch_monsca_item: 0,
            patch_monsca_droprate: 0,
            patch_monsca_levelscaling: 0,
            patch_monsca_plus: 0,
            patch_explus_var: 0,
            patch_explusplus_var: 0,
            patch_guardrevamp_normal: 0,
            patch_guardrevamp_strong: 0,
            patch_powermode: 0,
            patch_support: true,
            patch_override: false,
        }
    }
}

/// How a language shows itself to the player
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Language {
    /// In `Language`, empty for the language of the game itself
    pub folder: String,
    pub name: String,
    pub description: String,
    /// The word for "Language" in the title, empty for the usual one
    pub term: String,
    /// Such as `ja_JP`: chooses fonts, the letters for names and the form of some messages. Empty
    /// if the encoding of the game has to do it.
    pub code: String,
    /// The language does without the fonts of the game.
    pub has_built_in_font: bool,
}

impl Default for Language {
    fn default() -> Self {
        Self {
            folder: String::new(),
            name: "Default Language".into(),
            description: "Play the game in its original language.".into(),
            term: String::new(),
            code: String::new(),
            has_built_in_font: false,
        }
    }
}

#[derive(Clone)]
pub struct Env {
    pub config: GameConfig,
    /// To hold an entry while the game changes, clone the `Rc`: `let db = game.env.db.clone();`.
    /// Only `translation::select_language` and one setting of battles change it at run time.
    /// The command lists of common events are in `common_commands` instead.
    pub db: Rc<Database>,
    /// By ID, counting from 1; see [`Env::common_commands`].
    common_commands: Rc<[CommandList]>,
    pub tree: Rc<TreeMap>,
    pub encoding: Encoding,
    /// Ending of the files of maps, `lmu` if the game has not renamed them
    pub map_extension: String,
    /// Those of the folder `Language` (`Player::translation`)
    pub languages: Vec<Language>,
    /// The language of the game itself
    pub default_language: Language,
    /// `GetCurrentLanguage`: one of `languages`, `None` for that of the game itself.
    /// `translation::select_language` sets it.
    pub language: Option<Language>,
    /// Character before the letter of a command in texts: `\`, `¥` or `₩`
    pub escape_char: char,
    pub debug_flag: bool,
    /// `Game_Battle::IsBattleRunning()`. Here because many rules ask for it.
    pub is_battle_running: bool,
    pub screen_width: i32,
    pub screen_height: i32,
    /// `RPG_RT.ini` names a size. The player cannot choose another one then.
    pub has_custom_resolution: bool,
    /// `menu_offset_x` and `y`: menus and windows are in the middle of a larger screen.
    pub menu_offset: (i32, i32),
    /// Copy of the flags of the interpreter that runs now (`Player::active_interpreter_flags`).
    pub active_flags: EasyRpgStateRuntimeFlags,
    /// Whose flags these are. An interpreter that runs in the middle of another one leaves
    /// nothing for the rest of the other one.
    pub active_flags_of: Option<InterpreterId>,
    pub constants: ConstantOverrides,
    /// The extra font of the game
    pub fonts: Rc<FontAssets>,
}

impl Env {
    pub fn new(config: GameConfig, db: Database, tree: TreeMap, encoding: Encoding) -> Self {
        let mut env = Self {
            config,
            db: Rc::default(),
            common_commands: Rc::default(),
            tree: Rc::new(tree),
            encoding,
            map_extension: "lmu".into(),
            languages: Vec::new(),
            default_language: Language::default(),
            language: None,
            escape_char: '\\',
            debug_flag: false,
            is_battle_running: false,
            screen_width: SCREEN_SIZE.0,
            screen_height: SCREEN_SIZE.1,
            has_custom_resolution: false,
            menu_offset: (0, 0),
            active_flags: Default::default(),
            active_flags_of: None,
            constants: Default::default(),
            fonts: Rc::default(),
        };
        env.set_database(db);
        env
    }

    /// Another database, such as that of another language. What runs keeps its commands.
    pub fn set_database(&mut self, mut db: Database) {
        let events = db.commonevents.iter_mut();
        let commands = events.map(|event| std::mem::take(&mut event.event_commands));
        self.common_commands = commands.map(CommandList::new).collect();
        self.db = Rc::new(db);
    }

    /// `IsCP932` and the others: the Windows code page whose letters the texts are written in.
    /// The language says it, else the encoding of the game.
    pub fn code_page(&self) -> Option<u32> {
        let code = self.language.as_ref().map_or("", |language| &language.code);
        match code {
            "" => self.encoding.code_page(),
            "ja_JP" => Some(932),
            "ko_KR" => Some(949),
            "zh_TW" => Some(950),
            "zh_CN" => Some(936),
            "ru_RU" => Some(1251),
            _ => None,
        }
    }

    /// The commands of a common event.
    pub fn common_commands(&self, common_event_id: i32) -> CommandList {
        lcf::element(&self.common_commands, common_event_id)
            .cloned()
            .unwrap_or_default()
    }

    fn has_engine(&self, bits: i32) -> bool {
        self.config.engine & bits == bits
    }

    pub fn is_rpg2k(&self) -> bool {
        self.has_engine(engine_type::RPG2K)
    }

    pub fn is_rpg2k3(&self) -> bool {
        self.has_engine(engine_type::RPG2K3)
    }

    pub fn is_rpg2k_legacy(&self) -> bool {
        self.config.engine == engine_type::RPG2K
    }

    pub fn is_rpg2k3_legacy(&self) -> bool {
        self.config.engine == engine_type::RPG2K3
    }

    pub fn is_legacy(&self) -> bool {
        self.is_rpg2k_legacy() || self.is_rpg2k3_legacy()
    }

    pub fn is_major_updated_version(&self) -> bool {
        self.has_engine(engine_type::MAJOR_UPDATED)
    }

    pub fn is_english(&self) -> bool {
        self.has_engine(engine_type::ENGLISH)
    }

    pub fn is_rpg2k_e(&self) -> bool {
        self.is_rpg2k() && self.is_english()
    }

    pub fn is_rpg2k3_e(&self) -> bool {
        self.is_rpg2k3() && self.is_english()
    }

    /// What the running event has set for itself, if anything (`GetRuntimeFlag`).
    fn runtime_flag(&self, on: bool, off: bool) -> Option<bool> {
        match self.active_flags.conf_override_active {
            true if on => Some(true),
            true if off => Some(false),
            _ => None,
        }
    }

    pub fn is_rpg2k3_commands(&self) -> bool {
        let flags = &self.active_flags;
        self.runtime_flag(flags.patch_rpg2k3_cmds_on, flags.patch_rpg2k3_cmds_off)
            .unwrap_or_else(|| self.is_rpg2k3() || self.config.patch_rpg2k3_commands)
    }

    pub fn is_rpg2k3e_commands(&self) -> bool {
        let flags = &self.active_flags;
        self.runtime_flag(flags.patch_rpg2k3_cmds_on, flags.patch_rpg2k3_cmds_off)
            .unwrap_or_else(|| self.is_rpg2k3_e() || self.config.patch_rpg2k3_commands)
    }

    pub fn is_patch_dynrpg(&self) -> bool {
        let flags = &self.active_flags;
        self.runtime_flag(flags.patch_dynrpg_on, flags.patch_dynrpg_off)
            .unwrap_or(self.config.patch_dynrpg)
    }

    pub fn is_patch_maniac(&self) -> bool {
        let flags = &self.active_flags;
        self.runtime_flag(flags.patch_maniac_on, flags.patch_maniac_off)
            .unwrap_or(self.config.patch_maniac > 0)
    }

    pub fn is_patch_key_patch(&self) -> bool {
        let flags = &self.active_flags;
        self.runtime_flag(flags.patch_keypatch_on, flags.patch_keypatch_off)
            .unwrap_or(self.config.patch_key_patch)
    }

    pub fn is_patch_destiny(&self) -> bool {
        let flags = &self.active_flags;
        self.runtime_flag(flags.patch_destiny_on, flags.patch_destiny_off)
            .unwrap_or(self.config.patch_destiny)
    }

    pub fn is_patch_common_this_event(&self) -> bool {
        let flags = &self.active_flags;
        self.runtime_flag(
            flags.patch_common_this_event_on,
            flags.patch_common_this_event_off,
        )
        .unwrap_or(self.config.patch_common_this_event)
    }

    pub fn is_patch_unlock_pics(&self) -> bool {
        let flags = &self.active_flags;
        self.runtime_flag(flags.patch_unlock_pics_on, flags.patch_unlock_pics_off)
            .unwrap_or(self.config.patch_unlock_pics)
    }

    /// `Feature::HasRpg2kBattleSystem`
    pub fn has_rpg2k_battle_system(&self) -> bool {
        let flags = &self.active_flags;
        let (on, off) = (
            flags.use_rpg2k_battle_system_on,
            flags.use_rpg2k_battle_system_off,
        );
        self.is_rpg2k()
            || (self.runtime_flag(on, off))
                .unwrap_or(self.db.system.easyrpg_use_rpg2k_battle_system)
    }

    /// `Feature::HasRow`: actors stand in the front or in the back row.
    pub fn has_row(&self) -> bool {
        !self.has_rpg2k_battle_system() && !self.db.battlecommands.easyrpg_disable_row_feature
    }

    /// Cannot be changed by an event.
    pub fn has_easyrpg_extensions(&self) -> bool {
        self.config.patch_easyrpg
    }

    /// The program that files are written for.
    pub fn lcf_engine(&self) -> lcf::Engine {
        if self.is_rpg2k3() {
            lcf::Engine::Rm2k3
        } else {
            lcf::Engine::Rm2k
        }
    }
}
