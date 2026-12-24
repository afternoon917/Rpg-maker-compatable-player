//! How many of an item there are or how many SP a skill costs: `src/window_targetstatus.cpp`.

use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::scene_actortarget::TargetFor;
use crate::engine::text_draw::Align;

pub struct WindowTargetStatus {
    pub window: Window,
    /// `None` until the scene knows that the item or skill exists
    what: Option<TargetFor>,
}

impl WindowTargetStatus {
    /// Empty
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        Self { window, what: None }
    }

    /// `SetData`
    pub fn set_data(&mut self, game: &Game, what: TargetFor) {
        self.what = Some(what);
        self.refresh(game);
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let Some(what) = self.what else {
            return;
        };
        let terms = &game.env.db.terms;
        let (name, value) = match what {
            TargetFor::Item { item_id } => (&terms.possessed_items, game.party.item_count(item_id)),
            TargetFor::Skill {
                skill_id,
                actor_index,
            } => {
                let actor = game.party.actor_id(actor_index);
                let actor = actor.and_then(|id| game.actors.get(id));
                let cost = actor.map_or(0, |actor| actor.calculate_skill_cost(&game.env, skill_id));
                (&terms.sp_cost, cost)
            }
        };
        // The second color is the one for the names of values
        self.window.draw_text(game, (0, 2), 1, name, Align::Left);
        let (width, _) = self.window.contents_size();
        let color = system_color::DEFAULT;
        let at = (width, 2);
        (self.window).draw_text(game, at, color, &value.to_string(), Align::Right);
    }
}
