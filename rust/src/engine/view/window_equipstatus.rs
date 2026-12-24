//! What another equipment changes in the parameters of an actor: `src/window_equipstatus.cpp`.

use super::window::Window;
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};
use crate::lcf::Terms;

/// The color of the system graphic for the names of values
const NAME: i32 = 1;
/// And for a value that gets larger or smaller
const BETTER: i32 = 2;
const WORSE: i32 = 3;

pub struct WindowEquipStatus {
    pub window: Window,
    actor_id: i32,
    /// Attack, defense, spirit and agility with the item under the cursor
    new_parameters: Option<[i32; 4]>,
    /// The contents have to be drawn again.
    dirty: bool,
}

impl WindowEquipStatus {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, actor_id: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self {
            window,
            actor_id,
            new_parameters: None,
            dirty: true,
        };
        this.refresh(game);
        this
    }

    /// `SetNewParameters` and the refresh that follows it
    pub fn set_new_parameters(&mut self, game: &Game, parameters: [i32; 4]) {
        self.new_parameters = Some(parameters);
        self.dirty = true;
        self.refresh(game);
    }

    /// `ClearParameters`
    pub fn clear_parameters(&mut self, game: &Game) {
        if self.new_parameters.take().is_some() {
            self.dirty = true;
            self.refresh(game);
        }
    }

    pub fn refresh(&mut self, game: &Game) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.window.clear_contents();
        let Some(actor) = game.actors.get(self.actor_id) else {
            return;
        };
        let env = &game.env;
        let terms = &env.db.terms;
        let name = actor.name(env);
        (self.window).draw_text(game, (0, 2), system_color::DEFAULT, name, Align::Left);

        let parameters = [
            (&terms.attack, actor.atk(env)),
            (&terms.defense, actor.def(env)),
            (&terms.spirit, actor.spi(env)),
            (&terms.agility, actor.agi(env)),
        ];
        // Room for 4 digits instead of 3
        let limit = env.max_stat_base_value();
        let is_wide = (env.is_rpg2k3() && limit >= 500) || limit >= 1000;
        let (value_x, number_width) = match is_wide {
            true => (8 * 6 + 6 * 4, 6 * 4),
            false => (10 * 6 + 6 * 3, 6 * 3),
        };
        for (index, (name, value)) in parameters.into_iter().enumerate() {
            let y = 18 + 16 * index as i32;
            let color = system_color::DEFAULT;
            self.window.draw_text(game, (0, y), NAME, name, Align::Left);
            self.window.draw_number(game, (value_x, y), color, value);
            let Some(new) = self.new_parameters else {
                continue;
            };

            let arrow = &terms.easyrpg_equipment_arrow;
            let (offset, arrow) = if arrow != Terms::DEFAULT_TERM {
                let font = Font::current(env, &game.system.data);
                (
                    (12 - text_draw::size(&font, arrow).width) / 2,
                    arrow.as_str(),
                )
            } else if env.encoding.code_page() == Some(932) {
                (0, "→")
            } else {
                (3, ">")
            };
            let at = (value_x + offset, y);
            self.window.draw_text(game, at, NAME, arrow, Align::Left);

            let color = match new[index] {
                new if new > value => BETTER,
                new if new < value => WORSE,
                _ => system_color::DEFAULT,
            };
            let at = (value_x + 6 * 2 + number_width, y);
            self.window.draw_number(game, at, color, new[index]);
        }
    }
}
