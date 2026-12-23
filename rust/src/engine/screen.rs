//! Effects over the whole screen: `src/game_screen.cpp`.
//!
//! What the drawing of the original changes is here too: fog and sand draw random numbers
//! when they are first shown, see [`create_weather_overlay`].

use super::battle_animation::BattleAnimation;
use super::flash;
use super::game::Game;
use super::map::TILE_SIZE;
use super::scene::SceneKind;
use crate::lcf::SaveScreen;

/// `Game_Screen::Weather`
pub const RAIN: i32 = 1;
pub const SNOW: i32 = 2;
pub const FOG: i32 = 3;
pub const SANDSTORM: i32 = 4;

/// Particle of rain, snow, fog and sand
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Particle {
    pub t: i16,
    pub x: i16,
    pub y: i16,
    pub alpha: i16,
    pub vx: f32,
    pub vy: f32,
    pub ax: f32,
    pub ay: f32,
}

#[derive(Default)]
pub struct Screen {
    pub data: SaveScreen,
    pub flash_sat: i32,
    pub flash_period: i32,
    pub particles: Vec<Particle>,
    pub animation: Option<BattleAnimation>,
    /// `Weather` has made its picture. A new map scene starts without one.
    pub weather_overlay_created: bool,
}

impl Screen {
    pub fn shake_offset_x(&self) -> i32 {
        self.data.shake_position
    }

    pub fn shake_offset_y(&self) -> i32 {
        self.data.shake_position_y
    }

    pub fn is_battle_animation_waiting(&self) -> bool {
        self.animation.is_some()
    }

    pub fn tint_screen(&mut self, tint: [i32; 4], tenths: i32) {
        todo!("Map and screen")
    }

    pub fn flash_once(&mut self, color: [i32; 3], saturation: i32, frames: i32) {
        todo!("Map and screen")
    }

    pub fn flash_begin(&mut self, color: [i32; 3], saturation: i32, frames: i32) {
        todo!("Map and screen")
    }

    pub fn flash_end(&mut self) {
        todo!("Map and screen")
    }

    pub fn shake_once(&mut self, power: i32, speed: i32, tenths: i32) {
        todo!("Map and screen")
    }

    pub fn shake_begin(&mut self, power: i32, speed: i32) {
        todo!("Map and screen")
    }

    pub fn shake_end(&mut self) {
        todo!("Map and screen")
    }
}

/// `InitGraphics`, at the start of a map scene
pub fn init_graphics(game: &mut Game) {
    game.screen.weather_overlay_created = false;
    init_particles(game);
    let data = &game.screen.data;
    if data.battleanim_active {
        let (id, target) = (data.battleanim_id, data.battleanim_target);
        let (global, frame) = (data.battleanim_global, data.battleanim_frame);
        show_battle_animation(game, id, target, global, frame);
    }
}

/// `OnWeatherChanged`: more particles when the weather needs them, never less. Each new one
/// takes three random numbers.
pub fn init_particles(game: &mut Game) {
    let count = match game.screen.data.weather {
        RAIN | SNOW => 100,
        FOG => 2,
        SANDSTORM => 255,
        _ => 0,
    };
    let (limit_x, limit_y) = pan_limits(game);
    while game.screen.particles.len() < count {
        let rand = &mut game.rand;
        let particle = Particle {
            t: rand.number(0, 39) as i16,
            x: rand.number(0, limit_x / TILE_SIZE - 1) as i16,
            y: rand.number(0, limit_y / TILE_SIZE - 1) as i16,
            ..Default::default()
        };
        game.screen.particles.push(particle);
    }
}

/// `GetPanLimitX` and `Y`: where the picture of the weather repeats, in 16ths of a pixel
fn pan_limits(game: &Game) -> (i32, i32) {
    let env = &game.env;
    (
        env.screen_width * TILE_SIZE,
        env.screen_height * TILE_SIZE * 2 / 3,
    )
}

pub fn set_weather_effect(game: &mut Game, kind: i32, strength: i32) {
    todo!("Map and screen")
}

pub fn flash_map_step_damage(game: &mut Game) {
    game.screen.flash_once([31, 10, 10], 20, 6);
}

/// `ShowBattleAnimation`: how many frames it takes.
pub fn show_battle_animation(
    game: &mut Game,
    animation_id: i32,
    target_id: i32,
    global: bool,
    start_frame: i32,
) -> i32 {
    todo!("Map and screen")
}

pub fn update(game: &mut Game) {
    let screen = &mut game.screen;
    let data = &mut screen.data;
    if data.tint_time_left > 0 {
        let left = f64::from(data.tint_time_left);
        for (current, finish) in [
            (&mut data.tint_current_red, data.tint_finish_red),
            (&mut data.tint_current_green, data.tint_finish_green),
            (&mut data.tint_current_blue, data.tint_finish_blue),
            (&mut data.tint_current_sat, data.tint_finish_sat),
        ] {
            *current = (*current * (left - 1.0) + f64::from(finish)) / left;
        }
        data.tint_time_left -= 1;
    }
    flash::update_continuous(
        &mut data.flash_current_level,
        &mut data.flash_time_left,
        data.flash_continuous,
        screen.flash_period,
        screen.flash_sat,
    );
    if data.shake_time_left > 0 {
        todo!("Map and screen: shake.h")
    }
    if data.weather != 0 {
        todo!("Map and screen: UpdateWeather")
    }
    if screen.animation.is_some() {
        todo!("Map and screen: UpdateBattleAnimation")
    }
}

pub fn on_map_change(game: &mut Game) {
    let screen = &mut game.screen;
    let data = &mut screen.data;
    data.flash_red = 0;
    data.flash_green = 0;
    data.flash_blue = 0;
    data.flash_time_left = 0;
    data.flash_current_level = 0.0;
    screen.flash_sat = 0;
    screen.flash_period = 0;

    let tint = [
        &mut data.tint_current_red,
        &mut data.tint_current_green,
        &mut data.tint_current_blue,
        &mut data.tint_current_sat,
    ];
    if tint.iter().any(|value| **value < 0.0) {
        for value in tint {
            *value = 100.0;
        }
    }
    data.battleanim_active = false;
    screen.animation = None;
}

/// The weather moves with the map.
pub fn on_map_scrolled(game: &mut Game, dx: i32, dy: i32) {
    let (limit_x, limit_y) = pan_limits(game);
    let data = &mut game.screen.data;
    data.pan_x = (data.pan_x - dx + limit_x) % limit_x;
    data.pan_y = (data.pan_y - dy + limit_y) % limit_y;
}

/// Called by the program where the original draws the map for the player to see: at the end
/// of a frame without a transition while the screen is not erased, and by the first frame of
/// a transition. Draws the 256 random numbers of `Weather::CreateFogOverlay` once for each
/// map scene with fog or sand.
pub fn create_weather_overlay(game: &mut Game) {
    let shows_map = matches!(game.scenes.shown, SceneKind::Map | SceneKind::Battle);
    let has_overlay = matches!(game.screen.data.weather, FOG | SANDSTORM);
    if shows_map && has_overlay && !game.screen.weather_overlay_created {
        game.screen.weather_overlay_created = true;
        for _ in 0..256 {
            // M3 keeps the colours
            game.rand.number(0, 2);
        }
    }
}
