//! The end of a lost game: `src/scene_gameover.cpp`.

use super::game::Game;
use super::input::Button;
use super::scene::{self, SceneKind};
use super::scene_state::Scene;
use super::system::{self, Bgm};
use super::transition::{self, Type};
use super::view::window::Window;
use super::view::{cache, title};

const FADE_FRAMES: i32 = 80;

/// Has only its picture, a sprite of the view.
pub struct SceneGameover;

impl SceneGameover {
    pub fn start(game: &mut Game) -> Self {
        let name = &game.env.db.system.gameover_name;
        if !name.is_empty() && !game.exit_flag {
            let picture = cache::game_over(game, name);
            title::show(game, Some(picture));
        }
        let music = game.system.system_bgm(&game.env, Bgm::GameOver).clone();
        system::bgm_play(game, &music);
        Self
    }
}

impl Scene for SceneGameover {
    fn update(&mut self, game: &mut Game) {
        if game.input.is_triggered(Button::Decision) {
            scene::return_to_title(game);
        }
    }

    fn window(&self, _index: usize) -> Option<&Window> {
        None
    }

    fn transition_in(&mut self, game: &mut Game, _previous: SceneKind) {
        transition::init_show(game, Type::FadeIn, Some(FADE_FRAMES));
    }

    fn transition_out(&mut self, game: &mut Game, _next: SceneKind) {
        transition::init_erase(game, Type::FadeOut, Some(FADE_FRAMES));
    }
}
