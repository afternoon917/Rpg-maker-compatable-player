// Written by rust/tools/generate_lcf.py from the tables of liblcf. Do not edit.
// liblcf: Copyright (c) liblcf authors, MIT license, https://github.com/EasyRPG/liblcf

use super::record::{
    ALWAYS, ALWAYS_IN_2K, COUNT, Create, EMPTY, Field, Flag, FlagSet, IN_PLACE, RM2K3, Record,
    SIZE, VERSION, Value, flags, record,
};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Parameters {
    pub maxhp: Vec<i16>,
    pub maxsp: Vec<i16>,
    pub attack: Vec<i16>,
    pub defense: Vec<i16>,
    pub spirit: Vec<i16>,
    pub agility: Vec<i16>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Equipment {
    pub weapon_id: i16,
    pub shield_id: i16,
    pub armor_id: i16,
    pub helmet_id: i16,
    pub accessory_id: i16,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct EventCommand {
    pub code: i32,
    pub indent: i32,
    pub string: String,
    pub parameters: Vec<i32>,
}

impl EventCommand {
    pub const END: i32 = 10;
    pub const CALL_COMMON_EVENT: i32 = 1005;
    pub const FORCE_FLEE: i32 = 1006;
    pub const ENABLE_COMBO: i32 = 1007;
    pub const CHANGE_CLASS: i32 = 1008;
    pub const CHANGE_BATTLE_COMMANDS: i32 = 1009;
    pub const OPEN_LOAD_MENU: i32 = 5001;
    pub const EXIT_GAME: i32 = 5002;
    pub const TOGGLE_ATB_MODE: i32 = 5003;
    pub const TOGGLE_FULLSCREEN: i32 = 5004;
    pub const OPEN_VIDEO_OPTIONS: i32 = 5005;
    pub const SHOW_MESSAGE: i32 = 10110;
    pub const MESSAGE_OPTIONS: i32 = 10120;
    pub const CHANGE_FACE_GRAPHIC: i32 = 10130;
    pub const SHOW_CHOICE: i32 = 10140;
    pub const INPUT_NUMBER: i32 = 10150;
    pub const CONTROL_SWITCHES: i32 = 10210;
    pub const CONTROL_VARS: i32 = 10220;
    pub const TIMER_OPERATION: i32 = 10230;
    pub const CHANGE_GOLD: i32 = 10310;
    pub const CHANGE_ITEMS: i32 = 10320;
    pub const CHANGE_PARTY_MEMBERS: i32 = 10330;
    pub const CHANGE_EXP: i32 = 10410;
    pub const CHANGE_LEVEL: i32 = 10420;
    pub const CHANGE_PARAMETERS: i32 = 10430;
    pub const CHANGE_SKILLS: i32 = 10440;
    pub const CHANGE_EQUIPMENT: i32 = 10450;
    pub const CHANGE_HP: i32 = 10460;
    pub const CHANGE_SP: i32 = 10470;
    pub const CHANGE_CONDITION: i32 = 10480;
    pub const FULL_HEAL: i32 = 10490;
    pub const SIMULATED_ATTACK: i32 = 10500;
    pub const CHANGE_HERO_NAME: i32 = 10610;
    pub const CHANGE_HERO_TITLE: i32 = 10620;
    pub const CHANGE_SPRITE_ASSOCIATION: i32 = 10630;
    pub const CHANGE_ACTOR_FACE: i32 = 10640;
    pub const CHANGE_VEHICLE_GRAPHIC: i32 = 10650;
    pub const CHANGE_SYSTEM_BGM: i32 = 10660;
    pub const CHANGE_SYSTEM_SFX: i32 = 10670;
    pub const CHANGE_SYSTEM_GRAPHICS: i32 = 10680;
    pub const CHANGE_SCREEN_TRANSITIONS: i32 = 10690;
    pub const ENEMY_ENCOUNTER: i32 = 10710;
    pub const OPEN_SHOP: i32 = 10720;
    pub const SHOW_INN: i32 = 10730;
    pub const ENTER_HERO_NAME: i32 = 10740;
    pub const TELEPORT: i32 = 10810;
    pub const MEMORIZE_LOCATION: i32 = 10820;
    pub const RECALL_TO_LOCATION: i32 = 10830;
    pub const ENTER_EXIT_VEHICLE: i32 = 10840;
    pub const SET_VEHICLE_LOCATION: i32 = 10850;
    pub const CHANGE_EVENT_LOCATION: i32 = 10860;
    pub const TRADE_EVENT_LOCATIONS: i32 = 10870;
    pub const STORE_TERRAIN_ID: i32 = 10910;
    pub const STORE_EVENT_ID: i32 = 10920;
    pub const ERASE_SCREEN: i32 = 11010;
    pub const SHOW_SCREEN: i32 = 11020;
    pub const TINT_SCREEN: i32 = 11030;
    pub const FLASH_SCREEN: i32 = 11040;
    pub const SHAKE_SCREEN: i32 = 11050;
    pub const PAN_SCREEN: i32 = 11060;
    pub const WEATHER_EFFECTS: i32 = 11070;
    pub const SHOW_PICTURE: i32 = 11110;
    pub const MOVE_PICTURE: i32 = 11120;
    pub const ERASE_PICTURE: i32 = 11130;
    pub const SHOW_BATTLE_ANIMATION: i32 = 11210;
    pub const PLAYER_VISIBILITY: i32 = 11310;
    pub const FLASH_SPRITE: i32 = 11320;
    pub const MOVE_EVENT: i32 = 11330;
    pub const PROCEED_WITH_MOVEMENT: i32 = 11340;
    pub const HALT_ALL_MOVEMENT: i32 = 11350;
    pub const WAIT: i32 = 11410;
    pub const PLAY_BGM: i32 = 11510;
    pub const FADE_OUT_BGM: i32 = 11520;
    pub const MEMORIZE_BGM: i32 = 11530;
    pub const PLAY_MEMORIZED_BGM: i32 = 11540;
    pub const PLAY_SOUND: i32 = 11550;
    pub const PLAY_MOVIE: i32 = 11560;
    pub const KEY_INPUT_PROC: i32 = 11610;
    pub const CHANGE_MAP_TILESET: i32 = 11710;
    pub const CHANGE_PBG: i32 = 11720;
    pub const CHANGE_ENCOUNTER_STEPS: i32 = 11740;
    pub const TILE_SUBSTITUTION: i32 = 11750;
    pub const TELEPORT_TARGETS: i32 = 11810;
    pub const CHANGE_TELEPORT_ACCESS: i32 = 11820;
    pub const ESCAPE_TARGET: i32 = 11830;
    pub const CHANGE_ESCAPE_ACCESS: i32 = 11840;
    pub const OPEN_SAVE_MENU: i32 = 11910;
    pub const CHANGE_SAVE_ACCESS: i32 = 11930;
    pub const OPEN_MAIN_MENU: i32 = 11950;
    pub const CHANGE_MAIN_MENU_ACCESS: i32 = 11960;
    pub const CONDITIONAL_BRANCH: i32 = 12010;
    pub const LABEL: i32 = 12110;
    pub const JUMP_TO_LABEL: i32 = 12120;
    pub const LOOP: i32 = 12210;
    pub const BREAK_LOOP: i32 = 12220;
    pub const END_EVENT_PROCESSING: i32 = 12310;
    pub const ERASE_EVENT: i32 = 12320;
    pub const CALL_EVENT: i32 = 12330;
    pub const COMMENT: i32 = 12410;
    pub const GAME_OVER: i32 = 12420;
    pub const RETURNTO_TITLE_SCREEN: i32 = 12510;
    pub const CHANGE_MONSTER_HP: i32 = 13110;
    pub const CHANGE_MONSTER_MP: i32 = 13120;
    pub const CHANGE_MONSTER_CONDITION: i32 = 13130;
    pub const SHOW_HIDDEN_MONSTER: i32 = 13150;
    pub const CHANGE_BATTLE_BG: i32 = 13210;
    pub const SHOW_BATTLE_ANIMATION_B: i32 = 13260;
    pub const CONDITIONAL_BRANCH_B: i32 = 13310;
    pub const TERMINATE_BATTLE: i32 = 13410;
    pub const SHOW_MESSAGE_2: i32 = 20110;
    pub const SHOW_CHOICE_OPTION: i32 = 20140;
    pub const SHOW_CHOICE_END: i32 = 20141;
    pub const VICTORY_HANDLER: i32 = 20710;
    pub const ESCAPE_HANDLER: i32 = 20711;
    pub const DEFEAT_HANDLER: i32 = 20712;
    pub const END_BATTLE: i32 = 20713;
    pub const TRANSACTION: i32 = 20720;
    pub const NO_TRANSACTION: i32 = 20721;
    pub const END_SHOP: i32 = 20722;
    pub const STAY: i32 = 20730;
    pub const NO_STAY: i32 = 20731;
    pub const END_INN: i32 = 20732;
    pub const ELSE_BRANCH: i32 = 22010;
    pub const END_BRANCH: i32 = 22011;
    pub const END_LOOP: i32 = 22210;
    pub const COMMENT_2: i32 = 22410;
    pub const ELSE_BRANCH_B: i32 = 23310;
    pub const END_BRANCH_B: i32 = 23311;
    pub const EASYRPG_TRIGGER_EVENT_AT: i32 = 2002;
    pub const EASYRPG_PATHFINDER: i32 = 2003;
    pub const EASYRPG_CALL_MOVEMENT_ACTION: i32 = 2050;
    pub const EASYRPG_WAIT_FOR_SINGLE_MOVEMENT: i32 = 2051;
    pub const EASYRPG_ANIMATE_VARIABLE: i32 = 2052;
    pub const EASYRPG_SET_INTERPRETER_FLAG: i32 = 2053;
    pub const EASYRPG_PROCESS_JSON: i32 = 2055;
    pub const EASYRPG_CLONE_MAP_EVENT: i32 = 2056;
    pub const EASYRPG_DESTROY_MAP_EVENT: i32 = 2057;
    pub const EASYRPG_STRING_PICTURE_MENU: i32 = 2058;
    pub const MANIAC_GET_SAVE_INFO: i32 = 3001;
    pub const MANIAC_SAVE: i32 = 3002;
    pub const MANIAC_LOAD: i32 = 3003;
    pub const MANIAC_END_LOAD_PROCESS: i32 = 3004;
    pub const MANIAC_GET_MOUSE_POSITION: i32 = 3005;
    pub const MANIAC_SET_MOUSE_POSITION: i32 = 3006;
    pub const MANIAC_SHOW_STRING_PICTURE: i32 = 3007;
    pub const MANIAC_GET_PICTURE_INFO: i32 = 3008;
    pub const MANIAC_CONTROL_BATTLE: i32 = 3009;
    pub const MANIAC_CONTROL_ATB_GAUGE: i32 = 3010;
    pub const MANIAC_CHANGE_BATTLE_COMMAND_EX: i32 = 3011;
    pub const MANIAC_GET_BATTLE_INFO: i32 = 3012;
    pub const MANIAC_CONTROL_VAR_ARRAY: i32 = 3013;
    pub const MANIAC_KEY_INPUT_PROC_EX: i32 = 3014;
    pub const MANIAC_REWRITE_MAP: i32 = 3015;
    pub const MANIAC_CONTROL_GLOBAL_SAVE: i32 = 3016;
    pub const MANIAC_CHANGE_PICTURE_ID: i32 = 3017;
    pub const MANIAC_SET_GAME_OPTION: i32 = 3018;
    pub const MANIAC_CALL_COMMAND: i32 = 3019;
    pub const MANIAC_CONTROL_STRINGS: i32 = 3020;
    pub const MANIAC_GET_GAME_INFO: i32 = 3021;
    pub const MANIAC_EDIT_PICTURE: i32 = 3025;
    pub const MANIAC_WRITE_PICTURE: i32 = 3026;
    pub const MANIAC_ADD_MOVE_ROUTE: i32 = 3027;
    pub const MANIAC_EDIT_TILE: i32 = 3028;
    pub const MANIAC_CONTROL_TEXT_PROCESSING: i32 = 3029;
    pub const MANIAC_ZOOM: i32 = 3032;
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct MoveCommand {
    pub command_id: i32,
    pub parameter_string: String,
    pub parameter_a: i32,
    pub parameter_b: i32,
    pub parameter_c: i32,
}

impl MoveCommand {
    pub const MOVE_UP: i32 = 0;
    pub const MOVE_RIGHT: i32 = 1;
    pub const MOVE_DOWN: i32 = 2;
    pub const MOVE_LEFT: i32 = 3;
    pub const MOVE_UPRIGHT: i32 = 4;
    pub const MOVE_DOWNRIGHT: i32 = 5;
    pub const MOVE_DOWNLEFT: i32 = 6;
    pub const MOVE_UPLEFT: i32 = 7;
    pub const MOVE_RANDOM: i32 = 8;
    pub const MOVE_TOWARDS_HERO: i32 = 9;
    pub const MOVE_AWAY_FROM_HERO: i32 = 10;
    pub const MOVE_FORWARD: i32 = 11;
    pub const FACE_UP: i32 = 12;
    pub const FACE_RIGHT: i32 = 13;
    pub const FACE_DOWN: i32 = 14;
    pub const FACE_LEFT: i32 = 15;
    pub const TURN_90_DEGREE_RIGHT: i32 = 16;
    pub const TURN_90_DEGREE_LEFT: i32 = 17;
    pub const TURN_180_DEGREE: i32 = 18;
    pub const TURN_90_DEGREE_RANDOM: i32 = 19;
    pub const FACE_RANDOM_DIRECTION: i32 = 20;
    pub const FACE_HERO: i32 = 21;
    pub const FACE_AWAY_FROM_HERO: i32 = 22;
    pub const WAIT: i32 = 23;
    pub const BEGIN_JUMP: i32 = 24;
    pub const END_JUMP: i32 = 25;
    pub const LOCK_FACING: i32 = 26;
    pub const UNLOCK_FACING: i32 = 27;
    pub const INCREASE_MOVEMENT_SPEED: i32 = 28;
    pub const DECREASE_MOVEMENT_SPEED: i32 = 29;
    pub const INCREASE_MOVEMENT_FREQUENCE: i32 = 30;
    pub const DECREASE_MOVEMENT_FREQUENCE: i32 = 31;
    pub const SWITCH_ON: i32 = 32;
    pub const SWITCH_OFF: i32 = 33;
    pub const CHANGE_GRAPHIC: i32 = 34;
    pub const PLAY_SOUND_EFFECT: i32 = 35;
    pub const WALK_EVERYWHERE_ON: i32 = 36;
    pub const WALK_EVERYWHERE_OFF: i32 = 37;
    pub const STOP_ANIMATION: i32 = 38;
    pub const START_ANIMATION: i32 = 39;
    pub const INCREASE_TRANSP: i32 = 40;
    pub const DECREASE_TRANSP: i32 = 41;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Learning {
    pub id: i32,
    pub level: i32,
    pub skill_id: i32,
}

impl Default for Learning {
    fn default() -> Self {
        Self {
            id: 0,
            level: 1,
            skill_id: 1,
        }
    }
}

record!(Learning, id, {
    0x01 level,
    0x02 skill_id,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Actor {
    pub id: i32,
    pub name: String,
    pub title: String,
    pub character_name: String,
    pub character_index: i32,
    pub transparent: bool,
    pub initial_level: i32,
    pub final_level: i32,
    pub critical_hit: bool,
    pub critical_hit_chance: i32,
    pub face_name: String,
    pub face_index: i32,
    pub two_weapon: bool,
    pub lock_equipment: bool,
    pub auto_battle: bool,
    pub super_guard: bool,
    pub parameters: Parameters,
    pub exp_base: i32,
    pub exp_inflation: i32,
    pub exp_correction: i32,
    pub initial_equipment: Equipment,
    pub unarmed_animation: i32,
    pub class_id: i32,
    pub battle_x: i32,
    pub battle_y: i32,
    pub battler_animation: i32,
    pub skills: Vec<Learning>,
    pub rename_skill: bool,
    pub skill_name: String,
    pub state_ranks: Vec<u8>,
    pub attribute_ranks: Vec<u8>,
    pub battle_commands: Vec<i32>,
    /// Default autobattle AI behavior of the actor with 0=RPG_RT 1=RPG_RT+ 2=ATTACK
    pub easyrpg_actorai: i32,
    /// If the actor is protected against critical hits
    pub easyrpg_prevent_critical: bool,
    /// If the actor has an increased evasion rate
    pub easyrpg_raise_evasion: bool,
    /// If the actor is immune to attribute downshifts
    pub easyrpg_immune_to_attribute_downshifts: bool,
    /// If the actors unarmed physical attacks ignore evasion
    pub easyrpg_ignore_evasion: bool,
    /// Hit rate of the actor on unarmed attacks
    pub easyrpg_unarmed_hit: i32,
    /// States inflicted by unarmed normal attacks of the actor
    pub easyrpg_unarmed_state_set: Vec<bool>,
    /// State infliction probability by unarmed normal attacks of the actor
    pub easyrpg_unarmed_state_chance: i32,
    /// Attributes used by unarmed normal attacks of the actor
    pub easyrpg_unarmed_attribute_set: Vec<bool>,
    /// If the actors unarmed physical attacks hits twice
    pub easyrpg_dual_attack: bool,
    /// If the actors unarmed physical targets the entire enemy party
    pub easyrpg_attack_all: bool,
}

impl Default for Actor {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            title: String::new(),
            character_name: String::new(),
            character_index: 0,
            transparent: false,
            initial_level: 1,
            final_level: -1,
            critical_hit: true,
            critical_hit_chance: 30,
            face_name: String::new(),
            face_index: 0,
            two_weapon: false,
            lock_equipment: false,
            auto_battle: false,
            super_guard: false,
            parameters: Parameters::default(),
            exp_base: -1,
            exp_inflation: -1,
            exp_correction: 0,
            initial_equipment: Equipment::default(),
            unarmed_animation: 1,
            class_id: 0,
            battle_x: 220,
            battle_y: 120,
            battler_animation: 1,
            skills: Vec::new(),
            rename_skill: false,
            skill_name: String::new(),
            state_ranks: Vec::new(),
            attribute_ranks: Vec::new(),
            battle_commands: Vec::new(),
            easyrpg_actorai: -1,
            easyrpg_prevent_critical: false,
            easyrpg_raise_evasion: false,
            easyrpg_immune_to_attribute_downshifts: false,
            easyrpg_ignore_evasion: false,
            easyrpg_unarmed_hit: -1,
            easyrpg_unarmed_state_set: Vec::new(),
            easyrpg_unarmed_state_chance: 0,
            easyrpg_unarmed_attribute_set: Vec::new(),
            easyrpg_dual_attack: false,
            easyrpg_attack_all: false,
        }
    }
}

record!(Actor, id, setup, {
    0x01 name,
    0x02 title,
    0x03 character_name,
    0x04 character_index,
    0x05 transparent,
    0x07 initial_level,
    0x08 final_level,
    0x09 critical_hit,
    0x0A critical_hit_chance,
    0x0F face_name,
    0x10 face_index,
    0x15 two_weapon,
    0x16 lock_equipment,
    0x17 auto_battle,
    0x18 super_guard,
    0x1F parameters ALWAYS,
    0x29 exp_base,
    0x2A exp_inflation,
    0x2B exp_correction,
    0x33 initial_equipment ALWAYS,
    0x38 unarmed_animation,
    0x39 class_id RM2K3,
    0x3B battle_x RM2K3,
    0x3C battle_y RM2K3,
    0x3E battler_animation RM2K3,
    0x3F skills ALWAYS,
    0x42 rename_skill,
    0x43 skill_name,
    0x47 state_ranks SIZE,
    0x48 state_ranks ALWAYS,
    0x49 attribute_ranks SIZE,
    0x4A attribute_ranks ALWAYS,
    0x50 battle_commands ALWAYS RM2K3,
    0xC9 easyrpg_actorai,
    0xCA easyrpg_prevent_critical,
    0xCB easyrpg_raise_evasion,
    0xCC easyrpg_immune_to_attribute_downshifts,
    0xCD easyrpg_ignore_evasion,
    0xCE easyrpg_unarmed_hit,
    0xCF easyrpg_unarmed_state_set SIZE,
    0xD0 easyrpg_unarmed_state_set,
    0xD1 easyrpg_unarmed_state_chance,
    0xD2 easyrpg_unarmed_attribute_set SIZE,
    0xD3 easyrpg_unarmed_attribute_set,
    0xD4 easyrpg_dual_attack,
    0xD5 easyrpg_attack_all,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub name: String,
    pub volume: i32,
    pub tempo: i32,
    pub balance: i32,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            name: "(OFF)".to_owned(),
            volume: 100,
            tempo: 100,
            balance: 50,
        }
    }
}

record!(Sound, {
    0x01 name IN_PLACE ALWAYS,
    0x03 volume,
    0x04 tempo,
    0x05 balance,
});

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationTiming {
    pub id: i32,
    pub frame: i32,
    pub se: Sound,
    pub flash_scope: i32,
    pub flash_red: i32,
    pub flash_green: i32,
    pub flash_blue: i32,
    pub flash_power: i32,
    /// Integer - This field RPG2003 only but commonly found in some 2k LDB's. We disable the is2k3 field on purpose because if its defaulted in 2k it won't be written anyway.
    pub screen_shake: i32,
}

impl Default for AnimationTiming {
    fn default() -> Self {
        Self {
            id: 0,
            frame: 0,
            se: Sound::default(),
            flash_scope: 0,
            flash_red: 31,
            flash_green: 31,
            flash_blue: 31,
            flash_power: 31,
            screen_shake: 0,
        }
    }
}

impl AnimationTiming {
    pub const FLASH_SCOPE_NOTHING: i32 = 0;
    pub const FLASH_SCOPE_TARGET: i32 = 1;
    pub const FLASH_SCOPE_SCREEN: i32 = 2;
    pub const SCREEN_SHAKE_NOTHING: i32 = 0;
    pub const SCREEN_SHAKE_TARGET: i32 = 1;
    pub const SCREEN_SHAKE_SCREEN: i32 = 2;
}

record!(AnimationTiming, id, {
    0x01 frame,
    0x02 se ALWAYS,
    0x03 flash_scope ALWAYS,
    0x04 flash_red,
    0x05 flash_green,
    0x06 flash_blue,
    0x07 flash_power,
    0x08 screen_shake,
});

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationCellData {
    pub id: i32,
    pub valid: i32,
    pub cell_id: i32,
    pub x: i32,
    pub y: i32,
    pub zoom: i32,
    pub tone_red: i32,
    pub tone_green: i32,
    pub tone_blue: i32,
    pub tone_gray: i32,
    pub transparency: i32,
}

impl Default for AnimationCellData {
    fn default() -> Self {
        Self {
            id: 0,
            valid: 1,
            cell_id: 0,
            x: 0,
            y: 0,
            zoom: 100,
            tone_red: 100,
            tone_green: 100,
            tone_blue: 100,
            tone_gray: 100,
            transparency: 0,
        }
    }
}

record!(AnimationCellData, id, {
    0x01 valid,
    0x02 cell_id,
    0x03 x,
    0x04 y,
    0x05 zoom,
    0x06 tone_red,
    0x07 tone_green,
    0x08 tone_blue,
    0x09 tone_gray,
    0x0A transparency,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct AnimationFrame {
    pub id: i32,
    pub cells: Vec<AnimationCellData>,
}

record!(AnimationFrame, id, {
    0x01 cells ALWAYS,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub id: i32,
    pub name: String,
    pub animation_name: String,
    /// Battle2 animation when true
    pub large: bool,
    pub timings: Vec<AnimationTiming>,
    pub scope: i32,
    pub position: i32,
    pub frames: Vec<AnimationFrame>,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            animation_name: String::new(),
            large: false,
            timings: Vec::new(),
            scope: 0,
            position: 2,
            frames: Vec::new(),
        }
    }
}

impl Animation {
    pub const SCOPE_TARGET: i32 = 0;
    pub const SCOPE_SCREEN: i32 = 1;
    pub const POSITION_UP: i32 = 0;
    pub const POSITION_MIDDLE: i32 = 1;
    pub const POSITION_DOWN: i32 = 2;
}

record!(Animation, id, {
    0x01 name,
    0x02 animation_name,
    0x03 large,
    0x06 timings ALWAYS,
    0x09 scope ALWAYS,
    0x0A position ALWAYS,
    0x0C frames ALWAYS,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Attribute {
    pub id: i32,
    pub name: String,
    pub r#type: i32,
    pub a_rate: i32,
    pub b_rate: i32,
    pub c_rate: i32,
    pub d_rate: i32,
    pub e_rate: i32,
}

impl Default for Attribute {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            r#type: 0,
            a_rate: 300,
            b_rate: 200,
            c_rate: 100,
            d_rate: 50,
            e_rate: 0,
        }
    }
}

impl Attribute {
    pub const TYPE_PHYSICAL: i32 = 0;
    pub const TYPE_MAGICAL: i32 = 1;
}

record!(Attribute, id, {
    0x01 name,
    0x02 r#type ALWAYS,
    0x0B a_rate,
    0x0C b_rate,
    0x0D c_rate,
    0x0E d_rate,
    0x0F e_rate,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct BattleCommand {
    pub id: i32,
    pub name: String,
    pub r#type: i32,
}

impl BattleCommand {
    pub const TYPE_ATTACK: i32 = 0;
    pub const TYPE_SKILL: i32 = 1;
    pub const TYPE_SUBSKILL: i32 = 2;
    pub const TYPE_DEFENSE: i32 = 3;
    pub const TYPE_ITEM: i32 = 4;
    pub const TYPE_ESCAPE: i32 = 5;
    pub const TYPE_SPECIAL: i32 = 6;
}

record!(BattleCommand, id, {
    0x01 name ALWAYS,
    0x02 r#type,
});

#[derive(Clone, Debug, PartialEq)]
pub struct BattleCommands {
    pub placement: i32,
    /// Set by the RM2k3 Editor when you enable death handler; but has no effect in RPG_RT.
    pub death_handler_unused: bool,
    pub row: i32,
    pub battle_type: i32,
    /// Unused hidden checkbox Display normal parameters in RPG2003's battle settings tab
    pub unused_display_normal_parameters: bool,
    pub commands: Vec<BattleCommand>,
    /// True if a 2k3 random encounter death handler is active
    pub death_handler: bool,
    pub death_event: i32,
    pub window_size: i32,
    pub transparency: i32,
    pub death_teleport: bool,
    pub death_teleport_id: i32,
    pub death_teleport_x: i32,
    pub death_teleport_y: i32,
    pub death_teleport_face: i32,
    /// Default ATB mode of RPG 2003 battle system
    pub easyrpg_default_atb_mode: i32,
    /// If the row command should be enabled in RPG Maker 2003 battles
    pub easyrpg_enable_battle_row_command: bool,
    /// If alternative and gauge style battles should behave like traditional style battles
    pub easyrpg_sequential_order: bool,
    /// If the row feature should be disabled in RPG Maker 2003 games
    pub easyrpg_disable_row_feature: bool,
    /// If actor facing direction shouldn't ever change during battle. Applies only to Normal and Initiative battle types (0=Disabled, 1=Always flipped, 2=Never flipped)
    pub easyrpg_fixed_actor_facing_direction: i32,
    /// If enemy facing direction shouldn't ever change during battle. Applies only to Normal and Initiative battle types (0=Disabled, 1=Always flipped, 2=Never flipped)
    pub easyrpg_fixed_enemy_facing_direction: i32,
}

impl Default for BattleCommands {
    fn default() -> Self {
        Self {
            placement: 0,
            death_handler_unused: false,
            row: 0,
            battle_type: 0,
            unused_display_normal_parameters: true,
            commands: Vec::new(),
            death_handler: false,
            death_event: 1,
            window_size: 0,
            transparency: 0,
            death_teleport: false,
            death_teleport_id: 1,
            death_teleport_x: 0,
            death_teleport_y: 0,
            death_teleport_face: 0,
            easyrpg_default_atb_mode: -1,
            easyrpg_enable_battle_row_command: true,
            easyrpg_sequential_order: false,
            easyrpg_disable_row_feature: false,
            easyrpg_fixed_actor_facing_direction: 0,
            easyrpg_fixed_enemy_facing_direction: 0,
        }
    }
}

impl BattleCommands {
    pub const PLACEMENT_MANUAL: i32 = 0;
    pub const PLACEMENT_AUTOMATIC: i32 = 1;
    pub const ROW_SHOWN_FRONT: i32 = 0;
    pub const ROW_SHOWN_BACK: i32 = 1;
    pub const BATTLE_TYPE_TRADITIONAL: i32 = 0;
    pub const BATTLE_TYPE_ALTERNATIVE: i32 = 1;
    pub const BATTLE_TYPE_GAUGE: i32 = 2;
    pub const WINDOW_SIZE_LARGE: i32 = 0;
    pub const WINDOW_SIZE_SMALL: i32 = 1;
    pub const TRANSPARENCY_OPAQUE: i32 = 0;
    pub const TRANSPARENCY_TRANSPARENT: i32 = 1;
    pub const FACING_RETAIN: i32 = 0;
    pub const FACING_UP: i32 = 1;
    pub const FACING_RIGHT: i32 = 2;
    pub const FACING_DOWN: i32 = 3;
    pub const FACING_LEFT: i32 = 4;
}

record!(BattleCommands, {
    0x02 placement,
    0x04 death_handler_unused RM2K3,
    0x06 row,
    0x07 battle_type,
    0x09 unused_display_normal_parameters,
    0x0A commands ALWAYS,
    0x0F death_handler RM2K3,
    0x10 death_event,
    0x14 window_size,
    0x18 transparency,
    0x19 death_teleport,
    0x1A death_teleport_id,
    0x1B death_teleport_x,
    0x1C death_teleport_y,
    0x1D death_teleport_face,
    0xC8 easyrpg_default_atb_mode RM2K3,
    0xC9 easyrpg_enable_battle_row_command RM2K3,
    0xCA easyrpg_sequential_order RM2K3,
    0xCB easyrpg_disable_row_feature RM2K3,
    0xCC easyrpg_fixed_actor_facing_direction RM2K3,
    0xCD easyrpg_fixed_enemy_facing_direction RM2K3,
});

#[derive(Clone, Debug, PartialEq)]
pub struct BattlerAnimation {
    pub id: i32,
    pub name: String,
    pub speed: i32,
    pub poses: Vec<BattlerAnimationPose>,
    pub weapons: Vec<BattlerAnimationWeapon>,
}

impl Default for BattlerAnimation {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            speed: 20,
            poses: Vec::new(),
            weapons: Vec::new(),
        }
    }
}

impl BattlerAnimation {
    pub const SPEED_SLOW: i32 = 20;
    pub const SPEED_MEDIUM: i32 = 14;
    pub const SPEED_FAST: i32 = 8;
    pub const POSE_IDLE: i32 = 0;
    pub const POSE_ATTACK_RIGHT: i32 = 1;
    pub const POSE_ATTACK_LEFT: i32 = 2;
    pub const POSE_SKILL: i32 = 3;
    pub const POSE_DEAD: i32 = 4;
    pub const POSE_DAMAGE: i32 = 5;
    pub const POSE_DAZED: i32 = 6;
    pub const POSE_DEFEND: i32 = 7;
    pub const POSE_WALK_LEFT: i32 = 8;
    pub const POSE_WALK_RIGHT: i32 = 9;
    pub const POSE_VICTORY: i32 = 10;
    pub const POSE_ITEM: i32 = 11;
}

record!(BattlerAnimation, id, {
    0x01 name RM2K3,
    0x02 speed RM2K3,
    0x0A poses ALWAYS RM2K3,
    0x0B weapons ALWAYS RM2K3,
});

#[derive(Clone, Debug, PartialEq)]
pub struct BattlerAnimationItemSkill {
    pub id: i32,
    pub unknown02: i32,
    pub r#type: i32,
    pub weapon_animation_id: i32,
    pub movement: i32,
    pub after_image: i32,
    pub attacks: i32,
    pub ranged: bool,
    pub ranged_animation_id: i32,
    pub ranged_speed: i32,
    pub battle_animation_id: i32,
    pub pose: i32,
}

impl Default for BattlerAnimationItemSkill {
    fn default() -> Self {
        Self {
            id: 0,
            unknown02: 0,
            r#type: 0,
            weapon_animation_id: 0,
            movement: 0,
            after_image: 0,
            attacks: 0,
            ranged: false,
            ranged_animation_id: 0,
            ranged_speed: 0,
            battle_animation_id: 1,
            pose: 3,
        }
    }
}

impl BattlerAnimationItemSkill {
    pub const SPEED_FAST: i32 = 0;
    pub const SPEED_MEDIUM: i32 = 1;
    pub const SPEED_SLOW: i32 = 2;
    pub const ANIM_TYPE_WEAPON: i32 = 0;
    pub const ANIM_TYPE_BATTLE: i32 = 1;
    pub const MOVEMENT_NONE: i32 = 0;
    pub const MOVEMENT_STEP: i32 = 1;
    pub const MOVEMENT_JUMP: i32 = 2;
    pub const MOVEMENT_MOVE: i32 = 3;
    pub const AFTERIMAGE_NONE: i32 = 0;
    pub const AFTERIMAGE_ADD: i32 = 1;
}

record!(BattlerAnimationItemSkill, id, {
    0x02 unknown02 RM2K3,
    0x03 r#type RM2K3,
    0x04 weapon_animation_id RM2K3,
    0x05 movement RM2K3,
    0x06 after_image RM2K3,
    0x07 attacks RM2K3,
    0x08 ranged RM2K3,
    0x09 ranged_animation_id RM2K3,
    0x0C ranged_speed RM2K3,
    0x0D battle_animation_id RM2K3,
    0x0E pose RM2K3,
});

#[derive(Clone, Debug, PartialEq)]
pub struct BattlerAnimationPose {
    pub id: i32,
    pub name: String,
    pub battler_name: String,
    pub battler_index: i32,
    pub animation_type: i32,
    pub battle_animation_id: i32,
}

impl Default for BattlerAnimationPose {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            battler_name: String::new(),
            battler_index: 0,
            animation_type: 0,
            battle_animation_id: 1,
        }
    }
}

impl BattlerAnimationPose {
    pub const ANIM_TYPE_CHARACTER: i32 = 0;
    pub const ANIM_TYPE_BATTLE: i32 = 1;
}

record!(BattlerAnimationPose, id, {
    0x01 name RM2K3,
    0x02 battler_name RM2K3,
    0x03 battler_index RM2K3,
    0x04 animation_type RM2K3,
    0x05 battle_animation_id RM2K3,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct BattlerAnimationWeapon {
    pub id: i32,
    pub name: String,
    pub weapon_name: String,
    pub weapon_index: i32,
}

record!(BattlerAnimationWeapon, id, {
    0x01 name RM2K3,
    0x02 weapon_name RM2K3,
    0x03 weapon_index RM2K3,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Chipset {
    pub id: i32,
    pub name: String,
    pub chipset_name: String,
    /// Array - Short x 162
    pub terrain_data: Vec<i16>,
    /// Array - Bitflag x 162
    pub passable_data_lower: Vec<u8>,
    /// Array - Bitflag x 144
    pub passable_data_upper: Vec<u8>,
    pub animation_type: i32,
    pub animation_speed: i32,
}

impl Default for Chipset {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            chipset_name: String::new(),
            terrain_data: vec![1; 162],
            passable_data_lower: vec![15; 162],
            passable_data_upper: vec![
                31, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
                15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
                15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
                15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
                15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
                15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
                15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
            ],
            animation_type: 0,
            animation_speed: 0,
        }
    }
}

impl Chipset {
    pub const ANIM_TYPE_RECIPROCATING: i32 = 0;
    pub const ANIM_TYPE_CYCLIC: i32 = 1;
}

record!(Chipset, id, {
    0x01 name,
    0x02 chipset_name,
    0x03 terrain_data,
    0x04 passable_data_lower,
    0x05 passable_data_upper,
    0x0B animation_type,
    0x0C animation_speed,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub id: i32,
    pub name: String,
    pub two_weapon: bool,
    pub lock_equipment: bool,
    pub auto_battle: bool,
    pub super_guard: bool,
    pub parameters: Parameters,
    pub exp_base: i32,
    pub exp_inflation: i32,
    pub exp_correction: i32,
    pub battler_animation: i32,
    pub skills: Vec<Learning>,
    pub state_ranks: Vec<u8>,
    pub attribute_ranks: Vec<u8>,
    pub battle_commands: Vec<i32>,
}

impl Default for Class {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            two_weapon: false,
            lock_equipment: false,
            auto_battle: false,
            super_guard: false,
            parameters: Parameters::default(),
            exp_base: 300,
            exp_inflation: 300,
            exp_correction: 0,
            battler_animation: 1,
            skills: Vec::new(),
            state_ranks: Vec::new(),
            attribute_ranks: Vec::new(),
            battle_commands: Vec::new(),
        }
    }
}

record!(Class, id, {
    0x01 name,
    0x15 two_weapon,
    0x16 lock_equipment,
    0x17 auto_battle,
    0x18 super_guard,
    0x1F parameters,
    0x29 exp_base,
    0x2A exp_inflation,
    0x2B exp_correction,
    0x3E battler_animation,
    0x3F skills ALWAYS,
    0x47 state_ranks SIZE,
    0x48 state_ranks ALWAYS,
    0x49 attribute_ranks SIZE,
    0x4A attribute_ranks ALWAYS,
    0x50 battle_commands ALWAYS,
});

#[derive(Clone, Debug, PartialEq)]
pub struct CommonEvent {
    pub id: i32,
    pub name: String,
    pub trigger: i32,
    pub switch_flag: bool,
    pub switch_id: i32,
    pub event_commands: Vec<EventCommand>,
}

impl Default for CommonEvent {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            trigger: 5,
            switch_flag: false,
            switch_id: 1,
            event_commands: Vec::new(),
        }
    }
}

impl CommonEvent {
    pub const TRIGGER_AUTOMATIC: i32 = 3;
    pub const TRIGGER_PARALLEL: i32 = 4;
    pub const TRIGGER_CALL: i32 = 5;
    pub const TRIGGER_MANIAC_BATTLE_START: i32 = 6;
    pub const TRIGGER_MANIAC_BATTLE_PARALLEL: i32 = 7;
}

record!(CommonEvent, id, {
    0x01 name,
    0x0B trigger ALWAYS,
    0x0C switch_flag,
    0x0D switch_id,
    0x15 event_commands SIZE ALWAYS,
    0x16 event_commands ALWAYS,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub id: i32,
    pub name: String,
    pub description: String,
    /// String - RPG2000
    pub using_message1: String,
    /// String - RPG2000
    pub using_message2: String,
    /// Integer - RPG2000
    pub failure_message: i32,
    pub r#type: i32,
    pub sp_type: i32,
    pub sp_percent: i32,
    pub sp_cost: i32,
    pub scope: i32,
    pub switch_id: i32,
    pub animation_id: i32,
    pub sound_effect: Sound,
    pub occasion_field: bool,
    pub occasion_battle: bool,
    pub reverse_state_effect: bool,
    pub physical_rate: i32,
    pub magical_rate: i32,
    pub variance: i32,
    pub power: i32,
    pub hit: i32,
    pub affect_hp: bool,
    pub affect_sp: bool,
    pub affect_attack: bool,
    pub affect_defense: bool,
    pub affect_spirit: bool,
    pub affect_agility: bool,
    pub absorb_damage: bool,
    pub ignore_defense: bool,
    pub state_effects: Vec<bool>,
    pub attribute_effects: Vec<bool>,
    pub affect_attr_defence: bool,
    pub battler_animation: i32,
    pub battler_animation_data: Vec<BattlerAnimationItemSkill>,
    /// RPG Maker 2003 battle skill start notification
    pub easyrpg_battle2k3_message: String,
    /// If the skill bypasses reflect states. Useful for physical skills and skills which are meant to remove positive states from enemies
    pub easyrpg_ignore_reflect: bool,
    /// Separate accuracy value for state inflictions
    pub easyrpg_state_hit: i32,
    /// Separate accuracy value for attribute shifts
    pub easyrpg_attribute_hit: i32,
    /// If the skill should bypass skill restrictions by states
    pub easyrpg_ignore_restrict_skill: bool,
    /// If the skill should bypass magic restrictions by states
    pub easyrpg_ignore_restrict_magic: bool,
    /// If the skill can absorb attack/defense/spirit/agility
    pub easyrpg_enable_stat_absorbing: bool,
    /// If the skill should be affected by avoid attack states
    pub easyrpg_affected_by_evade_all_physical_attacks: bool,
    /// Critical hit rate percentage for the skill. If negative then the battler critical hit rate is used
    pub easyrpg_critical_hit_chance: i32,
    /// If the skill is affected by row modifiers
    pub easyrpg_affected_by_row_modifiers: bool,
    /// If the HP usage of the skill is a fixed number or in percent of the maximum HP
    pub easyrpg_hp_type: i32,
    /// How much percent of the maximum HP does the usage of the skill cost
    pub easyrpg_hp_percent: i32,
    /// How much HP does the usage of the skill cost
    pub easyrpg_hp_cost: i32,
}

impl Default for Skill {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            description: String::new(),
            using_message1: String::new(),
            using_message2: String::new(),
            failure_message: 0,
            r#type: 0,
            sp_type: 0,
            sp_percent: 0,
            sp_cost: 0,
            scope: 0,
            switch_id: 1,
            animation_id: 1,
            sound_effect: Sound::default(),
            occasion_field: true,
            occasion_battle: false,
            reverse_state_effect: false,
            physical_rate: 0,
            magical_rate: 3,
            variance: 4,
            power: 0,
            hit: 100,
            affect_hp: false,
            affect_sp: false,
            affect_attack: false,
            affect_defense: false,
            affect_spirit: false,
            affect_agility: false,
            absorb_damage: false,
            ignore_defense: false,
            state_effects: Vec::new(),
            attribute_effects: Vec::new(),
            affect_attr_defence: false,
            battler_animation: -1,
            battler_animation_data: Vec::new(),
            easyrpg_battle2k3_message: Self::DEFAULT_MESSAGE.to_owned(),
            easyrpg_ignore_reflect: false,
            easyrpg_state_hit: -1,
            easyrpg_attribute_hit: -1,
            easyrpg_ignore_restrict_skill: false,
            easyrpg_ignore_restrict_magic: false,
            easyrpg_enable_stat_absorbing: false,
            easyrpg_affected_by_evade_all_physical_attacks: false,
            easyrpg_critical_hit_chance: 0,
            easyrpg_affected_by_row_modifiers: false,
            easyrpg_hp_type: 0,
            easyrpg_hp_percent: 0,
            easyrpg_hp_cost: 0,
        }
    }
}

impl Skill {
    /// Sentinel name used to denote that the default skill start message should be used.
    pub const DEFAULT_MESSAGE: &str = "default_message";
    pub const TYPE_NORMAL: i32 = 0;
    pub const TYPE_TELEPORT: i32 = 1;
    pub const TYPE_ESCAPE: i32 = 2;
    pub const TYPE_SWITCH: i32 = 3;
    pub const TYPE_SUBSKILL: i32 = 4;
    pub const SP_TYPE_COST: i32 = 0;
    pub const SP_TYPE_PERCENT: i32 = 1;
    pub const SCOPE_ENEMY: i32 = 0;
    pub const SCOPE_ENEMIES: i32 = 1;
    pub const SCOPE_SELF: i32 = 2;
    pub const SCOPE_ALLY: i32 = 3;
    pub const SCOPE_PARTY: i32 = 4;
    pub const HP_TYPE_COST: i32 = 0;
    pub const HP_TYPE_PERCENT: i32 = 1;
}

record!(Skill, id, {
    0x01 name,
    0x02 description,
    0x03 using_message1,
    0x04 using_message2,
    0x07 failure_message,
    0x08 r#type ALWAYS,
    0x09 sp_type RM2K3,
    0x0A sp_percent RM2K3,
    0x0B sp_cost,
    0x0C scope ALWAYS,
    0x0D switch_id,
    0x0E animation_id,
    0x10 sound_effect ALWAYS,
    0x12 occasion_field,
    0x13 occasion_battle,
    0x14 reverse_state_effect RM2K3,
    0x15 physical_rate,
    0x16 magical_rate,
    0x17 variance,
    0x18 power,
    0x19 hit,
    0x1F affect_hp,
    0x20 affect_sp,
    0x21 affect_attack,
    0x22 affect_defense,
    0x23 affect_spirit,
    0x24 affect_agility,
    0x25 absorb_damage,
    0x26 ignore_defense,
    0x29 state_effects SIZE,
    0x2A state_effects ALWAYS,
    0x2B attribute_effects SIZE,
    0x2C attribute_effects ALWAYS,
    0x2D affect_attr_defence,
    0x31 battler_animation RM2K3,
    0x32 battler_animation_data ALWAYS RM2K3,
    0xC9 easyrpg_battle2k3_message RM2K3,
    0xCA easyrpg_ignore_reflect RM2K3,
    0xCB easyrpg_state_hit,
    0xCC easyrpg_attribute_hit,
    0xCD easyrpg_ignore_restrict_skill,
    0xCE easyrpg_ignore_restrict_magic,
    0xCF easyrpg_enable_stat_absorbing,
    0xD0 easyrpg_affected_by_evade_all_physical_attacks RM2K3,
    0xD1 easyrpg_critical_hit_chance,
    0xD2 easyrpg_affected_by_row_modifiers RM2K3,
    0xD3 easyrpg_hp_type RM2K3,
    0xD4 easyrpg_hp_percent RM2K3,
    0xD5 easyrpg_hp_cost,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: i32,
    pub name: String,
    pub description: String,
    pub r#type: i32,
    pub price: i32,
    pub uses: i32,
    pub atk_points1: i32,
    pub def_points1: i32,
    pub spi_points1: i32,
    pub agi_points1: i32,
    pub two_handed: bool,
    pub sp_cost: i32,
    pub hit: i32,
    pub critical_hit: i32,
    pub animation_id: i32,
    pub preemptive: bool,
    pub dual_attack: bool,
    pub attack_all: bool,
    pub ignore_evasion: bool,
    pub prevent_critical: bool,
    pub raise_evasion: bool,
    pub half_sp_cost: bool,
    pub no_terrain_damage: bool,
    pub cursed: bool,
    pub entire_party: bool,
    pub recover_hp_rate: i32,
    pub recover_hp: i32,
    pub recover_sp_rate: i32,
    pub recover_sp: i32,
    pub occasion_field1: bool,
    pub ko_only: bool,
    pub max_hp_points: i32,
    pub max_sp_points: i32,
    pub atk_points2: i32,
    pub def_points2: i32,
    pub spi_points2: i32,
    pub agi_points2: i32,
    pub using_message: i32,
    pub skill_id: i32,
    pub switch_id: i32,
    pub occasion_field2: bool,
    pub occasion_battle: bool,
    pub actor_set: Vec<bool>,
    pub state_set: Vec<bool>,
    pub attribute_set: Vec<bool>,
    pub state_chance: i32,
    pub reverse_state_effect: bool,
    pub weapon_animation: i32,
    pub animation_data: Vec<BattlerAnimationItemSkill>,
    pub use_skill: bool,
    pub class_set: Vec<bool>,
    pub ranged_trajectory: i32,
    pub ranged_target: i32,
    /// Item usage message in battle
    pub easyrpg_using_message: String,
    /// How many the player can carry of this item
    pub easyrpg_max_count: i32,
}

impl Default for Item {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            description: String::new(),
            r#type: 0,
            price: 0,
            uses: 1,
            atk_points1: 0,
            def_points1: 0,
            spi_points1: 0,
            agi_points1: 0,
            two_handed: false,
            sp_cost: 0,
            hit: 90,
            critical_hit: 0,
            animation_id: 1,
            preemptive: false,
            dual_attack: false,
            attack_all: false,
            ignore_evasion: false,
            prevent_critical: false,
            raise_evasion: false,
            half_sp_cost: false,
            no_terrain_damage: false,
            cursed: false,
            entire_party: false,
            recover_hp_rate: 0,
            recover_hp: 0,
            recover_sp_rate: 0,
            recover_sp: 0,
            occasion_field1: false,
            ko_only: false,
            max_hp_points: 0,
            max_sp_points: 0,
            atk_points2: 0,
            def_points2: 0,
            spi_points2: 0,
            agi_points2: 0,
            using_message: 0,
            skill_id: 1,
            switch_id: 1,
            occasion_field2: true,
            occasion_battle: false,
            actor_set: Vec::new(),
            state_set: Vec::new(),
            attribute_set: Vec::new(),
            state_chance: 0,
            reverse_state_effect: false,
            weapon_animation: -1,
            animation_data: Vec::new(),
            use_skill: false,
            class_set: Vec::new(),
            ranged_trajectory: 0,
            ranged_target: 0,
            easyrpg_using_message: Self::DEFAULT_MESSAGE.to_owned(),
            easyrpg_max_count: -1,
        }
    }
}

impl Item {
    /// Sentinel name used to denote that the default item start message should be used.
    pub const DEFAULT_MESSAGE: &str = "default_message";
    pub const TYPE_NORMAL: i32 = 0;
    pub const TYPE_WEAPON: i32 = 1;
    pub const TYPE_SHIELD: i32 = 2;
    pub const TYPE_ARMOR: i32 = 3;
    pub const TYPE_HELMET: i32 = 4;
    pub const TYPE_ACCESSORY: i32 = 5;
    pub const TYPE_MEDICINE: i32 = 6;
    pub const TYPE_BOOK: i32 = 7;
    pub const TYPE_MATERIAL: i32 = 8;
    pub const TYPE_SPECIAL: i32 = 9;
    pub const TYPE_SWITCH: i32 = 10;
    pub const TRAJECTORY_STRAIGHT: i32 = 0;
    pub const TRAJECTORY_RETURN: i32 = 1;
    pub const TARGET_SINGLE: i32 = 0;
    pub const TARGET_CENTER: i32 = 1;
    pub const TARGET_SIMULTANEOUS: i32 = 2;
    pub const TARGET_SEQUENTIAL: i32 = 3;
}

record!(Item, id, {
    0x01 name,
    0x02 description,
    0x03 r#type ALWAYS,
    0x05 price,
    0x06 uses,
    0x0B atk_points1,
    0x0C def_points1,
    0x0D spi_points1,
    0x0E agi_points1,
    0x0F two_handed ALWAYS,
    0x10 sp_cost,
    0x11 hit,
    0x12 critical_hit,
    0x14 animation_id,
    0x15 preemptive,
    0x16 dual_attack,
    0x17 attack_all,
    0x18 ignore_evasion,
    0x19 prevent_critical,
    0x1A raise_evasion,
    0x1B half_sp_cost,
    0x1C no_terrain_damage,
    0x1D cursed RM2K3,
    0x1F entire_party ALWAYS,
    0x20 recover_hp_rate,
    0x21 recover_hp,
    0x22 recover_sp_rate,
    0x23 recover_sp,
    0x25 occasion_field1,
    0x26 ko_only,
    0x29 max_hp_points,
    0x2A max_sp_points,
    0x2B atk_points2,
    0x2C def_points2,
    0x2D spi_points2,
    0x2E agi_points2,
    0x33 using_message ALWAYS,
    0x35 skill_id,
    0x37 switch_id,
    0x39 occasion_field2,
    0x3A occasion_battle,
    0x3D actor_set SIZE,
    0x3E actor_set ALWAYS,
    0x3F state_set SIZE,
    0x40 state_set ALWAYS,
    0x41 attribute_set SIZE,
    0x42 attribute_set ALWAYS,
    0x43 state_chance,
    0x44 reverse_state_effect,
    0x45 weapon_animation RM2K3,
    0x46 animation_data ALWAYS RM2K3,
    0x47 use_skill RM2K3,
    0x48 class_set SIZE RM2K3,
    0x49 class_set ALWAYS RM2K3,
    0x4B ranged_trajectory,
    0x4C ranged_target,
    0xC9 easyrpg_using_message,
    0xCA easyrpg_max_count,
});

#[derive(Clone, Debug, PartialEq)]
pub struct EnemyAction {
    pub id: i32,
    pub kind: i32,
    pub basic: i32,
    pub skill_id: i32,
    pub enemy_id: i32,
    pub condition_type: i32,
    pub condition_param1: i32,
    pub condition_param2: i32,
    pub switch_id: i32,
    pub switch_on: bool,
    pub switch_on_id: i32,
    pub switch_off: bool,
    pub switch_off_id: i32,
    pub rating: i32,
}

impl Default for EnemyAction {
    fn default() -> Self {
        Self {
            id: 0,
            kind: 0,
            basic: 0,
            skill_id: 1,
            enemy_id: 1,
            condition_type: 0,
            condition_param1: 0,
            condition_param2: 0,
            switch_id: 1,
            switch_on: false,
            switch_on_id: 1,
            switch_off: false,
            switch_off_id: 1,
            rating: 50,
        }
    }
}

impl EnemyAction {
    pub const KIND_BASIC: i32 = 0;
    pub const KIND_SKILL: i32 = 1;
    pub const KIND_TRANSFORMATION: i32 = 2;
    pub const BASIC_ATTACK: i32 = 0;
    pub const BASIC_DUAL_ATTACK: i32 = 1;
    pub const BASIC_DEFENSE: i32 = 2;
    pub const BASIC_OBSERVE: i32 = 3;
    pub const BASIC_CHARGE: i32 = 4;
    pub const BASIC_AUTODESTRUCTION: i32 = 5;
    pub const BASIC_ESCAPE: i32 = 6;
    pub const BASIC_NOTHING: i32 = 7;
    pub const CONDITION_TYPE_ALWAYS: i32 = 0;
    pub const CONDITION_TYPE_SWITCH: i32 = 1;
    pub const CONDITION_TYPE_TURN: i32 = 2;
    pub const CONDITION_TYPE_ACTORS: i32 = 3;
    pub const CONDITION_TYPE_HP: i32 = 4;
    pub const CONDITION_TYPE_SP: i32 = 5;
    pub const CONDITION_TYPE_PARTY_LVL: i32 = 6;
    pub const CONDITION_TYPE_PARTY_FATIGUE: i32 = 7;
}

record!(EnemyAction, id, {
    0x01 kind ALWAYS,
    0x02 basic ALWAYS,
    0x03 skill_id,
    0x04 enemy_id,
    0x05 condition_type ALWAYS,
    0x06 condition_param1,
    0x07 condition_param2,
    0x08 switch_id,
    0x09 switch_on,
    0x0A switch_on_id,
    0x0B switch_off,
    0x0C switch_off_id,
    0x0D rating,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Enemy {
    pub id: i32,
    pub name: String,
    pub battler_name: String,
    pub battler_hue: i32,
    pub max_hp: i32,
    pub max_sp: i32,
    pub attack: i32,
    pub defense: i32,
    pub spirit: i32,
    pub agility: i32,
    pub transparent: bool,
    pub exp: i32,
    pub gold: i32,
    pub drop_id: i32,
    pub drop_prob: i32,
    pub critical_hit: bool,
    pub critical_hit_chance: i32,
    pub miss: bool,
    pub levitate: bool,
    pub state_ranks: Vec<u8>,
    pub attribute_ranks: Vec<u8>,
    pub actions: Vec<EnemyAction>,
    /// Animation for normal enemy attacks (Maniac Patch only)
    pub maniac_unarmed_animation: i32,
    /// Default AI behavior of the enemy with 0=RPG_RT 1=RPG_RT+
    pub easyrpg_enemyai: i32,
    /// If the enemy is protected against critical hits
    pub easyrpg_prevent_critical: bool,
    /// If the enemy has an increased evasion rate
    pub easyrpg_raise_evasion: bool,
    /// If the enemy is immune to attribute downshifts
    pub easyrpg_immune_to_attribute_downshifts: bool,
    /// If the enemies unarmed physical attacks ignore evasion
    pub easyrpg_ignore_evasion: bool,
    /// Hit rate of the enemy on normal attacks
    pub easyrpg_hit: i32,
    /// States inflicted by normal attacks of the enemy
    pub easyrpg_state_set: Vec<bool>,
    /// State infliction probability by normal attacks of the enemy
    pub easyrpg_state_chance: i32,
    /// Attributes used by normal attacks of the enemy
    pub easyrpg_attribute_set: Vec<bool>,
    /// If the enemies defend action quarters instead of halves HP damage
    pub easyrpg_super_guard: bool,
    /// If the enemies unarmed physical targets the entire player party
    pub easyrpg_attack_all: bool,
}

impl Default for Enemy {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            battler_name: String::new(),
            battler_hue: 0,
            max_hp: 10,
            max_sp: 10,
            attack: 10,
            defense: 10,
            spirit: 10,
            agility: 10,
            transparent: false,
            exp: 0,
            gold: 0,
            drop_id: 0,
            drop_prob: 100,
            critical_hit: false,
            critical_hit_chance: 30,
            miss: false,
            levitate: false,
            state_ranks: Vec::new(),
            attribute_ranks: Vec::new(),
            actions: Vec::new(),
            maniac_unarmed_animation: 1,
            easyrpg_enemyai: -1,
            easyrpg_prevent_critical: false,
            easyrpg_raise_evasion: false,
            easyrpg_immune_to_attribute_downshifts: false,
            easyrpg_ignore_evasion: false,
            easyrpg_hit: -1,
            easyrpg_state_set: Vec::new(),
            easyrpg_state_chance: 0,
            easyrpg_attribute_set: Vec::new(),
            easyrpg_super_guard: false,
            easyrpg_attack_all: false,
        }
    }
}

record!(Enemy, id, {
    0x01 name,
    0x02 battler_name,
    0x03 battler_hue,
    0x04 max_hp,
    0x05 max_sp,
    0x06 attack,
    0x07 defense,
    0x08 spirit,
    0x09 agility,
    0x0A transparent,
    0x0B exp,
    0x0C gold,
    0x0D drop_id,
    0x0E drop_prob,
    0x15 critical_hit,
    0x16 critical_hit_chance,
    0x1A miss,
    0x1C levitate,
    0x1F state_ranks SIZE,
    0x20 state_ranks ALWAYS,
    0x21 attribute_ranks SIZE,
    0x22 attribute_ranks ALWAYS,
    0x2A actions ALWAYS,
    0x0F maniac_unarmed_animation,
    0xC9 easyrpg_enemyai,
    0xCA easyrpg_prevent_critical,
    0xCB easyrpg_raise_evasion,
    0xCC easyrpg_immune_to_attribute_downshifts,
    0xCD easyrpg_ignore_evasion,
    0xCE easyrpg_hit,
    0xCF easyrpg_state_set SIZE,
    0xD0 easyrpg_state_set,
    0xD1 easyrpg_state_chance,
    0xD2 easyrpg_attribute_set SIZE,
    0xD3 easyrpg_attribute_set,
    0xD4 easyrpg_super_guard,
    0xD5 easyrpg_attack_all,
});

#[derive(Clone, Debug, PartialEq)]
pub struct TroopMember {
    pub id: i32,
    pub enemy_id: i32,
    pub x: i32,
    pub y: i32,
    pub invisible: bool,
}

impl Default for TroopMember {
    fn default() -> Self {
        Self {
            id: 0,
            enemy_id: 1,
            x: 0,
            y: 0,
            invisible: false,
        }
    }
}

record!(TroopMember, id, {
    0x01 enemy_id,
    0x02 x,
    0x03 y,
    0x04 invisible,
});

#[derive(Clone, Debug, PartialEq)]
pub struct TroopPageCondition {
    /// Bitflag - x 2 if RPG2003
    pub flags: TroopPageConditionFlags,
    pub switch_a_id: i32,
    pub switch_b_id: i32,
    pub variable_id: i32,
    pub variable_value: i32,
    pub turn_a: i32,
    pub turn_b: i32,
    pub fatigue_min: i32,
    pub fatigue_max: i32,
    pub enemy_id: i32,
    pub enemy_hp_min: i32,
    pub enemy_hp_max: i32,
    pub actor_id: i32,
    pub actor_hp_min: i32,
    pub actor_hp_max: i32,
    pub turn_enemy_id: i32,
    pub turn_enemy_a: i32,
    pub turn_enemy_b: i32,
    pub turn_actor_id: i32,
    pub turn_actor_a: i32,
    pub turn_actor_b: i32,
    pub command_actor_id: i32,
    pub command_id: i32,
}

impl Default for TroopPageCondition {
    fn default() -> Self {
        Self {
            flags: TroopPageConditionFlags::default(),
            switch_a_id: 1,
            switch_b_id: 1,
            variable_id: 1,
            variable_value: 0,
            turn_a: 0,
            turn_b: 0,
            fatigue_min: 0,
            fatigue_max: 100,
            enemy_id: 0,
            enemy_hp_min: 0,
            enemy_hp_max: 100,
            actor_id: 1,
            actor_hp_min: 0,
            actor_hp_max: 100,
            turn_enemy_id: 0,
            turn_enemy_a: 0,
            turn_enemy_b: 0,
            turn_actor_id: 1,
            turn_actor_a: 0,
            turn_actor_b: 0,
            command_actor_id: 1,
            command_id: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TroopPageConditionFlags {
    pub switch_a: bool,
    pub switch_b: bool,
    pub variable: bool,
    pub turn: bool,
    pub fatigue: bool,
    pub enemy_hp: bool,
    pub actor_hp: bool,
    pub turn_enemy: bool,
    pub turn_actor: bool,
    pub command_actor: bool,
}

flags!(TroopPageConditionFlags, "TroopPageCondition_Flags", {
    switch_a,
    switch_b,
    variable,
    turn,
    fatigue,
    enemy_hp,
    actor_hp,
    turn_enemy RM2K3,
    turn_actor RM2K3,
    command_actor RM2K3,
});

record!(TroopPageCondition, {
    0x01 flags ALWAYS,
    0x02 switch_a_id,
    0x03 switch_b_id,
    0x04 variable_id,
    0x05 variable_value,
    0x06 turn_a,
    0x07 turn_b,
    0x08 fatigue_min,
    0x09 fatigue_max,
    0x0A enemy_id,
    0x0B enemy_hp_min,
    0x0C enemy_hp_max,
    0x0D actor_id,
    0x0E actor_hp_min,
    0x0F actor_hp_max,
    0x10 turn_enemy_id RM2K3,
    0x11 turn_enemy_a RM2K3,
    0x12 turn_enemy_b RM2K3,
    0x13 turn_actor_id RM2K3,
    0x14 turn_actor_a RM2K3,
    0x15 turn_actor_b RM2K3,
    0x16 command_actor_id RM2K3,
    0x17 command_id RM2K3,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TroopPage {
    pub id: i32,
    pub condition: TroopPageCondition,
    pub event_commands: Vec<EventCommand>,
}

record!(TroopPage, id, {
    0x02 condition ALWAYS,
    0x0B event_commands SIZE ALWAYS,
    0x0C event_commands ALWAYS,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Troop {
    pub id: i32,
    pub name: String,
    pub members: Vec<TroopMember>,
    pub auto_alignment: bool,
    pub terrain_set: Vec<bool>,
    pub appear_randomly: bool,
    pub pages: Vec<TroopPage>,
}

record!(Troop, id, {
    0x01 name,
    0x02 members ALWAYS,
    0x03 auto_alignment RM2K3,
    0x04 terrain_set SIZE,
    0x05 terrain_set ALWAYS,
    0x06 appear_randomly RM2K3,
    0x0B pages ALWAYS,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Terrain {
    pub id: i32,
    pub name: String,
    pub damage: i32,
    pub encounter_rate: i32,
    pub background_name: String,
    pub boat_pass: bool,
    pub ship_pass: bool,
    pub airship_pass: bool,
    pub airship_land: bool,
    pub bush_depth: i32,
    pub footstep: Sound,
    pub on_damage_se: bool,
    pub background_type: i32,
    pub background_a_name: String,
    pub background_a_scrollh: bool,
    pub background_a_scrollv: bool,
    pub background_a_scrollh_speed: i32,
    pub background_a_scrollv_speed: i32,
    pub background_b: bool,
    pub background_b_name: String,
    pub background_b_scrollh: bool,
    pub background_b_scrollv: bool,
    pub background_b_scrollh_speed: i32,
    pub background_b_scrollv_speed: i32,
    /// Bitflag - RPG2003
    pub special_flags: TerrainFlags,
    pub special_back_party: i32,
    pub special_back_enemies: i32,
    pub special_lateral_party: i32,
    pub special_lateral_enemies: i32,
    pub grid_location: i32,
    pub grid_top_y: i32,
    pub grid_elongation: i32,
    pub grid_inclination: i32,
    /// If the terrain damage is a percentage
    pub easyrpg_damage_in_percent: bool,
    /// If the terrain damage can kill the actors
    pub easyrpg_damage_can_kill: bool,
}

impl Default for Terrain {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            damage: 0,
            encounter_rate: 100,
            background_name: String::new(),
            boat_pass: false,
            ship_pass: false,
            airship_pass: true,
            airship_land: true,
            bush_depth: 0,
            footstep: Sound::default(),
            on_damage_se: false,
            background_type: 0,
            background_a_name: String::new(),
            background_a_scrollh: false,
            background_a_scrollv: false,
            background_a_scrollh_speed: 0,
            background_a_scrollv_speed: 0,
            background_b: false,
            background_b_name: String::new(),
            background_b_scrollh: false,
            background_b_scrollv: false,
            background_b_scrollh_speed: 0,
            background_b_scrollv_speed: 0,
            special_flags: TerrainFlags::default(),
            special_back_party: 15,
            special_back_enemies: 10,
            special_lateral_party: 10,
            special_lateral_enemies: 5,
            grid_location: 0,
            grid_top_y: 120,
            grid_elongation: 392,
            grid_inclination: 16000,
            easyrpg_damage_in_percent: false,
            easyrpg_damage_can_kill: false,
        }
    }
}

impl Terrain {
    pub const BUSH_DEPTH_NORMAL: i32 = 0;
    pub const BUSH_DEPTH_THIRD: i32 = 1;
    pub const BUSH_DEPTH_HALF: i32 = 2;
    pub const BUSH_DEPTH_FULL: i32 = 3;
    pub const BG_ASSOCIATION_BACKGROUND: i32 = 0;
    pub const BG_ASSOCIATION_FRAME: i32 = 1;
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TerrainFlags {
    pub back_party: bool,
    pub back_enemies: bool,
    pub lateral_party: bool,
    pub lateral_enemies: bool,
}

flags!(TerrainFlags, "Terrain_Flags", {
    back_party RM2K3,
    back_enemies RM2K3,
    lateral_party RM2K3,
    lateral_enemies RM2K3,
});

record!(Terrain, id, {
    0x01 name,
    0x02 damage,
    0x03 encounter_rate,
    0x04 background_name,
    0x05 boat_pass,
    0x06 ship_pass,
    0x07 airship_pass,
    0x09 airship_land,
    0x0B bush_depth ALWAYS,
    0x0F footstep ALWAYS RM2K3,
    0x10 on_damage_se RM2K3,
    0x11 background_type RM2K3,
    0x15 background_a_name RM2K3,
    0x16 background_a_scrollh RM2K3,
    0x17 background_a_scrollv RM2K3,
    0x18 background_a_scrollh_speed RM2K3,
    0x19 background_a_scrollv_speed RM2K3,
    0x1E background_b RM2K3,
    0x1F background_b_name RM2K3,
    0x20 background_b_scrollh RM2K3,
    0x21 background_b_scrollv RM2K3,
    0x22 background_b_scrollh_speed RM2K3,
    0x23 background_b_scrollv_speed RM2K3,
    0x28 special_flags RM2K3,
    0x29 special_back_party RM2K3,
    0x2A special_back_enemies RM2K3,
    0x2B special_lateral_party RM2K3,
    0x2C special_lateral_enemies RM2K3,
    0x2D grid_location RM2K3,
    0x2E grid_top_y RM2K3,
    0x2F grid_elongation RM2K3,
    0x30 grid_inclination RM2K3,
    0xC8 easyrpg_damage_in_percent,
    0xC9 easyrpg_damage_can_kill,
});

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub id: i32,
    pub name: String,
    pub r#type: i32,
    pub color: i32,
    pub priority: i32,
    pub restriction: i32,
    pub a_rate: i32,
    pub b_rate: i32,
    pub c_rate: i32,
    pub d_rate: i32,
    pub e_rate: i32,
    pub hold_turn: i32,
    pub auto_release_prob: i32,
    pub release_by_damage: i32,
    pub affect_type: i32,
    pub affect_attack: bool,
    pub affect_defense: bool,
    pub affect_spirit: bool,
    pub affect_agility: bool,
    pub reduce_hit_ratio: i32,
    pub avoid_attacks: bool,
    pub reflect_magic: bool,
    pub cursed: bool,
    pub battler_animation_id: i32,
    pub restrict_skill: bool,
    pub restrict_skill_level: i32,
    pub restrict_magic: bool,
    pub restrict_magic_level: i32,
    pub hp_change_type: i32,
    pub sp_change_type: i32,
    pub message_actor: String,
    pub message_enemy: String,
    pub message_already: String,
    pub message_affected: String,
    pub message_recovery: String,
    pub hp_change_max: i32,
    pub hp_change_val: i32,
    pub hp_change_map_steps: i32,
    pub hp_change_map_val: i32,
    pub sp_change_max: i32,
    pub sp_change_val: i32,
    pub sp_change_map_steps: i32,
    pub sp_change_map_val: i32,
    /// States cleared on infliction by this state
    pub easyrpg_immune_states: Vec<bool>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            r#type: 0,
            color: 6,
            priority: 50,
            restriction: 0,
            a_rate: 100,
            b_rate: 80,
            c_rate: 60,
            d_rate: 30,
            e_rate: 0,
            hold_turn: 0,
            auto_release_prob: 0,
            release_by_damage: 0,
            affect_type: 0,
            affect_attack: false,
            affect_defense: false,
            affect_spirit: false,
            affect_agility: false,
            reduce_hit_ratio: 100,
            avoid_attacks: false,
            reflect_magic: false,
            cursed: false,
            battler_animation_id: 6,
            restrict_skill: false,
            restrict_skill_level: 0,
            restrict_magic: false,
            restrict_magic_level: 0,
            hp_change_type: 0,
            sp_change_type: 0,
            message_actor: String::new(),
            message_enemy: String::new(),
            message_already: String::new(),
            message_affected: String::new(),
            message_recovery: String::new(),
            hp_change_max: 0,
            hp_change_val: 0,
            hp_change_map_steps: 0,
            hp_change_map_val: 0,
            sp_change_max: 0,
            sp_change_val: 0,
            sp_change_map_steps: 0,
            sp_change_map_val: 0,
            easyrpg_immune_states: Vec::new(),
        }
    }
}

impl State {
    /// The ID of the special death state
    pub const DEATH_ID: i32 = 1;
    pub const PERSISTENCE_ENDS: i32 = 0;
    pub const PERSISTENCE_PERSISTS: i32 = 1;
    pub const RESTRICTION_NORMAL: i32 = 0;
    pub const RESTRICTION_DO_NOTHING: i32 = 1;
    pub const RESTRICTION_ATTACK_ENEMY: i32 = 2;
    pub const RESTRICTION_ATTACK_ALLY: i32 = 3;
    pub const AFFECT_TYPE_HALF: i32 = 0;
    pub const AFFECT_TYPE_DOUBLE: i32 = 1;
    pub const AFFECT_TYPE_NOTHING: i32 = 2;
    pub const CHANGE_TYPE_LOSE: i32 = 0;
    pub const CHANGE_TYPE_GAIN: i32 = 1;
    pub const CHANGE_TYPE_NOTHING: i32 = 2;
}

record!(State, id, {
    0x01 name,
    0x02 r#type ALWAYS,
    0x03 color,
    0x04 priority,
    0x05 restriction ALWAYS,
    0x0B a_rate,
    0x0C b_rate,
    0x0D c_rate,
    0x0E d_rate,
    0x0F e_rate,
    0x15 hold_turn,
    0x16 auto_release_prob,
    0x17 release_by_damage,
    0x1E affect_type RM2K3,
    0x1F affect_attack,
    0x20 affect_defense,
    0x21 affect_spirit,
    0x22 affect_agility,
    0x23 reduce_hit_ratio,
    0x24 avoid_attacks RM2K3,
    0x25 reflect_magic RM2K3,
    0x26 cursed RM2K3,
    0x27 battler_animation_id RM2K3,
    0x29 restrict_skill,
    0x2A restrict_skill_level,
    0x2B restrict_magic,
    0x2C restrict_magic_level,
    0x2D hp_change_type,
    0x2E sp_change_type,
    0x33 message_actor,
    0x34 message_enemy,
    0x35 message_already,
    0x36 message_affected,
    0x37 message_recovery,
    0x3D hp_change_max,
    0x3E hp_change_val,
    0x3F hp_change_map_steps,
    0x40 hp_change_map_val,
    0x41 sp_change_max,
    0x42 sp_change_val,
    0x43 sp_change_map_steps,
    0x44 sp_change_map_val,
    0xC8 easyrpg_immune_states SIZE,
    0xC9 easyrpg_immune_states,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Terms {
    pub encounter: String,
    pub special_combat: String,
    pub escape_success: String,
    pub escape_failure: String,
    pub victory: String,
    pub defeat: String,
    pub exp_received: String,
    pub gold_recieved_a: String,
    pub gold_recieved_b: String,
    pub item_recieved: String,
    pub attacking: String,
    pub enemy_critical: String,
    pub actor_critical: String,
    pub defending: String,
    pub observing: String,
    pub focus: String,
    pub autodestruction: String,
    pub enemy_escape: String,
    pub enemy_transform: String,
    pub enemy_damaged: String,
    pub enemy_undamaged: String,
    pub actor_damaged: String,
    pub actor_undamaged: String,
    pub skill_failure_a: String,
    pub skill_failure_b: String,
    pub skill_failure_c: String,
    pub dodge: String,
    pub use_item: String,
    pub hp_recovery: String,
    pub parameter_increase: String,
    pub parameter_decrease: String,
    pub enemy_hp_absorbed: String,
    pub actor_hp_absorbed: String,
    pub resistance_increase: String,
    pub resistance_decrease: String,
    pub level_up: String,
    pub skill_learned: String,
    pub battle_start: String,
    pub miss: String,
    pub shop_greeting1: String,
    pub shop_regreeting1: String,
    pub shop_buy1: String,
    pub shop_sell1: String,
    pub shop_leave1: String,
    pub shop_buy_select1: String,
    pub shop_buy_number1: String,
    pub shop_purchased1: String,
    pub shop_sell_select1: String,
    pub shop_sell_number1: String,
    pub shop_sold1: String,
    pub shop_greeting2: String,
    pub shop_regreeting2: String,
    pub shop_buy2: String,
    pub shop_sell2: String,
    pub shop_leave2: String,
    pub shop_buy_select2: String,
    pub shop_buy_number2: String,
    pub shop_purchased2: String,
    pub shop_sell_select2: String,
    pub shop_sell_number2: String,
    pub shop_sold2: String,
    pub shop_greeting3: String,
    pub shop_regreeting3: String,
    pub shop_buy3: String,
    pub shop_sell3: String,
    pub shop_leave3: String,
    pub shop_buy_select3: String,
    pub shop_buy_number3: String,
    pub shop_purchased3: String,
    pub shop_sell_select3: String,
    pub shop_sell_number3: String,
    pub shop_sold3: String,
    pub inn_a_greeting_1: String,
    pub inn_a_greeting_2: String,
    pub inn_a_greeting_3: String,
    pub inn_a_accept: String,
    pub inn_a_cancel: String,
    pub inn_b_greeting_1: String,
    pub inn_b_greeting_2: String,
    pub inn_b_greeting_3: String,
    pub inn_b_accept: String,
    pub inn_b_cancel: String,
    pub possessed_items: String,
    pub equipped_items: String,
    pub gold: String,
    pub battle_fight: String,
    pub battle_auto: String,
    pub battle_escape: String,
    pub command_attack: String,
    pub command_defend: String,
    pub command_item: String,
    pub command_skill: String,
    pub menu_equipment: String,
    pub menu_save: String,
    pub menu_quit: String,
    pub new_game: String,
    pub load_game: String,
    pub exit_game: String,
    pub status: String,
    pub row: String,
    pub order: String,
    pub wait_on: String,
    pub wait_off: String,
    pub level: String,
    pub health_points: String,
    pub spirit_points: String,
    pub normal_status: String,
    /// String - char x 2?
    pub exp_short: String,
    /// String - char x 2?
    pub lvl_short: String,
    /// String - char x 2?
    pub hp_short: String,
    /// String - char x 2?
    pub sp_short: String,
    pub sp_cost: String,
    pub attack: String,
    pub defense: String,
    pub spirit: String,
    pub agility: String,
    pub weapon: String,
    pub shield: String,
    pub armor: String,
    pub helmet: String,
    pub accessory: String,
    pub save_game_message: String,
    pub load_game_message: String,
    pub file: String,
    pub exit_game_message: String,
    pub yes: String,
    pub no: String,
    /// Part 1 of item received message (item_received is part 2)
    pub maniac_item_received_a: String,
    /// Part 1 of level up message
    pub maniac_level_up_a: String,
    /// Part 3 of level up message (level_up is part 2)
    pub maniac_level_up_b: String,
    /// Part 4 of level up message
    pub maniac_level_up_c: String,
    /// Part 1 of exp message (exp_received is part 2)
    pub maniac_exp_received_a: String,
    /// Part 1 of skill learning message (skill_learned is part 2)
    pub maniac_skill_learned_a: String,
    /// Item number separator
    pub easyrpg_item_number_separator: String,
    /// Skill cost separator
    pub easyrpg_skill_cost_separator: String,
    /// Equipment window arrow
    pub easyrpg_equipment_arrow: String,
    /// Status scene Name
    pub easyrpg_status_scene_name: String,
    /// Status scene Class
    pub easyrpg_status_scene_class: String,
    /// Status scene Title
    pub easyrpg_status_scene_title: String,
    /// Status scene Condition
    pub easyrpg_status_scene_condition: String,
    /// Status scene Front
    pub easyrpg_status_scene_front: String,
    /// Status scene Back
    pub easyrpg_status_scene_back: String,
    /// Order scene Confirm
    pub easyrpg_order_scene_confirm: String,
    /// Order scene Redo
    pub easyrpg_order_scene_redo: String,
    /// RPG Maker 2003 battle monster Double attack notification
    pub easyrpg_battle2k3_double_attack: String,
    /// RPG Maker 2003 battle monster Defend notification
    pub easyrpg_battle2k3_defend: String,
    /// RPG Maker 2003 battle monster Observe notification
    pub easyrpg_battle2k3_observe: String,
    /// RPG Maker 2003 battle monster Charge notification
    pub easyrpg_battle2k3_charge: String,
    /// RPG Maker 2003 battle monster Self-Destruct notification
    pub easyrpg_battle2k3_selfdestruct: String,
    /// RPG Maker 2003 battle monster Escape notification
    pub easyrpg_battle2k3_escape: String,
    /// Message for back and pincer attack
    pub easyrpg_battle2k3_special_combat_back: String,
    /// RPG Maker 2003 battle general skill start notification
    pub easyrpg_battle2k3_skill: String,
    /// RPG Maker 2003 battle general item start notification
    pub easyrpg_battle2k3_item: String,
}

impl Default for Terms {
    fn default() -> Self {
        Self {
            encounter: String::new(),
            special_combat: String::new(),
            escape_success: String::new(),
            escape_failure: String::new(),
            victory: String::new(),
            defeat: String::new(),
            exp_received: String::new(),
            gold_recieved_a: String::new(),
            gold_recieved_b: String::new(),
            item_recieved: String::new(),
            attacking: String::new(),
            enemy_critical: String::new(),
            actor_critical: String::new(),
            defending: String::new(),
            observing: String::new(),
            focus: String::new(),
            autodestruction: String::new(),
            enemy_escape: String::new(),
            enemy_transform: String::new(),
            enemy_damaged: String::new(),
            enemy_undamaged: String::new(),
            actor_damaged: String::new(),
            actor_undamaged: String::new(),
            skill_failure_a: String::new(),
            skill_failure_b: String::new(),
            skill_failure_c: String::new(),
            dodge: String::new(),
            use_item: String::new(),
            hp_recovery: String::new(),
            parameter_increase: String::new(),
            parameter_decrease: String::new(),
            enemy_hp_absorbed: String::new(),
            actor_hp_absorbed: String::new(),
            resistance_increase: String::new(),
            resistance_decrease: String::new(),
            level_up: String::new(),
            skill_learned: String::new(),
            battle_start: String::new(),
            miss: String::new(),
            shop_greeting1: String::new(),
            shop_regreeting1: String::new(),
            shop_buy1: String::new(),
            shop_sell1: String::new(),
            shop_leave1: String::new(),
            shop_buy_select1: String::new(),
            shop_buy_number1: String::new(),
            shop_purchased1: String::new(),
            shop_sell_select1: String::new(),
            shop_sell_number1: String::new(),
            shop_sold1: String::new(),
            shop_greeting2: String::new(),
            shop_regreeting2: String::new(),
            shop_buy2: String::new(),
            shop_sell2: String::new(),
            shop_leave2: String::new(),
            shop_buy_select2: String::new(),
            shop_buy_number2: String::new(),
            shop_purchased2: String::new(),
            shop_sell_select2: String::new(),
            shop_sell_number2: String::new(),
            shop_sold2: String::new(),
            shop_greeting3: String::new(),
            shop_regreeting3: String::new(),
            shop_buy3: String::new(),
            shop_sell3: String::new(),
            shop_leave3: String::new(),
            shop_buy_select3: String::new(),
            shop_buy_number3: String::new(),
            shop_purchased3: String::new(),
            shop_sell_select3: String::new(),
            shop_sell_number3: String::new(),
            shop_sold3: String::new(),
            inn_a_greeting_1: String::new(),
            inn_a_greeting_2: String::new(),
            inn_a_greeting_3: String::new(),
            inn_a_accept: String::new(),
            inn_a_cancel: String::new(),
            inn_b_greeting_1: String::new(),
            inn_b_greeting_2: String::new(),
            inn_b_greeting_3: String::new(),
            inn_b_accept: String::new(),
            inn_b_cancel: String::new(),
            possessed_items: String::new(),
            equipped_items: String::new(),
            gold: String::new(),
            battle_fight: String::new(),
            battle_auto: String::new(),
            battle_escape: String::new(),
            command_attack: String::new(),
            command_defend: String::new(),
            command_item: String::new(),
            command_skill: String::new(),
            menu_equipment: String::new(),
            menu_save: String::new(),
            menu_quit: String::new(),
            new_game: String::new(),
            load_game: String::new(),
            exit_game: String::new(),
            status: String::new(),
            row: String::new(),
            order: String::new(),
            wait_on: String::new(),
            wait_off: String::new(),
            level: String::new(),
            health_points: String::new(),
            spirit_points: String::new(),
            normal_status: String::new(),
            exp_short: String::new(),
            lvl_short: String::new(),
            hp_short: String::new(),
            sp_short: String::new(),
            sp_cost: String::new(),
            attack: String::new(),
            defense: String::new(),
            spirit: String::new(),
            agility: String::new(),
            weapon: String::new(),
            shield: String::new(),
            armor: String::new(),
            helmet: String::new(),
            accessory: String::new(),
            save_game_message: String::new(),
            load_game_message: String::new(),
            file: String::new(),
            exit_game_message: String::new(),
            yes: String::new(),
            no: String::new(),
            maniac_item_received_a: String::new(),
            maniac_level_up_a: String::new(),
            maniac_level_up_b: String::new(),
            maniac_level_up_c: String::new(),
            maniac_exp_received_a: String::new(),
            maniac_skill_learned_a: String::new(),
            easyrpg_item_number_separator: Self::DEFAULT_TERM.to_owned(),
            easyrpg_skill_cost_separator: Self::DEFAULT_TERM.to_owned(),
            easyrpg_equipment_arrow: Self::DEFAULT_TERM.to_owned(),
            easyrpg_status_scene_name: Self::DEFAULT_TERM.to_owned(),
            easyrpg_status_scene_class: Self::DEFAULT_TERM.to_owned(),
            easyrpg_status_scene_title: Self::DEFAULT_TERM.to_owned(),
            easyrpg_status_scene_condition: Self::DEFAULT_TERM.to_owned(),
            easyrpg_status_scene_front: Self::DEFAULT_TERM.to_owned(),
            easyrpg_status_scene_back: Self::DEFAULT_TERM.to_owned(),
            easyrpg_order_scene_confirm: Self::DEFAULT_TERM.to_owned(),
            easyrpg_order_scene_redo: Self::DEFAULT_TERM.to_owned(),
            easyrpg_battle2k3_double_attack: Self::DEFAULT_TERM.to_owned(),
            easyrpg_battle2k3_defend: Self::DEFAULT_TERM.to_owned(),
            easyrpg_battle2k3_observe: Self::DEFAULT_TERM.to_owned(),
            easyrpg_battle2k3_charge: Self::DEFAULT_TERM.to_owned(),
            easyrpg_battle2k3_selfdestruct: Self::DEFAULT_TERM.to_owned(),
            easyrpg_battle2k3_escape: Self::DEFAULT_TERM.to_owned(),
            easyrpg_battle2k3_special_combat_back: String::new(),
            easyrpg_battle2k3_skill: Self::DEFAULT_TERM.to_owned(),
            easyrpg_battle2k3_item: Self::DEFAULT_TERM.to_owned(),
        }
    }
}

impl Terms {
    /// Sentinel name used to denote that the default hardcoded term should be used.
    pub const DEFAULT_TERM: &str = "default_term";
}

record!(Terms, {
    0x01 encounter ALWAYS_IN_2K,
    0x02 special_combat ALWAYS,
    0x03 escape_success ALWAYS_IN_2K,
    0x04 escape_failure ALWAYS,
    0x05 victory ALWAYS,
    0x06 defeat ALWAYS,
    0x07 exp_received ALWAYS,
    0x08 gold_recieved_a ALWAYS,
    0x09 gold_recieved_b ALWAYS,
    0x0A item_recieved ALWAYS,
    0x0B attacking ALWAYS,
    0x0C enemy_critical ALWAYS,
    0x0D actor_critical ALWAYS,
    0x0E defending ALWAYS,
    0x0F observing ALWAYS,
    0x10 focus ALWAYS,
    0x11 autodestruction ALWAYS,
    0x12 enemy_escape ALWAYS,
    0x13 enemy_transform ALWAYS,
    0x14 enemy_damaged ALWAYS,
    0x15 enemy_undamaged ALWAYS,
    0x16 actor_damaged ALWAYS,
    0x17 actor_undamaged ALWAYS,
    0x18 skill_failure_a ALWAYS,
    0x19 skill_failure_b ALWAYS,
    0x1A skill_failure_c ALWAYS,
    0x1B dodge ALWAYS,
    0x1C use_item ALWAYS,
    0x1D hp_recovery ALWAYS,
    0x1E parameter_increase ALWAYS,
    0x1F parameter_decrease ALWAYS,
    0x20 enemy_hp_absorbed ALWAYS,
    0x21 actor_hp_absorbed ALWAYS,
    0x22 resistance_increase ALWAYS,
    0x23 resistance_decrease ALWAYS,
    0x24 level_up ALWAYS,
    0x25 skill_learned ALWAYS,
    0x26 battle_start ALWAYS RM2K3,
    0x27 miss ALWAYS RM2K3,
    0x29 shop_greeting1 ALWAYS,
    0x2A shop_regreeting1 ALWAYS,
    0x2B shop_buy1 ALWAYS,
    0x2C shop_sell1 ALWAYS,
    0x2D shop_leave1 ALWAYS,
    0x2E shop_buy_select1 ALWAYS,
    0x2F shop_buy_number1 ALWAYS,
    0x30 shop_purchased1 ALWAYS,
    0x31 shop_sell_select1 ALWAYS,
    0x32 shop_sell_number1 ALWAYS,
    0x33 shop_sold1 ALWAYS,
    0x36 shop_greeting2 ALWAYS,
    0x37 shop_regreeting2 ALWAYS,
    0x38 shop_buy2 ALWAYS,
    0x39 shop_sell2 ALWAYS,
    0x3A shop_leave2 ALWAYS,
    0x3B shop_buy_select2 ALWAYS,
    0x3C shop_buy_number2 ALWAYS,
    0x3D shop_purchased2 ALWAYS,
    0x3E shop_sell_select2 ALWAYS,
    0x3F shop_sell_number2 ALWAYS,
    0x40 shop_sold2 ALWAYS,
    0x43 shop_greeting3 ALWAYS,
    0x44 shop_regreeting3 ALWAYS,
    0x45 shop_buy3 ALWAYS,
    0x46 shop_sell3 ALWAYS,
    0x47 shop_leave3 ALWAYS,
    0x48 shop_buy_select3 ALWAYS,
    0x49 shop_buy_number3 ALWAYS,
    0x4A shop_purchased3 ALWAYS,
    0x4B shop_sell_select3 ALWAYS,
    0x4C shop_sell_number3 ALWAYS,
    0x4D shop_sold3 ALWAYS,
    0x50 inn_a_greeting_1 ALWAYS,
    0x51 inn_a_greeting_2 ALWAYS,
    0x52 inn_a_greeting_3 ALWAYS,
    0x53 inn_a_accept ALWAYS,
    0x54 inn_a_cancel ALWAYS,
    0x55 inn_b_greeting_1 ALWAYS,
    0x56 inn_b_greeting_2 ALWAYS,
    0x57 inn_b_greeting_3 ALWAYS,
    0x58 inn_b_accept ALWAYS,
    0x59 inn_b_cancel ALWAYS,
    0x5C possessed_items ALWAYS,
    0x5D equipped_items ALWAYS,
    0x5F gold ALWAYS,
    0x65 battle_fight ALWAYS,
    0x66 battle_auto ALWAYS,
    0x67 battle_escape ALWAYS,
    0x68 command_attack ALWAYS,
    0x69 command_defend ALWAYS,
    0x6A command_item ALWAYS,
    0x6B command_skill ALWAYS,
    0x6C menu_equipment ALWAYS,
    0x6E menu_save ALWAYS,
    0x70 menu_quit ALWAYS,
    0x72 new_game ALWAYS,
    0x73 load_game ALWAYS,
    0x75 exit_game ALWAYS,
    0x76 status ALWAYS RM2K3,
    0x77 row ALWAYS RM2K3,
    0x78 order ALWAYS RM2K3,
    0x79 wait_on ALWAYS RM2K3,
    0x7A wait_off ALWAYS RM2K3,
    0x7B level ALWAYS,
    0x7C health_points ALWAYS,
    0x7D spirit_points ALWAYS,
    0x7E normal_status ALWAYS,
    0x7F exp_short ALWAYS,
    0x80 lvl_short ALWAYS,
    0x81 hp_short ALWAYS,
    0x82 sp_short ALWAYS,
    0x83 sp_cost ALWAYS,
    0x84 attack ALWAYS,
    0x85 defense ALWAYS,
    0x86 spirit ALWAYS,
    0x87 agility ALWAYS,
    0x88 weapon ALWAYS,
    0x89 shield ALWAYS,
    0x8A armor ALWAYS,
    0x8B helmet ALWAYS,
    0x8C accessory ALWAYS,
    0x92 save_game_message ALWAYS,
    0x93 load_game_message ALWAYS,
    0x94 file ALWAYS,
    0x97 exit_game_message ALWAYS,
    0x98 yes ALWAYS,
    0x99 no ALWAYS,
    0xA1 maniac_item_received_a,
    0xA2 maniac_level_up_a,
    0xA3 maniac_level_up_b,
    0xA4 maniac_level_up_c,
    0xA5 maniac_exp_received_a,
    0xA6 maniac_skill_learned_a,
    0xC8 easyrpg_item_number_separator,
    0xC9 easyrpg_skill_cost_separator,
    0xCA easyrpg_equipment_arrow,
    0xCB easyrpg_status_scene_name RM2K3,
    0xCC easyrpg_status_scene_class RM2K3,
    0xCD easyrpg_status_scene_title RM2K3,
    0xCE easyrpg_status_scene_condition RM2K3,
    0xCF easyrpg_status_scene_front RM2K3,
    0xD0 easyrpg_status_scene_back RM2K3,
    0xD1 easyrpg_order_scene_confirm RM2K3,
    0xD2 easyrpg_order_scene_redo RM2K3,
    0xD3 easyrpg_battle2k3_double_attack RM2K3,
    0xD4 easyrpg_battle2k3_defend RM2K3,
    0xD5 easyrpg_battle2k3_observe RM2K3,
    0xD6 easyrpg_battle2k3_charge RM2K3,
    0xD7 easyrpg_battle2k3_selfdestruct RM2K3,
    0xD8 easyrpg_battle2k3_escape RM2K3,
    0xD9 easyrpg_battle2k3_special_combat_back RM2K3,
    0xDA easyrpg_battle2k3_skill RM2K3,
    0xDB easyrpg_battle2k3_item RM2K3,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Music {
    pub name: String,
    pub fadein: i32,
    pub volume: i32,
    pub tempo: i32,
    pub balance: i32,
}

impl Default for Music {
    fn default() -> Self {
        Self {
            name: "(OFF)".to_owned(),
            fadein: 0,
            volume: 100,
            tempo: 100,
            balance: 50,
        }
    }
}

record!(Music, {
    0x01 name IN_PLACE ALWAYS,
    0x02 fadein,
    0x03 volume,
    0x04 tempo,
    0x05 balance,
});

#[derive(Clone, Debug, PartialEq)]
pub struct TestBattler {
    pub id: i32,
    pub actor_id: i32,
    pub level: i32,
    pub weapon_id: i32,
    pub shield_id: i32,
    pub armor_id: i32,
    pub helmet_id: i32,
    pub accessory_id: i32,
}

impl Default for TestBattler {
    fn default() -> Self {
        Self {
            id: 0,
            actor_id: 1,
            level: 1,
            weapon_id: 0,
            shield_id: 0,
            armor_id: 0,
            helmet_id: 0,
            accessory_id: 0,
        }
    }
}

record!(TestBattler, id, {
    0x01 actor_id,
    0x02 level,
    0x0B weapon_id,
    0x0C shield_id,
    0x0D armor_id,
    0x0E helmet_id,
    0x0F accessory_id,
});

#[derive(Clone, Debug, PartialEq)]
pub struct System {
    pub ldb_id: i32,
    pub boat_name: String,
    pub ship_name: String,
    pub airship_name: String,
    pub boat_index: i32,
    pub ship_index: i32,
    pub airship_index: i32,
    pub title_name: String,
    pub gameover_name: String,
    pub system_name: String,
    pub system2_name: String,
    pub party: Vec<i16>,
    pub menu_commands: Vec<i16>,
    pub title_music: Music,
    pub battle_music: Music,
    pub battle_end_music: Music,
    pub inn_music: Music,
    pub boat_music: Music,
    pub ship_music: Music,
    pub airship_music: Music,
    pub gameover_music: Music,
    pub cursor_se: Sound,
    pub decision_se: Sound,
    pub cancel_se: Sound,
    pub buzzer_se: Sound,
    pub battle_se: Sound,
    pub escape_se: Sound,
    pub enemy_attack_se: Sound,
    pub enemy_damaged_se: Sound,
    pub actor_damaged_se: Sound,
    pub dodge_se: Sound,
    pub enemy_death_se: Sound,
    pub item_se: Sound,
    pub transition_out: i32,
    pub transition_in: i32,
    pub battle_start_fadeout: i32,
    pub battle_start_fadein: i32,
    pub battle_end_fadeout: i32,
    pub battle_end_fadein: i32,
    pub message_stretch: i32,
    pub font_id: i32,
    pub selected_condition: i32,
    pub selected_hero: i32,
    pub battletest_background: String,
    pub battletest_data: Vec<TestBattler>,
    pub save_count: i32,
    pub battletest_terrain: i32,
    pub battletest_formation: i32,
    pub battletest_condition: i32,
    /// Integer RPG2003 - Whether equipment usage is by Actor or by Class. This is a global setting in RM2k3!
    pub equipment_setting: i32,
    /// Integer RPG2003 (EDITOR ONLY) - Double click on Terrain in Troops changes this setting and 0x54. Affects only the RM2k3 editor.
    pub battletest_alt_terrain: i32,
    pub show_frame: bool,
    pub frame_name: String,
    pub invert_animations: bool,
    /// When false the title is skipped and the game starts directly. In TestPlay mode skips directly to the Load scene. Added in RPG Maker 2003 v1.11
    pub show_title: bool,
    /// Which EXP formula to use: 0=Default 1=2k 2=2k3
    pub easyrpg_alternative_exp: i32,
    /// Available battle options where 0=Battle 1=AutoBattle 2=Escape 3=Win 4=Lose
    pub easyrpg_battle_options: Vec<i16>,
    /// Absolute maximum HP value actors can have
    pub easyrpg_max_actor_hp: i32,
    /// Absolute maximum HP value enemies can have
    pub easyrpg_max_enemy_hp: i32,
    /// How much damage can an attack inflict at most
    pub easyrpg_max_damage: i32,
    /// Absolute maximum EXP value actors can have
    pub easyrpg_max_exp: i32,
    /// Absolute maximum level actors can reach
    pub easyrpg_max_level: i32,
    /// How many savegame slots should be shown in the savegame scene
    pub easyrpg_max_savefiles: i32,
    /// How many items of a kind the player can carry. Can be overridden per item with the easyrpg_max_count setting of an item
    pub easyrpg_max_item_count: i32,
    /// Minimum value a variable can have
    pub easyrpg_variable_min_value: i32,
    /// Maximum value a variable can have
    pub easyrpg_variable_max_value: i32,
    /// Absolute maximum SP value actors can have
    pub easyrpg_max_actor_sp: i32,
    /// Absolute maximum SP value enemies can have
    pub easyrpg_max_enemy_sp: i32,
    /// Absolute maximum value a base stat can have
    pub easyrpg_max_stat_base_value: i32,
    /// Absolute maximum value a battle stat can have
    pub easyrpg_max_stat_battle_value: i32,
    /// If the RPG Maker 2000 battle system should be used in RPG Maker 2003 games
    pub easyrpg_use_rpg2k_battle_system: bool,
    /// If RPG Maker 2000 battles in RPG Maker 2003 games should use the RPG2kE strings
    pub easyrpg_battle_use_rpg2ke_strings: bool,
    /// If the RPG Maker 2000 battle commands should be used in RPG Maker 2003 games
    pub easyrpg_use_rpg2k_battle_commands: bool,
    /// System default actor AI with 0=RPG_RT 1=RPG_RT+ 2=ATTACK
    pub easyrpg_default_actorai: i32,
    /// System default enemy AI with 0=RPG_RT 1=RPG_RT+
    pub easyrpg_default_enemyai: i32,
}

impl Default for System {
    fn default() -> Self {
        Self {
            ldb_id: 2000,
            boat_name: String::new(),
            ship_name: String::new(),
            airship_name: String::new(),
            boat_index: 0,
            ship_index: 0,
            airship_index: 0,
            title_name: String::new(),
            gameover_name: String::new(),
            system_name: String::new(),
            system2_name: String::new(),
            party: vec![1],
            menu_commands: vec![1],
            title_music: Music::default(),
            battle_music: Music::default(),
            battle_end_music: Music::default(),
            inn_music: Music::default(),
            boat_music: Music::default(),
            ship_music: Music::default(),
            airship_music: Music::default(),
            gameover_music: Music::default(),
            cursor_se: Sound::default(),
            decision_se: Sound::default(),
            cancel_se: Sound::default(),
            buzzer_se: Sound::default(),
            battle_se: Sound::default(),
            escape_se: Sound::default(),
            enemy_attack_se: Sound::default(),
            enemy_damaged_se: Sound::default(),
            actor_damaged_se: Sound::default(),
            dodge_se: Sound::default(),
            enemy_death_se: Sound::default(),
            item_se: Sound::default(),
            transition_out: 0,
            transition_in: 0,
            battle_start_fadeout: 0,
            battle_start_fadein: 0,
            battle_end_fadeout: 0,
            battle_end_fadein: 0,
            message_stretch: 0,
            font_id: 0,
            selected_condition: 1,
            selected_hero: 1,
            battletest_background: String::new(),
            battletest_data: Vec::new(),
            save_count: 0,
            battletest_terrain: 1,
            battletest_formation: 0,
            battletest_condition: 0,
            equipment_setting: 0,
            battletest_alt_terrain: 0,
            show_frame: false,
            frame_name: String::new(),
            invert_animations: false,
            show_title: true,
            easyrpg_alternative_exp: 0,
            easyrpg_battle_options: vec![0, 1, 2],
            easyrpg_max_actor_hp: -1,
            easyrpg_max_enemy_hp: -1,
            easyrpg_max_damage: -1,
            easyrpg_max_exp: -1,
            easyrpg_max_level: -1,
            easyrpg_max_savefiles: 15,
            easyrpg_max_item_count: -1,
            easyrpg_variable_min_value: 0,
            easyrpg_variable_max_value: 0,
            easyrpg_max_actor_sp: -1,
            easyrpg_max_enemy_sp: -1,
            easyrpg_max_stat_base_value: -1,
            easyrpg_max_stat_battle_value: -1,
            easyrpg_use_rpg2k_battle_system: false,
            easyrpg_battle_use_rpg2ke_strings: false,
            easyrpg_use_rpg2k_battle_commands: false,
            easyrpg_default_actorai: -1,
            easyrpg_default_enemyai: -1,
        }
    }
}

impl System {
    pub const FADE_OUT_DEFAULT: i32 = 0;
    pub const FADE_OUT_FADE_OUT: i32 = 1;
    pub const FADE_OUT_REMOVE_BLOCKS: i32 = 2;
    pub const FADE_OUT_WIPE_DOWNWARD: i32 = 3;
    pub const FADE_OUT_WIPE_UPWARD: i32 = 4;
    pub const FADE_OUT_VENETIAN_BLINDS: i32 = 5;
    pub const FADE_OUT_VERTICAL_BLINDS: i32 = 6;
    pub const FADE_OUT_HORIZONTAL_BLINDS: i32 = 7;
    pub const FADE_OUT_RECEDING_SQUARE: i32 = 8;
    pub const FADE_OUT_EXPANDING_SQUARE: i32 = 9;
    pub const FADE_OUT_SCREEN_MOVES_UP: i32 = 10;
    pub const FADE_OUT_SCREEN_MOVES_DOWN: i32 = 11;
    pub const FADE_OUT_SCREEN_MOVES_LEFT: i32 = 12;
    pub const FADE_OUT_SCREEN_MOVES_RIGHT: i32 = 13;
    pub const FADE_OUT_VERTICAL_DIV: i32 = 14;
    pub const FADE_OUT_HORIZONTAL_DIV: i32 = 15;
    pub const FADE_OUT_QUADRASECTION: i32 = 16;
    pub const FADE_OUT_ZOOM_IN: i32 = 17;
    pub const FADE_OUT_MOSAIC: i32 = 18;
    pub const FADE_OUT_WAVER_SCREEN: i32 = 19;
    pub const FADE_OUT_INSTANTANEOUS: i32 = 20;
    pub const FADE_OUT_NONE: i32 = 21;
    pub const FADE_IN_DEFAULT: i32 = 0;
    pub const FADE_IN_FADE_IN: i32 = 1;
    pub const FADE_IN_RECONSTITUTE_BLOCKS: i32 = 2;
    pub const FADE_IN_UNWIPE_DOWNWARD: i32 = 3;
    pub const FADE_IN_UNWIPE_UPWARD: i32 = 4;
    pub const FADE_IN_VENETIAN_BLINDS: i32 = 5;
    pub const FADE_IN_VERTICAL_BLINDS: i32 = 6;
    pub const FADE_IN_HORIZONTAL_BLINDS: i32 = 7;
    pub const FADE_IN_RECEDING_SQUARE: i32 = 8;
    pub const FADE_IN_EXPANDING_SQUARE: i32 = 9;
    pub const FADE_IN_SCREEN_MOVES_DOWN: i32 = 10;
    pub const FADE_IN_SCREEN_MOVES_UP: i32 = 11;
    pub const FADE_IN_SCREEN_MOVES_RIGHT: i32 = 12;
    pub const FADE_IN_SCREEN_MOVES_LEFT: i32 = 13;
    pub const FADE_IN_VERTICAL_UNIFY: i32 = 14;
    pub const FADE_IN_HORIZONTAL_UNIFY: i32 = 15;
    pub const FADE_IN_UNIFY_QUADRANTS: i32 = 16;
    pub const FADE_IN_ZOOM_OUT: i32 = 17;
    pub const FADE_IN_MOSAIC: i32 = 18;
    pub const FADE_IN_WAVER_SCREEN: i32 = 19;
    pub const FADE_IN_INSTANTANEOUS: i32 = 20;
    pub const FADE_IN_NONE: i32 = 21;
    pub const STRETCH_STRETCH: i32 = 0;
    pub const STRETCH_TILED: i32 = 1;
    pub const STRETCH_EASYRPG_NONE: i32 = 2;
    pub const FONT_GOTHIC: i32 = 0;
    pub const FONT_MINCHO: i32 = 1;
    pub const BATTLE_FORMATION_TERRAIN: i32 = 0;
    pub const BATTLE_FORMATION_LOOSE: i32 = 1;
    pub const BATTLE_FORMATION_TIGHT: i32 = 2;
    pub const BATTLE_CONDITION_NONE: i32 = 0;
    pub const BATTLE_CONDITION_INITIATIVE: i32 = 1;
    pub const BATTLE_CONDITION_BACK: i32 = 2;
    pub const BATTLE_CONDITION_SURROUND: i32 = 3;
    pub const BATTLE_CONDITION_PINCERS: i32 = 4;
    pub const EQUIPMENT_SETTING_ACTOR: i32 = 0;
    pub const EQUIPMENT_SETTING_CLASS: i32 = 1;
}

record!(System, {
    0x0A ldb_id,
    0x0B boat_name,
    0x0C ship_name,
    0x0D airship_name,
    0x0E boat_index,
    0x0F ship_index,
    0x10 airship_index,
    0x11 title_name,
    0x12 gameover_name,
    0x13 system_name,
    0x14 system2_name RM2K3,
    0x15 party COUNT,
    0x16 party ALWAYS,
    0x1A menu_commands COUNT RM2K3,
    0x1B menu_commands ALWAYS RM2K3,
    0x1F title_music ALWAYS,
    0x20 battle_music ALWAYS,
    0x21 battle_end_music ALWAYS,
    0x22 inn_music ALWAYS,
    0x23 boat_music ALWAYS,
    0x24 ship_music ALWAYS,
    0x25 airship_music ALWAYS,
    0x26 gameover_music ALWAYS,
    0x29 cursor_se ALWAYS,
    0x2A decision_se ALWAYS,
    0x2B cancel_se ALWAYS,
    0x2C buzzer_se ALWAYS,
    0x2D battle_se ALWAYS,
    0x2E escape_se ALWAYS,
    0x2F enemy_attack_se ALWAYS,
    0x30 enemy_damaged_se ALWAYS,
    0x31 actor_damaged_se ALWAYS,
    0x32 dodge_se ALWAYS,
    0x33 enemy_death_se ALWAYS,
    0x34 item_se ALWAYS,
    0x3D transition_out ALWAYS,
    0x3E transition_in ALWAYS,
    0x3F battle_start_fadeout ALWAYS,
    0x40 battle_start_fadein ALWAYS,
    0x41 battle_end_fadeout ALWAYS,
    0x42 battle_end_fadein ALWAYS,
    0x47 message_stretch,
    0x48 font_id,
    0x51 selected_condition,
    0x52 selected_hero ALWAYS,
    0x54 battletest_background,
    0x55 battletest_data ALWAYS,
    0x5B save_count,
    0x5E battletest_terrain,
    0x5F battletest_formation,
    0x60 battletest_condition,
    0x61 equipment_setting RM2K3,
    0x62 battletest_alt_terrain RM2K3,
    0x63 show_frame RM2K3,
    0x64 frame_name RM2K3,
    0x65 invert_animations RM2K3,
    0x6F show_title RM2K3,
    0xC8 easyrpg_alternative_exp,
    0xC9 easyrpg_battle_options,
    0xCA easyrpg_max_actor_hp,
    0xCB easyrpg_max_enemy_hp,
    0xCC easyrpg_max_damage,
    0xCD easyrpg_max_exp,
    0xCE easyrpg_max_level,
    0xCF easyrpg_max_savefiles,
    0xD0 easyrpg_max_item_count,
    0xD1 easyrpg_variable_min_value,
    0xD2 easyrpg_variable_max_value,
    0xD3 easyrpg_max_actor_sp,
    0xD4 easyrpg_max_enemy_sp,
    0xD5 easyrpg_max_stat_base_value,
    0xD6 easyrpg_max_stat_battle_value,
    0xD7 easyrpg_use_rpg2k_battle_system RM2K3,
    0xD8 easyrpg_battle_use_rpg2ke_strings RM2K3,
    0xD9 easyrpg_use_rpg2k_battle_commands RM2K3,
    0xDA easyrpg_default_actorai,
    0xDB easyrpg_default_enemyai,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Switch {
    pub id: i32,
    pub name: String,
}

record!(Switch, id, {
    0x01 name,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Variable {
    pub id: i32,
    pub name: String,
}

record!(Variable, id, {
    0x01 name,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Database {
    pub actors: Vec<Actor>,
    pub skills: Vec<Skill>,
    pub items: Vec<Item>,
    pub enemies: Vec<Enemy>,
    pub troops: Vec<Troop>,
    pub terrains: Vec<Terrain>,
    pub attributes: Vec<Attribute>,
    pub states: Vec<State>,
    pub animations: Vec<Animation>,
    pub chipsets: Vec<Chipset>,
    pub terms: Terms,
    pub system: System,
    pub switches: Vec<Switch>,
    pub variables: Vec<Variable>,
    pub commonevents: Vec<CommonEvent>,
    /// Indicates version of database. When 1 the database was converted to RPG Maker 2000 v1.61
    pub version: i32,
    pub battlecommands: BattleCommands,
    pub classes: Vec<Class>,
    pub battleranimations: Vec<BattlerAnimation>,
    pub maniac_string_variables: Vec<StringVariable>,
}

record!(Database, {
    0x0B actors ALWAYS,
    0x0C skills ALWAYS,
    0x0D items ALWAYS,
    0x0E enemies ALWAYS,
    0x0F troops ALWAYS,
    0x10 terrains ALWAYS,
    0x11 attributes ALWAYS,
    0x12 states ALWAYS,
    0x13 animations ALWAYS,
    0x14 chipsets ALWAYS,
    0x15 terms ALWAYS,
    0x16 system ALWAYS,
    0x17 switches ALWAYS,
    0x18 variables ALWAYS,
    0x19 commonevents ALWAYS,
    0x1A version VERSION,
    // commoneventD2: always without content, the field here is not used
    0x1B actors EMPTY ALWAYS RM2K3,
    // commoneventD3: always without content, the field here is not used
    0x1C actors EMPTY ALWAYS RM2K3,
    0x1D battlecommands ALWAYS RM2K3,
    0x1E classes ALWAYS RM2K3,
    // classD1: always without content, the field here is not used
    0x1F actors EMPTY ALWAYS RM2K3,
    0x20 battleranimations ALWAYS RM2K3,
    0x21 maniac_string_variables,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct StringVariable {
    pub id: i32,
    pub name: String,
}

record!(StringVariable, id, {
    0x01 name,
});

#[derive(Clone, Debug, PartialEq)]
pub struct EventPageCondition {
    /// Bitflag
    pub flags: EventPageConditionFlags,
    pub switch_a_id: i32,
    pub switch_b_id: i32,
    pub variable_id: i32,
    pub variable_value: i32,
    pub item_id: i32,
    pub actor_id: i32,
    pub timer_sec: i32,
    pub timer2_sec: i32,
    pub compare_operator: i32,
}

impl Default for EventPageCondition {
    fn default() -> Self {
        Self {
            flags: EventPageConditionFlags::default(),
            switch_a_id: 1,
            switch_b_id: 1,
            variable_id: 1,
            variable_value: 0,
            item_id: 1,
            actor_id: 1,
            timer_sec: 0,
            timer2_sec: 0,
            compare_operator: 1,
        }
    }
}

impl EventPageCondition {
    pub const COMPARISON_EQUAL: i32 = 0;
    pub const COMPARISON_GREATER_EQUAL: i32 = 1;
    pub const COMPARISON_LESS_EQUAL: i32 = 2;
    pub const COMPARISON_GREATER: i32 = 3;
    pub const COMPARISON_LESS: i32 = 4;
    pub const COMPARISON_NOT_EQUAL: i32 = 5;
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct EventPageConditionFlags {
    pub switch_a: bool,
    pub switch_b: bool,
    pub variable: bool,
    pub item: bool,
    pub actor: bool,
    pub timer: bool,
    pub timer2: bool,
}

flags!(EventPageConditionFlags, "EventPageCondition_Flags", {
    switch_a,
    switch_b,
    variable,
    item,
    actor,
    timer,
    timer2 RM2K3,
});

record!(EventPageCondition, {
    0x01 flags ALWAYS,
    0x02 switch_a_id,
    0x03 switch_b_id,
    0x04 variable_id,
    0x05 variable_value,
    0x06 item_id,
    0x07 actor_id ALWAYS,
    0x08 timer_sec,
    0x09 timer2_sec RM2K3,
    0x0A compare_operator RM2K3,
});

#[derive(Clone, Debug, PartialEq)]
pub struct MoveRoute {
    pub move_commands: Vec<MoveCommand>,
    pub repeat: bool,
    pub skippable: bool,
}

impl Default for MoveRoute {
    fn default() -> Self {
        Self {
            move_commands: Vec::new(),
            repeat: true,
            skippable: false,
        }
    }
}

record!(MoveRoute, {
    0x0B move_commands SIZE,
    0x0C move_commands ALWAYS,
    0x15 repeat,
    0x16 skippable,
});

#[derive(Clone, Debug, PartialEq)]
pub struct EventPage {
    pub id: i32,
    pub condition: EventPageCondition,
    pub character_name: String,
    pub character_index: i32,
    pub character_direction: i32,
    pub character_pattern: i32,
    pub translucent: bool,
    pub move_type: i32,
    pub move_frequency: i32,
    pub trigger: i32,
    pub layer: i32,
    pub overlap_forbidden: bool,
    pub animation_type: i32,
    pub move_speed: i32,
    pub move_route: MoveRoute,
    pub event_commands: Vec<EventCommand>,
}

impl Default for EventPage {
    fn default() -> Self {
        Self {
            id: 0,
            condition: EventPageCondition::default(),
            character_name: String::new(),
            character_index: 0,
            character_direction: 2,
            character_pattern: 1,
            translucent: false,
            move_type: 0,
            move_frequency: 3,
            trigger: 0,
            layer: 0,
            overlap_forbidden: false,
            animation_type: 0,
            move_speed: 3,
            move_route: MoveRoute::default(),
            event_commands: Vec::new(),
        }
    }
}

impl EventPage {
    pub const DIRECTION_UP: i32 = 0;
    pub const DIRECTION_RIGHT: i32 = 1;
    pub const DIRECTION_DOWN: i32 = 2;
    pub const DIRECTION_LEFT: i32 = 3;
    pub const FRAME_LEFT: i32 = 0;
    pub const FRAME_MIDDLE: i32 = 1;
    pub const FRAME_RIGHT: i32 = 2;
    pub const FRAME_MIDDLE2: i32 = 3;
    pub const MOVE_TYPE_STATIONARY: i32 = 0;
    pub const MOVE_TYPE_RANDOM: i32 = 1;
    pub const MOVE_TYPE_VERTICAL: i32 = 2;
    pub const MOVE_TYPE_HORIZONTAL: i32 = 3;
    pub const MOVE_TYPE_TOWARD: i32 = 4;
    pub const MOVE_TYPE_AWAY: i32 = 5;
    pub const MOVE_TYPE_CUSTOM: i32 = 6;
    pub const TRIGGER_ACTION: i32 = 0;
    pub const TRIGGER_TOUCHED: i32 = 1;
    pub const TRIGGER_COLLISION: i32 = 2;
    pub const TRIGGER_AUTO_START: i32 = 3;
    pub const TRIGGER_PARALLEL: i32 = 4;
    pub const LAYERS_BELOW: i32 = 0;
    pub const LAYERS_SAME: i32 = 1;
    pub const LAYERS_ABOVE: i32 = 2;
    pub const ANIM_TYPE_NON_CONTINUOUS: i32 = 0;
    pub const ANIM_TYPE_CONTINUOUS: i32 = 1;
    pub const ANIM_TYPE_FIXED_NON_CONTINUOUS: i32 = 2;
    pub const ANIM_TYPE_FIXED_CONTINUOUS: i32 = 3;
    pub const ANIM_TYPE_FIXED_GRAPHIC: i32 = 4;
    pub const ANIM_TYPE_SPIN: i32 = 5;
    pub const ANIM_TYPE_STEP_FRAME_FIX: i32 = 6;
    pub const MOVE_SPEED_EIGHTH: i32 = 1;
    pub const MOVE_SPEED_QUARTER: i32 = 2;
    pub const MOVE_SPEED_HALF: i32 = 3;
    pub const MOVE_SPEED_NORMAL: i32 = 4;
    pub const MOVE_SPEED_DOUBLE: i32 = 5;
    pub const MOVE_SPEED_FOURFOLD: i32 = 6;
    pub const MANIAC_EVENT_INFO_ACTION: i32 = 0;
    pub const MANIAC_EVENT_INFO_TOUCHED: i32 = 1;
    pub const MANIAC_EVENT_INFO_COLLISION: i32 = 2;
    pub const MANIAC_EVENT_INFO_AUTO_START: i32 = 3;
    pub const MANIAC_EVENT_INFO_PARALLEL: i32 = 4;
    pub const MANIAC_EVENT_INFO_CALLED: i32 = 5;
    pub const MANIAC_EVENT_INFO_BATTLE_START: i32 = 6;
    pub const MANIAC_EVENT_INFO_BATTLE_PARALLEL: i32 = 7;
    pub const MANIAC_EVENT_INFO_MAP_EVENT: i32 = 16;
    pub const MANIAC_EVENT_INFO_COMMON_EVENT: i32 = 32;
    pub const MANIAC_EVENT_INFO_BATTLE_EVENT: i32 = 64;
}

record!(EventPage, id, {
    0x02 condition ALWAYS,
    0x15 character_name,
    0x16 character_index,
    0x17 character_direction ALWAYS,
    0x18 character_pattern,
    0x19 translucent ALWAYS,
    0x1F move_type ALWAYS,
    0x20 move_frequency,
    0x21 trigger ALWAYS,
    0x22 layer ALWAYS,
    0x23 overlap_forbidden ALWAYS,
    0x24 animation_type ALWAYS,
    0x25 move_speed,
    0x29 move_route ALWAYS,
    0x33 event_commands SIZE ALWAYS,
    0x34 event_commands ALWAYS,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Event {
    pub id: i32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub pages: Vec<EventPage>,
}

record!(Event, id, {
    0x01 name,
    0x02 x,
    0x03 y,
    0x05 pages ALWAYS,
});

#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub chipset_id: i32,
    pub width: i32,
    pub height: i32,
    pub scroll_type: i32,
    pub parallax_flag: bool,
    pub parallax_name: String,
    pub parallax_loop_x: bool,
    pub parallax_loop_y: bool,
    pub parallax_auto_loop_x: bool,
    pub parallax_sx: i32,
    pub parallax_auto_loop_y: bool,
    pub parallax_sy: i32,
    pub generator_flag: bool,
    pub generator_mode: i32,
    pub top_level: bool,
    pub generator_tiles: i32,
    pub generator_width: i32,
    pub generator_height: i32,
    pub generator_surround: bool,
    pub generator_upper_wall: bool,
    pub generator_floor_b: bool,
    pub generator_floor_c: bool,
    pub generator_extra_b: bool,
    pub generator_extra_c: bool,
    /// Uint32 x 9 RPG2003
    pub generator_x: Vec<u32>,
    /// Uint32 x 9 RPG2003
    pub generator_y: Vec<u32>,
    /// Array - Short RPG2003
    pub generator_tile_ids: Vec<i16>,
    pub lower_layer: Vec<i16>,
    pub upper_layer: Vec<i16>,
    pub events: Vec<Event>,
    /// Integer - Used by steam version of rm2k3 instead of 0x5B.
    pub save_count_2k3e: i32,
    pub save_count: i32,
}

impl Default for Map {
    fn default() -> Self {
        Self {
            chipset_id: 1,
            width: 20,
            height: 15,
            scroll_type: 0,
            parallax_flag: false,
            parallax_name: String::new(),
            parallax_loop_x: false,
            parallax_loop_y: false,
            parallax_auto_loop_x: false,
            parallax_sx: 0,
            parallax_auto_loop_y: false,
            parallax_sy: 0,
            generator_flag: false,
            generator_mode: 0,
            top_level: false,
            generator_tiles: 0,
            generator_width: 4,
            generator_height: 2,
            generator_surround: true,
            generator_upper_wall: true,
            generator_floor_b: true,
            generator_floor_c: true,
            generator_extra_b: true,
            generator_extra_c: true,
            generator_x: Vec::new(),
            generator_y: Vec::new(),
            generator_tile_ids: Vec::new(),
            lower_layer: Vec::new(),
            upper_layer: Vec::new(),
            events: Vec::new(),
            save_count_2k3e: 0,
            save_count: 0,
        }
    }
}

impl Map {
    pub const SCROLL_TYPE_NONE: i32 = 0;
    pub const SCROLL_TYPE_VERTICAL: i32 = 1;
    pub const SCROLL_TYPE_HORIZONTAL: i32 = 2;
    pub const SCROLL_TYPE_BOTH: i32 = 3;
    pub const GENERATOR_MODE_SINGLE_PASSAGE: i32 = 0;
    pub const GENERATOR_MODE_LINKED_ROOMS: i32 = 1;
    pub const GENERATOR_MODE_MAZE_PASSAGE: i32 = 2;
    pub const GENERATOR_MODE_OPEN_ROOM: i32 = 3;
    pub const GENERATOR_TILES_ONE: i32 = 0;
    pub const GENERATOR_TILES_TWO: i32 = 1;
}

record!(Map, {
    0x01 chipset_id,
    0x02 width,
    0x03 height,
    0x0B scroll_type ALWAYS,
    0x1F parallax_flag,
    0x20 parallax_name,
    0x21 parallax_loop_x,
    0x22 parallax_loop_y,
    0x23 parallax_auto_loop_x,
    0x24 parallax_sx,
    0x25 parallax_auto_loop_y,
    0x26 parallax_sy,
    0x28 generator_flag,
    0x29 generator_mode,
    0x2A top_level,
    0x30 generator_tiles,
    0x31 generator_width,
    0x32 generator_height,
    0x33 generator_surround,
    0x34 generator_upper_wall,
    0x35 generator_floor_b,
    0x36 generator_floor_c,
    0x37 generator_extra_b,
    0x38 generator_extra_c,
    0x3C generator_x,
    0x3D generator_y,
    0x3E generator_tile_ids,
    0x47 lower_layer ALWAYS,
    0x48 upper_layer ALWAYS,
    0x51 events ALWAYS,
    0x5A save_count_2k3e RM2K3,
    0x5B save_count,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveTitle {
    /// double - timestamp in Delphi's TDateTime format
    pub timestamp: f64,
    /// char[]: hero name
    pub hero_name: String,
    /// int: hero level
    pub hero_level: i32,
    /// int: hero HP
    pub hero_hp: i32,
    /// char[]: face filename
    pub face1_name: String,
    /// int: face id
    pub face1_id: i32,
    /// char[]: face filename
    pub face2_name: String,
    /// int: face id
    pub face2_id: i32,
    /// char[]: face filename
    pub face3_name: String,
    /// int: face id
    pub face3_id: i32,
    /// char[]: face filename
    pub face4_name: String,
    /// int: face id
    pub face4_id: i32,
}

record!(SaveTitle, {
    0x01 timestamp,
    0x0B hero_name IN_PLACE,
    0x0C hero_level,
    0x0D hero_hp,
    0x15 face1_name IN_PLACE,
    0x16 face1_id,
    0x17 face2_name IN_PLACE,
    0x18 face2_id,
    0x19 face3_name IN_PLACE,
    0x1A face3_id,
    0x1B face4_name IN_PLACE,
    0x1C face4_id,
});

#[derive(Clone, Debug, PartialEq)]
pub struct SaveSystem {
    /// The current Scene for RPG_RT. Legacy field only used by RPG_RT and not by EasyRPG Player. Savegames always have a scene of 5 (filemenu).
    pub scene: i32,
    pub frame_count: i32,
    pub graphics_name: String,
    pub message_stretch: i32,
    pub font_id: i32,
    pub switches: Vec<bool>,
    pub variables: Vec<i32>,
    pub message_transparent: i32,
    pub message_position: i32,
    pub message_prevent_overlap: i32,
    pub message_continue_events: i32,
    pub face_name: String,
    pub face_id: i32,
    pub face_right: bool,
    pub face_flip: bool,
    /// A flag set by RPG_RT when a message is spawned by ShowMessage; ShowChoices; or ShowNumberInput and cleared when message spawned for any other reason.
    pub event_message_active: bool,
    /// Music is being faded out or had been stopped (Play music with the same music as currently playing will restart the music when this flag is set)
    pub music_stopping: bool,
    pub title_music: Music,
    pub battle_music: Music,
    pub battle_end_music: Music,
    pub inn_music: Music,
    pub current_music: Music,
    pub before_vehicle_music: Music,
    pub before_battle_music: Music,
    pub stored_music: Music,
    pub boat_music: Music,
    pub ship_music: Music,
    pub airship_music: Music,
    pub gameover_music: Music,
    pub cursor_se: Sound,
    pub decision_se: Sound,
    pub cancel_se: Sound,
    pub buzzer_se: Sound,
    pub battle_se: Sound,
    pub escape_se: Sound,
    pub enemy_attack_se: Sound,
    pub enemy_damaged_se: Sound,
    pub actor_damaged_se: Sound,
    pub dodge_se: Sound,
    pub enemy_death_se: Sound,
    pub item_se: Sound,
    pub transition_out: i8,
    pub transition_in: i8,
    pub battle_start_fadeout: i8,
    pub battle_start_fadein: i8,
    pub battle_end_fadeout: i8,
    pub battle_end_fadein: i8,
    pub teleport_allowed: bool,
    pub escape_allowed: bool,
    pub save_allowed: bool,
    pub menu_allowed: bool,
    pub background: String,
    pub save_count: i32,
    pub save_slot: i32,
    /// ATB mode of RPG 2003 battle system. 2k3e sets this to 1, otherwise 0
    pub atb_mode: i32,
    pub maniac_strings: Vec<String>,
    /// Width of the message window in pixels
    pub maniac_message_window_width: i32,
    /// Height of the message window in pixels
    pub maniac_message_window_height: i32,
    /// Font to use in the message window
    pub maniac_message_font_name: String,
    /// Size of the font in the message window
    pub maniac_message_font_size: i32,
    /// Situations when to invoke the callbacks
    pub maniac_message_hook_flags: ManiacMessageHookFlags,
    /// Face Graphic Width in pixels
    pub maniac_message_face_width: i32,
    /// Face Graphic Height in pixels
    pub maniac_message_face_height: i32,
    /// Common Event to call for a hook
    pub maniac_message_hook_common_event_id: i32,
    /// Variable (starting range) populated when hook is invoked
    pub maniac_message_hook_callback_system_variable: i32,
    /// String Variable populated when hook is invoked
    pub maniac_message_hook_callback_system_string_variable: i32,
    /// Variable (starting range) populated when hook is invoked
    pub maniac_message_hook_callback_user_variable: i32,
    /// String Variable populated when hook is invoked (TODO: Difference between System and User callback)
    pub maniac_message_hook_callback_user_string_variable: i32,
    /// Position of the Battle Screen
    pub maniac_battle_origin: i32,
    /// FatalMix Frameskip (0=None, 1=1/5, 2=1/3, 3=1/2)
    pub maniac_frameskip: i32,
    /// FatalMix Picture Limit
    pub maniac_picture_limit: i32,
    /// Various FatalMix options (XX XA XB XC). A: MsgSkip OFF/RShift (0/4) B: TestPlay Keep/ON/OFF (0/2/4), C: Pause focus lost Wait/Run (0/1)
    pub maniac_options: Vec<u8>,
    /// JoyLeft, JoyRight, JoyUp, JoyDown, Joy1, ... Joy12
    pub maniac_joypad_bindings: Vec<u8>,
    /// Additional spacing between characters in the message window (Editor value - 1)
    pub maniac_message_spacing_char: i32,
    /// Additional spacing between lines in the message window (Editor value - 1)
    pub maniac_message_spacing_line: i32,
}

impl Default for SaveSystem {
    fn default() -> Self {
        Self {
            scene: 0,
            frame_count: 0,
            graphics_name: String::new(),
            message_stretch: 0,
            font_id: 0,
            switches: Vec::new(),
            variables: Vec::new(),
            message_transparent: 0,
            message_position: 2,
            message_prevent_overlap: 1,
            message_continue_events: 0,
            face_name: String::new(),
            face_id: 0,
            face_right: false,
            face_flip: false,
            event_message_active: false,
            music_stopping: false,
            title_music: Music {
                name: String::new(),
                ..Music::default()
            },
            battle_music: Music {
                name: String::new(),
                ..Music::default()
            },
            battle_end_music: Music {
                name: String::new(),
                ..Music::default()
            },
            inn_music: Music {
                name: String::new(),
                ..Music::default()
            },
            current_music: Music::default(),
            before_vehicle_music: Music::default(),
            before_battle_music: Music::default(),
            stored_music: Music::default(),
            boat_music: Music {
                name: String::new(),
                ..Music::default()
            },
            ship_music: Music {
                name: String::new(),
                ..Music::default()
            },
            airship_music: Music {
                name: String::new(),
                ..Music::default()
            },
            gameover_music: Music {
                name: String::new(),
                ..Music::default()
            },
            cursor_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            decision_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            cancel_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            buzzer_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            battle_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            escape_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            enemy_attack_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            enemy_damaged_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            actor_damaged_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            dodge_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            enemy_death_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            item_se: Sound {
                name: String::new(),
                ..Sound::default()
            },
            transition_out: -1,
            transition_in: -1,
            battle_start_fadeout: -1,
            battle_start_fadein: -1,
            battle_end_fadeout: -1,
            battle_end_fadein: -1,
            teleport_allowed: true,
            escape_allowed: true,
            save_allowed: true,
            menu_allowed: true,
            background: String::new(),
            save_count: 0,
            save_slot: 1,
            atb_mode: -1,
            maniac_strings: Vec::new(),
            maniac_message_window_width: 0,
            maniac_message_window_height: 0,
            maniac_message_font_name: String::new(),
            maniac_message_font_size: 0,
            maniac_message_hook_flags: ManiacMessageHookFlags::default(),
            maniac_message_face_width: 48,
            maniac_message_face_height: 48,
            maniac_message_hook_common_event_id: 0,
            maniac_message_hook_callback_system_variable: 0,
            maniac_message_hook_callback_system_string_variable: 0,
            maniac_message_hook_callback_user_variable: 0,
            maniac_message_hook_callback_user_string_variable: 0,
            maniac_battle_origin: 0,
            maniac_frameskip: 0,
            maniac_picture_limit: 0,
            maniac_options: Vec::new(),
            maniac_joypad_bindings: Vec::new(),
            maniac_message_spacing_char: 0,
            maniac_message_spacing_line: 0,
        }
    }
}

impl SaveSystem {
    pub const SCENE_MAP: i32 = 0;
    pub const SCENE_MENU: i32 = 1;
    pub const SCENE_BATTLE: i32 = 2;
    pub const SCENE_SHOP: i32 = 3;
    pub const SCENE_NAME: i32 = 4;
    pub const SCENE_FILE: i32 = 5;
    pub const SCENE_TITLE: i32 = 6;
    pub const SCENE_GAME_OVER: i32 = 7;
    pub const SCENE_DEBUG: i32 = 8;
    pub const ATB_MODE_ATB_UNSPECIFIED: i32 = -1;
    pub const ATB_MODE_ATB_ACTIVE: i32 = 0;
    pub const ATB_MODE_ATB_WAIT: i32 = 1;
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ManiacMessageHookFlags {
    pub user_event: bool,
    pub create_window: bool,
    pub destroy_window: bool,
    pub text_rendering: bool,
}

flags!(ManiacMessageHookFlags, "SaveSystem_ManiacMessageHook_Flags", {
    user_event,
    create_window,
    destroy_window,
    text_rendering,
});

record!(SaveSystem, {
    0x01 scene ALWAYS,
    0x0B frame_count,
    0x15 graphics_name IN_PLACE,
    0x16 message_stretch,
    0x17 font_id,
    0x1F switches COUNT,
    0x20 switches ALWAYS,
    0x21 variables COUNT,
    0x22 variables ALWAYS,
    0x29 message_transparent,
    0x2A message_position,
    0x2B message_prevent_overlap,
    0x2C message_continue_events,
    0x33 face_name IN_PLACE,
    0x34 face_id,
    0x35 face_right,
    0x36 face_flip,
    0x37 event_message_active,
    0x3D music_stopping,
    0x47 title_music ALWAYS,
    0x48 battle_music ALWAYS,
    0x49 battle_end_music ALWAYS,
    0x4A inn_music ALWAYS,
    0x4B current_music ALWAYS,
    0x4C before_vehicle_music ALWAYS,
    0x4D before_battle_music ALWAYS,
    0x4E stored_music ALWAYS,
    0x4F boat_music ALWAYS,
    0x50 ship_music ALWAYS,
    0x51 airship_music ALWAYS,
    0x52 gameover_music ALWAYS,
    0x5B cursor_se ALWAYS,
    0x5C decision_se ALWAYS,
    0x5D cancel_se ALWAYS,
    0x5E buzzer_se ALWAYS,
    0x5F battle_se ALWAYS,
    0x60 escape_se ALWAYS,
    0x61 enemy_attack_se ALWAYS,
    0x62 enemy_damaged_se ALWAYS,
    0x63 actor_damaged_se ALWAYS,
    0x64 dodge_se ALWAYS,
    0x65 enemy_death_se ALWAYS,
    0x66 item_se ALWAYS,
    0x6F transition_out ALWAYS,
    0x70 transition_in ALWAYS,
    0x71 battle_start_fadeout ALWAYS,
    0x72 battle_start_fadein ALWAYS,
    0x73 battle_end_fadeout ALWAYS,
    0x74 battle_end_fadein ALWAYS,
    0x79 teleport_allowed,
    0x7A escape_allowed,
    0x7B save_allowed,
    0x7C menu_allowed,
    0x7D background IN_PLACE,
    0x83 save_count,
    0x84 save_slot,
    0x8C atb_mode RM2K3,
    0x24 maniac_strings,
    0x2D maniac_message_window_width,
    0x2E maniac_message_window_height,
    0x2F maniac_message_font_name,
    0x30 maniac_message_font_size,
    0x32 maniac_message_hook_flags,
    0x40 maniac_message_face_width,
    0x41 maniac_message_face_height,
    0x42 maniac_message_hook_common_event_id,
    0x43 maniac_message_hook_callback_system_variable,
    0x44 maniac_message_hook_callback_system_string_variable,
    0x45 maniac_message_hook_callback_user_variable,
    0x46 maniac_message_hook_callback_user_string_variable,
    0x85 maniac_battle_origin,
    0x88 maniac_frameskip,
    0x89 maniac_picture_limit,
    0x8A maniac_options,
    0x8B maniac_joypad_bindings,
    0x8E maniac_message_spacing_char,
    0x8F maniac_message_spacing_line,
});

#[derive(Clone, Debug, PartialEq)]
pub struct SaveScreen {
    pub tint_finish_red: i32,
    pub tint_finish_green: i32,
    pub tint_finish_blue: i32,
    pub tint_finish_sat: i32,
    pub tint_current_red: f64,
    pub tint_current_green: f64,
    pub tint_current_blue: f64,
    pub tint_current_sat: f64,
    pub tint_time_left: i32,
    pub flash_continuous: bool,
    pub flash_red: i32,
    pub flash_green: i32,
    pub flash_blue: i32,
    pub flash_current_level: f64,
    pub flash_time_left: i32,
    pub shake_continuous: bool,
    pub shake_strength: i32,
    pub shake_speed: i32,
    pub shake_position: i32,
    /// int - unused
    pub shake_position_y: i32,
    pub shake_time_left: i32,
    pub pan_x: i32,
    pub pan_y: i32,
    /// int - battle animation ID
    pub battleanim_id: i32,
    /// int - battle animation target
    pub battleanim_target: i32,
    /// int - frame count - Ref<Animation>? FIXME
    pub battleanim_frame: i32,
    /// There is currently a battle animation playing
    pub battleanim_active: bool,
    /// int - battle animation global scope
    pub battleanim_global: bool,
    pub weather: i32,
    pub weather_strength: i32,
}

impl Default for SaveScreen {
    fn default() -> Self {
        Self {
            tint_finish_red: 100,
            tint_finish_green: 100,
            tint_finish_blue: 100,
            tint_finish_sat: 100,
            tint_current_red: 100.0,
            tint_current_green: 100.0,
            tint_current_blue: 100.0,
            tint_current_sat: 100.0,
            tint_time_left: 0,
            flash_continuous: false,
            flash_red: 0,
            flash_green: 0,
            flash_blue: 0,
            flash_current_level: 0.0,
            flash_time_left: 0,
            shake_continuous: false,
            shake_strength: 0,
            shake_speed: 0,
            shake_position: 0,
            shake_position_y: 0,
            shake_time_left: 0,
            pan_x: 0,
            pan_y: 0,
            battleanim_id: 0,
            battleanim_target: 0,
            battleanim_frame: 0,
            battleanim_active: false,
            battleanim_global: false,
            weather: 0,
            weather_strength: 0,
        }
    }
}

record!(SaveScreen, {
    0x01 tint_finish_red,
    0x02 tint_finish_green,
    0x03 tint_finish_blue,
    0x04 tint_finish_sat,
    0x0B tint_current_red,
    0x0C tint_current_green,
    0x0D tint_current_blue,
    0x0E tint_current_sat,
    0x0F tint_time_left,
    0x14 flash_continuous,
    0x15 flash_red,
    0x16 flash_green,
    0x17 flash_blue,
    0x18 flash_current_level,
    0x19 flash_time_left,
    0x1E shake_continuous,
    0x1F shake_strength,
    0x20 shake_speed,
    0x21 shake_position,
    0x22 shake_position_y,
    0x23 shake_time_left,
    0x29 pan_x,
    0x2A pan_y,
    0x2B battleanim_id,
    0x2C battleanim_target,
    0x2D battleanim_frame,
    0x2E battleanim_active,
    0x2F battleanim_global,
    0x30 weather,
    0x31 weather_strength,
});

#[derive(Clone, Debug, PartialEq)]
pub struct SavePicture {
    pub id: i32,
    pub name: String,
    /// X position where picture was originally shown
    pub start_x: f64,
    /// Y position where picture was originally shown
    pub start_y: f64,
    /// Current x position of picture
    pub current_x: f64,
    /// Current y position of picture
    pub current_y: f64,
    /// If true; picture will scroll with map
    pub fixed_to_map: bool,
    /// Current zoom level of picture.
    pub current_magnify: f64,
    /// Current transparency of picture. In RPG2k3 < 1.12 affects only top half of picture.
    pub current_top_trans: f64,
    /// If false; ignore the transparent color
    pub use_transparent_color: bool,
    /// Current red tint
    pub current_red: f64,
    /// Current green tint
    pub current_green: f64,
    /// Current blue tint.
    pub current_blue: f64,
    /// Current saturation
    pub current_sat: f64,
    /// Which effect is active.
    pub effect_mode: i32,
    /// The current power of the active effect.
    pub current_effect_power: f64,
    /// Bottom half transparency. Only has an effect in RPG2k3 < 1.12.
    pub current_bot_trans: f64,
    /// Spritesheet columns
    pub spritesheet_cols: i32,
    /// Spritesheet rows
    pub spritesheet_rows: i32,
    /// Current spritesheet frame
    pub spritesheet_frame: i32,
    /// Spritesheet speed (X frames per second)
    pub spritesheet_speed: i32,
    /// Frames since ShowPicture
    pub frames: i32,
    /// True: Play once and destroy; False: Loop spritesheet
    pub spritesheet_play_once: bool,
    /// Layer to show picture on at the map
    pub map_layer: i32,
    /// Layer to show picture on in battle
    pub battle_layer: i32,
    /// Bitflag. Persists Map/Battle change/end; Affected by Shake/Flash/Tint
    pub flags: SavePictureFlags,
    /// Final X position to move picture to.
    pub finish_x: f64,
    /// Final Y position to move picture to.
    pub finish_y: f64,
    /// Final zoom level to animate picture to.
    pub finish_magnify: i32,
    /// Final top_trans level to animate picture.
    pub finish_top_trans: i32,
    /// Final bot_trans level to animate picture.
    pub finish_bot_trans: i32,
    /// Final red tint to animate picture.
    pub finish_red: i32,
    /// Final green tint to animate picture.
    pub finish_green: i32,
    /// Final blue tint to animate picture.
    pub finish_blue: i32,
    /// Final saturation to animate picture.
    pub finish_sat: i32,
    /// Final power of the effect to animate picture.
    pub finish_effect_power: i32,
    /// How much time left in picture move / animation effects.
    pub time_left: i32,
    /// How much the picture is currently rotated.
    pub current_rotation: f64,
    /// Current wave effect for picture.
    pub current_waver: i32,
    /// How to flip the picture
    pub easyrpg_flip: i32,
    /// Blend mode to use for blit. See Bitmap::BlendMode
    pub easyrpg_blend_mode: i32,
    /// Type of this picture
    pub easyrpg_type: i32,
    /// Current zoom level of picture (y direction).
    pub maniac_current_magnify_height: f64,
    /// Deflate compressed image data of a picture modified with EditPicture command
    pub maniac_image_data: Vec<u8>,
    /// Final zoom level to animate picture to (y direction).
    pub maniac_finish_magnify_height: i32,
}

impl Default for SavePicture {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            start_x: 0.0,
            start_y: 0.0,
            current_x: 0.0,
            current_y: 0.0,
            fixed_to_map: false,
            current_magnify: 100.0,
            current_top_trans: 0.0,
            use_transparent_color: false,
            current_red: 100.0,
            current_green: 100.0,
            current_blue: 100.0,
            current_sat: 100.0,
            effect_mode: 0,
            current_effect_power: 0.0,
            current_bot_trans: 0.0,
            spritesheet_cols: 1,
            spritesheet_rows: 1,
            spritesheet_frame: 0,
            spritesheet_speed: 0,
            frames: 0,
            spritesheet_play_once: false,
            map_layer: 7,
            battle_layer: 0,
            flags: SavePictureFlags::default(),
            finish_x: 0.0,
            finish_y: 0.0,
            finish_magnify: 100,
            finish_top_trans: 0,
            finish_bot_trans: 0,
            finish_red: 100,
            finish_green: 100,
            finish_blue: 100,
            finish_sat: 100,
            finish_effect_power: 0,
            time_left: 0,
            current_rotation: 0.0,
            current_waver: 0,
            easyrpg_flip: 0,
            easyrpg_blend_mode: 0,
            easyrpg_type: 0,
            maniac_current_magnify_height: 100.0,
            maniac_image_data: Vec::new(),
            maniac_finish_magnify_height: 100,
        }
    }
}

impl SavePicture {
    pub const EFFECT_NONE: i32 = 0;
    pub const EFFECT_ROTATION: i32 = 1;
    pub const EFFECT_WAVE: i32 = 2;
    pub const EFFECT_MANIAC_FIXED_ANGLE: i32 = 3;
    pub const MAP_LAYER_NONE: i32 = 0;
    pub const MAP_LAYER_PARALLAX: i32 = 1;
    pub const MAP_LAYER_TILEMAP_BELOW: i32 = 2;
    pub const MAP_LAYER_EVENTS_BELOW: i32 = 3;
    pub const MAP_LAYER_EVENTS_SAME_AS_PLAYER: i32 = 4;
    pub const MAP_LAYER_TILEMAP_ABOVE: i32 = 5;
    pub const MAP_LAYER_EVENTS_ABOVE: i32 = 6;
    pub const MAP_LAYER_WEATHER: i32 = 7;
    pub const MAP_LAYER_ANIMATIONS: i32 = 8;
    pub const MAP_LAYER_WINDOWS: i32 = 9;
    pub const MAP_LAYER_TIMERS: i32 = 10;
    pub const BATTLE_LAYER_NONE: i32 = 0;
    pub const BATTLE_LAYER_BACKGROUND: i32 = 1;
    pub const BATTLE_LAYER_BATTLERS_AND_ANIMATIONS: i32 = 2;
    pub const BATTLE_LAYER_WEATHER: i32 = 3;
    pub const BATTLE_LAYER_WINDOWS_AND_STATUS: i32 = 4;
    pub const BATTLE_LAYER_TIMERS: i32 = 5;
    pub const EASYRPG_FLIP_NONE: i32 = 0;
    pub const EASYRPG_FLIP_X: i32 = 1;
    pub const EASYRPG_FLIP_Y: i32 = 2;
    pub const EASYRPG_FLIP_BOTH: i32 = 3;
    pub const EASYRPG_TYPE_DEFAULT: i32 = 0;
    pub const EASYRPG_TYPE_WINDOW: i32 = 1;
    pub const EASYRPG_TYPE_CANVAS: i32 = 2;
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavePictureFlags {
    pub erase_on_map_change: bool,
    pub erase_on_battle_end: bool,
    pub unused_bit: bool,
    pub unused_bit2: bool,
    pub affected_by_tint: bool,
    pub affected_by_flash: bool,
    pub affected_by_shake: bool,
}

impl Default for SavePictureFlags {
    fn default() -> Self {
        Self {
            erase_on_map_change: true,
            erase_on_battle_end: false,
            unused_bit: false,
            unused_bit2: false,
            affected_by_tint: false,
            affected_by_flash: true,
            affected_by_shake: true,
        }
    }
}

flags!(SavePictureFlags, "SavePicture_Flags", {
    erase_on_map_change RM2K3,
    erase_on_battle_end RM2K3,
    unused_bit RM2K3,
    unused_bit2 RM2K3,
    affected_by_tint RM2K3,
    affected_by_flash RM2K3,
    affected_by_shake RM2K3,
});

record!(SavePicture, id, {
    0x01 name IN_PLACE,
    0x02 start_x,
    0x03 start_y,
    0x04 current_x,
    0x05 current_y,
    0x06 fixed_to_map,
    0x07 current_magnify,
    0x08 current_top_trans,
    0x09 use_transparent_color,
    0x0B current_red,
    0x0C current_green,
    0x0D current_blue,
    0x0E current_sat,
    0x0F effect_mode,
    0x10 current_effect_power,
    0x12 current_bot_trans,
    0x13 spritesheet_cols RM2K3,
    0x14 spritesheet_rows RM2K3,
    0x15 spritesheet_frame RM2K3,
    0x16 spritesheet_speed RM2K3,
    0x17 frames RM2K3,
    0x18 spritesheet_play_once RM2K3,
    0x19 map_layer,
    0x1A battle_layer,
    0x1B flags,
    0x1F finish_x,
    0x20 finish_y,
    0x21 finish_magnify,
    0x22 finish_top_trans,
    0x23 finish_bot_trans,
    0x29 finish_red,
    0x2A finish_green,
    0x2B finish_blue,
    0x2C finish_sat,
    0x2E finish_effect_power,
    0x33 time_left,
    0x34 current_rotation,
    0x35 current_waver,
    0xC8 easyrpg_flip RM2K3,
    0xC9 easyrpg_blend_mode RM2K3,
    0xCA easyrpg_type RM2K3,
    0x0A maniac_current_magnify_height,
    0x1C maniac_image_data,
    0x24 maniac_finish_magnify_height,
});

#[derive(Clone, Debug, PartialEq)]
pub struct SavePartyLocation {
    pub base: SaveMapEventBase,
    pub boarding: bool,
    pub aboard: bool,
    /// Vehicle in use
    pub vehicle: i32,
    pub unboarding: bool,
    /// Move speed before the party boarded the vehicle
    pub preboard_move_speed: i32,
    /// Flag which briefly is true if the player presses ESC. At the right place in handling each frame's activities for the player; the code checks whether this flag is set and calls the menu; however there are several conditions which would cancel this flag and instead process another higher-priority action; such as when an encounter takes place during the same frame.
    pub menu_calling: bool,
    /// 0: screen is fixed; 1: screen moves with player.
    pub pan_state: i32,
    /// Number of 1/16 pixels to the left of player
    pub pan_current_x: i32,
    /// Number of 1/16 pixels above the player
    pub pan_current_y: i32,
    /// Number of 1/16 pixels to the left of player when current scroll finishes
    pub pan_finish_x: i32,
    /// Number of 1/16 pixels above the player when current scroll finishes.
    pub pan_finish_y: i32,
    /// speed in the scrolls of the screen - shown in sixteenth pixels.
    pub pan_speed: i32,
    /// int: sum of terrain.encounter_rate for each step
    pub total_encounter_rate: i32,
    /// Similar to 0x6C - is used to signal a different piece of code that an encounter is to be triggered; which may be cancelled by other conditions such as the player starting to interact with an event during the same frame.
    pub encounter_calling: bool,
    /// Mirrors save_count of current map. On mismatch events are not continued after load.
    pub map_save_count: i32,
    pub database_save_count: i32,
    /// horizontal speed in the scrolls of the screen
    pub maniac_horizontal_pan_speed: f64,
    /// vertical speed in the scrolls of the screen
    pub maniac_vertical_pan_speed: f64,
}

impl Default for SavePartyLocation {
    fn default() -> Self {
        Self {
            base: SaveMapEventBase::default(),
            boarding: false,
            aboard: false,
            vehicle: 0,
            unboarding: false,
            preboard_move_speed: 4,
            menu_calling: false,
            pan_state: 1,
            pan_current_x: Self::PAN_X_DEFAULT,
            pan_current_y: Self::PAN_Y_DEFAULT,
            pan_finish_x: Self::PAN_X_DEFAULT,
            pan_finish_y: Self::PAN_Y_DEFAULT,
            pan_speed: Self::PAN_SPEED_DEFAULT,
            total_encounter_rate: 0,
            encounter_calling: false,
            map_save_count: 0,
            database_save_count: 0,
            maniac_horizontal_pan_speed: 0.0,
            maniac_vertical_pan_speed: 0.0,
        }
    }
}

impl SavePartyLocation {
    /// Equal to 9 tiles in 1/16th pixels
    pub const PAN_X_DEFAULT: i32 = 9 * 256;
    /// Equal to 7 tiles in 1/16th pixels
    pub const PAN_Y_DEFAULT: i32 = 7 * 256;
    /// Frame speed in 1/16th pixels
    pub const PAN_SPEED_DEFAULT: i32 = 2 << 3;
    pub const VEHICLE_TYPE_NONE: i32 = 0;
    pub const VEHICLE_TYPE_SKIFF: i32 = 1;
    pub const VEHICLE_TYPE_SHIP: i32 = 2;
    pub const VEHICLE_TYPE_AIRSHIP: i32 = 3;
    pub const PAN_STATE_FIXED: i32 = 0;
    pub const PAN_STATE_FOLLOW: i32 = 1;
}

record!(SavePartyLocation, {
    0x01 base.active,
    0x0B base.map_id ALWAYS,
    0x0C base.position_x ALWAYS,
    0x0D base.position_y ALWAYS,
    0x15 base.direction ALWAYS,
    0x16 base.facing ALWAYS,
    0x17 base.anim_frame,
    0x18 base.transparency,
    0x1F base.remaining_step,
    0x20 base.move_frequency,
    0x21 base.layer ALWAYS,
    0x22 base.overlap_forbidden,
    0x23 base.animation_type ALWAYS,
    0x24 base.lock_facing,
    0x25 base.move_speed ALWAYS,
    0x29 base.move_route ALWAYS,
    0x2A base.move_route_overwrite,
    0x2B base.move_route_index,
    0x2C base.move_route_finished,
    0x2E base.sprite_hidden,
    0x2F base.move_route_through,
    0x30 base.anim_paused,
    0x33 base.through,
    0x34 base.stop_count,
    0x35 base.anim_count,
    0x36 base.max_stop_count,
    0x3D base.jumping,
    0x3E base.begin_jump_x,
    0x3F base.begin_jump_y,
    0x47 base.pause,
    0x48 base.flying,
    0x49 base.sprite_name IN_PLACE,
    0x4A base.sprite_id,
    0x4B base.processed,
    0x51 base.flash_red,
    0x52 base.flash_green,
    0x53 base.flash_blue,
    0x54 base.flash_current_level,
    0x55 base.flash_time_left,
    0xC9 base.easyrpg_move_failure_count,
    0xCA base.easyrpg_clone_map_id,
    0xCB base.easyrpg_clone_event_id,
    0xCC base.easyrpg_runtime_flags,
    0xCD base.easyrpg_clone_event_name,
    0x65 boarding,
    0x66 aboard,
    0x67 vehicle,
    0x68 unboarding,
    0x69 preboard_move_speed,
    0x6C menu_calling,
    0x6F pan_state,
    0x70 pan_current_x,
    0x71 pan_current_y,
    0x72 pan_finish_x,
    0x73 pan_finish_y,
    0x79 pan_speed,
    0x7C total_encounter_rate,
    0x7D encounter_calling,
    0x83 map_save_count,
    0x84 database_save_count,
    0x8D maniac_horizontal_pan_speed,
    0x8E maniac_vertical_pan_speed,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveVehicleLocation {
    pub base: SaveMapEventBase,
    /// Which vehicle
    pub vehicle: i32,
    /// From 0 to 255 - In flying vehicles; remaining distance to ascend
    pub remaining_ascent: i32,
    /// From 0 to 255 - In flying vehicles; remaining distance to descend
    pub remaining_descent: i32,
    /// Set by ChangeVehicleGraphic command
    pub orig_sprite_name: String,
    /// Set by ChangeVehicleGraphic command
    pub orig_sprite_id: i32,
}

impl SaveVehicleLocation {
    pub const VEHICLE_TYPE_NONE: i32 = 0;
    pub const VEHICLE_TYPE_SKIFF: i32 = 1;
    pub const VEHICLE_TYPE_SHIP: i32 = 2;
    pub const VEHICLE_TYPE_AIRSHIP: i32 = 3;
}

record!(SaveVehicleLocation, {
    0x01 base.active,
    0x0B base.map_id ALWAYS,
    0x0C base.position_x ALWAYS,
    0x0D base.position_y ALWAYS,
    0x15 base.direction ALWAYS,
    0x16 base.facing ALWAYS,
    0x17 base.anim_frame,
    0x18 base.transparency,
    0x1F base.remaining_step,
    0x20 base.move_frequency,
    0x21 base.layer ALWAYS,
    0x22 base.overlap_forbidden,
    0x23 base.animation_type ALWAYS,
    0x24 base.lock_facing,
    0x25 base.move_speed ALWAYS,
    0x29 base.move_route ALWAYS,
    0x2A base.move_route_overwrite,
    0x2B base.move_route_index,
    0x2C base.move_route_finished,
    0x2E base.sprite_hidden,
    0x2F base.move_route_through,
    0x30 base.anim_paused,
    0x33 base.through,
    0x34 base.stop_count,
    0x35 base.anim_count,
    0x36 base.max_stop_count,
    0x3D base.jumping,
    0x3E base.begin_jump_x,
    0x3F base.begin_jump_y,
    0x47 base.pause,
    0x48 base.flying,
    0x49 base.sprite_name IN_PLACE,
    0x4A base.sprite_id,
    0x4B base.processed,
    0x51 base.flash_red,
    0x52 base.flash_green,
    0x53 base.flash_blue,
    0x54 base.flash_current_level,
    0x55 base.flash_time_left,
    0xC9 base.easyrpg_move_failure_count,
    0xCA base.easyrpg_clone_map_id,
    0xCB base.easyrpg_clone_event_id,
    0xCC base.easyrpg_runtime_flags,
    0xCD base.easyrpg_clone_event_name,
    0x65 vehicle,
    0x6A remaining_ascent,
    0x6B remaining_descent,
    0x6F orig_sprite_name IN_PLACE,
    0x70 orig_sprite_id,
});

#[derive(Clone, Debug, PartialEq)]
pub struct SaveActor {
    pub id: i32,
    pub name: String,
    pub title: String,
    pub sprite_name: String,
    pub sprite_id: i32,
    /// transparency value. 0 means opaque; 3 is the value used when actor is transparent.
    pub transparency: i32,
    pub face_name: String,
    pub face_id: i32,
    pub level: i32,
    pub exp: i32,
    pub hp_mod: i32,
    pub sp_mod: i32,
    pub attack_mod: i32,
    pub defense_mod: i32,
    pub spirit_mod: i32,
    pub agility_mod: i32,
    pub skills: Vec<i16>,
    pub equipped: Vec<i16>,
    pub current_hp: i32,
    pub current_sp: i32,
    /// array of (uncompressed) int32
    pub battle_commands: Vec<i32>,
    pub status: Vec<i16>,
    pub changed_battle_commands: bool,
    /// int class-id
    pub class_id: i32,
    /// RPG2003 Battle row
    pub row: i32,
    pub two_weapon: bool,
    pub lock_equipment: bool,
    pub auto_battle: bool,
    pub super_guard: bool,
    pub battler_animation: i32,
}

impl Default for SaveActor {
    fn default() -> Self {
        Self {
            id: 0,
            name: Self::EMPTY_NAME.to_owned(),
            title: Self::EMPTY_NAME.to_owned(),
            sprite_name: String::new(),
            sprite_id: 0,
            transparency: 0,
            face_name: String::new(),
            face_id: 0,
            level: -1,
            exp: -1,
            hp_mod: -1,
            sp_mod: -1,
            attack_mod: 0,
            defense_mod: 0,
            spirit_mod: 0,
            agility_mod: 0,
            skills: Vec::new(),
            equipped: vec![0; 5],
            current_hp: -1,
            current_sp: -1,
            battle_commands: vec![-1; 7],
            status: Vec::new(),
            changed_battle_commands: false,
            class_id: -1,
            row: 0,
            two_weapon: false,
            lock_equipment: false,
            auto_battle: false,
            super_guard: false,
            battler_animation: 0,
        }
    }
}

impl SaveActor {
    /// Sentinel name used to denote that the default LDB name should be used.
    pub const EMPTY_NAME: &str = "\x01";
    pub const ROW_TYPE_FRONT: i32 = 0;
    pub const ROW_TYPE_BACK: i32 = 1;
}

record!(SaveActor, id, {
    0x01 name IN_PLACE ALWAYS,
    0x02 title IN_PLACE ALWAYS,
    0x0B sprite_name IN_PLACE,
    0x0C sprite_id,
    0x0D transparency,
    0x15 face_name IN_PLACE,
    0x16 face_id,
    0x1F level,
    0x20 exp,
    0x21 hp_mod,
    0x22 sp_mod,
    0x29 attack_mod,
    0x2A defense_mod,
    0x2B spirit_mod,
    0x2C agility_mod,
    0x33 skills COUNT ALWAYS,
    0x34 skills ALWAYS,
    0x3D equipped ALWAYS,
    0x47 current_hp,
    0x48 current_sp,
    0x50 battle_commands ALWAYS RM2K3,
    0x51 status COUNT,
    0x52 status ALWAYS,
    0x53 changed_battle_commands,
    0x5A class_id,
    0x5B row RM2K3,
    0x5C two_weapon RM2K3,
    0x5D lock_equipment RM2K3,
    0x5E auto_battle RM2K3,
    0x5F super_guard RM2K3,
    0x60 battler_animation RM2K3,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveInventory {
    pub party: Vec<i16>,
    /// short[]: item list
    pub item_ids: Vec<i16>,
    pub item_counts: Vec<u8>,
    pub item_usage: Vec<u8>,
    pub gold: i32,
    /// Number of frames remaining for timer1; When set; the value is seconds * 60 + 59.
    pub timer1_frames: i32,
    /// If timer1 is active
    pub timer1_active: bool,
    /// If timer1 is visible
    pub timer1_visible: bool,
    /// If timer1 will be active in battles
    pub timer1_battle: bool,
    /// Number of frames remaining for timer2; When set; the value is seconds * 60 + 59.
    pub timer2_frames: i32,
    /// If timer2 is active
    pub timer2_active: bool,
    /// If timer2 is visible
    pub timer2_visible: bool,
    /// If timer2 will be active in battles
    pub timer2_battle: bool,
    pub battles: i32,
    pub defeats: i32,
    pub escapes: i32,
    pub victories: i32,
    /// Number of turns passed in the latest battle fought. RPG2000: 'turn' passes after every character (enemies and heroes both) performed an action each. RPG2003: every time a hero or enemy performs an action that is considered a 'turn'.
    pub turns: i32,
    /// Number of steps taken in the field.
    pub steps: i32,
}

record!(SaveInventory, {
    0x01 party COUNT ALWAYS,
    0x02 party ALWAYS,
    0x0B item_ids COUNT ALWAYS,
    0x0C item_ids ALWAYS,
    0x0D item_counts ALWAYS,
    0x0E item_usage ALWAYS,
    0x15 gold,
    0x17 timer1_frames,
    0x18 timer1_active,
    0x19 timer1_visible,
    0x1A timer1_battle,
    0x1B timer2_frames,
    0x1C timer2_active,
    0x1D timer2_visible,
    0x1E timer2_battle,
    0x20 battles,
    0x21 defeats,
    0x22 escapes,
    0x23 victories,
    0x29 turns,
    0x2A steps,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveTarget {
    pub id: i32,
    pub map_id: i32,
    pub map_x: i32,
    pub map_y: i32,
    pub switch_on: bool,
    pub switch_id: i32,
}

record!(SaveTarget, id, {
    0x01 map_id,
    0x02 map_x,
    0x03 map_y,
    0x04 switch_on,
    0x05 switch_id,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveEventExecFrame {
    pub id: i32,
    /// event command list
    pub commands: Vec<EventCommand>,
    pub current_command: i32,
    /// 0 if it's common event or in other map
    pub event_id: i32,
    /// Event was triggered by the Action Key
    pub triggered_by_decision_key: bool,
    /// byte For each indention level in the script; an ID is stored there which corresponds to the branch to take in case a command allows multiple branches. For example; the Show Choice command would write the result of the choice (for example 2 for the third item) into the current indention level's entry in this array; and the script processor would later look for the Case subcommand with the corresponding ID; if any; and jump to that one (if none found; it would jump to the End Case subcommand). Once the jump is executed; the ID is set to 255 (probably a protection mechanism even though there should normally not be multiple subcommands with the same ID).
    pub subcommand_path: Vec<u8>,
    /// Event info bitfield
    pub maniac_event_info: i32,
    /// Event ID
    pub maniac_event_id: i32,
    /// Page ID when it is a map event
    pub maniac_event_page_id: i32,
    /// Amount of loop info groups
    pub maniac_loop_info_size: i32,
    /// One group of (Current loop count, end loop value) for each identation
    pub maniac_loop_info: Vec<i32>,
    /// Runtime changes to the engine config
    pub easyrpg_runtime_flags: EasyRpgFrameRuntimeFlags,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct EasyRpgFrameRuntimeFlags {
    pub reserved_1: bool,
}

flags!(EasyRpgFrameRuntimeFlags, "SaveEventExecFrame_EasyRpgFrameRuntime_Flags", {
    reserved_1,
});

record!(SaveEventExecFrame, id, {
    0x01 commands SIZE ALWAYS,
    0x02 commands ALWAYS,
    0x0B current_command,
    0x0C event_id,
    0x0D triggered_by_decision_key,
    0x15 subcommand_path SIZE,
    0x16 subcommand_path ALWAYS,
    0x0E maniac_event_info,
    0x0F maniac_event_id,
    0x10 maniac_event_page_id,
    0x11 maniac_loop_info_size,
    0x12 maniac_loop_info,
    0xCC easyrpg_runtime_flags,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveEventExecState {
    pub stack: Vec<SaveEventExecFrame>,
    /// Show Message command has been executed in the current move route
    pub show_message: bool,
    /// Flag which is set before a fight if the EnemyEncounter event command had battle_escape_mode set to 1 (abort event on escape). After the fight; the interpreter checks if the battle result was an escape and this flag was set and abort the event in that case.
    pub abort_on_escape: bool,
    /// Whether Wait for all movement is in effect
    pub wait_movement: bool,
    pub keyinput_wait: bool,
    pub keyinput_variable: u8,
    pub keyinput_all_directions: bool,
    /// Maniac: Mouse Left (Bit 1)
    pub keyinput_decision: i32,
    /// Maniac: Mouse Right (Bit 1)
    pub keyinput_cancel: i32,
    /// In RM2k Value this is keyinput_shift
    pub keyinput_2kshift_2k3numbers: i32,
    /// In Value keyinput_down
    pub keyinput_2kdown_2k3operators: i32,
    /// In Value keyinput_left; Maniac: Mouse Middle (Bit 1)
    pub keyinput_2kleft_2k3shift: i32,
    /// Only in Value
    pub keyinput_2kright: i32,
    /// Only in Value
    pub keyinput_2kup: i32,
    pub wait_time: i32,
    pub keyinput_time_variable: i32,
    /// Maniac: Mouse Scroll Down (Bit 1)
    pub keyinput_2k3down: i32,
    pub keyinput_2k3left: i32,
    pub keyinput_2k3right: i32,
    /// Maniac: Mouse Scroll Up (Bit 1)
    pub keyinput_2k3up: i32,
    pub keyinput_timed: bool,
    /// Used for a wait command WaitForKeyInput rm2k3 feature to wait for decision key press.
    pub wait_key_enter: bool,
    /// When true state of an event is preserved in easyrpg_string and easyrpg_parameters
    pub easyrpg_active: bool,
    /// Preserved string data of an event
    pub easyrpg_string: String,
    /// Preserved int parameter of an event
    pub easyrpg_parameters: Vec<i32>,
    /// Runtime changes to the engine config
    pub easyrpg_runtime_flags: EasyRpgStateRuntimeFlags,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct EasyRpgStateRuntimeFlags {
    pub conf_override_active: bool,
    pub reserved_1: bool,
    pub reserved_2: bool,
    pub reserved_3: bool,
    pub patch_destiny_on: bool,
    pub patch_destiny_off: bool,
    pub patch_dynrpg_on: bool,
    pub patch_dynrpg_off: bool,
    pub patch_maniac_on: bool,
    pub patch_maniac_off: bool,
    pub patch_common_this_event_on: bool,
    pub patch_common_this_event_off: bool,
    pub patch_unlock_pics_on: bool,
    pub patch_unlock_pics_off: bool,
    pub patch_keypatch_on: bool,
    pub patch_keypatch_off: bool,
    pub patch_rpg2k3_cmds_on: bool,
    pub patch_rpg2k3_cmds_off: bool,
    pub use_rpg2k_battle_system_on: bool,
    pub use_rpg2k_battle_system_off: bool,
}

flags!(EasyRpgStateRuntimeFlags, "SaveEventExecState_EasyRpgStateRuntime_Flags", {
    conf_override_active,
    reserved_1,
    reserved_2,
    reserved_3,
    patch_destiny_on,
    patch_destiny_off,
    patch_dynrpg_on,
    patch_dynrpg_off,
    patch_maniac_on,
    patch_maniac_off,
    patch_common_this_event_on,
    patch_common_this_event_off,
    patch_unlock_pics_on,
    patch_unlock_pics_off,
    patch_keypatch_on,
    patch_keypatch_off,
    patch_rpg2k3_cmds_on,
    patch_rpg2k3_cmds_off,
    use_rpg2k_battle_system_on,
    use_rpg2k_battle_system_off,
});

record!(SaveEventExecState, {
    0x01 stack ALWAYS,
    0x04 show_message,
    0x0B abort_on_escape,
    0x0D wait_movement,
    0x15 keyinput_wait,
    0x16 keyinput_variable,
    0x17 keyinput_all_directions,
    0x18 keyinput_decision,
    0x19 keyinput_cancel,
    0x1A keyinput_2kshift_2k3numbers,
    0x1B keyinput_2kdown_2k3operators,
    0x1C keyinput_2kleft_2k3shift,
    0x1D keyinput_2kright,
    0x1E keyinput_2kup,
    0x1F wait_time,
    0x20 keyinput_time_variable,
    0x23 keyinput_2k3down,
    0x24 keyinput_2k3left,
    0x25 keyinput_2k3right,
    0x26 keyinput_2k3up,
    0x29 keyinput_timed,
    0x2A wait_key_enter,
    0xC9 easyrpg_active,
    0xCA easyrpg_string,
    0xCB easyrpg_parameters,
    0xCC easyrpg_runtime_flags,
});

#[derive(Clone, Debug, PartialEq)]
pub struct SaveMapEventBase {
    pub active: bool,
    pub map_id: i32,
    pub position_x: i32,
    pub position_y: i32,
    /// Sprite direction
    pub direction: i32,
    /// Facing direction
    pub facing: i32,
    pub anim_frame: i32,
    /// 0 or 3 - Transparency level of the current event page
    pub transparency: i32,
    /// From 0 to 255 - Remaining distance of the current move
    pub remaining_step: i32,
    pub move_frequency: i32,
    pub layer: i32,
    pub overlap_forbidden: bool,
    pub animation_type: i32,
    /// facing locked
    pub lock_facing: bool,
    pub move_speed: i32,
    /// chunks: rpg::MoveRoute
    pub move_route: MoveRoute,
    /// Use custom move route
    pub move_route_overwrite: bool,
    /// Index of MoveEvent command route
    pub move_route_index: i32,
    /// Boolean - Repeating move route has been completed at least once
    pub move_route_finished: bool,
    /// When true the sprite is not displayed
    pub sprite_hidden: bool,
    /// Whether the move route (MoveEvent or defined route) activated through mode. Almost the same as 0x33 (through). 0x2F represents that by MoveEvent the through mode has been activated; but 0x33 is what's actually checked for collisions. In several cases; 0x33 will be changed to indicate a condition in which an event or the hero is in through mode through other means than a MoveEvent; which can be: an event with an empty page being activated; player pressing Ctrl in test play; hero entering or exiting a vehicle (only very briefly)
    pub move_route_through: bool,
    pub anim_paused: i32,
    /// Can go through anything
    pub through: bool,
    pub stop_count: i32,
    pub anim_count: i32,
    /// 2^move_frequency unless it's a random move route - Once stop_count reaches it; the next move command is executed
    pub max_stop_count: i32,
    pub jumping: bool,
    pub begin_jump_x: i32,
    pub begin_jump_y: i32,
    /// Indicates paused movement for an event; set while the player is talking to the event so that it won't run away
    pub pause: bool,
    pub flying: bool,
    pub sprite_name: String,
    pub sprite_id: i32,
    /// Flag whether an event (the hero is also an event) in the current frame processed their movement actions (may also be none). This is required because events are asked every frame to initiate their next movement step if required; but not necessarily in order; because checking passability for an event trying to move onto another tile will trigger any event's movement initiation which is on the target tile (because this way the target event may move away; allowing the other event to move to that tile). This flag ensures that every event processes their possible movements only once per frame even if it was already asked to do so out of order as part of another event's movement initiation.
    pub processed: bool,
    pub flash_red: i32,
    pub flash_green: i32,
    pub flash_blue: i32,
    pub flash_current_level: f64,
    pub flash_time_left: i32,
    /// Tracks how often the current move operation in a move route failed
    pub easyrpg_move_failure_count: i32,
    /// The original map id of a cloned event
    pub easyrpg_clone_map_id: u32,
    /// The original event id of a cloned event
    pub easyrpg_clone_event_id: u32,
    /// Runtime changes to the engine config
    pub easyrpg_runtime_flags: EasyRpgEventRuntimeFlags,
    /// Name of the cloned event
    pub easyrpg_clone_event_name: String,
}

impl Default for SaveMapEventBase {
    fn default() -> Self {
        Self {
            active: true,
            map_id: 0,
            position_x: 0,
            position_y: 0,
            direction: 2,
            facing: 2,
            anim_frame: 1,
            transparency: 0,
            remaining_step: 0,
            move_frequency: 2,
            layer: 1,
            overlap_forbidden: false,
            animation_type: 0,
            lock_facing: false,
            move_speed: 4,
            move_route: MoveRoute::default(),
            move_route_overwrite: false,
            move_route_index: 0,
            move_route_finished: false,
            sprite_hidden: false,
            move_route_through: false,
            anim_paused: 0,
            through: false,
            stop_count: 0,
            anim_count: 0,
            max_stop_count: 0,
            jumping: false,
            begin_jump_x: 0,
            begin_jump_y: 0,
            pause: false,
            flying: false,
            sprite_name: String::new(),
            sprite_id: 0,
            processed: false,
            flash_red: 100,
            flash_green: 100,
            flash_blue: 100,
            flash_current_level: 0.0,
            flash_time_left: 0,
            easyrpg_move_failure_count: 0,
            easyrpg_clone_map_id: 0,
            easyrpg_clone_event_id: 0,
            easyrpg_runtime_flags: EasyRpgEventRuntimeFlags::default(),
            easyrpg_clone_event_name: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct EasyRpgEventRuntimeFlags {
    pub reserved_1: bool,
}

flags!(EasyRpgEventRuntimeFlags, "SaveMapEventBase_EasyRpgEventRuntime_Flags", {
    reserved_1,
});

record!(SaveMapEventBase, {
    0x01 active,
    0x0B map_id ALWAYS,
    0x0C position_x ALWAYS,
    0x0D position_y ALWAYS,
    0x15 direction ALWAYS,
    0x16 facing ALWAYS,
    0x17 anim_frame,
    0x18 transparency,
    0x1F remaining_step,
    0x20 move_frequency,
    0x21 layer ALWAYS,
    0x22 overlap_forbidden,
    0x23 animation_type ALWAYS,
    0x24 lock_facing,
    0x25 move_speed ALWAYS,
    0x29 move_route ALWAYS,
    0x2A move_route_overwrite,
    0x2B move_route_index,
    0x2C move_route_finished,
    0x2E sprite_hidden,
    0x2F move_route_through,
    0x30 anim_paused,
    0x33 through,
    0x34 stop_count,
    0x35 anim_count,
    0x36 max_stop_count,
    0x3D jumping,
    0x3E begin_jump_x,
    0x3F begin_jump_y,
    0x47 pause,
    0x48 flying,
    0x49 sprite_name IN_PLACE,
    0x4A sprite_id,
    0x4B processed,
    0x51 flash_red,
    0x52 flash_green,
    0x53 flash_blue,
    0x54 flash_current_level,
    0x55 flash_time_left,
    0xC9 easyrpg_move_failure_count,
    0xCA easyrpg_clone_map_id,
    0xCB easyrpg_clone_event_id,
    0xCC easyrpg_runtime_flags,
    0xCD easyrpg_clone_event_name,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveMapEvent {
    pub base: SaveMapEventBase,
    pub id: i32,
    /// If true; this event is waiting for foreground execution.
    pub waiting_execution: bool,
    /// Index of custom move route
    pub original_move_route_index: i32,
    /// If true; this event was started by the decision key.
    pub triggered_by_decision_key: bool,
    pub parallel_event_execstate: SaveEventExecState,
}

record!(SaveMapEvent, id, {
    0x01 base.active,
    0x0B base.map_id ALWAYS,
    0x0C base.position_x ALWAYS,
    0x0D base.position_y ALWAYS,
    0x15 base.direction ALWAYS,
    0x16 base.facing ALWAYS,
    0x17 base.anim_frame,
    0x18 base.transparency,
    0x1F base.remaining_step,
    0x20 base.move_frequency,
    0x21 base.layer ALWAYS,
    0x22 base.overlap_forbidden,
    0x23 base.animation_type ALWAYS,
    0x24 base.lock_facing,
    0x25 base.move_speed ALWAYS,
    0x29 base.move_route ALWAYS,
    0x2A base.move_route_overwrite,
    0x2B base.move_route_index,
    0x2C base.move_route_finished,
    0x2E base.sprite_hidden,
    0x2F base.move_route_through,
    0x30 base.anim_paused,
    0x33 base.through,
    0x34 base.stop_count,
    0x35 base.anim_count,
    0x36 base.max_stop_count,
    0x3D base.jumping,
    0x3E base.begin_jump_x,
    0x3F base.begin_jump_y,
    0x47 base.pause,
    0x48 base.flying,
    0x49 base.sprite_name IN_PLACE,
    0x4A base.sprite_id,
    0x4B base.processed,
    0x51 base.flash_red,
    0x52 base.flash_green,
    0x53 base.flash_blue,
    0x54 base.flash_current_level,
    0x55 base.flash_time_left,
    0xC9 base.easyrpg_move_failure_count,
    0xCA base.easyrpg_clone_map_id,
    0xCB base.easyrpg_clone_event_id,
    0xCC base.easyrpg_runtime_flags,
    0xCD base.easyrpg_clone_event_name,
    0x65 waiting_execution,
    0x66 original_move_route_index,
    0x67 triggered_by_decision_key,
    0x6C parallel_event_execstate ALWAYS,
});

#[derive(Clone, Debug, PartialEq)]
pub struct SaveMapInfo {
    pub position_x: i32,
    pub position_y: i32,
    pub encounter_steps: i32,
    pub chipset_id: i32,
    /// ? array
    pub events: Vec<SaveMapEvent>,
    /// ? [00 01 02 ... 8E 8F]
    pub lower_tiles: Vec<u8>,
    pub upper_tiles: Vec<u8>,
    pub parallax_name: String,
    pub parallax_horz: bool,
    pub parallax_vert: bool,
    pub parallax_horz_auto: bool,
    pub parallax_horz_speed: i32,
    pub parallax_vert_auto: bool,
    pub parallax_vert_speed: i32,
}

impl Default for SaveMapInfo {
    fn default() -> Self {
        Self {
            position_x: 0,
            position_y: 0,
            encounter_steps: -1,
            chipset_id: 0,
            events: Vec::new(),
            lower_tiles: (0..144).collect(),
            upper_tiles: (0..144).collect(),
            parallax_name: String::new(),
            parallax_horz: false,
            parallax_vert: false,
            parallax_horz_auto: false,
            parallax_horz_speed: 0,
            parallax_vert_auto: false,
            parallax_vert_speed: 0,
        }
    }
}

record!(SaveMapInfo, {
    0x01 position_x,
    0x02 position_y,
    0x03 encounter_steps,
    0x05 chipset_id,
    0x0B events ALWAYS,
    0x15 lower_tiles ALWAYS,
    0x16 upper_tiles ALWAYS,
    0x20 parallax_name IN_PLACE,
    0x21 parallax_horz,
    0x22 parallax_vert,
    0x23 parallax_horz_auto,
    0x24 parallax_horz_speed,
    0x25 parallax_vert_auto,
    0x26 parallax_vert_speed,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveCommonEvent {
    pub id: i32,
    pub parallel_event_execstate: SaveEventExecState,
}

record!(SaveCommonEvent, id, {
    0x01 parallel_event_execstate ALWAYS,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SavePanorama {
    /// Panorama X position
    pub pan_x: i32,
    /// Panorama Y position
    pub pan_y: i32,
}

record!(SavePanorama, {
    0x01 pan_x,
    0x02 pan_y,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Save {
    pub title: SaveTitle,
    pub system: SaveSystem,
    pub screen: SaveScreen,
    pub pictures: Vec<SavePicture>,
    pub party_location: SavePartyLocation,
    pub boat_location: SaveVehicleLocation,
    pub ship_location: SaveVehicleLocation,
    pub airship_location: SaveVehicleLocation,
    pub actors: Vec<SaveActor>,
    pub inventory: SaveInventory,
    pub targets: Vec<SaveTarget>,
    pub map_info: SaveMapInfo,
    /// Used to store panorama position data. Used by RPG_RT 2k3 1.12 in other versions an empty object.
    pub panorama: SavePanorama,
    pub foreground_event_execstate: SaveEventExecState,
    pub common_events: Vec<SaveCommonEvent>,
    /// Additional save data written by EasyRPG Player
    pub easyrpg_data: SaveEasyRpgData,
}

record!(Save, {
    0x64 title,
    0x65 system ALWAYS,
    0x66 screen ALWAYS,
    0x67 pictures ALWAYS,
    0x68 party_location ALWAYS,
    0x69 boat_location ALWAYS,
    0x6A ship_location ALWAYS,
    0x6B airship_location ALWAYS,
    0x6C actors ALWAYS,
    0x6D inventory ALWAYS,
    0x6E targets ALWAYS,
    0x6F map_info ALWAYS,
    0x70 panorama ALWAYS,
    0x71 foreground_event_execstate ALWAYS,
    0x72 common_events ALWAYS,
    0xC8 easyrpg_data,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveEasyRpgData {
    /// Savegame version
    pub version: i32,
    /// Codepage used to store text in the savegame data
    pub codepage: i32,
    /// User generated windows e.g. through ShowStringPicture
    pub windows: Vec<SaveEasyRpgWindow>,
}

record!(SaveEasyRpgData, {
    0x01 version,
    0x02 codepage,
    0x64 windows,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SaveEasyRpgWindow {
    pub id: i32,
    /// Texts to render
    pub texts: Vec<SaveEasyRpgText>,
    /// Window width (px)
    pub width: i32,
    /// Window height (px)
    pub height: i32,
    pub system_name: String,
    pub message_stretch: i32,
    /// Various window settings
    pub flags: SaveEasyRpgWindowFlags,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SaveEasyRpgWindowFlags {
    pub draw_frame: bool,
    pub border_margin: bool,
}

impl Default for SaveEasyRpgWindowFlags {
    fn default() -> Self {
        Self {
            draw_frame: true,
            border_margin: true,
        }
    }
}

flags!(SaveEasyRpgWindowFlags, "SaveEasyRpgWindow_Flags", {
    draw_frame,
    border_margin,
});

record!(SaveEasyRpgWindow, id, {
    0x01 texts,
    0x02 width,
    0x03 height,
    0x04 system_name,
    0x05 message_stretch,
    0x06 flags,
});

#[derive(Clone, Debug, PartialEq)]
pub struct SaveEasyRpgText {
    /// Text to render
    pub text: String,
    pub position_x: i32,
    pub position_y: i32,
    /// Font to use for rendering
    pub font_name: String,
    /// Font size
    pub font_size: i32,
    /// Additional spacing between letters
    pub letter_spacing: i32,
    /// Additional spacing between lines
    pub line_spacing: i32,
    /// Various text settings
    pub flags: SaveEasyRpgTextFlags,
}

impl Default for SaveEasyRpgText {
    fn default() -> Self {
        Self {
            text: String::new(),
            position_x: 0,
            position_y: 0,
            font_name: String::new(),
            font_size: 12,
            letter_spacing: 0,
            line_spacing: 4,
            flags: SaveEasyRpgTextFlags::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SaveEasyRpgTextFlags {
    pub draw_gradient: bool,
    pub draw_shadow: bool,
    pub bold: bool,
    pub italic: bool,
}

impl Default for SaveEasyRpgTextFlags {
    fn default() -> Self {
        Self {
            draw_gradient: true,
            draw_shadow: true,
            bold: false,
            italic: false,
        }
    }
}

flags!(SaveEasyRpgTextFlags, "SaveEasyRpgText_Flags", {
    draw_gradient,
    draw_shadow,
    bold,
    italic,
});

record!(SaveEasyRpgText, {
    0x01 text,
    0x02 position_x,
    0x03 position_y,
    0x04 font_name,
    0x05 font_size,
    0x06 letter_spacing,
    0x07 line_spacing,
    0x08 flags,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Rect {
    pub l: u32,
    pub t: u32,
    pub r: u32,
    pub b: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Encounter {
    pub id: i32,
    pub troop_id: i32,
}

impl Default for Encounter {
    fn default() -> Self {
        Self { id: 0, troop_id: 1 }
    }
}

record!(Encounter, id, {
    0x01 troop_id,
});

#[derive(Clone, Debug, PartialEq)]
pub struct MapInfo {
    pub id: i32,
    /// String. Note: Map ID 0 used to be game title but it should be ignored (TreeCtrl dummy editor dumped data); always use RPG_RT.ini GameTitle instead
    pub name: String,
    /// Integer. Used to inherit parent map properties
    pub parent_map: i32,
    /// Integer. Dummy editor dumped data. Branch indentation level in TreeCtrl
    pub indentation: i32,
    pub r#type: i32,
    /// Integer. Editor only
    pub scrollbar_x: i32,
    /// Integer. Editor only
    pub scrollbar_y: i32,
    /// Flag. Editor only
    pub expanded_node: bool,
    /// Integer. 0=inherit; 1=from event; 2=specified in 0x0C
    pub music_type: i32,
    pub music: Music,
    /// Integer. 0=inherit; 1=from terrain ldb data; 2=specified in 0x16
    pub background_type: i32,
    pub background_name: String,
    /// Flag. 0=inherit; 1=allow; 2=disallow
    pub teleport: i32,
    /// Flag. 0=inherit; 1=allow; 2=disallow
    pub escape: i32,
    /// Flag. 0=inherit; 1=allow; 2=disallow
    pub save: i32,
    pub encounters: Vec<Encounter>,
    /// 0=Encounters Disabled; 1=Encounter Rate for the map
    pub encounter_steps: i32,
    /// Uint32 x 4 (Left; Top; Right; Bottom). Normal map (non-area) is 0; 0; 0; 0
    pub area_rect: Rect,
}

impl Default for MapInfo {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            parent_map: 0,
            indentation: 0,
            r#type: 0,
            scrollbar_x: 0,
            scrollbar_y: 0,
            expanded_node: false,
            music_type: 0,
            music: Music::default(),
            background_type: 0,
            background_name: String::new(),
            teleport: 0,
            escape: 0,
            save: 0,
            encounters: Vec::new(),
            encounter_steps: 25,
            area_rect: Rect::default(),
        }
    }
}

impl MapInfo {
    pub const MUSIC_TYPE_PARENT: i32 = 0;
    pub const MUSIC_TYPE_EVENT: i32 = 1;
    pub const MUSIC_TYPE_SPECIFIC: i32 = 2;
    pub const BGM_TYPE_PARENT: i32 = 0;
    pub const BGM_TYPE_TERRAIN: i32 = 1;
    pub const BGM_TYPE_SPECIFIC: i32 = 2;
    pub const TRI_STATE_PARENT: i32 = 0;
    pub const TRI_STATE_ALLOW: i32 = 1;
    pub const TRI_STATE_FORBID: i32 = 2;
}

record!(MapInfo, id, {
    0x01 name,
    0x02 parent_map,
    0x03 indentation,
    0x04 r#type,
    0x05 scrollbar_x,
    0x06 scrollbar_y,
    0x07 expanded_node,
    0x0B music_type ALWAYS,
    0x0C music ALWAYS,
    0x15 background_type ALWAYS,
    0x16 background_name,
    0x1F teleport ALWAYS,
    0x20 escape ALWAYS,
    0x21 save ALWAYS,
    0x29 encounters ALWAYS,
    0x2C encounter_steps,
    0x33 area_rect ALWAYS,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Start {
    pub party_map_id: i32,
    pub party_x: i32,
    pub party_y: i32,
    pub boat_map_id: i32,
    pub boat_x: i32,
    pub boat_y: i32,
    pub ship_map_id: i32,
    pub ship_x: i32,
    pub ship_y: i32,
    pub airship_map_id: i32,
    pub airship_x: i32,
    pub airship_y: i32,
}

record!(Start, {
    0x01 party_map_id,
    0x02 party_x,
    0x03 party_y,
    0x0B boat_map_id,
    0x0C boat_x,
    0x0D boat_y,
    0x15 ship_map_id,
    0x16 ship_x,
    0x17 ship_y,
    0x1F airship_map_id,
    0x20 airship_x,
    0x21 airship_y,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TreeMap {
    pub maps: Vec<MapInfo>,
    pub tree_order: Vec<i32>,
    pub active_node: i32,
    pub start: Start,
}

impl TreeMap {
    pub const MAP_TYPE_ROOT: i32 = 0;
    pub const MAP_TYPE_MAP: i32 = 1;
    pub const MAP_TYPE_AREA: i32 = 2;
}

/// Makes every structure by its name in liblcf, for the comparison with the original.
pub(crate) const STRUCTS: &[(&str, Create)] = &[
    ("Actor", || Box::new(Actor::default())),
    ("Animation", || Box::new(Animation::default())),
    ("AnimationCellData", || {
        Box::new(AnimationCellData::default())
    }),
    ("AnimationFrame", || Box::new(AnimationFrame::default())),
    ("AnimationTiming", || Box::new(AnimationTiming::default())),
    ("Attribute", || Box::new(Attribute::default())),
    ("BattleCommand", || Box::new(BattleCommand::default())),
    ("BattleCommands", || Box::new(BattleCommands::default())),
    ("BattlerAnimation", || Box::new(BattlerAnimation::default())),
    ("BattlerAnimationItemSkill", || {
        Box::new(BattlerAnimationItemSkill::default())
    }),
    ("BattlerAnimationPose", || {
        Box::new(BattlerAnimationPose::default())
    }),
    ("BattlerAnimationWeapon", || {
        Box::new(BattlerAnimationWeapon::default())
    }),
    ("Chipset", || Box::new(Chipset::default())),
    ("Class", || Box::new(Class::default())),
    ("CommonEvent", || Box::new(CommonEvent::default())),
    ("Database", || Box::new(Database::default())),
    ("Encounter", || Box::new(Encounter::default())),
    ("Enemy", || Box::new(Enemy::default())),
    ("EnemyAction", || Box::new(EnemyAction::default())),
    ("Equipment", || Box::new(Equipment::default())),
    ("Event", || Box::new(Event::default())),
    ("EventCommand", || Box::new(EventCommand::default())),
    ("EventPage", || Box::new(EventPage::default())),
    ("EventPageCondition", || {
        Box::new(EventPageCondition::default())
    }),
    ("Item", || Box::new(Item::default())),
    ("Learning", || Box::new(Learning::default())),
    ("Map", || Box::new(Map::default())),
    ("MapInfo", || Box::new(MapInfo::default())),
    ("MoveCommand", || Box::new(MoveCommand::default())),
    ("MoveRoute", || Box::new(MoveRoute::default())),
    ("Music", || Box::new(Music::default())),
    ("Parameters", || Box::new(Parameters::default())),
    ("Rect", || Box::new(Rect::default())),
    ("Save", || Box::new(Save::default())),
    ("SaveActor", || Box::new(SaveActor::default())),
    ("SaveCommonEvent", || Box::new(SaveCommonEvent::default())),
    ("SaveEasyRpgData", || Box::new(SaveEasyRpgData::default())),
    ("SaveEasyRpgText", || Box::new(SaveEasyRpgText::default())),
    ("SaveEasyRpgWindow", || {
        Box::new(SaveEasyRpgWindow::default())
    }),
    ("SaveEventExecFrame", || {
        Box::new(SaveEventExecFrame::default())
    }),
    ("SaveEventExecState", || {
        Box::new(SaveEventExecState::default())
    }),
    ("SaveInventory", || Box::new(SaveInventory::default())),
    ("SaveMapEvent", || Box::new(SaveMapEvent::default())),
    ("SaveMapEventBase", || Box::new(SaveMapEventBase::default())),
    ("SaveMapInfo", || Box::new(SaveMapInfo::default())),
    ("SavePanorama", || Box::new(SavePanorama::default())),
    ("SavePartyLocation", || {
        Box::new(SavePartyLocation::default())
    }),
    ("SavePicture", || Box::new(SavePicture::default())),
    ("SaveScreen", || Box::new(SaveScreen::default())),
    ("SaveSystem", || Box::new(SaveSystem::default())),
    ("SaveTarget", || Box::new(SaveTarget::default())),
    ("SaveTitle", || Box::new(SaveTitle::default())),
    ("SaveVehicleLocation", || {
        Box::new(SaveVehicleLocation::default())
    }),
    ("Skill", || Box::new(Skill::default())),
    ("Sound", || Box::new(Sound::default())),
    ("Start", || Box::new(Start::default())),
    ("State", || Box::new(State::default())),
    ("StringVariable", || Box::new(StringVariable::default())),
    ("Switch", || Box::new(Switch::default())),
    ("System", || Box::new(System::default())),
    ("Terms", || Box::new(Terms::default())),
    ("Terrain", || Box::new(Terrain::default())),
    ("TestBattler", || Box::new(TestBattler::default())),
    ("TreeMap", || Box::new(TreeMap::default())),
    ("Troop", || Box::new(Troop::default())),
    ("TroopMember", || Box::new(TroopMember::default())),
    ("TroopPage", || Box::new(TroopPage::default())),
    ("TroopPageCondition", || {
        Box::new(TroopPageCondition::default())
    }),
    ("Variable", || Box::new(Variable::default())),
];
