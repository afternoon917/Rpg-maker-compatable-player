//! Engine and patches of a game: `src/game_config_game.cpp`. The settings of the player
//! itself (`src/game_config.cpp`) come in M4; here they have their defaults.

use super::command_line::Parser;
use crate::engine::env::{GameConfig, engine_type};
use crate::engine::output;
use crate::files::path;
use crate::text::Ini;

/// `Game_ConfigGame::Initialize`: `EasyRPG.ini` of the game, then the command line.
pub fn load(ini: Option<&Ini>, args: &[String]) -> GameConfig {
    let mut config = GameConfig::default();
    match ini {
        Some(ini) if ini.error_line() != 0 => {
            output::debug(format_args!("Failed to parse ini config file EasyRPG.ini"));
        }
        Some(ini) => load_from_ini(&mut config, ini),
        None => {}
    }
    load_from_args(&mut config, args);
    config.engine = engine_of(&config.engine_str);
    config
}

/// `NONE` for an unknown name, so that the engine is detected.
fn engine_of(name: &str) -> i32 {
    use engine_type::{ENGLISH, MAJOR_UPDATED, NONE, RPG2K, RPG2K3};
    match name {
        "rpg2k" | "2000" => RPG2K,
        "rpg2kv150" | "2000v150" => RPG2K | MAJOR_UPDATED,
        "rpg2ke" | "2000e" => RPG2K | MAJOR_UPDATED | ENGLISH,
        "rpg2k3" | "2003" => RPG2K3,
        "rpg2k3v105" | "2003v105" => RPG2K3 | MAJOR_UPDATED,
        "rpg2k3e" | "2003e" => RPG2K3 | MAJOR_UPDATED | ENGLISH,
        _ => NONE,
    }
}

/// `Game_ConfigGame::LoadFromStream`
fn load_from_ini(config: &mut GameConfig, ini: &Ini) {
    let text = |name| {
        let value = ini.get("Game", name)?;
        Some(String::from_utf8_lossy(value).into_owned())
    };
    let flag = |section, name| {
        ini.get(section, name)?;
        Some(ini.get_boolean(section, name).unwrap_or(false))
    };
    config.new_game = flag("Game", "NewGame").unwrap_or(config.new_game);
    config.engine_str = text("Engine").unwrap_or_default();
    config.engine_path = text("EnginePath").unwrap_or_default();
    config.fake_resolution = flag("Game", "FakeResolution").unwrap_or(config.fake_resolution);

    for (patch, name) in [
        (&mut config.patch_easyrpg, "EasyRPG"),
        (&mut config.patch_dynrpg, "DynRPG"),
        (&mut config.patch_common_this_event, "CommonThisEvent"),
        (&mut config.patch_unlock_pics, "PicUnlock"),
        (&mut config.patch_key_patch, "KeyPatch"),
        (&mut config.patch_rpg2k3_commands, "RPG2k3Commands"),
    ] {
        if let Some(value) = flag("Patch", name) {
            *patch = value;
            config.patch_override = true;
        }
    }
    let mut number = |patch: &mut i32, name: &str| {
        if ini.get("Patch", name).is_some() {
            // What is too large for `int` loses its upper bits
            *patch = ini.get_integer("Patch", name).unwrap_or(0) as i32;
            config.patch_override = true;
        }
    };
    number(&mut config.patch_maniac, "Maniac");
    number(&mut config.patch_anti_lag_switch, "AntiLagSwitch");
    number(&mut config.patch_direct_menu, "DirectMenu");
    number(&mut config.patch_better_aep, "BetterAEP");
    number(&mut config.patch_powermode, "PowerMode2003");
    number(
        &mut config.patch_encounter_random_alert_sw,
        "EncounterAlert.Switch",
    );
    number(
        &mut config.patch_encounter_random_alert_var,
        "EncounterAlert.Var",
    );
    number(&mut config.patch_monsca_maxhp, "MonSca.MaxHP");
    number(&mut config.patch_monsca_maxsp, "MonSca.MaxSP");
    number(&mut config.patch_monsca_atk, "MonSca.Attack");
    number(&mut config.patch_monsca_def, "MonSca.Defense");
    number(&mut config.patch_monsca_spi, "MonSca.Spirit");
    number(&mut config.patch_monsca_agi, "MonSca.Agility");
    number(&mut config.patch_monsca_exp, "MonSca.Experience");
    number(&mut config.patch_monsca_gold, "MonSca.Money");
    number(&mut config.patch_monsca_item, "MonSca.ItemId");
    number(&mut config.patch_monsca_droprate, "MonSca.ItemDropRate");
    number(&mut config.patch_monsca_levelscaling, "MonSca.LevelScaling");
    number(&mut config.patch_monsca_plus, "MonSca.Plus");
    number(&mut config.patch_explus_var, "EXPlus.VarExpBoost");
    number(&mut config.patch_explusplus_var, "EXPlus.VarActorInParty");
    number(
        &mut config.patch_guardrevamp_normal,
        "GuardRevamp.NormalDefense",
    );
    number(
        &mut config.patch_guardrevamp_strong,
        "GuardRevamp.StrongDefense",
    );
}

/// The options of one of the patches in `src/game_runtime_patches.h`: value, option and what
/// the value is without the option.
type PatchArg<'a> = (&'a mut i32, &'static str, i32);

fn encounter_alert(config: &mut GameConfig) -> Vec<PatchArg<'_>> {
    vec![
        (&mut config.patch_encounter_random_alert_sw, "-sw", 1018),
        (&mut config.patch_encounter_random_alert_var, "-var", 3355),
    ]
}

fn monsca(config: &mut GameConfig) -> Vec<PatchArg<'_>> {
    vec![
        (&mut config.patch_monsca_maxhp, "-maxhp", 1001),
        (&mut config.patch_monsca_maxsp, "-maxsp", 1002),
        (&mut config.patch_monsca_atk, "-atk", 1003),
        (&mut config.patch_monsca_def, "-def", 1004),
        (&mut config.patch_monsca_spi, "-spi", 1005),
        (&mut config.patch_monsca_agi, "-agi", 1006),
        (&mut config.patch_monsca_exp, "-exp", 1007),
        (&mut config.patch_monsca_gold, "-gold", 1008),
        (&mut config.patch_monsca_item, "-item", 1009),
        (&mut config.patch_monsca_droprate, "-droprate", 1010),
        (&mut config.patch_monsca_levelscaling, "-lvlscale", 1001),
        (&mut config.patch_monsca_plus, "-plus", 0),
    ]
}

fn explus(config: &mut GameConfig) -> Vec<PatchArg<'_>> {
    vec![
        // Both have the same option: the first use is for the first, the next for the second
        (&mut config.patch_explus_var, "-var", 3333),
        (&mut config.patch_explusplus_var, "-var", 3332),
    ]
}

fn guardrevamp(config: &mut GameConfig) -> Vec<PatchArg<'_>> {
    vec![
        (&mut config.patch_guardrevamp_normal, "-normal", 50),
        (&mut config.patch_guardrevamp_strong, "-strong", 25),
    ]
}

/// Name, options to switch it on and off, further options
type RuntimePatch = (
    &'static str,
    [&'static str; 2],
    fn(&mut GameConfig) -> Vec<PatchArg<'_>>,
);

const RUNTIME_PATCHES: [RuntimePatch; 4] = [
    (
        "Encounter Randomness Alert",
        ["--patch-encounter-alert", "--no-patch-encounter-alert"],
        encounter_alert,
    ),
    ("MonSca", ["--patch-monsca", "--no-patch-monsca"], monsca),
    ("EXPlus", ["--patch-explus", "--no-patch-explus"], explus),
    (
        "GuardRevamp",
        ["--patch-guardrevamp", "--no-patch-guardrevamp"],
        guardrevamp,
    ),
];

/// `RuntimePatches::ParseFromCommandLine`
fn parse_runtime_patch(parser: &mut Parser, config: &mut GameConfig) -> bool {
    for (_, names, args) in RUNTIME_PATCHES {
        let Some(arg) = parser.next(&names, 1) else {
            continue;
        };
        let mut args = args(config);
        for (patch, _, default) in &mut args {
            **patch = if arg.is_on() { *default } else { 0 };
        }
        let mut found = arg.is_on();
        while found {
            found = false;
            for (patch, name, _) in &mut args {
                if let Some(arg) = parser.next(&[name], 1) {
                    found = true;
                    **patch = arg.number(0).unwrap_or(**patch);
                }
            }
        }
        return true;
    }
    false
}

/// `Game_ConfigGame::LoadFromArgs`
fn load_from_args(config: &mut GameConfig, args: &[String]) {
    let mut parser = Parser::new(args);
    while !parser.is_done() {
        if let Some(arg) = parser.next(&["--new-game", "--no-new-game"], 0) {
            config.new_game = arg.is_on();
        } else if let Some(arg) = parser.next(&["--engine"], 1) {
            if let Some(engine) = arg.values.first() {
                config.engine_str = engine.clone();
            }
        } else if let Some(arg) = parser.next(&["--engine-path"], 1) {
            if let Some(engine_path) = arg.values.first().map(|path| path::canonical(path))
                && !engine_path.is_empty()
            {
                config.engine_path = engine_path;
            }
        } else if parser.next(&["--no-patch"], 0).is_some() {
            config.patch_support = false;
            config.patch_override = true;
        } else if let Some(arg) = parser.next(&["--patch-easyrpg", "--no-patch-easyrpg"], 0) {
            config.patch_easyrpg = arg.is_on();
            config.patch_override = true;
        } else if let Some(is_set) = parse_patch(&mut parser, config) {
            config.patch_override |= is_set;
        } else {
            parser.skip();
        }
    }
    if !config.patch_support {
        // It also locks these patches: only what comes here is left
        let old = std::mem::take(config);
        *config = GameConfig {
            new_game: old.new_game,
            engine_str: old.engine_str,
            engine_path: old.engine_path,
            fake_resolution: old.fake_resolution,
            patch_easyrpg: old.patch_easyrpg,
            patch_support: false,
            patch_override: true,
            ..Default::default()
        };
    }
}

/// `PrintActivePatches`: names and numbers of the patches that are on, for the log.
pub fn describe_patches(config: &mut GameConfig) -> String {
    let flags = [
        ("EasyRPG", config.patch_easyrpg),
        ("Destiny Patch", config.patch_destiny),
        ("DynRPG", config.patch_dynrpg),
        ("Common This Event", config.patch_common_this_event),
        ("Unlock Pictures", config.patch_unlock_pics),
        ("Ineluki Key Patch", config.patch_key_patch),
        ("RPG2k3 Event Commands", config.patch_rpg2k3_commands),
        ("Power Mode 2003", config.patch_powermode != 0),
    ];
    let flags = flags.iter().filter(|(_, is_on)| *is_on);
    let mut patches: Vec<String> = flags.map(|(name, _)| name.to_string()).collect();
    let numbers = [
        ("Maniac Patch", config.patch_maniac),
        ("Anti-Lag Switch", config.patch_anti_lag_switch),
        ("Direct Menu", config.patch_direct_menu),
        ("BetterAEP", config.patch_better_aep),
    ];
    let numbers = numbers.iter().filter(|&&(_, number)| number > 0);
    patches.extend(numbers.map(|(name, number)| format!("{name} ({number})")));
    for (name, _, args) in RUNTIME_PATCHES {
        let args = args(config);
        if args.iter().any(|(number, ..)| **number > 0) {
            let numbers: Vec<_> = args.iter().map(|(number, ..)| number.to_string()).collect();
            patches.push(format!("{name} ({})", numbers.join(", ")));
        }
    }
    if patches.is_empty() {
        return "None".into();
    }
    patches.join(", ")
}

/// The options of patches that `--no-patch` switches off. `None` if the next argument is not
/// one, `Some(false)` if it has no effect.
fn parse_patch(parser: &mut Parser, config: &mut GameConfig) -> Option<bool> {
    let flags: [(&mut bool, &[&str]); 5] = [
        (
            &mut config.patch_dynrpg,
            &["--patch-dynrpg", "--no-patch-dynrpg"],
        ),
        (
            &mut config.patch_common_this_event,
            &["--patch-common-this", "--no-patch-common-this"],
        ),
        (
            &mut config.patch_unlock_pics,
            &["--patch-pic-unlock", "--no-patch-pic-unlock"],
        ),
        (
            &mut config.patch_key_patch,
            &["--patch-key-patch", "--no-patch-key-patch"],
        ),
        (
            &mut config.patch_rpg2k3_commands,
            &[
                "--patch-rpg2k3-cmds",
                "--patch-rpg2k3-commands",
                "--no-patch-rpg2k3-cmds",
                "--no-patch-rpg2k3-commands",
            ],
        ),
    ];
    for (patch, names) in flags {
        if let Some(arg) = parser.next(names, 0) {
            *patch = arg.is_on();
            return Some(true);
        }
    }
    if let Some(arg) = parser.next(&["--patch-maniac", "--no-patch-maniac"], 1) {
        config.patch_maniac = match arg.is_on() {
            true => arg.number(0).unwrap_or(1),
            false => 0,
        };
        return Some(true);
    }
    if let Some(arg) = parser.next(&["--patch-powermode", "--no-patch-powermode"], 0) {
        config.patch_powermode = i32::from(arg.is_on());
        return Some(true);
    }
    let numbers = [
        (
            &mut config.patch_anti_lag_switch,
            ["--patch-antilag-switch", "--no-patch-antilag-switch"],
        ),
        (
            &mut config.patch_direct_menu,
            ["--patch-direct-menu", "--no-patch-direct-menu"],
        ),
        (
            &mut config.patch_better_aep,
            ["--patch-better-aep", "--no-patch-better-aep"],
        ),
    ];
    for (patch, names) in numbers {
        if let Some(arg) = parser.next(&names, 1) {
            let value = if arg.is_on() { arg.number(0) } else { Some(0) };
            *patch = value.unwrap_or(*patch);
            return Some(value.is_some());
        }
    }
    if parse_runtime_patch(parser, config) {
        return Some(true);
    }
    // Only for old command lines
    let arg = parser.next(&["--patch"], 6)?;
    for name in arg.values {
        match name.as_str() {
            "dynrpg" => config.patch_dynrpg = true,
            "maniac" => config.patch_maniac = 1,
            "common-this" => config.patch_common_this_event = true,
            "pic-unlock" => config.patch_unlock_pics = true,
            "key-patch" => config.patch_key_patch = true,
            "rpg2k3-cmds" | "rpg2k3-commands" => config.patch_rpg2k3_commands = true,
            _ => {}
        }
    }
    Some(true)
}
