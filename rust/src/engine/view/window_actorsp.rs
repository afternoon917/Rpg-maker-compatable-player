//! The SP of an actor in battles: `src/window_actorsp.cpp`.

use super::window::Window;
use super::window_base::value_color;
use crate::engine::actors::Actor;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;

pub struct WindowActorSp {
    pub window: Window,
}

impl WindowActorSp {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self { window };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, _game: &Game) {
        self.window.clear_contents();
    }

    /// `SetBattler`
    pub fn set_battler(&mut self, game: &Game, actor: &Actor) {
        const Y: i32 = 2;
        let env = &game.env;
        let digits = match env.max_actor_sp_value() >= 1000 {
            true => 4,
            false => 3,
        };
        let max_sp = actor.max_sp(env);
        let window = &mut self.window;
        window.clear_contents();
        let middle = digits * 6;
        let color = value_color(actor.sp(), max_sp, false);
        window.draw_number(game, (middle, Y), color, actor.sp());
        let color = system_color::DEFAULT;
        window.draw_text(game, (middle, Y), color, "/", Align::Left);
        window.draw_number(game, (middle + 6 + digits * 6, Y), color, max_sp);
    }
}
