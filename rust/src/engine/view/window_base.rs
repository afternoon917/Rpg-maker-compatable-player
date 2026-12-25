//! What windows show about the party, its things and the enemies: the functions for drawing of
//! `src/window_base.cpp`. All of them draw into the contents.
//!
//! Names of actors, items and skills need nothing special: [`Window::draw_text`] with
//! [`item_color`].

use super::cache;
use super::window::Window;
use crate::engine::actors::Actor;
use crate::engine::battler::{BattlerData, MAX_ATB_GAUGE};
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::state;
use crate::engine::text_draw::{self, Align};
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

/// The color of the system graphic for the names of values
const NAME: i32 = 1;

/// Pixels from one actor to the next in menus: a face and a gap
pub const ACTOR_STEP: i32 = 58;

/// `DrawActorParameter`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    Attack,
    Defense,
    Spirit,
    Agility,
}

/// `GetValueFontColor`: points that are low or gone have other colors. `can_knockout` is true
/// for HP.
pub fn value_color(value: i32, max: i32, can_knockout: bool) -> i32 {
    if can_knockout && value == 0 {
        system_color::KNOCKOUT
    } else if max > 0 && value <= max / 4 {
        system_color::CRITICAL
    } else {
        system_color::DEFAULT
    }
}

/// Of something that cannot be chosen when it is not `enabled`
pub fn item_color(enabled: bool) -> i32 {
    match enabled {
        true => system_color::DEFAULT,
        false => system_color::DISABLED,
    }
}

impl Window {
    /// `DrawFace`: a face of 48x48 pixels, nothing without a name.
    pub fn draw_face(&mut self, game: &Game, name: &str, index: i32, at: (i32, i32), flip: bool) {
        const SIZE: i32 = 48;
        // A program that ends loads nothing any more
        if name.is_empty() || game.exit_flag {
            return;
        }
        let faces = cache::faceset(game, name);
        let rect = Rect::new(index % 4 * SIZE, (index / 4).wrapping_mul(SIZE), SIZE, SIZE);
        let Some(contents) = &mut self.contents else {
            return;
        };
        if flip {
            contents.flip_blit(at.0, at.1, &faces, &rect, true, false, Opacity::OPAQUE);
        } else {
            contents.blit(at.0, at.1, &faces, &rect, Opacity::OPAQUE);
        }
    }

    /// `DrawActorFace`
    pub fn draw_actor_face(&mut self, game: &Game, actor: &Actor, at: (i32, i32)) {
        let (name, index) = actor.face(&game.env);
        self.draw_face(game, name, index, at, false);
    }

    /// `DrawActorLevel`
    pub fn draw_level(&mut self, game: &Game, actor: &Actor, (x, y): (i32, i32)) {
        let system = &game.env.db.system;
        let name = &game.env.db.terms.lvl_short;
        self.draw_text(game, (x, y), NAME, name, Align::Left);
        let right = x + if system.easyrpg_max_level >= 100 {
            30
        } else {
            24
        };
        self.draw_number(game, (right, y), system_color::DEFAULT, actor.level());
    }

    /// `DrawActorState` with the states of an actor or an enemy
    pub fn draw_state(&mut self, game: &Game, states: &[i16], at: (i32, i32)) {
        let (color, name) = match state::significant_state(&game.env, states) {
            Some(state) => (state.color, &state.name),
            None => (system_color::DEFAULT, &game.env.db.terms.normal_status),
        };
        self.draw_text(game, at, color, name, Align::Left);
    }

    /// `DrawActorExp`: `------/------`
    pub fn draw_exp(&mut self, game: &Game, actor: &Actor, (x, y): (i32, i32)) {
        let env = &game.env;
        let is_short = env.max_exp_value() < 1_000_000;
        let (width, dashes, offset) = match is_short {
            true => (6, "------", 12),
            false => (7, "-------", 0),
        };
        if is_short {
            self.draw_text(game, (x, y), NAME, &env.db.terms.exp_short, Align::Left);
        }
        let next = match actor.next_exp(env, actor.level()) {
            -1 => dashes.to_owned(),
            next => next.to_string(),
        };
        let text = format!("{:>width$}/{next:>width$}", actor.exp());
        let at = (x + offset, y);
        self.draw_text(game, at, system_color::DEFAULT, &text, Align::Left);
    }

    /// `DrawActorHp` with the largest value; there is room for `digits` in both numbers.
    pub fn draw_hp(&mut self, game: &Game, at: (i32, i32), hp: i32, max_hp: i32, digits: i32) {
        let color = value_color(hp, max_hp, true);
        let name = &game.env.db.terms.hp_short;
        self.draw_points(game, at, name, (color, hp), max_hp, digits);
    }

    /// `DrawActorSp`
    pub fn draw_sp(&mut self, game: &Game, at: (i32, i32), sp: i32, max_sp: i32, digits: i32) {
        let color = value_color(sp, max_sp, false);
        let name = &game.env.db.terms.sp_short;
        self.draw_points(game, at, name, (color, sp), max_sp, digits);
    }

    /// `DrawActorSp` without the largest value, which only decides about the color
    pub fn draw_current_sp(
        &mut self,
        game: &Game,
        (x, y): (i32, i32),
        sp: i32,
        max_sp: i32,
        digits: i32,
    ) {
        let name = &game.env.db.terms.sp_short;
        self.draw_text(game, (x, y), NAME, name, Align::Left);
        let color = value_color(sp, max_sp, false);
        self.draw_number(game, (x + 12 + digits * 6, y), color, sp);
    }

    fn draw_points(
        &mut self,
        game: &Game,
        (x, y): (i32, i32),
        name: &str,
        (color, value): (i32, i32),
        max: i32,
        digits: i32,
    ) {
        self.draw_text(game, (x, y), NAME, name, Align::Left);
        let middle = x + 12 + digits * 6;
        self.draw_number(game, (middle, y), color, value);
        let color = system_color::DEFAULT;
        self.draw_text(game, (middle, y), color, "/", Align::Left);
        self.draw_number(game, (middle + 6 + digits * 6, y), color, max);
    }

    /// A number that ends at `x`: `DrawActorHpValue` and others with [`value_color`]
    pub fn draw_number(&mut self, game: &Game, at: (i32, i32), color: i32, number: i32) {
        self.draw_text(game, at, color, &number.to_string(), Align::Right);
    }

    /// `DrawGauge`: how long somebody has to wait in a battle of 2003, out of `System2`
    pub fn draw_gauge(
        &mut self,
        game: &Game,
        (x, y): (i32, i32),
        battler: &BattlerData,
        opacity: Opacity,
    ) {
        /// The third gauge of the image: left end, middle, right end, not full and full
        const ROW: i32 = 64;
        const SIZE: i32 = 16;
        const WIDTH: i32 = 25;
        let part = |x| Rect::new(x, ROW, SIZE, SIZE);
        let Some(image) = cache::system2(game) else {
            return;
        };
        let Some(contents) = &mut self.contents else {
            return;
        };
        let middle = Rect::new(x + SIZE, y, WIDTH, SIZE);
        contents.blit(x, y, &image, &part(0), opacity);
        contents.blit(x + SIZE + WIDTH, y, &image, &part(32), opacity);
        contents.stretch_blit(&middle, &image, &part(16), opacity);
        let width = WIDTH * battler.atb_gauge() / MAX_ATB_GAUGE;
        if width > 0 {
            let bar = part(if battler.is_atb_gauge_full() { 64 } else { 48 });
            let filled = Rect { width, ..middle };
            contents.stretch_blit(&filled, &image, &bar, opacity);
        }
    }

    /// `DrawActorParameter`
    pub fn draw_parameter(
        &mut self,
        game: &Game,
        (x, y): (i32, i32),
        parameter: Parameter,
        value: i32,
    ) {
        let terms = &game.env.db.terms;
        let name = match parameter {
            Parameter::Attack => &terms.attack,
            Parameter::Defense => &terms.defense,
            Parameter::Spirit => &terms.spirit,
            Parameter::Agility => &terms.agility,
        };
        self.draw_text(game, (x, y), NAME, name, Align::Left);
        self.draw_number(game, (x + 78, y), system_color::DEFAULT, value);
    }

    /// `DrawEquipmentType`: the name of a slot, 0 for the weapon to 4 for the accessory
    pub fn draw_equipment_type(&mut self, game: &Game, actor: &Actor, at: (i32, i32), slot: i32) {
        let terms = &game.env.db.terms;
        let name = match slot {
            0 => &terms.weapon,
            1 if actor.has_two_weapons() => &terms.weapon,
            1 => &terms.shield,
            2 => &terms.armor,
            3 => &terms.helmet,
            4 => &terms.accessory,
            _ => return,
        };
        self.draw_text(game, at, NAME, name, Align::Left);
    }

    /// `DrawCurrencyValue`: the currency ends at `x`.
    pub fn draw_currency(&mut self, game: &Game, (x, y): (i32, i32), money: i32) {
        let gold = &game.env.db.terms.gold;
        let font = Font::current(&game.env, &game.system.data);
        let width = text_draw::size(&font, gold).width;
        self.draw_text(game, (x, y), NAME, gold, Align::Right);
        self.draw_number(game, (x - width, y), system_color::DEFAULT, money);
    }
}
