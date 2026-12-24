//! The order of the party: `src/scene_order.cpp`.

use super::game::Game;
use super::input::Button;
use super::party;
use super::scene;
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::view::window::Window;
use super::view::window_command::WindowCommand;
use crate::lcf::Terms;

pub struct SceneOrder {
    /// The party as it is
    left: WindowCommand,
    /// The new order
    right: WindowCommand,
    /// Visible when all actors have a new place
    confirm: WindowCommand,
    /// The old place of the actor at each new one, `None` while it is free
    order: Vec<Option<usize>>,
    /// How many places are taken
    taken: usize,
}

impl SceneOrder {
    pub fn start(game: &mut Game) -> Self {
        let (x, y) = game.env.menu_offset;
        let size = game.party.actor_ids().count();
        let names = (0..size).map(|place| name(game, place)).collect();
        let empty = vec![String::new(); size];
        let terms = &game.env.db.terms;
        let answers = [
            (&terms.easyrpg_order_scene_confirm, "Confirm"),
            (&terms.easyrpg_order_scene_redo, "Redo"),
        ]
        .map(|(term, default)| Terms::term_or_default(term, default).to_owned());

        let mut left = WindowCommand::new(game, names, Some(88), Some(4));
        (left.window.x, left.window.y) = (x + 68, y + 48);
        let mut right = WindowCommand::new(game, empty, Some(88), Some(4));
        (right.window.x, right.window.y) = (x + 164, y + 48);
        right.window.active = false;
        right.list.set_index(&mut right.window, -1);
        let mut confirm = WindowCommand::new(game, answers.into(), Some(80), None);
        (confirm.window.x, confirm.window.y) = (x + 120, y + 144);
        confirm.window.active = false;
        confirm.window.visible = false;
        Self {
            left,
            right,
            confirm,
            order: vec![None; size],
            taken: 0,
        }
    }

    fn update_order(&mut self, game: &mut Game) {
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            if self.taken == 0 {
                scene::pop(game);
                return;
            }
            self.taken -= 1;
            if let Some(place) = self.order[self.taken].take() {
                self.left.set_text(game, place, name(game, place));
                self.right.set_text(game, self.taken, String::new());
            }
        } else if game.input.is_triggered(Button::Decision) {
            let place = usize::try_from(self.left.list.index).ok();
            // The original reads behind the end of an empty party
            let Some(place) = place.filter(|place| *place < self.order.len()) else {
                return;
            };
            if self.order.contains(&Some(place)) {
                system::se_play_system(game, Sfx::Cancel);
                return;
            }
            system::se_play_system(game, Sfx::Decision);
            self.left.set_text(game, place, String::new());
            self.right.set_text(game, self.taken, name(game, place));
            self.order[self.taken] = Some(place);
            self.taken += 1;

            if self.taken == self.order.len() {
                self.left.list.set_index(&mut self.left.window, -1);
                self.left.window.active = false;
                self.confirm.list.set_index(&mut self.confirm.window, 0);
                self.confirm.window.active = true;
                self.confirm.window.visible = true;
            }
        }
    }

    fn update_confirm(&mut self, game: &mut Game) {
        if game.input.is_triggered(Button::Cancel) {
            self.redo(game);
        } else if game.input.is_triggered(Button::Decision) {
            if self.confirm.list.index == 0 {
                self.apply(game);
                scene::pop(game);
            } else {
                self.redo(game);
            }
        }
    }

    fn redo(&mut self, game: &mut Game) {
        system::se_play_system(game, Sfx::Cancel);
        for place in 0..self.order.len() {
            self.left.set_text(game, place, name(game, place));
            self.right.set_text(game, place, String::new());
        }
        self.left.window.active = true;
        self.left.list.set_index(&mut self.left.window, 0);
        self.confirm.window.active = false;
        self.confirm.window.visible = false;
        self.confirm.list.set_index(&mut self.confirm.window, -1);
        self.order.fill(None);
        self.taken = 0;
    }

    /// `Confirm`: everybody leaves and joins again in the new order.
    fn apply(&mut self, game: &mut Game) {
        system::se_play_system(game, Sfx::Decision);
        let old: Vec<i32> = game.party.actor_ids().collect();
        let new: Vec<i32> = (self.order.iter())
            .filter_map(|place| old.get((*place)?).copied())
            .collect();
        for id in &new {
            party::remove_actor(game, *id);
        }
        for id in &new {
            party::add_actor(game, *id);
        }
    }
}

/// Of the actor at a place of the party
fn name(game: &Game, place: usize) -> String {
    let id = game.party.actor_ids().nth(place).unwrap_or(0);
    let actor = game.actors.get(id);
    actor.map_or("", |actor| actor.name(&game.env)).to_owned()
}

impl Scene for SceneOrder {
    fn update(&mut self, game: &mut Game) {
        self.left.update(game);
        self.right.update(game);
        self.confirm.update(game);
        if self.left.window.active {
            self.update_order(game);
        } else if self.confirm.window.active {
            self.update_confirm(game);
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [&self.left.window, &self.right.window, &self.confirm.window];
        windows.get(index).copied()
    }
}
