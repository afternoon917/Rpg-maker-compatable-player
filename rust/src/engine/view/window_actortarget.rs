//! The actors, for an item or a skill: `src/window_actortarget.cpp`.

use super::window::Window;
use super::window_base::ACTOR_STEP;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::Selectable;
use crate::gfx::rect::Rect;

/// `index` for the whole party; -1 to -10 are one fixed place in the party.
pub const WHOLE_PARTY: i32 = -100;

pub struct WindowActorTarget {
    pub window: Window,
    pub list: Selectable,
}

/// Who the cursor is on
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Everybody
    Party,
    /// A place in the party, which can be empty
    Place(usize),
}

impl WindowActorTarget {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let list = Selectable::new(0);
        let mut this = Self { window, list };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, game: &Game) {
        let env = &game.env;
        let window = &mut self.window;
        window.clear_contents();
        self.list.item_max = game.party.actor_ids().count() as i32;
        let digits = if env.max_actor_hp_value() >= 1000 || env.max_actor_sp_value() >= 1000 {
            4
        } else {
            3
        };
        let x = 48 + 8;
        let points_x = x + 46 + if digits == 3 { 12 } else { 0 };
        let actors = { game.party.actor_ids() }.map(|id| game.actors.get(id));
        for (actor, y) in actors.zip((0..).step_by(ACTOR_STEP as usize)) {
            // A party has only actors of the database
            let Some(actor) = actor else {
                continue;
            };
            window.draw_actor_face(game, actor, (0, y));
            let color = system_color::DEFAULT;
            window.draw_text(game, (x, y + 2), color, actor.name(env), Align::Left);
            window.draw_level(game, actor, (x, y + 18));
            window.draw_state(game, &actor.data.status, (x, y + 34));
            let (hp, sp) = ((points_x, y + 18), (points_x, y + 34));
            window.draw_hp(game, hp, actor.hp(), actor.max_hp(env), digits);
            window.draw_sp(game, sp, actor.sp(), actor.max_sp(env), digits);
        }
    }

    pub fn set_index(&mut self, index: i32) {
        self.list.set_index(&mut self.window, index);
        self.update_cursor();
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
        self.update_cursor();
    }

    /// `UpdateCursorRect`: also around everybody, or around one who cannot be changed
    fn update_cursor(&mut self) {
        let index = self.list.index;
        let (y, height) = if index < -10 {
            (0, self.list.item_max * ACTOR_STEP - 10)
        } else if index < 0 {
            ((-index - 1) * ACTOR_STEP, 48)
        } else {
            (index * ACTOR_STEP, 48)
        };
        self.window.cursor_rect = Rect::new(48 + 4, y, 120, height);
    }

    /// `GetActor`
    pub fn target(&self) -> Target {
        match self.list.index {
            WHOLE_PARTY => Target::Party,
            index @ -10..0 => Target::Place((-index - 1) as usize),
            index => Target::Place(usize::try_from(index).unwrap_or(usize::MAX)),
        }
    }
}
