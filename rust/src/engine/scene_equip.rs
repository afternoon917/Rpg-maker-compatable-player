//! The equipment of an actor: `src/scene_equip.cpp`.

use super::actors::{self, Actor, Parameter};
use super::env::Env;
use super::game::Game;
use super::input::Button;
use super::scene;
use super::scene::{ActorChoice, SceneRequest};
use super::scene_menu::{MENU_HEIGHT, MENU_WIDTH};
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::view::window::Window;
use super::view::window_equip::WindowEquip;
use super::view::window_equipitem::WindowEquipItem;
use super::view::window_equipstatus::WindowEquipStatus;
use super::view::window_help::WindowHelp;
use crate::lcf::{self, Item};

const HELP_HEIGHT: i32 = 32;
/// Of the parameters and of the list of the equipment beside them
const STATUS_HEIGHT: i32 = 96;
const STATUS_WIDTH: i32 = 124;

pub struct SceneEquip {
    choice: ActorChoice,
    help: WindowHelp,
    status: WindowEquipStatus,
    equipment: WindowEquip,
    /// For each slot. Only the one of the slot under the cursor is visible.
    items: [WindowEquipItem; 5],
}

impl SceneEquip {
    pub fn start(game: &mut Game, choice: ActorChoice, equip_index: i32) -> Self {
        let (x, y) = game.env.menu_offset;
        let actor_id = choice.actor_id();
        let help = WindowHelp::new(game, x, y, MENU_WIDTH, HELP_HEIGHT);
        let y = y + HELP_HEIGHT;
        let status = WindowEquipStatus::new(game, x, y, STATUS_WIDTH, STATUS_HEIGHT, actor_id);
        let (equip_x, width) = (x + STATUS_WIDTH, MENU_WIDTH - STATUS_WIDTH);
        let mut equipment = WindowEquip::new(game, equip_x, y, width, STATUS_HEIGHT, actor_id);
        (equipment.list).set_index(&mut equipment.window, equip_index);
        let y = y + STATUS_HEIGHT;
        let height = MENU_HEIGHT - HELP_HEIGHT - STATUS_HEIGHT;
        let items = [0, 1, 2, 3, 4].map(|slot| {
            let mut window = WindowEquipItem::new(game, x, y, MENU_WIDTH, height, actor_id, slot);
            window.items.window.visible = slot == equip_index;
            window.items.window.active = false;
            window.refresh(game);
            window
        });
        let mut scene = Self {
            choice,
            help,
            status,
            equipment,
            items,
        };
        scene.equipment.list.request_help(&scene.equipment.window);
        scene.equipment.update_help(game, &mut scene.help);
        scene
    }

    /// The slot under the cursor, 0 to 4
    fn slot(&self) -> usize {
        self.equipment.list.index.clamp(0, 4) as usize
    }

    /// `UpdateStatusWindow`: what the item under the cursor would change.
    fn update_status(&mut self, game: &mut Game) {
        let item_window = &self.items[self.slot()].items;
        if self.equipment.window.active {
            self.status.clear_parameters(game);
        } else if item_window.window.active
            && let Some(actor) = game.actors.get(self.choice.actor_id())
        {
            let item = lcf::element(&game.env.db.items, item_window.item_id());
            let parameters = parameters_with(&game.env, actor, self.slot() as i32, item);
            self.status.set_new_parameters(game, parameters);
        }
        self.status.window.update(game);
    }

    fn update_item_windows(&mut self, game: &mut Game) {
        let slot = self.slot();
        for (index, window) in self.items.iter_mut().enumerate() {
            window.items.window.visible = index == slot;
            window.items.update(game);
            window.items.update_help(game, &mut self.help);
        }
    }

    fn update_equip_selection(&mut self, game: &mut Game) {
        let count = self.choice.actor_ids.len();
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            scene::pop(game);
        } else if game.input.is_triggered(Button::Decision) {
            let slot = self.slot();
            let actor = game.actors.get(self.choice.actor_id());
            if !actor.is_some_and(|actor| can_remove(&game.env, actor, slot as i32)) {
                system::se_play_system(game, Sfx::Buzzer);
                return;
            }
            system::se_play_system(game, Sfx::Decision);
            self.equipment.window.active = false;
            let items = &mut self.items[slot].items;
            items.window.active = true;
            items.list.set_index(&mut items.window, 0);
            items.update_help(game, &mut self.help);
        } else if count > 1 && game.input.is_triggered(Button::Right) {
            self.show_actor(game, (self.choice.index + 1) % count);
        } else if count > 1 && game.input.is_triggered(Button::Left) {
            self.show_actor(game, (self.choice.index + count - 1) % count);
        }
    }

    /// The scene of another actor comes in the place of this one.
    fn show_actor(&mut self, game: &mut Game, index: usize) {
        system::se_play_system(game, Sfx::Cursor);
        let choice = ActorChoice {
            index,
            ..self.choice.clone()
        };
        let equip_index = self.equipment.list.index;
        scene::replace(
            game,
            SceneRequest::Equip {
                choice,
                equip_index,
            },
        );
    }

    fn update_item_selection(&mut self, game: &mut Game) {
        let slot = self.slot();
        let is_chosen = if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            false
        } else if game.input.is_triggered(Button::Decision) {
            system::se_play_system(game, Sfx::Decision);
            true
        } else {
            return;
        };
        if is_chosen {
            let item_id = self.items[slot].items.item_id();
            let item_id = lcf::element(&game.env.db.items, item_id).map_or(0, |item| item.id);
            actors::change_equipment(game, self.choice.actor_id(), slot as i32 + 1, item_id);
        }
        self.equipment.window.active = true;
        let items = &mut self.items[slot].items;
        items.window.active = false;
        items.list.set_index(&mut items.window, -1);
        if is_chosen {
            self.equipment.refresh(game);
            for window in &mut self.items {
                window.refresh(game);
            }
        }
    }
}

/// `CanRemoveEquipment`: neither is all of it fixed nor the item of the slot cursed.
fn can_remove(env: &Env, actor: &Actor, slot: i32) -> bool {
    !actor.is_equipment_fixed(env, true)
        && !(actor.equipment(env, slot + 1)).is_some_and(|item| item.cursed)
}

/// Attack, defense, spirit and agility of the actor with `item` (or nothing) in the slot.
fn parameters_with(env: &Env, actor: &Actor, slot: i32, item: Option<&Item>) -> [i32; 4] {
    use Parameter::{Agility, Attack, Defense, Spirit};
    let parameters = [Attack, Defense, Spirit, Agility];
    let mut values = parameters.map(|parameter| actor.base_without_equipment(env, parameter));
    let mut add = |item: Option<&Item>, sign: i32| {
        let Some(item) = item else {
            return;
        };
        let points = [
            item.atk_points1,
            item.def_points1,
            item.spi_points1,
            item.agi_points1,
        ];
        for (value, points) in values.iter_mut().zip(points) {
            *value = value.wrapping_add(points.wrapping_mul(sign));
        }
    };

    for equip_type in 1..=5 {
        add(actor.equipment(env, equip_type), 1);
    }
    add(actor.equipment(env, slot + 1), -1);
    // A weapon for two hands empties the other hand, whichever of the two has it
    let other = match slot {
        0 => actor.equipment(env, 2),
        1 => actor.equipment(env, 1),
        _ => None,
    };
    let two_handed = |item: &Item| item.r#type == Item::TYPE_WEAPON && item.two_handed;
    if let (Some(item), Some(other)) = (item, other)
        && (two_handed(other) || two_handed(item))
    {
        add(Some(other), -1);
    }
    add(item, 1);

    let limit = env.max_stat_base_value();
    std::array::from_fn(|index| {
        let value = values[index].max(1).min(limit);
        actor.after_states(env, parameters[index], value)
    })
}

impl Scene for SceneEquip {
    fn update(&mut self, game: &mut Game) {
        self.help.update(game);
        self.equipment.update(game);
        self.equipment.update_help(game, &mut self.help);
        self.update_status(game);
        self.update_item_windows(game);

        if self.equipment.window.active {
            self.update_equip_selection(game);
        } else if self.items[self.slot()].items.window.active {
            self.update_item_selection(game);
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        match index {
            0 => Some(&self.help.window),
            1 => Some(&self.status.window),
            2 => Some(&self.equipment.window),
            _ => self.items.get(index - 3).map(|window| &window.items.window),
        }
    }
}
