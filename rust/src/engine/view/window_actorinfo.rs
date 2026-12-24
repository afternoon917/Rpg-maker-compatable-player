//! Face, name and more of an actor in the scene of the status: `src/window_actorinfo.cpp`.

use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;
use crate::lcf::Terms;

/// The color of the system graphic for the names of values
const NAME: i32 = 1;

pub struct WindowActorInfo {
    pub window: Window,
    actor_id: i32,
}

impl WindowActorInfo {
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
        let color = system_color::DEFAULT;

        if env.has_row() {
            let row = match actor.is_in_back_row() {
                true => Terms::term_or_default(&terms.easyrpg_status_scene_back, "Back"),
                false => Terms::term_or_default(&terms.easyrpg_status_scene_front, "Front"),
            };
            let (width, _) = window.contents_size();
            window.draw_text(game, (width, 2), color, row, Align::Right);
        }
        window.draw_actor_face(game, actor, (0, 0));

        let class = actor.class(env).map_or("", |class| class.name.as_str());
        let headings = [
            (&terms.easyrpg_status_scene_name, "Name"),
            (&terms.easyrpg_status_scene_class, "Class"),
            (&terms.easyrpg_status_scene_title, "Title"),
            (&terms.easyrpg_status_scene_condition, "State"),
        ];
        for ((term, default), y) in headings.into_iter().zip([50, 82, 114, 146]) {
            let heading = Terms::term_or_default(term, default);
            window.draw_text(game, (0, y), NAME, heading, Align::Left);
        }
        window.draw_text(game, (36, 66), color, actor.name(env), Align::Left);
        window.draw_text(game, (36, 98), color, class, Align::Left);
        window.draw_text(game, (36, 130), color, actor.title(env), Align::Left);
        window.draw_state(game, &actor.data.status, (36, 162));

        window.draw_text(game, (0, 178), NAME, &terms.level, Align::Left);
        window.draw_number(game, (78, 178), color, actor.level());
    }
}
