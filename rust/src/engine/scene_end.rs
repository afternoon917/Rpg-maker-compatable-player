//! The question whether the game shall end: `src/scene_end.cpp`.

use super::font::{Font, system_color};
use super::game::Game;
use super::input::Button;
use super::scene::{self, SceneKind};
use super::scene_menu::MENU_WIDTH;
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::text_draw::{self, Align};
use super::view::window::Window;
use super::view::window_command::WindowCommand;
use super::view::window_help::WindowHelp;

pub struct SceneEnd {
    command: WindowCommand,
    /// The question. It is not updated, so it keeps the system graphic.
    help: WindowHelp,
    /// Where the answer yes goes
    target: SceneKind,
}

const YES: i32 = 0;

impl SceneEnd {
    pub fn start(game: &mut Game, target: SceneKind) -> Self {
        let terms = &game.env.db.terms;
        let or = |term: &str, default: &str| match term {
            "" => default.to_owned(),
            term => term.to_owned(),
        };
        let answers = vec![or(&terms.yes, "Yes"), or(&terms.no, "No")];
        let question = or(&terms.exit_game_message, "Do you really want to quit?");

        let (x, y) = game.env.menu_offset;
        let mut command = WindowCommand::new(game, answers, None, None);
        command.window.x = game.env.screen_width / 2 - command.window.width / 2;
        command.window.y = y + 72 + 48;
        command.list.set_index(&mut command.window, 1);

        let font = Font::current(&game.env, &game.system.data);
        let resolved = text_draw::resolve_symbols(game, &question);
        let width = text_draw::size(&font, &resolved).width + 16;
        let x = x + MENU_WIDTH / 2 - width / 2;
        let mut help = WindowHelp::new(game, x, y + 72, width, 32);
        help.set_text_with(game, &question, system_color::DEFAULT, Align::Left, false);
        Self {
            command,
            help,
            target,
        }
    }
}

impl Scene for SceneEnd {
    fn update(&mut self, game: &mut Game) {
        self.command.update(game);
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            scene::pop(game);
        } else if game.input.is_triggered(Button::Decision) {
            system::se_play_system(game, Sfx::Decision);
            if self.command.list.index != YES {
                scene::pop(game);
                return;
            }
            system::bgm_fade(game, 400, false);
            if self.target == SceneKind::Title {
                scene::return_to_title(game);
            } else {
                scene::pop_until(game, self.target);
            }
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [&self.command.window, &self.help.window];
        windows.get(index).copied()
    }
}
