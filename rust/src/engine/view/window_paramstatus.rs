//! The parameters of an actor in the scene of the status: `src/window_paramstatus.cpp`.

use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;

/// The color of the system graphic for the names of values
const NAME: i32 = 1;

pub struct WindowParamStatus {
    pub window: Window,
    actor_id: i32,
}

impl WindowParamStatus {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, actor_id: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self { window, actor_id };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, game: &Game) {
        let window = &mut self.window;
        window.clear_contents();
        let Some(actor) = game.actors.get(self.actor_id) else {
            return;
        };
        let env = &game.env;
        let terms = &env.db.terms;
        let parameters = [
            (&terms.attack, actor.atk(env)),
            (&terms.defense, actor.def(env)),
            (&terms.spirit, actor.spi(env)),
            (&terms.agility, actor.agi(env)),
        ];
        for ((name, value), y) in parameters.into_iter().zip([2, 18, 34, 50]) {
            window.draw_text(game, (0, y), NAME, name, Align::Left);
            window.draw_number(game, (90, y), system_color::DEFAULT, value);
        }
    }
}
