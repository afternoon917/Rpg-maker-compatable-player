//! The actors in the main menu: `src/window_menustatus.cpp`.

use super::window::Window;
use super::window_base::ACTOR_STEP;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::{Cursor, Selectable};
use crate::gfx::rect::Rect;

pub struct WindowMenuStatus {
    pub window: Window,
    pub list: Selectable,
    /// 2003 has a smaller border, and the faces can be moved for the row
    text_x: i32,
}

impl WindowMenuStatus {
    /// Without a cursor
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        let (border, offset) = match game.env.is_rpg2k3() {
            true => (12, 4),
            false => (16, 0),
        };
        window.create_contents(width - border, height - 16);
        if game.env.is_rpg2k3() {
            window.border_x = 4;
        }
        let text_x = 56 + offset;
        let mut list = Selectable::new(0);
        list.cursor = Cursor::Large {
            first: Rect::new(text_x - 4, 0, 168, 48),
            step: ACTOR_STEP,
        };
        let mut status = Self {
            window,
            list,
            text_x,
        };
        status.refresh(game);
        status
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
        let x = self.text_x;
        let points_x = x + if digits == 3 { 106 } else { 94 };
        let actors = { game.party.actor_ids() }.map(|id| game.actors.get(id));
        for (actor, y) in actors.zip((0..).step_by(ACTOR_STEP as usize)) {
            // A party has only actors of the database
            let Some(actor) = actor else {
                continue;
            };
            let face_x = match (env.is_rpg2k3(), env.has_row()) {
                (true, true) if actor.is_in_back_row() => 8,
                (true, false) => 4,
                _ => 0,
            };
            window.draw_actor_face(game, actor, (face_x, y));
            let color = system_color::DEFAULT;
            window.draw_text(game, (x, y + 2), color, actor.name(env), Align::Left);
            window.draw_text(game, (x + 88, y + 2), color, actor.title(env), Align::Left);
            window.draw_level(game, actor, (x, y + 18));
            window.draw_state(game, &actor.data.status, (x + 42, y + 18));
            window.draw_exp(game, actor, (x, y + 34));
            let (hp, sp) = ((points_x, y + 18), (points_x, y + 34));
            window.draw_hp(game, hp, actor.hp(), actor.max_hp(env), digits);
            window.draw_sp(game, sp, actor.sp(), actor.max_sp(env), digits);
        }
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
    }
}
