//! The windows and the cursors of battles of 2003: their places and what is in them.

use super::SceneBattle2k3;
use crate::engine::auto_battle::AutoBattle;
use crate::engine::battle;
use crate::engine::battler::{BattlerId, Side};
use crate::engine::enemy_ai::EnemyAi;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::output;
use crate::engine::scene_battle::{
    self, Base, BattleArgs, MENU_WIDTH, OPTION_COMMAND_MOVE, OwnWindows, WINDOW_HEIGHT,
};
use crate::engine::text_draw::Align;
use crate::engine::view::SceneSprite;
use crate::engine::view::list::{Id, priority};
use crate::engine::view::sprite::Sprite;
use crate::engine::view::window::Window;
use crate::engine::view::window_actorsp::WindowActorSp;
use crate::engine::view::window_battlestatus::WindowBattleStatus;
use crate::engine::view::window_command::WindowCommand;
use crate::engine::view::{cache, spriteset_battle};
use crate::engine::window_selectable::Selectable;
use crate::gfx::rect::Rect;
use crate::lcf::{self, BattleCommand, BattleCommands};

pub(super) const TRADITIONAL: i32 = BattleCommands::BATTLE_TYPE_TRADITIONAL;
pub(super) const ALTERNATIVE: i32 = BattleCommands::BATTLE_TYPE_ALTERNATIVE;
pub(super) const GAUGE: i32 = BattleCommands::BATTLE_TYPE_GAUGE;

/// `Id::Window` of the window with the SP
pub(super) const SP_WINDOW: usize = 7;

/// `Id::Sprite` of the cursors
const ALLY_CURSOR: usize = 0;
const ENEMY_CURSOR: usize = 1;

/// Which windows there are and where: one of the constants above
pub(super) fn battle_type(game: &Game) -> i32 {
    game.env.db.battlecommands.battle_type
}

fn is_small(game: &Game) -> bool {
    game.env.db.battlecommands.window_size == BattleCommands::WINDOW_SIZE_SMALL
}

/// Of the windows that are not in the traditional style
fn back_opacity(game: &Game) -> i32 {
    match game.env.db.battlecommands.transparency {
        BattleCommands::TRANSPARENCY_TRANSPARENT => 160,
        _ => 255,
    }
}

/// `CreateUi`. All windows are visible still.
pub(super) fn create(
    game: &mut Game,
    args: &BattleArgs,
    algorithms: (AutoBattle, EnemyAi),
) -> (Base, WindowActorSp) {
    let mut base = Base::new(game, args, algorithms, create_own_windows);
    let sp_window = create_sp_window(game, None);
    for index in 4..=SP_WINDOW {
        game.view.list.add(Id::Window(index));
    }
    let cursor = || SceneSprite {
        z: 0,
        sprite: Sprite::default(),
    };
    game.view.sprites = vec![cursor(), cursor()];
    game.view.list.add(Id::Sprite(ALLY_CURSOR));
    game.view.list.add(Id::Sprite(ENEMY_CURSOR));

    let (_, menu_y) = game.env.menu_offset;
    if battle_type(game) == GAUGE {
        base.item_window.window.y = menu_y + 64;
        base.skill_window.window.y = menu_y + 64;
    }
    if battle_type(game) != TRADITIONAL {
        let opacity = back_opacity(game);
        for window in [
            &mut base.options_window.window,
            &mut base.item_window.window,
            &mut base.skill_window.window,
            &mut base.help_window.window,
            &mut base.status_window.window,
        ] {
            window.back_opacity = opacity;
        }
    }
    set_up_cursors(game);
    if is_small(game) {
        make_small(game, &mut base);
    }
    (base, sp_window)
}

/// `SetupSystem2Graphics`. The first battle also gets the image of the cursors; its windows were
/// made before.
fn set_up_cursors(game: &mut Game) {
    let name = &game.env.db.system.system2_name;
    if cache::system2(game).is_none() && !name.is_empty() {
        game.images.set_system2_name(name.clone());
    }
    let Some(system2) = cache::system2(game) else {
        return;
    };
    for cursor in &mut game.view.sprites {
        cursor.z = priority::WINDOW;
        cursor.sprite.set_bitmap(Some(system2.clone()));
        cursor.sprite.visible = false;
    }
}

/// The windows for `BattleCommands::WINDOW_SIZE_SMALL`
fn make_small(game: &Game, base: &mut Base) {
    let height = 68;
    let y = game.env.screen_height - game.env.menu_offset.1 - height;
    let windows: [(&mut Window, &mut Selectable); 5] = [
        (
            &mut base.options_window.window,
            &mut base.options_window.list,
        ),
        (
            &mut base.command_window.window,
            &mut base.command_window.list,
        ),
        (&mut base.skill_window.window, &mut base.skill_window.list),
        (&mut base.item_window.window, &mut base.item_window.list),
        (&mut base.target_window.window, &mut base.target_window.list),
    ];
    for (window, list) in windows {
        window.height = height;
        window.y = y;
        window.border_y = 5;
        window.create_contents(
            window.width - window.border_x * 2,
            window.height - window.border_y * 2,
        );
        list.row_height = 14;
    }
    // `Refresh`. The others are filled before they are shown.
    let options = &mut base.options_window;
    for index in 0..base.battle_options.len() {
        options.set_enabled(game, index, options.is_enabled(index));
    }
    base.status_window.window.y = y;

    if battle_type(game) == GAUGE {
        base.command_window.window.y = game.env.screen_height / 2 - WINDOW_HEIGHT / 2 + 12;
        base.item_window.window.y = 76;
        base.skill_window.window.y = 76;
    }
}

fn create_own_windows(game: &mut Game, options: &WindowCommand) -> OwnWindows {
    let target = create_target_window(game);
    OwnWindows {
        status: create_status_window(game, &options.window, &target.window),
        command: create_command_window(game, &target.window),
        target,
    }
}

/// `CreateBattleTargetWindow`
fn create_target_window(game: &Game) -> WindowCommand {
    let is_traditional = battle_type(game) == TRADITIONAL;
    let width = if is_traditional { 104 } else { 136 };
    let mut target = WindowCommand::new(game, enemy_names(game), Some(width), Some(4));
    let (menu_x, menu_y) = game.env.menu_offset;
    let window = &mut target.window;
    window.height = WINDOW_HEIGHT;
    window.x = menu_x;
    window.y = game.env.screen_height - menu_y - WINDOW_HEIGHT;
    // Above other windows
    window.z = priority::WINDOW + 10;
    if !is_traditional {
        window.back_opacity = back_opacity(game);
    }
    // `SetSingleColumnWrapping`
    target.list.min_columns_for_sides = 1;
    target
}

/// `CreateBattleStatusWindow`
fn create_status_window(game: &mut Game, options: &Window, target: &Window) -> WindowBattleStatus {
    let (menu_x, menu_y) = game.env.menu_offset;
    let (x, width) = match battle_type(game) {
        TRADITIONAL => (menu_x + target.width, MENU_WIDTH - target.width),
        ALTERNATIVE => (menu_x + options.width, MENU_WIDTH - options.width),
        // Too small for four actors otherwise
        GAUGE => (menu_x + options.width, MENU_WIDTH),
        _ => (menu_x, MENU_WIDTH),
    };
    let y = game.env.screen_height - menu_y - WINDOW_HEIGHT;
    let mut status = WindowBattleStatus::new(game, x, y, width, WINDOW_HEIGHT);
    status.window.z = priority::WINDOW + 1;
    status
}

/// `CreateBattleCommandWindow`
fn create_command_window(game: &Game, target: &Window) -> WindowCommand {
    let actor_id = game.party.actor_id(0);
    let names = command_names(game, actor_id);
    let mut command = WindowCommand::new(game, names, Some(OPTION_COMMAND_MOVE), None);
    enable_commands(game, &mut command, actor_id);

    let (menu_x, menu_y) = game.env.menu_offset;
    let window = &mut command.window;
    window.height = WINDOW_HEIGHT;
    let bottom_y = game.env.screen_height - menu_y - WINDOW_HEIGHT;
    match battle_type(game) {
        TRADITIONAL => (window.x, window.y) = (menu_x + target.width - window.width, bottom_y),
        ALTERNATIVE => (window.x, window.y) = (menu_x + MENU_WIDTH, bottom_y),
        GAUGE => {
            (window.x, window.y) = (menu_x, game.env.screen_height / 2 - WINDOW_HEIGHT / 2);
        }
        _ => {}
    }
    // Above the target window
    window.z = priority::WINDOW + 20;
    if battle_type(game) != TRADITIONAL {
        window.back_opacity = back_opacity(game);
    }
    command
}

/// `RecreateSpWindow` with the SP of an actor
fn create_sp_window(game: &Game, actor_id: Option<i32>) -> WindowActorSp {
    let actor = actor_id.and_then(|id| game.actors.get(id));
    let is_wide = actor.is_some() && game.env.max_actor_sp_value() >= 1000;
    let width = if is_wide { 72 } else { 60 };
    let (height, y, border_y) = if is_small(game) {
        (20, 154, 2)
    } else {
        (32, 136, 8)
    };
    let (menu_x, menu_y) = game.env.menu_offset;
    let x = game.env.screen_width - menu_x - width;
    let mut sp_window = WindowActorSp::new(game, x, menu_y + y, width, height);
    let window = &mut sp_window.window;
    window.visible = false;
    window.border_y = border_y;
    window.create_contents(
        window.width - window.border_x / 2,
        window.height - window.border_y * 2,
    );
    window.z = priority::WINDOW + 2;

    if let Some(actor) = actor {
        sp_window.set_battler(game, actor);
    }
    sp_window
}

/// `GetEnemyTargetNames`
fn enemy_names(game: &Game) -> Vec<String> {
    let enemies = battle::active_battlers(game, Side::Enemies).into_iter();
    enemies
        .map(|enemy| game.battler(enemy).name(&game.env).to_owned())
        .collect()
}

/// What the actor can choose, with holes: IDs of commands, 0 (once the change of the row) and
/// -1 for no command
fn command_ids(game: &Game, actor_id: i32) -> &[i32] {
    let Some(actor) = game.actors.get(actor_id) else {
        return &[];
    };
    if actor.data.changed_battle_commands {
        return &actor.data.battle_commands;
    }
    let actor = lcf::element(&game.env.db.actors, actor_id);
    actor.map_or(&[], |actor| &actor.battle_commands)
}

/// `GetBattleCommand`: the one at this place of the list with holes
pub(super) fn command_at(game: &Game, actor_id: i32, index: i32) -> Option<&BattleCommand> {
    let ids = command_ids(game, actor_id);
    let id = usize::try_from(index).ok().and_then(|index| ids.get(index));
    lcf::element(&game.env.db.battlecommands.commands, *id?)
}

/// `GetBattleCommands`: without the holes, as the window shows them
fn commands(game: &Game, actor_id: Option<i32>) -> Vec<&BattleCommand> {
    let ids = actor_id.map_or(&[][..], |actor_id| command_ids(game, actor_id));
    let ids = ids.iter().filter(|id| !matches!(id, 0 | -1));
    ids.filter_map(|id| {
        let command = lcf::element(&game.env.db.battlecommands.commands, *id);
        if command.is_none() {
            output::warning(format_args!(
                "GetBattleCommands: Invalid battle command ID {id}"
            ));
        }
        command
    })
    .collect()
}

/// Whether the last command of the window changes the row of the actor
pub(super) fn has_row_command(game: &Game) -> bool {
    game.env.has_row() && game.env.db.battlecommands.easyrpg_enable_battle_row_command
}

/// `GetBattleCommandNames`
fn command_names(game: &Game, actor_id: Option<i32>) -> Vec<String> {
    let commands = commands(game, actor_id).into_iter();
    let mut names: Vec<_> = commands.map(|command| command.name.clone()).collect();
    if has_row_command(game) {
        names.push(game.env.db.terms.row.clone());
    }
    names
}

/// `SetBattleCommandsDisable`
fn enable_commands(game: &Game, window: &mut WindowCommand, actor_id: Option<i32>) {
    let can_escape = super::is_escape_allowed_from_command(game);
    for (index, command) in commands(game, actor_id).into_iter().enumerate() {
        let is_escape = command.r#type == BattleCommand::TYPE_ESCAPE;
        window.set_enabled(game, index, !is_escape || can_escape);
    }
}

fn set_cursor(command: &mut WindowCommand, index: i32) {
    command.list.set_index(&mut command.window, index);
}

impl SceneBattle2k3 {
    /// `RefreshTargetWindow`
    pub(super) fn refresh_target_window(&mut self, game: &Game) {
        let target = &mut self.base.target_window;
        target.set_commands(game, enemy_names(game));
        if !target.window.active {
            set_cursor(target, -1);
        }
    }

    /// `RefreshCommandWindow`
    pub(super) fn refresh_command_window(&mut self, game: &Game, actor_id: Option<i32>) {
        let command = &mut self.base.command_window;
        command.set_commands(game, command_names(game, actor_id));
        enable_commands(game, command, actor_id);
        set_cursor(command, -1);
    }

    /// `RecreateSpWindow`
    pub(super) fn recreate_sp_window(&mut self, game: &mut Game) {
        self.sp_window = create_sp_window(game, self.base.active_actor);
        game.view.list.add(Id::Window(SP_WINDOW));
    }

    pub(super) fn set_command_cursor(&mut self, index: i32) {
        set_cursor(&mut self.base.command_window, index);
    }

    pub(super) fn set_target_cursor(&mut self, index: i32) {
        set_cursor(&mut self.base.target_window, index);
    }

    pub(super) fn set_status_cursor(&mut self, index: i32) {
        let status = &mut self.base.status_window;
        status.list.set_index(&mut status.window, index);
    }

    /// `SetActiveActor`: the one with this place in the party, or nobody. Then the commands are
    /// those of the first one.
    pub(super) fn set_active_actor(&mut self, game: &Game, index: i32) {
        self.set_status_cursor(index);
        let index = usize::try_from(index).ok();
        self.base.active_actor = index.and_then(|index| game.party.actor_id(index));
        let shown = self.base.active_actor.or_else(|| game.party.actor_id(0));
        self.refresh_command_window(game, shown);
    }

    /// `ResetWindows`: none of them is active or, with `make_invisible`, visible.
    pub(super) fn reset_windows(&mut self, make_invisible: bool) {
        let base = &mut self.base;
        for window in [
            &mut base.options_window.window,
            &mut base.status_window.window,
            &mut base.command_window.window,
            &mut base.target_window.window,
            &mut base.item_window.window,
            &mut base.skill_window.window,
            &mut self.sp_window.window,
        ] {
            window.active = false;
            window.visible &= !make_invisible;
        }
        base.help_window.window.visible &= !make_invisible;
    }

    /// `MoveCommandWindows`: the options go to `x`, the others follow on their right side.
    pub(super) fn move_command_windows(&mut self, game: &Game, mut x: i32, frames: i32) {
        if battle_type(game) == TRADITIONAL {
            return;
        }
        let base = &mut self.base;
        let mut windows = vec![
            &mut base.options_window.window,
            &mut base.status_window.window,
        ];
        if battle_type(game) == ALTERNATIVE {
            windows.push(&mut base.command_window.window);
        }
        for window in windows {
            window.start_movement((window.x, window.y), (x, window.y), frames);
            x += window.width;
        }
    }

    /// `ShowNotification`
    pub(super) fn show_notification(&mut self, game: &Game, text: &str) {
        if text.is_empty() {
            return;
        }
        let help = &mut self.base.help_window;
        help.window.visible = true;
        help.set_text_with(game, text, system_color::DEFAULT, Align::Left, false);
    }

    /// `EndNotification`
    pub(super) fn end_notification(&mut self) {
        self.base.help_window.window.visible = false;
    }

    /// `UpdateAnimations`: numbers of damage, actors who run away, and the cursors
    pub(super) fn update_animations(&mut self, game: &mut Game) {
        spriteset_battle::update_float_texts(game);
        if self.running_away {
            for actor in battle::battlers(game, Side::Allies) {
                let data = game.battler_data_mut(actor);
                let step = if data.direction_flipped { -6 } else { 6 };
                data.position.0 = data.position.0.wrapping_add(step);
            }
        }

        let frame_counter = game.system.data.frame_count as u32;
        let frame = [0, 1, 2, 1][(frame_counter / 15 % 4) as usize];

        let ally = self.ally_at_cursor(game);
        if let Some(ally) = ally {
            let place = game.battler_data(ally).position;
            let src_rect = Rect::new(frame * 16, 16, 16, 16);
            show_cursor(
                game,
                ALLY_CURSOR,
                (place.0, place.1.wrapping_sub(40)),
                src_rect,
            );
            if frame_counter.is_multiple_of(30) {
                scene_battle::selection_flash(game, ally);
            }
        } else {
            hide_cursor(game, ALLY_CURSOR);
        }

        let enemy = self.enemy_at_cursor(game);
        if let Some((enemy, width)) = enemy {
            let place = game.battler_data(enemy).position;
            let src_rect = Rect::new(frame * 16, 0, 16, 16);
            show_cursor(
                game,
                ENEMY_CURSOR,
                (place.0.wrapping_add(width / 2), place.1),
                src_rect,
            );
            self.show_states(game, enemy);
            // The original asks for the frame of the cursor, not for the counter of all frames.
            if frame == 0 {
                scene_battle::selection_flash(game, enemy);
            }
        } else {
            hide_cursor(game, ENEMY_CURSOR);
            if self.base.target_window.window.active {
                self.base.help_window.clear();
            }
        }
    }

    /// The actor that the player looks at, if it has a picture
    fn ally_at_cursor(&self, game: &Game) -> Option<BattlerId> {
        let status = &self.base.status_window;
        if !status.window.active || battle_type(game) == TRADITIONAL {
            return None;
        }
        let index = usize::try_from(status.list.index).ok()?;
        let actor = BattlerId::Actor(game.party.actor_id(index)?);
        spriteset_battle::sprite_size(game, actor).map(|_| actor)
    }

    /// The enemy that the player looks at with the width of its picture, if it has one
    fn enemy_at_cursor(&self, game: &Game) -> Option<(BattlerId, i32)> {
        if !self.base.target_window.window.active {
            return None;
        }
        let enemy = self.base.target_enemy(game)?;
        spriteset_battle::sprite_size(game, enemy).map(|(width, _)| (enemy, width))
    }

    /// The states of the enemy that the player looks at
    fn show_states(&mut self, game: &Game, enemy: BattlerId) {
        let states = game.battler(enemy).states_by_priority(&game.env);
        let help = &mut self.base.help_window;
        help.window.visible = !states.is_empty();
        if states.is_empty() {
            return;
        }
        help.clear();
        for state in states.iter().take(5) {
            let name = padded(&state.name, 9);
            help.add_text(game, &name, state.color, Align::Left, false);
        }
    }
}

fn show_cursor(game: &mut Game, index: usize, place: (i32, i32), src_rect: Rect) {
    let (menu_x, menu_y) = game.env.menu_offset;
    if let Some(cursor) = game.view.sprites.get_mut(index) {
        let sprite = &mut cursor.sprite;
        sprite.src_rect = src_rect;
        sprite.visible = true;
        sprite.x = menu_x.wrapping_add(place.0);
        sprite.y = menu_y.wrapping_add(place.1);
    }
}

fn hide_cursor(game: &mut Game, index: usize) {
    if let Some(cursor) = game.view.sprites.get_mut(index) {
        cursor.sprite.visible = false;
    }
}

/// `{:9s}` of the formatting library of the original: spaces up to this width, in which wide
/// characters count twice
fn padded(text: &str, width: usize) -> String {
    let widths = text.chars().map(|c| if is_wide(c) { 2 } else { 1 });
    let spaces = width.saturating_sub(widths.sum());
    format!("{text}{}", " ".repeat(spaces))
}

fn is_wide(character: char) -> bool {
    matches!(u32::from(character),
        0x1100..=0x115F
        | 0x2329
        | 0x232A
        | 0x2E80..=0x303E
        | 0x3040..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE19
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x20000..=0x2FFFD
        | 0x30000..=0x3FFFD
        | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::{database, game_with, map_with};

    fn game_with_commands(ids: &[i32]) -> Game {
        let mut database = database();
        let kinds = [
            BattleCommand::TYPE_ATTACK,
            BattleCommand::TYPE_ESCAPE,
            BattleCommand::TYPE_ITEM,
        ];
        let command = |(kind, id)| BattleCommand {
            id,
            r#type: kind,
            name: format!("Command{id}"),
        };
        database.battlecommands.commands = kinds.into_iter().zip(1..).map(command).collect();
        database.terms.row = "Row".into();
        let mut actor = lcf::Actor {
            id: 1,
            battle_commands: ids.to_vec(),
            ..Default::default()
        };
        actor.setup(lcf::Engine::Rm2k3);
        database.actors = vec![actor];
        database.system.party = vec![1];
        game_with(database, map_with(vec![]))
    }

    /// The window shows no holes, but its cursor counts them.
    #[test]
    fn commands_with_holes() {
        let mut game = game_with_commands(&[2, 0, 99, 3, -1, -1, -1]);
        assert_eq!(
            command_names(&game, Some(1)),
            ["Command2", "Command3", "Row"]
        );
        let id_at = |game: &Game, index| command_at(game, 1, index).map(|command| command.id);
        let ids = [-1, 0, 1, 2, 3, 4, 7].map(|index| id_at(&game, index));
        assert_eq!(ids, [None, Some(2), None, None, Some(3), None, None]);

        // Events can give others.
        let data = &mut game.actors.get_mut(1).unwrap().data;
        data.changed_battle_commands = true;
        data.battle_commands = vec![1];
        assert_eq!(command_names(&game, Some(1)), ["Command1", "Row"]);
        assert_eq!(command_names(&game, None), ["Row"]);
        assert_eq!(command_names(&game, Some(9)), ["Row"]);
    }

    #[test]
    fn flight_is_no_command_between_two_groups() {
        let mut game = game_with_commands(&[1, 2, 3, -1, -1, -1, -1]);
        let mut window = WindowCommand::new(&game, command_names(&game, Some(1)), None, None);
        game.battle.allow_escape = true;
        for (condition, can_escape) in [
            (lcf::System::BATTLE_CONDITION_NONE, true),
            (lcf::System::BATTLE_CONDITION_PINCERS, false),
        ] {
            game.battle.condition = condition;
            enable_commands(&game, &mut window, Some(1));
            let enabled = [0, 1, 2, 3].map(|index| window.is_enabled(index));
            assert_eq!(enabled, [true, can_escape, true, true]);
        }
    }

    #[test]
    fn wide_characters_need_less_padding() {
        assert_eq!(padded("Sleep", 9), "Sleep    ");
        assert_eq!(padded("Unconscious", 9), "Unconscious");
        assert_eq!(padded("眠り", 9), "眠り     ");
        assert_eq!(padded("é", 3), "é  ");
    }
}
