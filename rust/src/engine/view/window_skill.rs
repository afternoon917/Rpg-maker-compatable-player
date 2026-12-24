//! The skills of an actor: `src/window_skill.cpp`.

use super::window::Window;
use super::window_base::item_color;
use super::window_help::WindowHelp;
use crate::engine::actors;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::Selectable;
use crate::lcf::{self, Skill, Terms};

pub struct WindowSkill {
    pub window: Window,
    pub list: Selectable,
    actor_id: i32,
    /// IDs of the skills. 0 is the empty place of an actor without skills.
    data: Vec<i32>,
}

impl WindowSkill {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, actor_id: i32) -> Self {
        let window = Window::new(game, x, y, width, height);
        let mut list = Selectable::new(0);
        list.column_max = 2;
        let mut this = Self {
            window,
            list,
            actor_id,
            data: Vec::new(),
        };
        this.refresh(game);
        this
    }

    /// `GetSkill`: `None` without a cursor and at the empty place
    pub fn skill<'a>(&self, game: &'a Game) -> Option<&'a Skill> {
        self.skill_at(game, self.list.index)
    }

    fn skill_at<'a>(&self, game: &'a Game, index: i32) -> Option<&'a Skill> {
        let index = usize::try_from(index).ok()?;
        lcf::element(&game.env.db.skills, *self.data.get(index)?)
    }

    /// `Refresh`; the cursor stays where it is. Battles of 2003 show only one kind of skills.
    pub fn refresh(&mut self, game: &Game) {
        self.data.clear();
        if let Some(actor) = game.actors.get(self.actor_id) {
            let skills = actor.data.skills.iter();
            self.data.extend(skills.map(|id| i32::from(*id)));
        }
        if self.data.is_empty() {
            self.data.push(0);
        }
        self.list.item_max = self.data.len() as i32;
        self.list.create_contents(&mut self.window);
        for index in 0..self.data.len() {
            self.draw_item(game, index);
        }
    }

    fn draw_item(&mut self, game: &Game, index: usize) {
        let skill_id = self.data[index];
        let rect = self.list.item_rect(&self.window, index as i32);
        // What a long name on the left drew into this place goes away
        if let Some(contents) = &mut self.window.contents {
            contents.clear_rect(&rect);
        }
        let Some(actor) = game.actors.get(self.actor_id) else {
            return;
        };
        if skill_id <= 0 {
            return;
        }
        let color = item_color(self.is_enabled(game, skill_id));
        let separator = &game.env.db.terms.easyrpg_skill_cost_separator;
        let separator = Terms::term_or_default(separator, "-");
        let cost = actor.calculate_skill_cost(&game.env, skill_id);
        let at = (rect.x + rect.width - 24, rect.y);
        let text = format!("{separator}{cost:3}");
        self.window.draw_text(game, at, color, &text, Align::Left);
        // A skill that is not in the database can only come from a damaged saved game
        if let Some(skill) = lcf::element(&game.env.db.skills, skill_id) {
            let at = (rect.x, rect.y);
            (self.window).draw_text(game, at, color, &skill.name, Align::Left);
        }
    }

    /// `CheckEnable`
    pub fn is_enabled(&self, game: &Game, skill_id: i32) -> bool {
        let actor = game.actors.get(self.actor_id);
        actor.is_some_and(|actor| actor.is_skill_learned(skill_id))
            && actors::is_skill_usable(game, self.actor_id, skill_id)
    }

    /// `UpdateHelp`: to be called after everything that moves the cursor.
    pub fn update_help(&mut self, game: &Game, help: &mut WindowHelp) {
        // Not the cursor: it may have moved on since the help was wanted
        if let Some(index) = self.list.take_help() {
            let skill = self.skill_at(game, index);
            let description = skill.map_or("", |skill| &skill.description);
            help.set_text(game, description);
        }
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
    }
}
