//! The windows of battles of 2000: their places and what is in them.

use super::SceneBattle2k;
use crate::engine::auto_battle::AutoBattle;
use crate::engine::enemy_ai::EnemyAi;
use crate::engine::env::Env;
use crate::engine::game::Game;
use crate::engine::scene_battle::{
    Base, BattleArgs, BattleOption, MENU_WIDTH, OPTION_COMMAND_MOVE, OwnWindows, WINDOW_HEIGHT,
    commands, enemy_names,
};
use crate::engine::view::list::{Id, priority};
use crate::engine::view::window::Window;
use crate::engine::view::window_battlemessage::WindowBattleMessage;
use crate::engine::view::window_battlestatus::WindowBattleStatus;
use crate::engine::view::window_command::WindowCommand;
use crate::lcf::{self, BattleCommand};

/// `Id::Window` of the window with what happens, behind those of `scene_battle::window`
pub(super) const MESSAGE_WINDOW: usize = 7;

/// `battle_menu_offset_x`: the options, the status and the commands next to each other. A screen
/// that is as wide shows all of them, so they do not move.
const COMMAND_WINDOWS_WIDTH: i32 = MENU_WIDTH + OPTION_COMMAND_MOVE;

/// Whether actors choose from their own commands, which only games of 2003 have
pub(super) fn has_own_commands(env: &Env) -> bool {
    env.is_rpg2k3()
        && env.has_rpg2k_battle_system()
        && !env.db.system.easyrpg_use_rpg2k_battle_commands
}

/// Place of the windows at the bottom
fn bottom_left(game: &Game) -> (i32, i32) {
    let (menu_x, menu_y) = game.env.menu_offset;
    (menu_x, game.env.screen_height - menu_y - WINDOW_HEIGHT)
}

/// `CreateUi`. All windows are visible still.
pub(super) fn create(
    game: &mut Game,
    args: &BattleArgs,
    algorithms: (AutoBattle, EnemyAi),
) -> (Base, WindowBattleMessage) {
    let mut base = Base::new(game, args, algorithms, create_own_windows);
    let (x, y) = bottom_left(game);
    let messages = WindowBattleMessage::new(game, x, y, MENU_WIDTH, WINDOW_HEIGHT);
    // The status comes before the target window here
    for index in [5, 4, 6, MESSAGE_WINDOW] {
        game.view.list.add(Id::Window(index));
    }

    let mut options = base.battle_options.iter();
    let escape = options.position(|option| *option == BattleOption::Escape);
    if let Some(index) = escape.filter(|_| !args.allow_escape) {
        base.options_window.set_enabled(game, index, false);
    }
    (base, messages)
}

fn create_own_windows(game: &mut Game, _options: &WindowCommand) -> OwnWindows {
    let (x, y) = bottom_left(game);
    let width = MENU_WIDTH - OPTION_COMMAND_MOVE;
    let status = WindowBattleStatus::new(game, x, y, width, WINDOW_HEIGHT);

    // `CreateBattleTargetWindow`
    let mut target = WindowCommand::new(game, enemy_names(game), Some(136), Some(4));
    target.window.height = WINDOW_HEIGHT;
    (target.window.x, target.window.y) = (x, y);
    // Above other windows
    target.window.z = priority::WINDOW + 10;

    // `CreateBattleCommandWindow`
    let terms = &game.env.db.terms;
    let names = [
        &terms.command_attack,
        &terms.command_skill,
        &terms.command_defend,
        &terms.command_item,
    ];
    let names = names.map(String::clone).into();
    let mut command = WindowCommand::new(game, names, Some(OPTION_COMMAND_MOVE), None);
    command.window.height = WINDOW_HEIGHT;
    command.window.y = y;

    OwnWindows {
        target,
        status,
        command,
    }
}

/// `GetBattleCommandNames2k3`: flight is no command here, only an option.
fn command_names(game: &Game, actor_id: Option<i32>) -> Vec<String> {
    let commands = commands(game, actor_id).into_iter();
    commands
        .filter(|command| command.r#type != BattleCommand::TYPE_ESCAPE)
        .map(|command| command.name.clone())
        .collect()
}

/// `GetSkillName`: what the actor calls the command for its skills
fn skill_command_name(game: &Game, actor_id: Option<i32>) -> String {
    let db = &game.env.db;
    let actor = actor_id.and_then(|actor_id| lcf::element(&db.actors, actor_id));
    let name = match actor {
        Some(actor) if actor.rename_skill => &actor.skill_name,
        _ => &db.terms.command_skill,
    };
    name.clone()
}

impl SceneBattle2k {
    /// `RefreshTargetWindow`
    pub(super) fn refresh_target_window(&mut self, game: &Game) {
        self.base
            .target_window
            .set_commands(game, enemy_names(game));
    }

    /// `RefreshCommandWindow`: the commands of the active actor. The cursor stays.
    pub(super) fn refresh_command_window(&mut self, game: &Game) {
        let actor_id = self.base.active_actor;
        let command = &mut self.base.command_window;
        if has_own_commands(&game.env) {
            let index = command.list.index;
            command.set_commands(game, command_names(game, actor_id));
            command.list.set_index(&mut command.window, index);
        } else {
            command.set_text(game, 1, skill_command_name(game, actor_id));
        }
    }

    /// `ResetWindows`: none of them is active or, with `make_invisible`, visible.
    pub(super) fn reset_windows(&mut self, make_invisible: bool) {
        self.base.reset_windows(make_invisible);
        self.message_window.window.active = false;
        self.message_window.window.visible &= !make_invisible;
    }

    /// Nobody chooses now.
    pub(super) fn show_only_messages(&mut self) {
        self.reset_windows(true);
        self.message_window.window.visible = true;
    }

    /// `SetCommandWindowsX`: the options are on the left side. The commands are out of the screen
    /// unless it is wide.
    pub(super) fn set_command_windows_x(&mut self, game: &Game) {
        let mut x = game.env.menu_offset.0;
        if game.env.screen_width >= COMMAND_WINDOWS_WIDTH {
            x = (game.env.screen_width - COMMAND_WINDOWS_WIDTH) / 2;
        }
        for window in self.command_windows() {
            window.x = x;
            x += window.width;
        }
    }

    /// `MoveCommandWindows`: the options go to `x`, the others follow on their right side.
    pub(super) fn move_command_windows(&mut self, game: &Game, mut x: i32, frames: i32) {
        if game.env.screen_width >= COMMAND_WINDOWS_WIDTH {
            return;
        }
        for window in self.command_windows() {
            window.start_movement((window.x, window.y), (x, window.y), frames);
            x += window.width;
        }
    }

    /// From the left to the right
    fn command_windows(&mut self) -> [&mut Window; 3] {
        [
            &mut self.base.options_window.window,
            &mut self.base.status_window.window,
            &mut self.base.command_window.window,
        ]
    }
}
