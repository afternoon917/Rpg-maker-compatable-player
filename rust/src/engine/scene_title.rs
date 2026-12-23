//! The scene `Title`: `src/scene_title.cpp` without the drawing.

use super::game::Game;
use super::input::Button;
use super::scene::{self, SceneKind};
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::window_selectable::Selectable;
use super::{output, program};

#[derive(Debug, Default)]
pub struct SceneTitle {
    /// `restart_title_cache`: a game was started or the language left the title, so everything begins anew when the title
    /// comes back.
    pub game_was_started: bool,
    pub window: Option<TitleWindow>,
}

/// The commands
#[derive(Debug)]
pub struct TitleWindow {
    pub list: Selectable,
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
    if is_shown(game) && !game.start.hide_title {
        system::bgm_stop(game);
        let db = game.env.db.clone();
        system::bgm_play(game, &db.system.title_music);
    }
    // The settings of the player can add their own scene here: M6
    let mut items = vec![TitleItem::NewGame, TitleItem::Load, TitleItem::Exit];
    if !game.env.languages.is_empty() {
        items.insert(2, TitleItem::Language);
    }
    let mut list = Selectable::new(items.len() as i32, items.len() as i32);
    if game.has_savegame {
        list.set_index(1);
    }
    game.scenes.title.window = Some(TitleWindow { list, items });
}

pub fn continue_(game: &mut Game, _previous: SceneKind) {
    system::reset_system_graphic(game);
    if game.scenes.title.game_was_started {
        program::reset_game_objects(game);
        start(game);
        game.scenes.title.game_was_started = false;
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
    let Some(window) = &mut game.scenes.title.window else {
        return;
    };
    let moved = window.list.update(&game.input);
    let item = window.items[window.list.index as usize];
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
