//! Particle effects: `src/dynrpg_particle_v1.cpp`. An effect is a description of particles. Each
//! burst makes some of them, which fly away and fade.
//! After DynRPG Particle Effects V1 by Kazesui (MIT license).

use super::{Call, settings, strip_image_extension};
use crate::engine::algo::to_int;
use crate::engine::game::Game;
use crate::engine::map;
use crate::engine::output;
use crate::engine::view::list::{Id, Z, priority};
use crate::gfx::bitmap::{Bitmap, Flags};
use crate::gfx::color::{Color, Tone};
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;
use std::f64::consts::PI;

/// More bursts and particles of all effects together are not made, more effects neither. The
/// original ends when there is no memory left, and long before that a frame takes seconds.
const MAX_PARTICLES: usize = 1 << 21;
const MAX_EFFECTS: usize = 1 << 16;

pub struct ParticlesV1 {
    plugin: usize,
    /// The functions name them by their place here. They are never removed.
    effects: Vec<Effect>,
    do_draw: bool,
    bugfix: bool,
}

/// `ParticleEffectV1`
struct Effect {
    visible: bool,
    amount: i32,
    size: i32,
    color: [i32; 3],
    rand_x: i32,
    rand_y: i32,
    speed: f64,
    rand_speed: f64,
    timeout: f64,
    delay: f64,
    angle_start: f64,
    angle_span: f64,
    mask: bool,
    file_name: String,
    /// `dr`, `dg`, `db`: what a frame adds to the color
    color_change: [f64; 3],
    /// `ds`, the same for the size
    growth: f64,
    /// `da`, what it takes away from the alpha
    fading: f64,
    bursts: Vec<Burst>,
    /// Of all bursts, each counts as one more
    particle_count: usize,
    image: Option<Bitmap>,
    /// Also true if the file could not be loaded: then the particles are rectangles, and it is not
    /// tried again.
    has_texture: bool,
}

struct Burst {
    color: [i32; 3],
    /// Integers as in the library, so the fractions are lost in every frame. This is a tint of
    /// its own, where 100 is no change.
    fade: [i32; 3],
    alpha: i32,
    particles: Vec<Particle>,
}

struct Particle {
    size: f64,
    x: f64,
    dx: f64,
    y: f64,
    dy: f64,
}

impl Effect {
    fn new(visible: bool) -> Self {
        Self {
            visible,
            amount: 50,
            size: 2,
            color: [255; 3],
            rand_x: 0,
            rand_y: 0,
            speed: 2.0,
            rand_speed: 2.0,
            timeout: 30.0,
            delay: 0.0,
            angle_start: 0.0,
            angle_span: 2.0 * PI,
            mask: false,
            file_name: "DynPlugins/Particle".into(),
            color_change: [0.0; 3],
            growth: 0.0,
            fading: 8.5,
            bursts: Vec::new(),
            particle_count: 0,
            image: None,
            has_texture: false,
        }
    }

    fn set_timeout(&mut self, timeout: f64) {
        let mut duration = timeout - self.delay;
        if duration <= 0.0 {
            duration = 1.0;
        }
        self.fading = 255.0 / duration;
        self.timeout = timeout;
    }

    /// The time in which color and size change
    fn time(&self) -> f64 {
        if self.timeout > 0.0 {
            self.timeout
        } else {
            1.0
        }
    }

    fn set_angle(&mut self, first: f64, last: f64) {
        self.angle_start = first * PI / 180.0;
        self.angle_span = (last - first) * PI / 180.0;
    }

    fn set_growth(&mut self, size: i32, new_size: i32) {
        self.size = size;
        self.growth = f64::from(new_size.wrapping_sub(size)) / self.time();
    }

    fn color_fade(&mut self, color: [i32; 3]) {
        let time = self.time();
        for ((change, to), from) in self.color_change.iter_mut().zip(color).zip(self.color) {
            *change = (f64::from(to) - f64::from(from)) / time;
        }
    }

    /// The name is a path in the folder of the game. If this fails the old image stays.
    fn load_texture(&mut self, game: &Game) {
        self.has_texture = true;
        let name = strip_image_extension(&self.file_name);
        if name.is_empty() {
            return;
        }
        let Ok((id, file)) = game.files.open_image_with_name(".", name) else {
            output::warning(format_args!(
                "DynRPG ParticleV1: Could not load '{}'",
                self.file_name
            ));
            return;
        };
        let bytes = file.into_bytes().unwrap_or_default();
        self.image = Bitmap::from_file(&bytes, &id, self.mask, Flags::default());
    }

    /// Adds a burst. `make` makes its particles, without the size. `used` is the `particle_count` of
    /// all effects.
    fn add_burst(
        &mut self,
        game: &mut Game,
        used: usize,
        make: impl Fn(&Self, &mut dyn FnMut() -> f64) -> Particle,
    ) {
        if !self.has_texture && !self.file_name.is_empty() {
            self.load_texture(game);
        }
        if used >= MAX_PARTICLES {
            return;
        }
        let free = MAX_PARTICLES - used - 1;
        let amount = usize::try_from(self.amount).unwrap_or(0).min(free);
        self.particle_count += 1 + amount;
        let mut random = || f64::from(game.rand.number(0, 32767)) / 32767.0;
        let particles = (0..amount).map(|_| make(self, &mut random)).collect();
        self.bursts.push(Burst {
            color: self.color,
            fade: [100; 3],
            alpha: 255,
            particles,
        });
    }

    fn new_burst(&mut self, game: &mut Game, used: usize, x: i32, y: i32) {
        self.add_burst(game, used, |effect, random| {
            let [angle, speed, by_x, by_y] = [random(), random(), random(), random()];
            let angle = effect.angle_start + angle * effect.angle_span;
            let speed = effect.speed + effect.rand_speed * speed;
            let place = |place: i32, range: i32, random: f64| {
                f64::from(place) + f64::from(range.wrapping_mul(2)) * random - f64::from(range)
            };
            Particle {
                size: f64::from(effect.size),
                x: place(x, effect.rand_x, by_x),
                dx: speed * angle.cos(),
                y: place(y, effect.rand_y, by_y),
                dy: speed * angle.sin(),
            }
        });
    }

    fn new_heart(&mut self, game: &mut Game, used: usize, x: i32, y: i32) {
        self.add_burst(game, used, |effect, random| {
            let angle = random() * 2.0 * PI;
            let height = 13.0 * angle.cos()
                - 5.0 * (2.0 * angle).cos()
                - 2.0 * (3.0 * angle).cos()
                - (4.0 * angle).cos();
            Particle {
                size: f64::from(effect.size),
                x: f64::from(x),
                dx: effect.speed * (16.0 * angle.sin().powf(3.0)),
                y: f64::from(y),
                dy: -effect.speed * height,
            }
        });
    }

    fn update(&mut self) {
        let Self {
            bursts,
            delay,
            particle_count,
            ..
        } = self;
        bursts.retain_mut(|burst| {
            for (fade, change) in burst.fade.iter_mut().zip(self.color_change) {
                *fade = to_int(f64::from(*fade) + change);
            }
            if *delay <= 0.0 {
                burst.alpha = to_int(f64::from(burst.alpha) - self.fading);
                if burst.alpha <= 0 {
                    *particle_count -= 1 + burst.particles.len();
                    return false;
                }
            } else {
                // Sic: it is that of the effect, and every burst counts
                *delay -= 1.0;
            }
            for particle in &mut burst.particles {
                particle.x += particle.dx;
                particle.y += particle.dy;
                particle.size += self.growth;
            }
            true
        });
    }

    fn draw(&self, game: &Game, bugfix: bool, screen: &mut Bitmap) {
        let camera_x = f64::from(map::display_x(game) / 16);
        let camera_y = f64::from(map::display_y(game) / 16);
        for burst in &self.bursts {
            let alpha = burst.alpha.clamp(0, 255);
            let part = |part: usize| {
                let sum = burst.color[part].wrapping_add(burst.fade[part]);
                sum.wrapping_sub(100).clamp(0, 255)
            };
            let [red, green, blue] = [part(0), part(1), part(2)];
            let image = self.image.as_ref().filter(|_| self.has_texture);
            let image = image.and_then(|image| {
                let mut tinted = Bitmap::new(image.width(), image.height(), true)?;
                // The library uses the color as a tint, where 100 is no change. `Bugfix` makes it
                // 0 to 255 as its manual says
                let unchanged = if bugfix { 255 } else { 100 };
                let tint = |part: i32| part * 128 / unchanged;
                let tone = Tone::new(tint(red), tint(green), tint(blue), 128);
                tinted.tone_blit(0, 0, image, &image.rect(), tone, Opacity::OPAQUE);
                Some(tinted)
            });
            for particle in &burst.particles {
                // Not in the center, as in the library
                let size = to_int(particle.size);
                let x = to_int(particle.x - camera_x);
                let y = to_int(particle.y - camera_y);
                let rect = Rect::new(x, y, size, size);
                if rect.is_empty() {
                    continue;
                }
                match &image {
                    Some(image) => {
                        screen.stretch_blit(&rect, image, &image.rect(), Opacity::new(alpha));
                    }
                    None => {
                        let [red, green, blue, alpha] =
                            [red, green, blue, alpha].map(|it| it as u8);
                        screen.fill_rect(&rect, Color::new(red, green, blue, alpha));
                    }
                }
            }
        }
    }
}

impl ParticlesV1 {
    /// The name of the library and of its section in `DynRPG.ini`
    pub const DLL_NAME: &str = "ParticleEffects";

    pub fn new(game: &mut Game, plugin: usize) -> Self {
        let bugfix = settings(game).get_boolean(Self::DLL_NAME, "Bugfix");
        Self {
            plugin,
            effects: Vec::new(),
            do_draw: true,
            bugfix: bugfix.unwrap_or(false),
        }
    }

    fn set_drawing(&mut self, do_draw: bool) {
        self.do_draw = do_draw;
        for effect in &mut self.effects {
            effect.visible = do_draw;
        }
    }

    /// False if the function is not one of this plugin.
    pub fn invoke(&mut self, game: &mut Game, call: &mut Call) -> bool {
        match call.function {
            "new_effect" => {
                if self.effects.len() < MAX_EFFECTS {
                    game.view.list.add(Id::DynRpg {
                        plugin: self.plugin,
                        id: self.effects.len() as u32,
                    });
                    self.effects.push(Effect::new(self.do_draw));
                }
                return true;
            }
            "stop" => {
                self.set_drawing(false);
                return true;
            }
            "start" => {
                self.set_drawing(true);
                return true;
            }
            function if !function.starts_with("effect_") => return false,
            _ => {}
        }
        let used = match call.function {
            "effect_burst" | "effect_heart" => self
                .effects
                .iter()
                .map(|effect| effect.particle_count)
                .sum(),
            _ => 0,
        };
        let index = call.int(0).and_then(|index| usize::try_from(index).ok());
        let Some(effect) = index.and_then(|index| self.effects.get_mut(index)) else {
            return true;
        };
        invoke_effect(effect, game, call, used).is_none_or(|is_known| is_known)
    }

    pub fn update(&mut self, _game: &mut Game) {
        if self.do_draw {
            self.effects.iter_mut().for_each(Effect::update);
        }
    }

    pub fn place(&self, id: u32) -> Option<(Z, bool)> {
        let effect = self.effects.get(id as usize)?;
        Some((priority::FRAME + 1, effect.visible))
    }

    pub fn draw(&self, game: &Game, id: u32, screen: &mut Bitmap) {
        if let Some(effect) = self.effects.get(id as usize) {
            effect.draw(game, self.bugfix, screen);
        }
    }
}

/// The part of `Invoke` for functions of one effect. `None` after a wrong argument, false if there
/// is no such function. `used` is for bursts, see `Effect::add_burst`.
fn invoke_effect(effect: &mut Effect, game: &mut Game, call: &Call, used: usize) -> Option<bool> {
    match call.function {
        "effect_burst" => {
            // Sic: also with wrong arguments, which are 0
            let ((x, y), _) = call.args_or_default(1);
            effect.new_burst(game, used, x, y);
        }
        "effect_heart" => {
            let (x, y) = call.args(1)?;
            effect.new_heart(game, used, x, y);
        }
        "effect_color" => {
            let (red, green, blue) = call.args(1)?;
            effect.color = [red, green, blue];
        }
        "effect_colorfade" => {
            let (red, green, blue) = call.args(1)?;
            effect.color_fade([red, green, blue]);
        }
        "effect_amount" => (effect.amount,) = call.args(1)?,
        "effect_random" => (effect.rand_x, effect.rand_y) = call.args(1)?,
        "effect_angle" => {
            let (first, last) = call.args::<(f32, f32)>(1)?;
            effect.set_angle(first.into(), last.into());
        }
        "effect_growth" => {
            let (first, last) = call.args(1)?;
            effect.set_growth(first, last);
        }
        "effect_speed" => {
            effect.speed = call.float(1)?.into();
            if call.args.len() > 2
                && let Some(speed) = call.float(2)
            {
                effect.rand_speed = speed.into();
            }
        }
        "effect_timeout" => {
            let (timeout,) = call.args::<(f32,)>(1)?;
            effect.set_timeout(timeout.into());
        }
        "effect_delay" => {
            let (delay,) = call.args::<(f32,)>(1)?;
            effect.delay = delay.into();
        }
        "effect_file" => {
            let (file_name, mask) = call.args::<(&str, &str)>(1)?;
            effect.file_name = file_name.to_owned();
            // Nothing sets it to false again
            effect.mask |= mask.to_ascii_lowercase().starts_with("true");
            effect.load_texture(game);
        }
        "effect_kill" => {
            effect.bursts.clear();
            effect.particle_count = 0;
        }
        _ => return Some(false),
    }
    Some(true)
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use super::*;
    use crate::engine::game::InterpreterId;
    use crate::engine::testing;

    #[test]
    fn particles_have_a_limit() {
        let mut game = testing::game(vec![]);
        let mut effect = Effect::new(true);
        effect.amount = i32::MAX;
        effect.new_burst(&mut game, 0, 0, 0);
        assert_eq!(effect.bursts[0].particles.len(), MAX_PARTICLES - 1);
        let used = effect.particle_count;
        effect.new_burst(&mut game, used, 0, 0);
        assert_eq!(effect.bursts.len(), 1);
        while !effect.bursts.is_empty() {
            effect.update();
        }
        assert_eq!(effect.particle_count, 0);

        // All effects together
        let mut plugin = ParticlesV1::new(&mut game, 0);
        for call in [
            "@new_effect",
            "@new_effect",
            "@effect_amount 0, 2000000",
            "@effect_amount 1, 2000000",
            "@effect_burst 0, 1, 1",
            "@effect_heart 1, 1, 1",
            "@effect_burst 1, 1, 1",
        ] {
            let (function, args) = parse::command(&game, call).unwrap();
            let mut call = Call {
                function: &function,
                args: &args,
                comment: call,
                interpreter: InterpreterId::Foreground,
                yields: false,
            };
            assert!(plugin.invoke(&mut game, &mut call));
        }
        let counts = plugin.effects.iter().map(|effect| effect.particle_count);
        assert_eq!(counts.sum::<usize>(), MAX_PARTICLES);
    }
}
