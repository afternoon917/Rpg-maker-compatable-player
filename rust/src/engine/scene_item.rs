//! The items of the party: `src/scene_item.cpp`.

use super::game::Game;
use super::input::Button;
use super::scene::{self, SceneKind, SceneRequest};
use super::scene_actortarget::TargetFor;
use super::scene_menu::{MENU_HEIGHT, MENU_WIDTH};
use super::scene_state::Scene;
use super::scene_teleport::{TeleportBy, TeleportUser};
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::view::window::Window;
use super::view::window_help::WindowHelp;
use super::view::window_item::{self, WindowItem};
use super::{output, player};
use crate::lcf::{self, Item, Skill};

const HELP_HEIGHT: i32 = 32;

pub struct SceneItem {
    help: WindowHelp,
    items: WindowItem,
}

impl SceneItem {
    pub fn start(game: &mut Game) -> Self {
        let (x, y) = game.env.menu_offset;
        let help = WindowHelp::new(game, x, y, MENU_WIDTH, HELP_HEIGHT);
        let height = MENU_HEIGHT - HELP_HEIGHT;
        let items = WindowItem::new(game, x, y + HELP_HEIGHT, MENU_WIDTH, height);
        let mut scene = Self { help, items };
        scene.items.list.request_help(&scene.items.window);
        scene.items.refresh(game);
        scene.items.list.set_index(&mut scene.items.window, 0);
        scene.items.update_help(game, &mut scene.help);
        scene
    }

    /// The skill that a special item invokes
    fn skill_of<'a>(game: &'a Game, item: &Item) -> Option<&'a Skill> {
        let is_special = item.r#type == Item::TYPE_SPECIAL && item.skill_id > 0;
        lcf::element(&game.env.db.skills, item.skill_id).filter(|_| is_special)
    }

    fn decide(&mut self, game: &mut Game) {
        let item_id = self.items.item_id();
        let db = game.env.db.clone();
        let item = lcf::element(&db.items, item_id);
        let item = item.filter(|_| window_item::is_enabled(game, item_id));
        let Some(item) = item else {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        };
        if item.r#type == Item::TYPE_SWITCH {
            system::se_play_system(game, Sfx::Decision);
            game.party.consume_item_use(&game.env, item_id);
            game.switches.set(item.switch_id, true);
            scene::pop_until(game, SceneKind::Map);
            game.map.set_need_refresh(true);
            return;
        }
        if item.r#type == Item::TYPE_SPECIAL && item.skill_id > 0 {
            let Some(skill) = lcf::element(&db.skills, item.skill_id) else {
                output::warning(format_args!(
                    "Scene Item: Item references invalid skill ID {}",
                    item.skill_id
                ));
                return;
            };
            match skill.r#type {
                Skill::TYPE_TELEPORT => {
                    system::se_play_system(game, Sfx::Decision);
                    let by = TeleportBy {
                        skill_id: skill.id,
                        user: TeleportUser::Item(item_id),
                    };
                    scene::push(game, SceneRequest::Teleport(by));
                    return;
                }
                Skill::TYPE_ESCAPE => {
                    game.party.consume_item_use(&game.env, item_id);
                    system::se_play(game, &skill.sound_effect, false);
                    player::force_get_off_vehicle(game);
                    let target = game.targets.escape.clone();
                    player::reserve_teleport_to(game, &target);
                    scene::pop_until(game, SceneKind::Map);
                    return;
                }
                Skill::TYPE_SWITCH => {
                    game.party.consume_item_use(&game.env, item_id);
                    system::se_play(game, &skill.sound_effect, false);
                    game.switches.set(skill.switch_id, true);
                    scene::pop_until(game, SceneKind::Map);
                    game.map.set_need_refresh(true);
                    return;
                }
                _ => {}
            }
        }
        system::se_play_system(game, Sfx::Decision);
        let what = TargetFor::Item { item_id };
        scene::push(game, SceneRequest::ActorTarget(what));
    }
}

impl Scene for SceneItem {
    fn update(&mut self, game: &mut Game) {
        self.help.update(game);
        self.items.update(game);
        self.items.update_help(game, &mut self.help);
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            scene::pop(game);
        } else if game.input.is_triggered(Button::Decision) {
            self.decide(game);
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [&self.help.window, &self.items.window];
        windows.get(index).copied()
    }

    fn continue_(&mut self, game: &mut Game, _previous: SceneKind) {
        self.items.refresh(game);
        self.items.update_help(game, &mut self.help);
    }

    fn transition_out(&mut self, game: &mut Game, next: SceneKind) {
        let item = lcf::element(&game.env.db.items, self.items.item_id());
        let skill = item.and_then(|item| Self::skill_of(game, item));
        if next == SceneKind::Map && skill.is_some_and(|skill| skill.r#type == Skill::TYPE_ESCAPE) {
            transition::init_erase(game, Type::FadeOut, None);
        } else {
            scene::default_transition_out(game);
        }
    }
}
