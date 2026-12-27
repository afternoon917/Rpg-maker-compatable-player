//! The scene `Title`: `src/scene_title.cpp`.

use super::env::{Env, SCREEN_SIZE};
use super::game::Game;
use super::input::Button;
use super::player_settings::Resolution;
use super::scene::{self, SceneKind, SceneRequest};
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::view::list::Id;
use super::view::window::Window;
use super::view::window_command::WindowCommand;
use super::view::{self, message_overlay, title};
use super::{ineluki, output, program};
use crate::lcf::BattleCommands;

pub struct SceneTitle {
    command: WindowCommand,
    /// What the commands do
    items: Vec<TitleItem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TitleItem {
    NewGame,
    /// Gray without a saved game
    Load,
    /// A setting of the player shows it.
    Settings,
    /// Only with translations
    Language,
    Exit,
}

/// `GetExVocabTranslateTitleText`
fn language_term(env: &Env) -> String {
    let language = env.language.as_ref().unwrap_or(&env.default_language);
    match language.term.as_str() {
        "" => "Language".into(),
        term => term.into(),
    }
}

/// `Check2k3ShowTitle`, `new_game` and `battle_test`: else the game starts at once.
fn is_shown(game: &Game) -> bool {
    let env = &game.env;
    (!env.is_rpg2k3_e() || env.db.system.show_title)
        && !env.config.new_game
        && game.start.battle_test.is_none()
}

impl SceneTitle {
    pub fn start(game: &mut Game) -> Self {
        system::reset_system_graphic(game);
        change_resolution(game);
        if is_shown(game) && !game.start.hide_title {
            title::create(game);
            system::bgm_stop(game);
            let db = game.env.db.clone();
            system::bgm_play(game, &db.system.title_music);
        }
        let mut items = vec![TitleItem::NewGame, TitleItem::Load];
        if game.player_settings.settings_in_title {
            items.push(TitleItem::Settings);
        }
        if !game.env.languages.is_empty() && game.player_settings.language_in_title {
            items.push(TitleItem::Language);
        }
        items.push(TitleItem::Exit);
        let terms = &game.env.db.terms;
        let names = items.iter().map(|item| match item {
            TitleItem::NewGame => terms.new_game.clone(),
            TitleItem::Load => terms.load_game.clone(),
            TitleItem::Settings => "Settings".into(),
            TitleItem::Language => language_term(&game.env),
            TitleItem::Exit => terms.exit_game.clone(),
        });
        let mut command = WindowCommand::new(game, names.collect(), None, None);
        place_window(game, &mut command.window);
        if game.files.save.has_savegame() {
            command.list.set_index(&mut command.window, 1);
        } else {
            command.set_enabled(game, 1, false);
        }
        if !game.start.hide_title {
            command.window.open(OPENING_FRAMES);
        }
        set_transparency(game, &mut command.window);
        Self { command, items }
    }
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

/// `Player::ChangeResolution`: the logo still has the size of a normal game. A game that does
/// not set its own takes the one of the settings.
fn change_resolution(game: &mut Game) {
    let env = &mut game.env;
    if !env.has_custom_resolution {
        let resolution = game.player_settings.video.resolution;
        env.screen_width = resolution.width();
        env.config.fake_resolution |= resolution != Resolution::Original;
    }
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

impl Scene for SceneTitle {
    fn window(&self, index: usize) -> Option<&Window> {
        [&self.command.window].get(index).copied()
    }

    fn suspend(&mut self, game: &mut Game, next: SceneKind) {
        // The other language or font can change all that the title has
        if matches!(next, SceneKind::Settings | SceneKind::Language) {
            game.scenes.restart_title = true;
        }
        // Loaded again when the scene comes back
        game.view.sprites.clear();
    }

    fn continue_(&mut self, game: &mut Game, previous: SceneKind) {
        system::reset_system_graphic(game);
        if game.scenes.restart_title {
            game.images.clear_all();
            game.audio.forget_sounds();
            program::reset_game_objects(game);
            if game.env.is_patch_key_patch() {
                ineluki::autorun(game);
            }
            *self = Self::start(game);
            game.view.list.add(Id::Window(0));
            game.scenes.restart_title = false;
        } else if is_shown(game) && !game.start.hide_title {
            title::create(game);
        }
        if previous != SceneKind::Load && !game.start.hide_title {
            self.command.window.open(OPENING_FRAMES);
        }
    }

    fn transition_in(&mut self, game: &mut Game, previous: SceneKind) {
        if !is_shown(game) {
            return;
        }
        if previous == SceneKind::Load || game.start.hide_title {
            scene::default_transition_in(game);
            return;
        }
        transition::init_show(game, Type::FadeIn, None);
    }

    fn update(&mut self, game: &mut Game) {
        if let Some(test) = game.start.battle_test.clone() {
            program::setup_battle_test(game, &test);
            game.scenes.restart_title = true;
            return;
        }
        if !is_shown(game) {
            program::setup_new_game(game);
            if game.env.debug_flag && game.start.hide_title {
                scene::push(game, SceneRequest::Load);
            }
            return;
        }
        self.command.update(game);
        let item = self.items[self.command.list.index as usize];
        let shift = game.input.is_triggered(Button::Shift);
        if game.input.is_triggered(Button::Decision) || (shift && item == TitleItem::Load) {
            let can_load = shift || self.command.is_enabled(1);
            choose(game, item, can_load);
        }
    }
}

/// `CommandNewGame` and the others. With shift the list of saved games opens also if it is empty.
fn choose(game: &mut Game, item: TitleItem, can_load: bool) {
    if item == TitleItem::NewGame && game.env.tree.start.party_map_id <= 0 {
        output::warning(format_args!("The game has no start location set."));
        return;
    }
    if item == TitleItem::Load && !can_load {
        system::se_play_system(game, Sfx::Buzzer);
        return;
    }
    system::se_play_system(game, Sfx::Decision);
    match item {
        TitleItem::NewGame => program::setup_new_game(game),
        TitleItem::Load => scene::push(game, SceneRequest::Load),
        TitleItem::Settings => scene::push(game, SceneRequest::Settings),
        TitleItem::Language => scene::push(game, SceneRequest::Language),
        TitleItem::Exit => {
            transition::init_erase(game, Type::FadeOut, None);
            scene::pop(game);
        }
    }
}
