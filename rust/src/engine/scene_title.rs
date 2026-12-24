//! The scene `Title`: `src/scene_title.cpp`.

use super::env::SCREEN_SIZE;
use super::game::Game;
use super::input::Button;
use super::scene::{self, SceneKind};
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::view::list::Id;
use super::view::window::Window;
use super::view::window_command::WindowCommand;
use super::view::{self, message_overlay, title};
use super::{output, program};
use crate::lcf::BattleCommands;

#[derive(Default)]
pub struct SceneTitle {
    /// `restart_title_cache`: a game was started or the language was changed, so everything
    /// begins anew when the title comes back.
    pub game_was_started: bool,
    pub window: Option<TitleWindow>,
}

/// The commands
pub struct TitleWindow {
    pub command: WindowCommand,
    pub items: Vec<TitleItem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleItem {
    NewGame,
    /// Gray without a saved game
    Load,
    /// Only with translations
    Language,
    Exit,
}

/// `Check2k3ShowTitle`, `new_game` and `battle_test`: else the game starts at once.
fn is_shown(game: &Game) -> bool {
    let env = &game.env;
    (!env.is_rpg2k3_e() || env.db.system.show_title)
        && !env.config.new_game
        && game.start.battle_test.is_none()
}

pub fn start(game: &mut Game) {
    system::reset_system_graphic(game);
    change_resolution(game);
    if is_shown(game) && !game.start.hide_title {
        title::create(game);
        system::bgm_stop(game);
        let db = game.env.db.clone();
        system::bgm_play(game, &db.system.title_music);
    }
    // The settings of the player can add their own scene here: M6
    let mut items = vec![TitleItem::NewGame, TitleItem::Load, TitleItem::Exit];
    if !game.env.languages.is_empty() {
        items.insert(2, TitleItem::Language);
    }
    let terms = &game.env.db.terms;
    let names = items.iter().map(|item| match item {
        TitleItem::NewGame => terms.new_game.clone(),
        TitleItem::Load => terms.load_game.clone(),
        TitleItem::Language => "Translate".into(),
        TitleItem::Exit => terms.exit_game.clone(),
    });
    let mut command = WindowCommand::new(game, names.collect(), None, None);
    place_window(game, &mut command.window);
    if game.has_savegame {
        command.list.set_index(&mut command.window, 1);
    } else {
        command.set_enabled(game, 1, false);
    }
    if !game.start.hide_title {
        command.window.open(OPENING_FRAMES);
    }
    set_transparency(game, &mut command.window);
    game.scenes.title.window = Some(TitleWindow { command, items });
    game.view.list.add(Id::TitleWindow);
}

const OPENING_FRAMES: i32 = 8;

/// `RepositionWindow`: below the middle, or in the middle without the picture of the title.
pub(super) fn place_window(game: &Game, window: &mut Window) {
    let (width, height) = (game.env.screen_width, game.env.screen_height);
    window.x = width / 2 - window.width / 2;
    window.y = match game.start.hide_title {
        false => height * 53 / 60 - window.height,
        true => height / 2 - window.height / 2,
    };
}

/// Windows of the English RPG Maker 2003 can be transparent.
pub(super) fn set_transparency(game: &Game, window: &mut Window) {
    let transparency = game.env.db.battlecommands.transparency;
    if game.env.is_rpg2k3_e() && transparency == BattleCommands::TRANSPARENCY_TRANSPARENT {
        window.back_opacity = 160;
        window.keep_background = true;
    }
}

/// `Player::ChangeResolution`: the logo still has the size of a normal game.
fn change_resolution(game: &mut Game) {
    let (width, height) = (game.env.screen_width, game.env.screen_height);
    if view::resize_screen(game) {
        let center = |size: i32, usual: i32| ((size - usual) / 2).max(0);
        game.env.menu_offset = (center(width, SCREEN_SIZE.0), center(height, SCREEN_SIZE.1));
        message_overlay::on_resolution_change(game);
        output::debug(format_args!("Resolution changed to {width}x{height}"));
    } else {
        output::warning(format_args!(
            "ChangeDisplaySurfaceResolution: {width}x{height} is too large"
        ));
        output::warning(format_args!("Resolution change to {width}x{height} failed"));
    }
}

pub fn continue_(game: &mut Game, previous: SceneKind) {
    system::reset_system_graphic(game);
    if game.scenes.title.game_was_started {
        game.images.clear_all();
        program::reset_game_objects(game);
        start(game);
        game.scenes.title.game_was_started = false;
    } else if is_shown(game) && !game.start.hide_title {
        title::create(game);
    }
    if previous != SceneKind::Load
        && !game.start.hide_title
        && let Some(title) = &mut game.scenes.title.window
    {
        title.command.window.open(OPENING_FRAMES);
    }
}

pub fn transition_in(game: &mut Game, previous: SceneKind) {
    if !is_shown(game) {
        return;
    }
    if previous == SceneKind::Load || game.start.hide_title {
        scene::default_transition_in(game);
        return;
    }
    transition::init_show(game, Type::FadeIn, None);
}

pub fn update(game: &mut Game) {
    if let Some(test) = game.start.battle_test.clone() {
        program::setup_battle_test(game, &test);
        game.scenes.title.game_was_started = true;
        return;
    }
    if !is_shown(game) {
        program::setup_new_game(game);
        if game.env.debug_flag && game.start.hide_title {
            scene::push(game, SceneKind::Load);
        }
        return;
    }
    let Some(mut window) = game.scenes.title.window.take() else {
        return;
    };
    let moved = window.command.update(game);
    let item = window.items[window.command.list.index as usize];
    game.scenes.title.window = Some(window);
    if moved {
        system::se_play_system(game, Sfx::Cursor);
    }
    let shift = game.input.is_triggered(Button::Shift);
    if game.input.is_triggered(Button::Decision) || (shift && item == TitleItem::Load) {
        choose(game, item, shift);
    }
}

/// `CommandNewGame` and the others. `shift` opens the list of saved games also if it is empty.
fn choose(game: &mut Game, item: TitleItem, shift: bool) {
    if item == TitleItem::NewGame && game.env.tree.start.party_map_id <= 0 {
        output::warning(format_args!("The game has no start location set."));
        return;
    }
    if item == TitleItem::Load && !game.has_savegame && !shift {
        system::se_play_system(game, Sfx::Buzzer);
        return;
    }
    system::se_play_system(game, Sfx::Decision);
    match item {
        TitleItem::NewGame => program::setup_new_game(game),
        TitleItem::Load => scene::push(game, SceneKind::Load),
        TitleItem::Language => {
            // `Suspend`: the other language can change all that the title has
            game.scenes.title.game_was_started = true;
            scene::push(game, SceneKind::Language);
        }
        TitleItem::Exit => {
            transition::init_erase(game, Type::FadeOut, None);
            scene::pop(game);
        }
    }
}
