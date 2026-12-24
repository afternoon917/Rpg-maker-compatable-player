//! HP, SP and experience of an actor: `src/window_actorstatus.cpp`.

use super::window::Window;
use super::window_base::value_color;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;

/// The color of the system graphic for the names of values
const NAME: i32 = 1;

pub struct WindowActorStatus {
    pub window: Window,
    actor_id: i32,
}

impl WindowActorStatus {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, actor_id: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self { window, actor_id };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let Some(actor) = game.actors.get(self.actor_id) else {
            return;
        };
        let env = &game.env;
        let terms = &env.db.terms;

        let (hp, max_hp) = (actor.hp(), actor.max_hp(env));
        let color = value_color(hp, max_hp, true);
        let values = (hp.to_string(), max_hp.to_string());
        self.draw_row(game, 2, &terms.health_points, color, values);

        let (sp, max_sp) = (actor.sp(), actor.max_sp(env));
        let color = value_color(sp, max_sp, false);
        let values = (sp.to_string(), max_sp.to_string());
        self.draw_row(game, 18, &terms.spirit_points, color, values);

        let next = match actor.next_exp(env, actor.level()) {
            -1 => "-------".to_owned(),
            next => next.to_string(),
        };
        let values = (actor.exp().to_string(), next);
        self.draw_row(game, 34, &terms.exp_short, system_color::DEFAULT, values);
    }

    /// `DrawMinMax` behind a name
    fn draw_row(
        &mut self,
        game: &Game,
        y: i32,
        name: &str,
        color: i32,
        (value, max): (String, String),
    ) {
        let window = &mut self.window;
        window.draw_text(game, (1, y), NAME, name, Align::Left);
        window.draw_text(game, (90, y), color, &value, Align::Right);
        window.draw_text(game, (90, y), system_color::DEFAULT, "/", Align::Left);
        window.draw_text(
            game,
            (90 + 48, y),
            system_color::DEFAULT,
            &max,
            Align::Right,
        );
    }
}
