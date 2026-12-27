//! The DynRPG patch: `src/game_dynrpg.cpp`. Its plugins are programs for Windows, so the
//! original has some of them built in, and so has the port.
//!
//! While a plugin runs, all plugins are taken out of the game ([`with_plugins`]), so it can change
//! everything else. For switches and variables it takes [`set_switch`] and [`set_variable`].
//!
//! A plugin has `new(game, plugin)`, its constructor, which reads its section of [`settings`].
//! `plugin` is its place in `plugins`, for the [`Id::DynRpg`](super::view::list::Id::DynRpg) of
//! what it draws. [`Call`] has the arguments of a function.

mod call;
mod easyrpg;
mod file;
mod game_clock;
mod params;
mod parse;
mod particles_v1;
mod particles_v2;
mod text;

pub use call::{Call, strip_image_extension};

use super::game::{Game, InterpreterId};
use super::output;
use super::variables::{Op, Variables, WriteHook};
use super::view::list::Z;
use super::view::sprite_picture::SpritePicture;
use crate::gfx::bitmap::Bitmap;
use crate::text::Ini;
use std::collections::BTreeMap;

/// `Game_DynRpg`
#[derive(Default)]
pub struct DynRpg {
    pub plugins: Vec<Plugin>,
    /// `plugins_loaded`
    pub is_loaded: bool,
}

/// `DynRpgPlugin` and its heirs, in the order in which `InitPlugins` adds them
pub enum Plugin {
    /// The functions that the EasyRPG Player has itself
    EasyRpg,
    Text(text::TextPlugin),
    ParticlesV1(particles_v1::ParticlesV1),
    ParticlesV2(particles_v2::ParticlesV2),
    Params(params::ParamsPlugin),
    GameClock(game_clock::GameClock),
}

/// The file `DynRPG.ini` of the game, empty if there is none.
pub fn settings(game: &Game) -> Ini {
    let file = game.files.folder().open("DynRPG.ini", &[]);
    let bytes = file.and_then(|file| file.into_bytes());
    Ini::parse(&bytes.unwrap_or_default())
}

/// `HasPlugin`: `DynRPG.ini` decides if it has a section for the plugin, which turns it on unless
/// it says `Enabled=0`. Without the section a plugin that only acts when a comment calls it
/// (`by_comment`) is on, and another one if the game has its library.
fn has_plugin(game: &Game, settings: &Ini, name: &str, by_comment: bool) -> bool {
    if settings.has_section(name) {
        return settings.get_boolean(name, "Enabled").unwrap_or(true);
    }
    let library = format!("DynPlugins/{name}.dll");
    by_comment || game.files.folder().find(&library, &[]).is_some()
}

/// `InitPlugins`
fn init_plugins(game: &mut Game) {
    if game.dynrpg.is_loaded {
        return;
    }
    game.dynrpg.is_loaded = true;
    let is_dynrpg = game.env.is_patch_dynrpg();
    if is_dynrpg || game.env.has_easyrpg_extensions() {
        game.dynrpg.plugins.push(Plugin::EasyRpg);
    }
    if !is_dynrpg {
        return;
    }
    let settings = settings(game);
    macro_rules! add {
        ($plugin:path, $type:ty, $by_comment:literal) => {
            if has_plugin(game, &settings, <$type>::DLL_NAME, $by_comment) {
                let plugin = <$type>::new(game, game.dynrpg.plugins.len());
                game.dynrpg.plugins.push($plugin(plugin));
            }
        };
    }
    add!(Plugin::Text, text::TextPlugin, true);
    add!(Plugin::ParticlesV1, particles_v1::ParticlesV1, true);
    add!(Plugin::ParticlesV2, particles_v2::ParticlesV2, true);
    add!(Plugin::Params, params::ParamsPlugin, true);
    add!(Plugin::GameClock, game_clock::GameClock, false);
}

/// A plugin changes a switch. As in DynRPG the pages of events notice it when the next command of
/// an event changes a switch or variable (`PluginCall`).
pub fn set_switch(game: &mut Game, id: i32, value: bool) {
    game.switches.set(id, value);
    game.map.set_need_delayed_refresh_for_switch_change(id);
}

/// A plugin changes a variable, see [`set_switch`]. No other plugin is told.
pub fn set_variable(game: &mut Game, id: i32, value: i32) {
    game.variables.op(id, Op::Set, value);
    game.map.set_need_delayed_refresh_for_var_change(id);
}

impl Plugin {
    /// `GetIdentifier`: the name in saved games
    fn identifier(&self) -> &'static str {
        match self {
            Plugin::EasyRpg => easyrpg::IDENTIFIER,
            Plugin::Text(_) => text::TextPlugin::DLL_NAME,
            Plugin::ParticlesV1(_) => particles_v1::ParticlesV1::DLL_NAME,
            Plugin::ParticlesV2(_) => particles_v2::ParticlesV2::DLL_NAME,
            Plugin::Params(_) => params::ParamsPlugin::DLL_NAME,
            Plugin::GameClock(_) => game_clock::GameClock::DLL_NAME,
        }
    }

    fn load(&mut self, game: &mut Game, data: &[u8]) {
        match self {
            Plugin::EasyRpg => easyrpg::load(data),
            Plugin::Text(plugin) => plugin.load(game, data),
            _ => {}
        }
    }

    /// Nothing for a plugin that keeps nothing. The file names it nevertheless.
    fn save(&self, game: &Game) -> Vec<u8> {
        match self {
            Plugin::EasyRpg => easyrpg::save(),
            Plugin::Text(plugin) => plugin.save(game),
            _ => Vec::new(),
        }
    }
}

/// Runs `call` with the plugins outside of the game. What they write into variables is not told
/// to them (`PluginCall`).
fn with_plugins<T>(game: &mut Game, call: impl FnOnce(&mut Vec<Plugin>, &mut Game) -> T) -> T {
    let mut plugins = std::mem::take(&mut game.dynrpg.plugins);
    let hook = game.variables.set_write_hook(None);
    let result = call(&mut plugins, game);
    game.variables.set_write_hook(hook);
    game.dynrpg.plugins = plugins;
    result
}

/// `Invoke`: runs a comment that begins with `@`. The answer of the command.
pub fn invoke(game: &mut Game, id: InterpreterId, comment: &str) -> bool {
    init_plugins(game);
    let Some((function, args)) = parse::command(game, comment) else {
        return true;
    };
    let mut call = Call {
        function: &function,
        args: &args,
        comment,
        interpreter: id,
        yields: false,
    };
    if with_plugins(game, |plugins, game| {
        invoke_function(plugins, game, &mut call)
    }) {
        return !call.yields;
    }
    output::warning(format_args!("Unsupported DynRPG function: {function}"));
    true
}

/// Asks one plugin after the other. False if none has the function.
fn invoke_function(plugins: &mut [Plugin], game: &mut Game, call: &mut Call) -> bool {
    let mut inner = *call;
    // `@call function, ...` of the first plugin is the function itself (`EasyCall`)
    while inner.function == "call" && matches!(plugins.first(), Some(Plugin::EasyRpg)) {
        let function = inner.args_or_default::<(&str,)>(0).0.0;
        if function.is_empty() {
            output::warning(format_args!("call: Empty RPGSS function name"));
            return true;
        }
        inner = Call {
            function,
            ..inner.skip(1)
        };
    }
    let is_handled = (0..plugins.len()).any(|index| match &mut plugins[index] {
        Plugin::EasyRpg => easyrpg::invoke(plugins, game, &inner),
        Plugin::Text(plugin) => plugin.invoke(game, &mut inner),
        Plugin::ParticlesV1(plugin) => plugin.invoke(game, &mut inner),
        Plugin::ParticlesV2(plugin) => plugin.invoke(game, &mut inner),
        Plugin::Params(plugin) => plugin.invoke(game, &inner),
        Plugin::GameClock(_) => false,
    });
    call.yields = inner.yields;
    is_handled
}

/// `OnSetVariable`, before a variable gets a new value: from the hook of [`Variables`] when a
/// command writes it, and from `@easyrpg_add`. No plugin of the original refuses the value.
fn on_set_variable(plugins: &[Plugin], variables: &mut Variables, id: i32, value: i32) {
    for plugin in plugins {
        if let Plugin::GameClock(clock) = plugin {
            clock.on_set_variable(variables, id, value);
        }
    }
}

/// `OnEventCommand`: a plugin can change the command that the interpreter runs now, in the list
/// of its frame. The original one is put back when another command runs. The command exists.
pub fn on_event_command(game: &mut Game, id: InterpreterId) {
    game.interpreter_mut(id).restore_other_command();
    let is_waiting =
        |plugin: &Plugin| matches!(plugin, Plugin::Params(plugin) if plugin.wants_commands());
    if !game.dynrpg.plugins.iter().any(is_waiting) {
        return;
    }
    with_plugins(game, |plugins, game| {
        for plugin in plugins {
            if let Plugin::Params(plugin) = plugin {
                plugin.on_event_command(game, id);
            }
        }
    });
}

/// `OnSystemBackgroundDrawn`: draws on the background that menus have.
pub fn on_system_background_drawn(game: &Game, screen: &mut Bitmap) {
    for plugin in &game.dynrpg.plugins {
        if let Plugin::GameClock(clock) = plugin {
            clock.on_system_background_drawn(game, screen);
        }
    }
}

/// `Update`, once per frame for the sprites of the map.
pub fn update(game: &mut Game) {
    if game.dynrpg.plugins.is_empty() {
        return;
    }
    with_plugins(game, |plugins, game| {
        for plugin in plugins {
            match plugin {
                Plugin::Text(plugin) => plugin.update(game),
                Plugin::ParticlesV1(plugin) => plugin.update(game),
                Plugin::ParticlesV2(plugin) => plugin.update(game),
                Plugin::EasyRpg | Plugin::Params(_) | Plugin::GameClock(_) => {}
            }
        }
    });
}

/// Runs a function of the clock, the only plugin that has it.
fn with_clock(game: &mut Game, call: fn(&game_clock::GameClock, &mut Game)) {
    if !game.env.is_patch_dynrpg() {
        return;
    }
    init_plugins(game);
    with_plugins(game, |plugins, game| {
        for plugin in plugins {
            if let Plugin::GameClock(clock) = plugin {
                call(clock, game);
            }
        }
    });
}

/// The time of the clock goes on. Only comparisons with the original need this.
pub fn next_frame(game: &Game) {
    for plugin in &game.dynrpg.plugins {
        if let Plugin::GameClock(clock) = plugin {
            clock.next_frame(game);
        }
    }
}

/// `OnFrame`, once per frame in every scene.
pub fn on_frame(game: &mut Game) {
    with_clock(game, game_clock::GameClock::on_frame);
}

/// `OnNewGame`
pub fn on_new_game(game: &mut Game) {
    with_clock(game, game_clock::GameClock::on_new_game);
}

/// The file with what the plugins keep, beside the saved game with this number
/// (`get_filename`).
fn file_name(game: &Game, slot: i32) -> String {
    // The number is never below 0
    let name = format!("Save{slot:02}.dyn");
    game.files.save.find(&name).unwrap_or(name)
}

/// `Load`: what the plugins have saved, `slot` is the number of the saved game.
pub fn load(game: &mut Game, slot: i32) {
    if !game.env.is_patch_dynrpg() {
        return;
    }
    init_plugins(game);
    let name = file_name(game, slot);
    match game
        .files
        .save
        .open(&name)
        .and_then(|file| file.into_bytes())
    {
        Ok(file) => with_plugins(game, |plugins, game| {
            if !file::load(plugins, game, &file) {
                output::warning(format_args!("Corrupted DynRPG save: {name}"));
            }
        }),
        // Normal for games that RPG_RT has saved
        Err(_) => output::debug(format_args!("No DynRPG save data: {name}")),
    }
    with_clock(game, game_clock::GameClock::on_load_game);
}

/// `Save`
pub fn save(game: &mut Game, slot: i32) {
    if !game.env.is_patch_dynrpg() {
        return;
    }
    init_plugins(game);
    let name = file_name(game, slot);
    let file = file::make(game);
    if game.files.save.write(&name, &file).is_err() {
        output::warning(format_args!("Couldn't write DynRPG save: {name}"));
    }
}

/// `GetBattleSpeed`: percent of the speed with which the gauges fill. It is for plugins that the
/// original does not have: none of those here changes it.
pub fn battle_speed(_game: &mut Game) -> i32 {
    100
}

/// Something that a plugin draws ([`Id::DynRpg`](super::view::list::Id::DynRpg)): its `z` and
/// whether it is visible, `None` if it does not exist any more. `plugin` is the place in
/// `plugins`, `id` a number of the plugin's own.
pub fn place(game: &Game, plugin: usize, id: u32) -> Option<(Z, bool)> {
    match game.dynrpg.plugins.get(plugin)? {
        Plugin::Text(plugin) => plugin.place(id),
        Plugin::ParticlesV1(plugin) => plugin.place(id),
        Plugin::ParticlesV2(plugin) => plugin.place(id),
        Plugin::GameClock(plugin) => plugin.place(id),
        Plugin::EasyRpg | Plugin::Params(_) => None,
    }
}

/// The view draws, so it is not in the game now: `pictures` are its pictures.
pub fn draw(
    game: &Game,
    pictures: &BTreeMap<i32, SpritePicture>,
    plugin: usize,
    id: u32,
    screen: &mut Bitmap,
) {
    match game.dynrpg.plugins.get(plugin) {
        Some(Plugin::Text(plugin)) => plugin.draw(game, pictures, id, screen),
        Some(Plugin::ParticlesV1(plugin)) => plugin.draw(game, id, screen),
        Some(Plugin::ParticlesV2(plugin)) => plugin.draw(game, id, screen),
        Some(Plugin::GameClock(plugin)) => plugin.draw(game, id, screen),
        _ => {}
    }
}
