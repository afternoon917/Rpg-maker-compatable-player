//! The actors with their HP, SP and gauges in a battle: `src/window_battlestatus.cpp`. It has
//! one look for 2000 and three for 2003 (`BattleCommands::battle_type`).
//!
//! The original can show the enemies instead for debugging, which nothing uses.

use super::cache;
use super::window::Window;
use super::window_base::value_color;
use crate::engine::actors::Actor;
use crate::engine::battler::MAX_ATB_GAUGE;
use crate::engine::env::Env;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::system::{self, Sfx};
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::{Cursor, Selectable};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;
use crate::lcf::BattleCommands;

/// Actors that have a place in the window
const MAX_ROWS: i32 = 4;
/// Pixels from one actor to the next with [`BattleCommands::BATTLE_TYPE_GAUGE`]
const COLUMN: i32 = 80;
/// Width of a full gauge
const GAUGE_WIDTH: i32 = 25;

pub struct WindowBattleStatus {
    pub window: Window,
    pub list: Selectable,
    mode: ChoiceMode,
    actor_face_height: i32,
}

/// Which actors the cursor can go to
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChoiceMode {
    #[default]
    All,
    Alive,
    Dead,
    /// Their gauge is full.
    Ready,
    None,
}

impl WindowBattleStatus {
    pub fn new(game: &mut Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let commands = &game.env.db.battlecommands;
        let mut window = Window::new(game, x, y, width, height);
        let mut list = Selectable::new(0);
        let mut actor_face_height = 24;
        window.border_x = 4;
        window.create_contents(width - 8, height - 16);
        if game.env.is_rpg2k3() && commands.window_size == BattleCommands::WINDOW_SIZE_SMALL {
            window.height = 68;
            list.row_height = 14;
            actor_face_height = 17;
            window.border_y = 5;
            window.create_contents(width - 8, window.height - 10);
        }
        let is_gauge = commands.battle_type == BattleCommands::BATTLE_TYPE_GAUGE;
        if is_gauge {
            // As if it had no frame
            (window.border_x, window.border_y) = (0, 0);
            window.create_contents(width, window.height);
            window.opacity = 0;
        }
        list.cursor = match is_gauge {
            true => Cursor::Large {
                first: Rect::default(),
                step: 0,
            },
            false => Cursor::Large {
                first: Rect::new(0, 0, window.contents_size().0, list.row_height),
                step: list.row_height,
            },
        };
        let mut status = Self {
            window,
            list,
            mode: ChoiceMode::default(),
            actor_face_height,
        };
        status.refresh(game);
        status
    }

    pub fn refresh(&mut self, game: &Game) {
        let env = &game.env;
        self.window.clear_contents();
        self.list.item_max = actor_count(game).min(MAX_ROWS);
        let battle_type = env.db.battlecommands.battle_type;
        for (index, actor) in self.actors(game) {
            if battle_type == BattleCommands::BATTLE_TYPE_GAUGE {
                let at = (COLUMN * index, self.actor_face_height);
                self.window.draw_actor_face(game, actor, at);
                continue;
            }
            let y = self.row_y(index);
            let window = &mut self.window;
            let color = system_color::DEFAULT;
            window.draw_text(game, (4, y), color, actor.name(env), Align::Left);
            let states = &actor.data.status;
            if env.has_rpg2k_battle_system() {
                let x = if digits(env) == (3, 3) { 86 } else { 80 };
                window.draw_state(game, states, (x, y));
                draw_points(window, game, actor, y);
            } else if battle_type == BattleCommands::BATTLE_TYPE_TRADITIONAL {
                window.draw_state(game, states, (84, y));
                let color = value_color(actor.hp(), actor.max_hp(env), true);
                window.draw_number(game, (160, y), color, actor.hp());
            } else {
                window.draw_state(game, states, (80, y));
            }
        }
        self.refresh_gauge(game);
    }

    /// `RefreshGauge`: what changes all the time in 2003
    fn refresh_gauge(&mut self, game: &Game) {
        let env = &game.env;
        if env.has_rpg2k_battle_system() {
            return;
        }
        let commands = &env.db.battlecommands;
        let is_opaque = commands.transparency == BattleCommands::TRANSPARENCY_OPAQUE;
        let is_alternative = commands.battle_type == BattleCommands::BATTLE_TYPE_ALTERNATIVE;
        if is_alternative && let Some(contents) = &mut self.window.contents {
            let is_small = commands.window_size == BattleCommands::WINDOW_SIZE_SMALL;
            let height = if is_small { 58 } else { 64 };
            contents.clear_rect(&Rect::new(192, 0, 45, height));
        }
        for (index, actor) in self.actors(game) {
            if commands.battle_type == BattleCommands::BATTLE_TYPE_GAUGE {
                self.draw_face_with_gauges(game, index, actor);
                continue;
            }
            let y = self.row_y(index);
            if !is_alternative {
                let at = (156, y - 2);
                self.window
                    .draw_gauge(game, at, &actor.battle, Opacity::OPAQUE);
                continue;
            }
            // Sic: in transparent windows the chosen actor has no gauge
            if is_opaque || index != self.list.index {
                let opacity = match is_opaque {
                    true => Opacity::new(96),
                    false => Opacity::OPAQUE,
                };
                let at = (192, y - 2);
                self.window.draw_gauge(game, at, &actor.battle, opacity);
            }
            draw_points(&mut self.window, game, actor, y);
        }
    }

    /// The part of `RefreshGauge` for [`BattleCommands::BATTLE_TYPE_GAUGE`]
    fn draw_face_with_gauges(&mut self, game: &Game, index: i32, actor: &Actor) {
        const HEIGHT: i32 = 48;
        const END: i32 = 16;
        let Some(image) = cache::system2(game) else {
            return;
        };
        let (left, y) = (COLUMN * index, self.actor_face_height);
        if let Some(contents) = &mut self.window.contents {
            contents.clear_rect(&Rect::new(left + 40, y, 32, HEIGHT));
        }
        // The numbers cover a part of the face, and not every face is large enough to remove
        // the old ones
        self.window.draw_actor_face(game, actor, (left, y));
        let Some(contents) = &mut self.window.contents else {
            return;
        };

        let x = left + 32 + END;
        let part = |x| Rect::new(x, 32, END, HEIGHT);
        contents.blit(x - END, y, &image, &part(0), Opacity::OPAQUE);
        let middle = Rect::new(x, y, GAUGE_WIDTH, HEIGHT);
        contents.stretch_blit(&middle, &image, &part(16), Opacity::OPAQUE);
        contents.blit(x + GAUGE_WIDTH, y, &image, &part(32), Opacity::OPAQUE);

        let atb = (actor.battle.atb_gauge(), MAX_ATB_GAUGE);
        let (hp, sp) = (actor.hp(), actor.sp());
        let (max_hp, max_sp) = (actor.max_hp(&game.env), actor.max_sp(&game.env));
        for (which, value) in (0..).zip([(hp, max_hp), (sp, max_sp), atb]) {
            draw_gauge_system2(contents, &image, (x, y + 16 * which), value, which);
        }
        draw_number_system2(contents, &image, (left + 40, y), hp);
        draw_number_system2(contents, &image, (left + 40, y + 16), sp);
    }

    /// The first `item_max` actors of the party with their places
    fn actors<'a>(&self, game: &'a Game) -> impl Iterator<Item = (i32, &'a Actor)> + use<'a> {
        let ids = (0..self.list.item_max).zip(game.party.actor_ids());
        // A party has only actors of the database
        ids.filter_map(|(index, id)| Some((index, game.actors.get(id)?)))
    }

    /// Where the text of an actor is
    fn row_y(&self, index: i32) -> i32 {
        let height = self.list.row_height;
        height / 8 + index * height
    }

    /// It plays sounds. The keys do other things than in `Window_Selectable`.
    pub fn update(&mut self, game: &mut Game) {
        self.window.update(game);
        // Sic: more than `MAX_ROWS`, which `refresh` changes back
        let count = actor_count(game);
        let is_changed = count != std::mem::replace(&mut self.list.item_max, count);
        if is_changed {
            self.refresh(game);
        } else {
            self.refresh_gauge(game);
        }

        if self.window.active && self.list.index >= 0 {
            let input = &game.input;
            let forward = input.is_repeated(Button::Down)
                || input.is_repeated(Button::Right)
                || input.is_triggered(Button::ScrollDown);
            let back = input.is_repeated(Button::Up)
                || input.is_repeated(Button::Left)
                || input.is_triggered(Button::ScrollUp);
            let count = self.list.item_max;
            if forward {
                system::se_play_system(game, Sfx::Cursor);
                self.move_cursor(game, 1..count);
            }
            if back {
                system::se_play_system(game, Sfx::Cursor);
                self.move_cursor(game, (1..count).rev());
            }
        }
        self.update_cursor();
    }

    /// Goes to the first actor who can be chosen, so many places after the current one.
    fn move_cursor(&mut self, game: &Game, mut steps: impl Iterator<Item = i32>) {
        let (index, count) = (self.list.index, self.list.item_max);
        let next = steps.find_map(|step| {
            let index = (index + step) % count;
            let actor = actor_at(game, index)?;
            self.is_choice_valid(actor).then_some(index)
        });
        self.list.index = next.unwrap_or(index);
    }

    /// `ChooseActiveCharacter`: goes to the next actor who can choose. Returns the index, -1
    /// for none.
    pub fn choose_active_character(&mut self, game: &Game) -> i32 {
        let (old_index, count) = (self.list.index.max(0), self.list.item_max);
        let next = (0..count)
            .map(|step| (old_index + step) % count)
            .find(|index| {
                actor_at(game, *index).is_some_and(|actor| actor.battle.is_atb_gauge_full())
            });
        self.list.index = next.unwrap_or(-1);
        // Otherwise the cursor moves in the next update
        if next.is_none() {
            self.update_cursor();
        }
        self.list.index
    }

    pub fn set_choice_mode(&mut self, _game: &Game, mode: ChoiceMode) {
        self.mode = mode;
    }

    /// `RefreshActiveFromValid`
    pub fn refresh_active_from_valid(&mut self, game: &Game) {
        for (index, id) in (0..).zip(game.party.actor_ids()) {
            let actor = game.actors.get(id);
            if actor.is_some_and(|actor| self.is_choice_valid(actor)) {
                if !self.window.active || self.list.index < 0 {
                    self.list.set_index(&mut self.window, index);
                    self.window.active = true;
                }
                return;
            }
            self.list.set_index(&mut self.window, -1);
            self.window.active = false;
        }
        self.update_cursor();
    }

    fn is_choice_valid(&self, actor: &Actor) -> bool {
        match self.mode {
            ChoiceMode::All => true,
            ChoiceMode::Alive => !actor.is_dead(),
            ChoiceMode::Dead => actor.is_dead(),
            ChoiceMode::Ready => actor.battle.is_atb_gauge_full(),
            ChoiceMode::None => false,
        }
    }

    /// `UpdateCursorRect`. The index stays also if it is too large now.
    fn update_cursor(&mut self) {
        let Cursor::Large { first, step } = self.list.cursor else {
            return;
        };
        self.window.cursor_rect = match self.list.index {
            ..0 => Rect::default(),
            index => Rect {
                y: first.y + index * step,
                ..first
            },
        };
    }
}

fn actor_count(game: &Game) -> i32 {
    game.party.actor_ids().count() as i32
}

fn actor_at(game: &Game, index: i32) -> Option<&Actor> {
    let id = game.party.actor_ids().nth(usize::try_from(index).ok()?)?;
    game.actors.get(id)
}

/// How many digits HP and SP have
fn digits(env: &Env) -> (i32, i32) {
    let digits = |max| if max >= 1000 { 4 } else { 3 };
    (
        digits(env.max_actor_hp_value()),
        digits(env.max_actor_sp_value()),
    )
}

/// HP with the largest value and SP without it
fn draw_points(window: &mut Window, game: &Game, actor: &Actor, y: i32) {
    let env = &game.env;
    let (hp_digits, sp_digits) = digits(env);
    let at = (178 - hp_digits * 6 - sp_digits * 6, y);
    window.draw_hp(game, at, actor.hp(), actor.max_hp(env), hp_digits);
    let at = (220 - sp_digits * 6, y);
    window.draw_current_sp(game, at, actor.sp(), actor.max_sp(env), sp_digits);
}

/// `DrawGaugeSystem2`: `which` is 0 for HP, 1 for SP and 2 for the time.
fn draw_gauge_system2(
    contents: &mut Bitmap,
    image: &Bitmap,
    (x, y): (i32, i32),
    (value, max): (i32, i32),
    which: i32,
) {
    const SIZE: i32 = 16;
    let width = match max {
        0 => return,
        ..0 => GAUGE_WIDTH,
        max => GAUGE_WIDTH.wrapping_mul(value) / max,
    };
    let column = if value == max { 64 } else { 48 };
    contents.stretch_blit(
        &Rect::new(x, y, width, SIZE),
        image,
        &Rect::new(column, 32 + SIZE * which, SIZE, SIZE),
        Opacity::OPAQUE,
    );
}

/// `DrawNumberSystem2`: right aligned in four places. Sic: more than four digits take what is at
/// the right of the 9, and a negative number is one digit, which is left of the image.
fn draw_number_system2(contents: &mut Bitmap, image: &Bitmap, (x, y): (i32, i32), value: i32) {
    const WIDTH: i32 = 8;
    let mut draw = |place, digit: i32| {
        let symbol = Rect::new(digit.wrapping_mul(WIDTH), 80, WIDTH, 16);
        contents.blit(x + place * WIDTH, y, image, &symbol, Opacity::OPAQUE);
    };
    let mut rest = value;
    let mut has_begun = false;
    for (place, unit) in (0..).zip([1000, 100, 10]) {
        has_begun |= rest >= unit;
        if has_begun {
            draw(place, rest / unit);
            rest %= unit;
        }
    }
    draw(3, rest);
}
