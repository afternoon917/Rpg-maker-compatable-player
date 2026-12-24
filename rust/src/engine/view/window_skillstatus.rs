//! The actor whose skills are shown: `src/window_skillstatus.cpp`.

use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;

pub struct WindowSkillStatus {
    pub window: Window,
    actor_id: i32,
}

impl WindowSkillStatus {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, actor_id: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self { window, actor_id };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, game: &Game) {
        let env = &game.env;
        let window = &mut self.window;
        window.clear_contents();
        let Some(actor) = game.actors.get(self.actor_id) else {
            return;
        };
        let color = system_color::DEFAULT;
        window.draw_text(game, (0, 2), color, actor.name(env), Align::Left);
        window.draw_level(game, actor, (80, 2));
        window.draw_state(game, &actor.data.status, (124, 2));
        // Room for the largest values of the game, not of the actor
        let digits = |max: i32| if max >= 1000 { 4 } else { 3 };
        let (hp_digits, sp_digits) = (
            digits(env.max_actor_hp_value()),
            digits(env.max_actor_sp_value()),
        );
        let x = 124 + 96 - hp_digits * 6 - sp_digits * 6;
        window.draw_hp(game, (x, 2), actor.hp(), actor.max_hp(env), hp_digits);
        let x = x + 66 + hp_digits * 6 - sp_digits * 6;
        window.draw_sp(game, (x, 2), actor.sp(), actor.max_sp(env), sp_digits);
    }
}
