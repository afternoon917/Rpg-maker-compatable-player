//! The actors in a shop, who show whether an item is good for them: `src/window_shopparty.cpp`.

use super::cache;
use super::sprite_character::character_rect;
use super::window::Window;
use crate::engine::actors::{Actor, Parameter};
use crate::engine::env::Env;
use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Tone;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;
use crate::lcf::{self, Item};

/// Frames for one pose
const ANIM_RATE: i32 = 12;
/// Actors that have room in the window
const SHOWN: usize = 4;

/// An actor looking down: `[pose][1 if the item is for them, 0 in gray]`
type Poses = [[Option<Bitmap>; 2]; 3];

pub struct WindowShopParty {
    pub window: Window,
    /// 0 for none
    item_id: i32,
    cycle: i32,
    /// The first actors of the party when the window was made
    bitmaps: Vec<Poses>,
}

impl WindowShopParty {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        (window.border_x, window.border_y) = (4, 4);
        window.create_contents(width - 8, height - 16);
        let actors = game.party.actor_ids().take(SHOWN);
        let bitmaps = actors.map(|id| poses(game, game.actors.get(id))).collect();
        let mut this = Self {
            window,
            item_id: 0,
            cycle: 0,
            bitmaps,
        };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let system = cache::system_or_black(game, false);
        let items = &game.env.db.items;
        let item_id = self.item_id;
        if item_id < 0 || item_id > items.len() as i32 {
            return;
        }
        let item = lcf::element(items, item_id);
        let Some(contents) = &mut self.window.contents else {
            return;
        };
        let actors = game.party.actor_ids().zip(&self.bitmaps);
        for (x, (actor_id, poses)) in (0..).step_by(32).zip(actors) {
            // A party has only actors of the database
            let Some(actor) = game.actors.get(actor_id) else {
                continue;
            };
            let phase_cmp = self.cycle / ANIM_RATE % 4;
            let phase = if phase_cmp == 3 { 1 } else { phase_cmp };
            // RPG_RT shows the actors also in an empty shop
            let usable = item_id == 0 || actor.is_equippable(&game.env, item_id);
            let pose = if usable { phase } else { 1 };
            if let Some(bitmap) = &poses[pose as usize][usize::from(usable)] {
                contents.blit(x, 0, bitmap, &bitmap.rect(), Opacity::OPAQUE);
            }
            // Without an item only the first actor is drawn
            let Some(item) = item else {
                return;
            };
            if !usable || !is_equipment(item) {
                continue;
            }
            let is_equipped = (1..=5)
                .filter_map(|slot| actor.equipment(&game.env, slot))
                .any(|worn| worn.id == item_id);
            let (frame, y) = if is_equipped {
                (phase, 24)
            } else {
                let y = match compare_equipment(&game.env, actor, item) {
                    1.. => 0,
                    0 => 8,
                    _ => 16,
                };
                (phase_cmp, y)
            };
            let symbol = Rect::new(128 + 8 * frame, y, 8, 8);
            contents.blit(x + 20, 24, &system, &symbol, Opacity::OPAQUE);
        }
    }

    pub fn set_item_id(&mut self, game: &Game, item_id: i32) {
        if item_id != self.item_id {
            self.item_id = item_id;
            self.refresh(game);
        }
    }

    /// The window itself is not updated: it keeps its system graphic.
    pub fn update(&mut self, game: &Game) {
        self.cycle = self.cycle.wrapping_add(1);
        if self.cycle % ANIM_RATE == 0 {
            self.refresh(game);
        }
    }
}

/// The three poses of an actor who looks down, in gray and in color
fn poses(game: &Game, actor: Option<&Actor>) -> Poses {
    let mut poses = Poses::default();
    let Some(actor) = actor else {
        return poses;
    };
    let name = actor.sprite_name(&game.env);
    let index = actor.sprite_index(&game.env);
    let charset = cache::charset(game, name);
    let rect = character_rect(game, name, index, &charset.rect());
    let (width, height) = (rect.width / 3, rect.height / 4);
    let sy = (index / 4).wrapping_mul(4).wrapping_add(2);
    let sy = sy.wrapping_mul(height);
    for (step, pose) in (0..).zip(&mut poses) {
        let sx = (index % 4 * 3 + step).wrapping_mul(width);
        let src = Rect::new(sx, sy, width, height);
        for (colored, bitmap) in pose.iter_mut().enumerate() {
            *bitmap = Bitmap::new(width, height, true);
            let Some(bitmap) = bitmap else {
                continue;
            };
            bitmap.blit(0, 0, &charset, &src, Opacity::OPAQUE);
            if colored == 0 {
                bitmap.tone(Tone {
                    red: 128,
                    green: 128,
                    blue: 128,
                    gray: 0,
                });
            }
        }
    }
    poses
}

fn is_equipment(item: &Item) -> bool {
    (Item::TYPE_WEAPON..=Item::TYPE_ACCESSORY).contains(&item.r#type)
}

/// `CmpEquip`: how much better the sum of the battle values is with the item. Above 0 for
/// better. For equipment only.
fn compare_equipment(env: &Env, actor: &Actor, new_item: &Item) -> i32 {
    use Parameter as P;
    let parameters = [P::Attack, P::Defense, P::Spirit, P::Agility];
    let points = |item: &Item| {
        [
            item.atk_points1,
            item.def_points1,
            item.spi_points1,
            item.agi_points1,
        ]
    };
    let base = parameters.map(|parameter| actor.base_without_equipment(env, parameter));
    let mut worn = base;
    let add = |values: &mut [i32; 4], item: Option<&Item>, sign: i32| {
        let Some(item) = item else {
            return;
        };
        for (value, points) in values.iter_mut().zip(points(item)) {
            *value = value.wrapping_add(points.wrapping_mul(sign));
        }
    };
    for slot in 1..=5 {
        add(&mut worn, actor.equipment(env, slot), 1);
    }
    let sum = |values: [i32; 4], limit: i32| {
        let values = values.map(|value| value.min(limit).max(1));
        values.into_iter().fold(0, i32::wrapping_add)
    };
    // Sic: a limit of 999 for what is worn, whatever the game allows
    let old_score = sum(worn, 999);

    let mut values = worn;
    add(&mut values, actor.equipment(env, new_item.r#type), -1);
    // With a weapon or a shield the other hand is looked at
    let other = match new_item.r#type {
        Item::TYPE_WEAPON => actor.equipment(env, Item::TYPE_SHIELD),
        Item::TYPE_SHIELD => actor.equipment(env, Item::TYPE_WEAPON),
        _ => None,
    };
    // A weapon for two hands leaves no room for the other one
    let needs_both = |item: &Item| item.r#type == Item::TYPE_WEAPON && item.two_handed;
    if let Some(other) = other
        && (needs_both(other) || needs_both(new_item))
    {
        add(&mut values, Some(other), -1);
    }
    add(&mut values, Some(new_item), 1);
    sum(values, env.max_stat_base_value()).wrapping_sub(old_score)
}
