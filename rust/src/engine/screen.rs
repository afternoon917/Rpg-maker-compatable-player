//! Effects over the whole screen: `src/game_screen.cpp`.
//!
//! The drawing is in `view::screen`, `view::weather` and `view::battle_animation`.

use std::f32::consts::PI;

use super::battle_animation::BattleAnimation;
use super::env::Env;
use super::game::Game;
use super::map::TILE_SIZE;
use super::rand::Rand;
use super::view::battle_animation::BattleAnimationMap;
use super::view::list::Id;
use super::view::weather::Weather;
use super::{character, flash, output, shake};
use crate::gfx::color::{Color, Tone};
use crate::gfx::rect::Rect;
use crate::lcf::{self, SaveScreen};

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

impl Particle {
    /// Goes to a random place for `time` frames.
    fn appear(&mut self, env: &Env, rand: &mut Rand, time: i16) {
        let (limit_x, limit_y) = pan_limits(env);
        self.t = time;
        self.x = rand.number(0, limit_x / TILE_SIZE - 1) as i16;
        self.y = rand.number(0, limit_y / TILE_SIZE - 1) as i16;
    }

    fn move_by(&mut self, x: i32, y: i32) {
        self.x = self.x.wrapping_add(x as i16);
        self.y = self.y.wrapping_add(y as i16);
    }
}

#[derive(Default)]
pub struct Screen {
    pub data: SaveScreen,
    /// These two are not saved. In a loaded game a flash that repeats goes on without a color;
    /// the original has any numbers here then.
    pub flash_sat: i32,
    pub flash_period: i32,
    pub particles: Vec<Particle>,
    pub animation: Option<BattleAnimation>,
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

    /// Changes the color of the whole screen to red, green, blue and saturation in percent.
    pub fn tint_screen(&mut self, [red, green, blue, saturation]: [i32; 4], frames: i32) {
        let data = &mut self.data;
        data.tint_finish_red = red;
        data.tint_finish_green = green;
        data.tint_finish_blue = blue;
        data.tint_finish_sat = saturation;
        data.tint_time_left = frames;
        if frames == 0 {
            data.tint_current_red = red.into();
            data.tint_current_green = green.into();
            data.tint_current_blue = blue.into();
            data.tint_current_sat = saturation.into();
        }
    }

    pub fn flash_once(&mut self, [red, green, blue]: [i32; 3], saturation: i32, frames: i32) {
        let data = &mut self.data;
        data.flash_red = red;
        data.flash_green = green;
        data.flash_blue = blue;
        data.flash_current_level = saturation.into();
        data.flash_time_left = frames;
        data.flash_continuous = false;
        self.flash_sat = saturation;
        self.flash_period = 0;
    }

    pub fn flash_begin(&mut self, color: [i32; 3], saturation: i32, frames: i32) {
        self.flash_once(color, saturation, frames);
        self.flash_period = frames;
        self.data.flash_continuous = true;
    }

    pub fn flash_end(&mut self) {
        self.data.flash_time_left = 0;
        self.data.flash_current_level = 0.0;
        self.data.flash_continuous = false;
        self.flash_period = 0;
    }

    /// The position stays as it is, so that shakes go over into each other.
    pub fn shake_once(&mut self, power: i32, speed: i32, frames: i32) {
        let data = &mut self.data;
        data.shake_strength = power;
        data.shake_speed = speed;
        data.shake_time_left = frames;
        data.shake_continuous = false;
    }

    pub fn shake_begin(&mut self, power: i32, speed: i32) {
        self.shake_once(power, speed, shake::CONTINUOUS_TIME);
        self.data.shake_continuous = true;
    }

    /// Does not reset `shake_continuous`, as in RPG_RT.
    pub fn shake_end(&mut self) {
        self.data.shake_position = 0;
        self.data.shake_time_left = 0;
    }

    /// `GetFlashColor`
    pub fn flash_color(&self) -> Color {
        let data = &self.data;
        let color = [data.flash_red, data.flash_green, data.flash_blue];
        flash::color(color, data.flash_current_level)
    }

    /// `GetTone`
    pub fn tone(&self) -> Tone {
        let data = &self.data;
        let part = |percent: f64| (percent * 128.0 / 100.0) as i32;
        Tone::new(
            part(data.tint_current_red),
            part(data.tint_current_green),
            part(data.tint_current_blue),
            part(data.tint_current_sat),
        )
    }

    /// `GetScreenEffectsRect`: size of the picture of the weather and how far it has moved with
    /// the map. An animation that covers the map moves the same way.
    pub fn effects_rect(&self, env: &Env) -> Rect {
        let (limit_x, limit_y) = pan_limits(env);
        Rect::new(
            self.data.pan_x / TILE_SIZE,
            self.data.pan_y / TILE_SIZE,
            limit_x / TILE_SIZE,
            limit_y / TILE_SIZE,
        )
    }
}

fn cancel_battle_animation(game: &mut Game) {
    game.view.battle_animation = None;
    let screen = &mut game.screen;
    let animation = screen.animation.take();
    screen.data.battleanim_frame = animation.map_or(0, |animation| animation.num_frames);
    screen.data.battleanim_active = false;
}

/// `SetSaveData`
pub fn set_save_data(game: &mut Game, save: SaveScreen) {
    cancel_battle_animation(game);
    game.screen.data = save;
}

/// `UpdateUnderlyingEventReferences`: the list of events was changed. An animation goes on at its
/// target, or ends if that is gone. An animation at the event 10005 always ends: the number means
/// "this event" here.
pub fn update_target_of_animation(game: &mut Game) {
    if !game.screen.is_battle_animation_waiting() {
        return;
    }
    let target_id = game.screen.data.battleanim_target;
    match character::get(game, target_id, target_id) {
        Some(target) => {
            if let Some(animation) = &mut game.screen.animation {
                animation.set_target(target);
            }
        }
        None => cancel_battle_animation(game),
    }
}

/// `InitGraphics`, at the start of a map scene
pub fn init_graphics(game: &mut Game) {
    game.view.weather = Some(Weather::new(&game.env));
    game.view.list.add(Id::Weather);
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
fn init_particles(game: &mut Game) {
    let count = match game.screen.data.weather {
        RAIN | SNOW => 100,
        FOG => 2,
        SANDSTORM => 255,
        _ => 0,
    };
    while game.screen.particles.len() < count {
        let t = game.rand.number(0, 39) as i16;
        let mut particle = Particle::default();
        particle.appear(&game.env, &mut game.rand, t);
        game.screen.particles.push(particle);
    }
}

/// `GetPanLimitX` and `Y`: where the picture of the weather repeats, in 16ths of a pixel
fn pan_limits(env: &Env) -> (i32, i32) {
    (
        env.screen_width * TILE_SIZE,
        env.screen_height * TILE_SIZE * 2 / 3,
    )
}

pub fn set_weather_effect(game: &mut Game, kind: i32, strength: i32) {
    game.screen.data.weather = kind;
    game.screen.data.weather_strength = strength;
    init_particles(game);
}

pub fn flash_map_step_damage(game: &mut Game) {
    game.screen.flash_once([31, 10, 10], 20, 6);
}

/// `ShowBattleAnimation`: how many frames it takes. `target_id` is the number of a character
/// in event commands, but not that of "this event".
pub fn show_battle_animation(
    game: &mut Game,
    animation_id: i32,
    target_id: i32,
    global: bool,
    start_frame: i32,
) -> i32 {
    let db = game.env.db.clone();
    let Some(data) = lcf::element(&db.animations, animation_id) else {
        output::warning(format_args!(
            "ShowBattleAnimation: Invalid battle animation ID {animation_id}"
        ));
        return 0;
    };
    let target = character::get(game, target_id, target_id);
    let Some(target) = target else {
        output::warning(format_args!(
            "ShowBattleAnimation: Invalid target event ID {target_id}"
        ));
        cancel_battle_animation(game);
        return 0;
    };
    let screen = &mut game.screen;
    screen.data.battleanim_id = animation_id;
    screen.data.battleanim_target = target_id;
    screen.data.battleanim_global = global;
    screen.data.battleanim_active = true;
    screen.data.battleanim_frame = start_frame;

    let mut animation = BattleAnimation::new(animation_id, data, target, global);
    if start_frame != 0 {
        animation.set_frame(data, start_frame);
    }
    let frames = animation.num_frames;
    screen.animation = Some(animation);
    game.view.battle_animation = Some(BattleAnimationMap::new(game, data));
    game.view.list.add(Id::BattleAnimation);
    frames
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
    shake::update(
        &mut data.shake_position,
        &mut data.shake_time_left,
        data.shake_strength,
        data.shake_speed,
        data.shake_continuous,
    );
    update_weather(game);
    update_battle_animation(game);
}

fn update_weather(game: &mut Game) {
    let Game {
        env, rand, screen, ..
    } = game;
    let particles = &mut screen.particles;
    match screen.data.weather {
        RAIN => {
            for particle in particles {
                if particle.t > 0 {
                    particle.t -= 1;
                    particle.move_by(-1, 4);
                } else if rand.percent_chance(10) {
                    particle.appear(env, rand, 12);
                }
            }
        }
        SNOW => {
            for particle in particles {
                if particle.t > 0 {
                    particle.t -= 1;
                    let x = -rand.number(0, 1);
                    let y = rand.number(2, 3);
                    particle.move_by(x, y);
                } else if rand.percent_chance(5) {
                    particle.appear(env, rand, 30);
                }
            }
        }
        FOG => update_fog(particles),
        SANDSTORM => update_sandstorm(env, rand, particles),
        _ => {}
    }
}

/// The first two particles count the frames for the two layers of the fog.
fn update_fog(particles: &mut [Particle]) {
    for particle in particles.iter_mut().take(2) {
        particle.move_by(1, 0);
    }
}

fn update_sandstorm(env: &Env, rand: &mut Rand, particles: &mut [Particle]) {
    update_fog(particles);
    let (width, height) = (env.screen_width, env.screen_height);
    for particle in particles.iter_mut().skip(2) {
        if particle.t > 0 {
            particle.t -= 1;
            particle.alpha += 2;
            particle.move_by(particle.vx as i32, particle.vy as i32);
            particle.vx += particle.ax;
            particle.vy += particle.ay;
        } else if rand.percent_chance(10) {
            let cos = sand_angle(rand).cos();
            let sin = sand_angle(rand).sin();
            let distance = rand.number(16, 95) as f32;
            let x = (distance * cos * 2.0) as i32 * width / 320 + width / 2;
            let y = (distance * sin) as i32 * height / 240;
            *particle = Particle {
                t: 80,
                x: x as i16,
                y: y as i16,
                alpha: 180,
                vx: 0.0,
                vy: 0.0,
                ax: cos * 2.0 * width as f32 / 320.0,
                ay: sin * 2.0 * height as f32 / 240.0,
            };
        }
    }
}

/// An angle between 0 and 180 degrees, without the ends. Takes one number of the generator,
/// also while the random numbers are locked.
fn sand_angle(rand: &mut Rand) -> f32 {
    const EPSILON: f32 = 1.0 / 128.0;
    let unit = (rand.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0);
    EPSILON + (PI - 2.0 * EPSILON) * unit
}

fn update_battle_animation(game: &mut Game) {
    // It changes the flash of the screen, so it cannot stay in its place meanwhile
    let Some(mut animation) = game.screen.animation.take() else {
        return;
    };
    if !animation.is_done() {
        animation.update(game);
        game.screen.data.battleanim_frame = animation.frame;
    }
    let is_done = animation.is_done();
    game.screen.animation = Some(animation);
    // In a battle it stays for its flash and sound
    if is_done && !game.is_battle_running() {
        cancel_battle_animation(game);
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
    game.view.battle_animation = None;
}

/// The weather moves with the map.
pub fn on_map_scrolled(game: &mut Game, dx: i32, dy: i32) {
    let (limit_x, limit_y) = pan_limits(&game.env);
    let data = &mut game.screen.data;
    // A screen without lines or columns crashes the original
    let pan = |pan: i32, moved: i32, limit: i32| {
        pan.wrapping_sub(moved).wrapping_add(limit) % limit.max(1)
    };
    data.pan_x = pan(data.pan_x, dx, limit_x);
    data.pan_y = pan(data.pan_y, dy, limit_y);
}

/// `tests/map_screen.rs` compares the rest with the original.
#[cfg(test)]
mod tests {
    use super::super::testing::game;
    use super::*;
    use crate::probe::fnv1a;

    /// Only drawing uses the particles, so they are not in the compared state. The sums are
    /// those of `Game_Screen::GetParticles` in the original after each of 500 frames.
    #[test]
    fn particles() {
        let expected = [
            (RAIN, 0x98af_a1b1_f6e9_c1d9),
            (SNOW, 0x627f_9133_bd01_d795),
            (FOG, 0x2979_e121_d3bc_edc5),
            (SANDSTORM, 0xe6e2_c84c_4d11_7c50),
        ];
        for (kind, sum) in expected {
            let mut game = game(vec![]);
            game.rand.seed(1);
            set_weather_effect(&mut game, kind, 1);
            let mut bytes = Vec::new();
            for _ in 0..500 {
                update(&mut game);
                for particle in &game.screen.particles {
                    let numbers = [particle.t, particle.x, particle.y, particle.alpha];
                    bytes.extend(numbers.into_iter().flat_map(i16::to_le_bytes));
                }
            }
            assert_eq!(fnv1a(&bytes), sum, "weather {kind}");
        }
    }
}
