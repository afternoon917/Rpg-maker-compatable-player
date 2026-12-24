//! Who gets an item or a skill: `src/scene_actortarget.cpp`.

use super::game::Game;
use super::input::Button;
use super::scene;
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::view::window::Window;
use super::view::window_actortarget::{Target, WHOLE_PARTY, WindowActorTarget};
use super::view::window_help::WindowHelp;
use super::view::window_targetstatus::WindowTargetStatus;
use super::{output, party};
use crate::engine::font::system_color;
use crate::engine::text_draw::Align;
use crate::lcf::{self, Item, Skill};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetFor {
    Item {
        item_id: i32,
    },
    Skill {
        skill_id: i32,
        /// Who uses it: the place in the party
        actor_index: usize,
    },
}

pub struct SceneActorTarget {
    what: TargetFor,
    help: WindowHelp,
    targets: WindowActorTarget,
    status: WindowTargetStatus,
}

impl SceneActorTarget {
    pub fn start(game: &mut Game, what: TargetFor) -> Self {
        // Not in the middle of a larger screen, as in the original
        let help = WindowHelp::new(game, 0, 0, 136, 32);
        let height = game.env.screen_height;
        let targets = WindowActorTarget::new(game, 136, 0, 184, height);
        let status = WindowTargetStatus::new(game, 0, 32, 136, 32);
        let mut scene = Self {
            what,
            help,
            targets,
            status,
        };
        scene.targets.set_index(0);
        scene.set_up(game);
        scene
    }

    /// The rest of `Start`, which leaves the scene if the item or skill does not exist.
    fn set_up(&mut self, game: &mut Game) {
        let db = game.env.db.clone();
        let name = match self.what {
            TargetFor::Item { item_id } => {
                let Some(item) = lcf::element(&db.items, item_id) else {
                    output::warning(format_args!("Scene ActorTarget: Invalid item ID {item_id}"));
                    scene::pop(game);
                    return;
                };
                let is_for_party = if item.r#type == Item::TYPE_SPECIAL {
                    let Some(skill) = lcf::element(&db.skills, item.skill_id) else {
                        output::warning(format_args!(
                            "Scene ActorTarget: Item {item_id} has invalid skill ID {}",
                            item.skill_id
                        ));
                        scene::pop(game);
                        return;
                    };
                    skill.scope == Skill::SCOPE_PARTY
                } else {
                    item.entire_party
                };
                if is_for_party {
                    self.targets.set_index(WHOLE_PARTY);
                }
                &item.name
            }
            TargetFor::Skill {
                skill_id,
                actor_index,
            } => {
                let Some(skill) = lcf::element(&db.skills, skill_id) else {
                    output::warning(format_args!(
                        "Scene ActorTarget: Invalid skill ID {skill_id}"
                    ));
                    scene::pop(game);
                    return;
                };
                if skill.scope == Skill::SCOPE_SELF {
                    self.targets.set_index(-(actor_index as i32) - 1);
                } else if skill.scope == Skill::SCOPE_PARTY {
                    self.targets.set_index(WHOLE_PARTY);
                }
                &skill.name
            }
        };
        self.status.set_data(game, self.what);
        let color = system_color::DEFAULT;
        (self.help).set_text_with(game, name, color, Align::Left, false);
    }

    /// Who the item or skill goes to: everybody for `None`. `Err` for an empty place.
    fn target(&self, game: &Game) -> Result<Option<i32>, ()> {
        match self.targets.target() {
            Target::Party => Ok(None),
            Target::Place(place) => game.party.actor_id(place).map(Some).ok_or(()),
        }
    }

    fn use_item(&mut self, game: &mut Game, item_id: i32) {
        if game.party.item_count(item_id) <= 0 {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        let was_used = self
            .target(game)
            .is_ok_and(|target| party::use_item(game, item_id, target));
        let db = game.env.db.clone();
        let item = lcf::element(&db.items, item_id).filter(|_| was_used);
        match item {
            Some(item) => {
                let is_equipment =
                    (Item::TYPE_WEAPON..=Item::TYPE_ACCESSORY).contains(&item.r#type);
                if item.r#type == Item::TYPE_SPECIAL || (item.use_skill && is_equipment) {
                    let skill = lcf::element(&db.skills, item.skill_id);
                    let animation =
                        skill.and_then(|skill| lcf::element(&db.animations, skill.animation_id));
                    if let Some(animation) = animation {
                        system::se_play_animation(game, animation);
                    }
                } else {
                    system::se_play_system(game, Sfx::UseItem);
                }
            }
            None => system::se_play_system(game, Sfx::Buzzer),
        }
        self.refresh(game);
    }

    fn use_skill(&mut self, game: &mut Game, skill_id: i32, actor_index: usize) {
        // Only an actor of the database that is not in the party has no place in it
        let Some(source_id) = game.party.actor_id(actor_index) else {
            return;
        };
        let env = &game.env;
        let can_pay = game.actors.get(source_id).is_some_and(|actor| {
            actor.sp() >= actor.calculate_skill_cost(env, skill_id)
                && actor.hp() > actor.calculate_skill_hp_cost(env, skill_id)
        });
        if !can_pay {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        let was_used = self
            .target(game)
            .is_ok_and(|target| party::use_skill(game, skill_id, source_id, target));
        let db = game.env.db.clone();
        match lcf::element(&db.skills, skill_id).filter(|_| was_used) {
            Some(skill) => match lcf::element(&db.animations, skill.animation_id) {
                Some(animation) => system::se_play_animation(game, animation),
                None => output::warning(format_args!(
                    "UpdateSkill: Skill {skill_id} references invalid animation {}",
                    skill.animation_id
                )),
            },
            None => system::se_play_system(game, Sfx::Buzzer),
        }
        self.refresh(game);
    }

    fn refresh(&mut self, game: &Game) {
        self.status.refresh(game);
        self.targets.refresh(game);
    }
}

impl Scene for SceneActorTarget {
    fn update(&mut self, game: &mut Game) {
        self.help.update(game);
        self.targets.update(game);
        self.status.window.update(game);
        if game.input.is_triggered(Button::Decision) {
            match self.what {
                TargetFor::Item { item_id } => self.use_item(game, item_id),
                TargetFor::Skill {
                    skill_id,
                    actor_index,
                } => self.use_skill(game, skill_id, actor_index),
            }
        }
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            scene::pop(game);
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [&self.help.window, &self.targets.window, &self.status.window];
        windows.get(index).copied()
    }
}
