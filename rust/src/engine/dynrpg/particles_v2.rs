//! More particle effects: `src/dynrpg_particle_v2.cpp`. An effect has a name and is of one of two
//! kinds: bursts make all their particles at once, streams go on until they are stopped.
//! After DynRPG Particle Effects V2 by Kazesui (MIT license).

use super::{Call, set_switch, settings, strip_image_extension};
use crate::engine::algo;
use crate::engine::game::Game;
use crate::engine::map;
use crate::engine::output;
use crate::engine::rand::Rand;
use crate::engine::scene::SceneKind;
use crate::engine::view::cache;
use crate::engine::view::list::{Id, Z, priority};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::{Color, Tone};
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;
use std::rc::Rc;

/// More bursts and particles of all effects together are not made, more effects neither. The
/// original ends when there is no memory left, and long before that a frame takes seconds.
const MAX_PARTICLES: usize = 1 << 21;
const MAX_EFFECTS: usize = 1 << 12;

/// `kSinLutStep`: a turn has 32 steps.
const STEP: f64 = 0.1963495408;

/// The full turn that new effects have, not exactly `TAU`
#[expect(clippy::approx_constant)]
const TURN: f32 = 6.2832;

const RADIANS_PER_DEGREE: f32 = 0.017_453_292;

pub struct ParticlesV2 {
    plugin: usize,
    bugfix: bool,
    /// `pfx_list`: the numbers of the effects by their names. The order counts for the random
    /// numbers.
    names: BTreeMap<String, u32>,
    effects: HashMap<u32, Effect>,
    next_id: u32,
    /// `sin_lut`
    sines: [f32; 32],
}

struct Effect {
    base: Base,
    kind: Kind,
}

enum Kind {
    Burst(Bursts),
    Stream(Streams),
}

/// `ParticleEffectV2`: what the particles look like and how they fly
struct Base {
    is_screen_relative: bool,
    bugfix: bool,
    is_radial: bool,
    /// `r0`
    radius: i32,
    /// `rand_r`
    rand_radius: i32,
    rand_x: i32,
    rand_y: i32,
    /// Pixels in a frame
    speed: f32,
    rand_speed: f32,
    first_size: f32,
    last_size: f32,
    /// `ds`: what a frame adds to the size
    growth: f32,
    /// `da`: what it takes away from the alpha
    fading: f32,
    /// `gx`, `gy`
    gravity: (f32, f32),
    /// `ax0`, `ay0`
    acceleration_point: (f32, f32),
    /// `afc`
    acceleration: f32,
    /// `beta`: the range of the angle
    angle_range: f32,
    /// `alpha`
    first_angle: f32,
    /// `theta`: between the place of a particle and its way
    secondary_angle: f32,
    /// How many frames a particle lives, at least 1
    fade: u8,
    /// In these frames it keeps the first color.
    delay: u8,
    amount: u16,
    first_color: [u8; 3],
    last_color: [u8; 3],
    /// By the age of a particle
    palette: [Color; 256],
    texture: Option<Rc<Bitmap>>,
    /// `toned_textures`: the texture in the colors of the palette, made when they are drawn
    tinted: Vec<OnceCell<Option<Bitmap>>>,
}

#[derive(Clone, Copy, Default)]
struct Particle {
    x: f32,
    y: f32,
    size: f32,
    dx: f32,
    dy: f32,
}

fn to_int(value: f32) -> i32 {
    algo::to_int(value.into())
}

/// `GetRandomFloat`: from 0 to less than 1
fn random(rand: &mut Rand) -> f32 {
    rand.number(0, 0xff_ffff) as f32 * (1.0 / 16_777_216.0)
}

/// Cosine and sine of an angle, from a table with 32 of them
fn direction(sines: &[f32; 32], angle: f32) -> (f32, f32) {
    let step = algo::to_int(f64::from(angle) / STEP);
    let rest = ((f64::from(angle) - f64::from(step) * STEP) / STEP) as f32;
    let sine = |offset: i32| sines[(step.wrapping_add(offset) & 31) as usize];
    let between = |offset| sine(offset + 1) * rest + sine(offset) * (1.0 - rest);
    (between(8), between(0))
}

fn untinted() -> Vec<OnceCell<Option<Bitmap>>> {
    vec![OnceCell::new(); 256]
}

impl Base {
    fn new(bugfix: bool, amount: u16) -> Self {
        let fade = 30;
        let mut base = Self {
            is_screen_relative: false,
            bugfix,
            is_radial: false,
            radius: 50,
            rand_radius: 0,
            rand_x: 0,
            rand_y: 0,
            speed: 0.5,
            rand_speed: 0.5,
            first_size: 1.0,
            last_size: 1.0,
            growth: 0.0,
            fading: f32::from(255 / fade),
            gravity: (0.0, 0.0),
            acceleration_point: (0.0, 0.0),
            acceleration: 0.0,
            angle_range: TURN,
            first_angle: 0.0,
            secondary_angle: 0.0,
            fade,
            delay: 0,
            amount,
            first_color: [255; 3],
            last_color: [255; 3],
            palette: [Color::default(); 256],
            texture: None,
            tinted: Vec::new(),
        };
        base.update_color();
        base
    }

    fn set_texture(&mut self, game: &Game, file_name: &str) {
        let name = strip_image_extension(file_name);
        self.texture = Some(cache::picture(game, name, true));
        self.tinted = untinted();
    }

    fn set_gravity_direction(&mut self, angle: f32, factor: f32) {
        let angle = angle * RADIANS_PER_DEGREE;
        self.gravity = (factor * angle.cos() / 600.0, factor * angle.sin() / 600.0);
    }

    fn set_growth(&mut self, first: f32, last: f32) {
        self.first_size = first;
        self.last_size = last;
        self.growth = (last - first) / f32::from(self.fade);
    }

    fn set_angle(&mut self, middle: f32, range: f32) {
        let range = range * RADIANS_PER_DEGREE;
        self.angle_range = if range < 0.0 { -range } else { range };
        self.first_angle = middle * RADIANS_PER_DEGREE - range / 2.0;
    }

    fn set_secondary_angle(&mut self, mut angle: f32) {
        // For a number so large that 360 less are the same the original never ends
        while angle > 360.0 && angle - 360.0 != angle {
            angle -= 360.0;
        }
        while angle < -360.0 && angle + 360.0 != angle {
            angle += 360.0;
        }
        self.secondary_angle = angle * RADIANS_PER_DEGREE;
    }

    fn set_timeout(&mut self, fade: i32, delay: i32) {
        let fade = fade.clamp(1, 255);
        self.fade = fade as u8;
        self.delay = delay.clamp(0, fade - 1) as u8;
        // Division of integers as in the library
        self.fading = (255 / fade) as f32;
        self.growth = (self.last_size - self.first_size) / fade as f32;
        self.update_color();
    }

    fn update_color(&mut self) {
        self.tinted = untinted();
        let mut color = self.first_color.map(f32::from);
        let last = self.last_color.map(f32::from);
        let hold = self.delay.min(self.fade - 1);
        let change: [f32; 3] =
            std::array::from_fn(|part| (last[part] - color[part]) / f32::from(self.fade - hold));
        for (age, entry) in self.palette[..usize::from(self.fade)]
            .iter_mut()
            .enumerate()
        {
            let [red, green, blue] = color.map(|part| to_int(part) as u8);
            *entry = Color::new(red, green, blue, 255);
            if age >= usize::from(hold) {
                for (part, change) in color.iter_mut().zip(change) {
                    *part += change;
                }
            }
        }
    }

    /// `InitBasic` and `InitRadial`: a new particle at `x`, `y`.
    fn make(&self, sines: &[f32; 32], rand: &mut Rand, x: f32, y: f32) -> Particle {
        let mut place = |place: f32, range: i32| {
            place + range.wrapping_mul(2) as f32 * random(rand) - range as f32
        };
        if !self.is_radial {
            let x = place(x, self.rand_x);
            let y = place(y, self.rand_y);
            let angle = random(rand) * self.angle_range + self.first_angle;
            let speed = self.speed + self.rand_speed * random(rand);
            let (cosine, sine) = direction(sines, angle);
            return Particle {
                x,
                y,
                size: self.first_size,
                dx: speed * cosine,
                dy: speed * sine,
            };
        }
        let radius = self.rand_radius as f32 * random(rand);
        let radius = self.radius as f32 + radius;
        let angle = random(rand) * self.angle_range + self.first_angle;
        let speed = self.speed + self.rand_speed * random(rand);
        let (cosine, sine) = direction(sines, angle);
        let (to_x, to_y) = direction(sines, angle + self.secondary_angle);
        Particle {
            x: x + radius * cosine,
            y: y + radius * sine,
            size: self.first_size,
            dx: -speed * to_x,
            dy: -speed * to_y,
        }
    }

    /// One frame of a particle
    #[inline]
    fn move_particle(&self, particle: &mut Particle) {
        particle.x += particle.dx;
        particle.y += particle.dy;
        let to_x = self.acceleration_point.0 - particle.x;
        let to_y = self.acceleration_point.1 - particle.y;
        let distance = (to_x * to_x + to_y * to_y + 0.001).sqrt();
        particle.dx += self.gravity.0 + self.acceleration * to_x / distance;
        particle.dy += self.gravity.1 + self.acceleration * to_y / distance;
        particle.size += self.growth;
    }

    /// The part of the map that is visible, in pixels
    fn camera(&self, game: &Game) -> (f32, f32) {
        if self.is_screen_relative {
            return (0.0, 0.0);
        }
        let camera = |position: i32| (position / 16) as f32;
        (camera(map::display_x(game)), camera(map::display_y(game)))
    }

    /// Draws particles that were made in the same frame.
    fn draw(&self, screen: &mut Bitmap, camera: (f32, f32), particles: &[Particle], age: usize) {
        let (Some(color), Some(tinted)) = (self.palette.get(age), self.tinted.get(age)) else {
            return;
        };
        let alpha = to_int(255.0 - self.fading * age as f32);
        let color = Color::new(color.red, color.green, color.blue, alpha as u8);
        let Some(texture) = &self.texture else {
            for particle in particles {
                let half = particle.size / 2.0;
                let size = to_int(particle.size);
                let x = to_int(particle.x - camera.0 - half);
                let y = to_int(particle.y - camera.1 - half);
                screen.fill_rect(&Rect::new(x, y, size, size), color);
            }
            return;
        };
        let Some(image) = tinted.get_or_init(|| self.tint(texture, color)) else {
            return;
        };
        for particle in particles {
            let size = particle.size;
            let width = image.width() as f32 * size;
            let height = image.height() as f32 * size;
            // Sic: the library moves it by the factor instead of the size, so it is not in the
            // center
            let (by_x, by_y) = if self.bugfix {
                (width, height)
            } else {
                (size, size)
            };
            let rect = Rect::new(
                to_int(particle.x - camera.0 - by_x / 2.0),
                to_int(particle.y - camera.1 - by_y / 2.0),
                to_int(width),
                to_int(height),
            );
            if !rect.is_empty() {
                screen.stretch_blit(&rect, image, &image.rect(), Opacity::new(alpha));
            }
        }
    }

    /// As in the library the color is a tint, where 100 is no change. It also swaps red and blue.
    fn tint(&self, texture: &Bitmap, color: Color) -> Option<Bitmap> {
        let (red, blue) = if self.bugfix {
            (color.red, color.blue)
        } else {
            (color.blue, color.red)
        };
        let [red, green, blue] = [red, color.green, blue].map(|part| i32::from(part) * 128 / 100);
        let mut image = Bitmap::new(texture.width(), texture.height(), true)?;
        let tone = Tone::new(red, green, blue, 128);
        image.tone_blit(0, 0, texture, &texture.rect(), tone, Opacity::OPAQUE);
        Some(image)
    }
}

/// `Burst`. The original has memory for `simul_max` bursts and takes twice as much when more are
/// needed, so `pfx_set_simul_effects` only ends all of them.
#[derive(Default)]
struct Bursts {
    bursts: Vec<Burst>,
    /// Of all bursts, each counts as one more
    particle_count: usize,
}

struct Burst {
    /// `itr`: how many frames it has moved
    age: u8,
    particles: Vec<Particle>,
}

impl Bursts {
    /// `used` is the `particle_count` of all effects.
    fn add(
        &mut self,
        base: &Base,
        sines: &[f32; 32],
        rand: &mut Rand,
        used: usize,
        (x, y): (i32, i32),
    ) {
        let amount = usize::from(base.amount);
        if used + 1 + amount > MAX_PARTICLES {
            return;
        }
        self.particle_count += 1 + amount;
        let make = |_| base.make(sines, rand, x as f32, y as f32);
        self.bursts.push(Burst {
            age: 0,
            particles: (0..amount).map(make).collect(),
        });
    }

    fn update(&mut self, base: &Base) {
        let mut at = 0;
        while let Some(burst) = self.bursts.get_mut(at) {
            if burst.age >= base.fade {
                self.particle_count -= 1 + burst.particles.len();
                self.bursts.swap_remove(at);
                continue;
            }
            burst.age += 1;
            for particle in &mut burst.particles {
                base.move_particle(particle);
            }
            at += 1;
        }
    }

    fn draw(&self, base: &Base, camera: (f32, f32), screen: &mut Bitmap) {
        for burst in &self.bursts {
            // The update has already counted this frame
            let age = burst.age.saturating_sub(1);
            base.draw(screen, camera, &burst.particles, age.into());
        }
    }
}

/// `Stream`. Each one has a block of memory with the particles of the last `fade` frames, and
/// writes in a circle from the end to the start of it.
struct Streams {
    /// `simul_max`: for how many streams there is memory. A larger number of them doubles it.
    max: usize,
    /// `simul_beg`, `simul_run` and `simul_cnt`: the streams in `order` before the first one are
    /// starting, before the second one running and before the last one stopping.
    starting_end: usize,
    running_end: usize,
    count: usize,
    /// `pfx_ref`: numbers of streams. As long as there was no more than one of them it is 0. Here
    /// the numbers that were never used are missing at the end.
    order: Vec<u16>,
    streams: Vec<Stream>,
    /// The blocks of all streams, one after the other. Here those that were never used are missing
    /// at the end. A stream that stops while it is starting shows what was in its block before.
    particles: Vec<Particle>,
    /// `pfx_tag`: the numbers of streams that have not been stopped by their names
    names: HashMap<String, u16>,
    /// `blocks`: what the last update has made visible
    visible: Vec<Visible>,
}

#[derive(Clone, Copy, Default)]
struct Stream {
    /// `itr`: the frame in the circle
    frame: u8,
    /// `end_cnt`: how many frames of it are visible after the stop
    rest: u8,
    x: i16,
    y: i16,
}

/// `Block`
struct Visible {
    stream: u16,
    frame_count: u8,
    /// The first of them in the circle
    first: u8,
    /// Its age
    age: u8,
}

impl Default for Streams {
    fn default() -> Self {
        Self {
            max: 1,
            starting_end: 0,
            running_end: 0,
            count: 0,
            order: Vec::new(),
            streams: Vec::new(),
            particles: Vec::new(),
            names: HashMap::new(),
            visible: Vec::new(),
        }
    }
}

fn block_size(base: &Base) -> usize {
    usize::from(base.amount) * usize::from(base.fade)
}

impl Streams {
    /// `Reallocate(false)`. What is left of the memory keeps its content.
    fn reallocate(&mut self, base: &Base) {
        self.particles.truncate(block_size(base) * self.max);
        self.particles.shrink_to_fit();
        self.order.clear();
        self.streams.clear();
        self.starting_end = 0;
        self.running_end = 0;
        self.count = 0;
        self.visible.clear();
        self.names.clear();
    }

    /// `used` is the `particle_count` of all effects.
    fn start(&mut self, base: &Base, used: usize, (x, y): (i32, i32), name: &str) {
        if self.names.contains_key(name) {
            return;
        }
        if self.count == self.order.len() {
            let Ok(new) = u16::try_from(self.count) else {
                return;
            };
            let size = block_size(base) * (self.count + 1);
            let missing = size.saturating_sub(self.particles.len());
            if used + missing > MAX_PARTICLES {
                return;
            }
            // `Reallocate(true)`. Sic: the original writes behind its memory if `max` is 0
            if self.count >= self.max {
                self.max = (self.max * 2).max(self.count + 1);
            }
            self.order.push(new);
            self.streams.push(Stream::default());
            if self.particles.len() < size {
                self.particles.resize(size, Particle::default());
            }
        }
        let number = self.order[self.count];
        self.order.swap(self.count, self.running_end);
        self.order.swap(self.running_end, self.starting_end);
        self.names.insert(name.to_owned(), number);
        self.streams[usize::from(number)] = Stream {
            frame: 0,
            rest: base.fade - 1,
            x: x as i16,
            y: y as i16,
        };
        self.starting_end += 1;
        self.running_end += 1;
        self.count += 1;
    }

    /// The place in `order` of the stream with this name. Sic: only the lowest byte of its number
    /// is compared.
    fn find(&self, name: &str) -> Option<usize> {
        let probe = u16::from(*self.names.get(name)? as u8);
        let mut order = self.order[..self.count].iter();
        order.position(|number| *number == probe)
    }

    fn stop(&mut self, name: &str) {
        if let Some(at) = self.find(name) {
            self.running_end -= 1;
            // Sic: if it is starting it stays before the end of these, or another one gets there
            self.order.swap(at, self.running_end);
            self.names.remove(name);
        }
    }

    fn stop_all(&mut self) {
        self.starting_end = 0;
        self.running_end = 0;
        self.names.clear();
    }

    fn set_position(&mut self, base: &Base, name: &str, x: i32, y: i32) {
        let Some(at) = self.find(name) else {
            return;
        };
        // Sic: the library takes the place in the order for the number. This is another stream
        // when the order has changed
        let number = if base.bugfix {
            self.order[at].into()
        } else {
            at
        };
        if let Some(stream) = self.streams.get_mut(number) {
            (stream.x, stream.y) = (x as i16, y as i16);
        }
    }

    /// Makes the particles for one frame in the circle of a stream.
    fn emit(&mut self, base: &Base, sines: &[f32; 32], rand: &mut Rand, number: u16, frame: u8) {
        let stream = self.streams[usize::from(number)];
        let amount = usize::from(base.amount);
        let start = usize::from(number) * block_size(base) + usize::from(frame) * amount;
        if let Some(particles) = self.particles.get_mut(start..start + amount) {
            particles.fill_with(|| base.make(sines, rand, stream.x.into(), stream.y.into()));
        }
    }

    fn update(&mut self, base: &Base, sines: &[f32; 32], rand: &mut Rand) {
        self.visible.clear();
        let block_size = block_size(base);
        for number in &self.order[..self.count] {
            let start = usize::from(*number) * block_size;
            // Also those that were not made yet
            for particle in self.particles.iter_mut().skip(start).take(block_size) {
                base.move_particle(particle);
            }
        }
        let fade = base.fade;
        let mut at = 0;
        // A stream that was stopped while it was starting finishes that first
        while at < self.starting_end {
            let number = self.order[at];
            let stream = &mut self.streams[usize::from(number)];
            if stream.frame < fade {
                let first = fade - stream.frame - 1;
                stream.frame += 1;
                let frame_count = stream.frame;
                self.emit(base, sines, rand, number, first);
                self.visible.push(Visible {
                    stream: number,
                    frame_count,
                    first,
                    age: 0,
                });
                at += 1;
            } else {
                // `StartToStream`
                stream.frame = 0;
                self.starting_end -= 1;
                self.order.swap(self.starting_end, at);
            }
        }
        while at < self.running_end {
            let number = self.order[at];
            let stream = &mut self.streams[usize::from(number)];
            let first = fade.saturating_sub(stream.frame + 1);
            stream.frame = (stream.frame + 1) % fade;
            self.emit(base, sines, rand, number, first);
            self.visible.push(Visible {
                stream: number,
                frame_count: fade,
                first,
                age: 0,
            });
            at += 1;
        }
        while at < self.count {
            let number = self.order[at];
            let stream = &mut self.streams[usize::from(number)];
            self.visible.push(Visible {
                stream: number,
                frame_count: stream.rest,
                first: (fade - stream.frame) % fade,
                age: fade - stream.rest,
            });
            stream.rest = stream.rest.saturating_sub(1);
            if stream.rest == 0 {
                // `StreamToEnd`. Sic: the one that takes its place is not visible in this frame
                self.count -= 1;
                self.order.swap(self.count, at);
            }
            at += 1;
        }
    }

    fn draw(&self, base: &Base, camera: (f32, f32), screen: &mut Bitmap) {
        let amount = usize::from(base.amount);
        for block in &self.visible {
            let start = usize::from(block.stream) * block_size(base);
            for index in 0..usize::from(block.frame_count) {
                let frame = (usize::from(block.first) + index) % usize::from(base.fade);
                let start = start + frame * amount;
                if let Some(particles) = self.particles.get(start..start + amount) {
                    base.draw(screen, camera, particles, index + usize::from(block.age));
                }
            }
        }
    }
}

impl Effect {
    fn new(kind: Kind, bugfix: bool) -> Self {
        let amount = match kind {
            Kind::Burst(_) => 50,
            Kind::Stream(_) => 10,
        };
        Self {
            base: Base::new(bugfix, amount),
            kind,
        }
    }

    /// For [`MAX_PARTICLES`]
    fn particle_count(&self) -> usize {
        match &self.kind {
            Kind::Burst(bursts) => bursts.particle_count,
            Kind::Stream(streams) => streams.particles.len(),
        }
    }

    /// `Reallocate(false)`: ends everything that is visible.
    fn reallocate(&mut self) {
        match &mut self.kind {
            Kind::Burst(bursts) => *bursts = Bursts::default(),
            Kind::Stream(streams) => streams.reallocate(&self.base),
        }
    }
}

impl ParticlesV2 {
    /// The name of the library and of its section in `DynRPG.ini`
    pub const DLL_NAME: &str = "KazeParticles";

    pub fn new(game: &mut Game, plugin: usize) -> Self {
        let bugfix = settings(game).get_boolean(Self::DLL_NAME, "Bugfix");
        Self {
            plugin,
            bugfix: bugfix.unwrap_or(false),
            names: BTreeMap::new(),
            effects: HashMap::new(),
            next_id: 0,
            sines: std::array::from_fn(|step| (PI / 16.0 * step as f64).sin() as f32),
        }
    }

    fn create(&mut self, game: &mut Game, name: &str, kind: &str) {
        if self.effects.len() >= MAX_EFFECTS {
            return;
        }
        let kind = kind.to_ascii_lowercase();
        let kind = if kind.starts_with("burst") {
            Kind::Burst(Bursts::default())
        } else if kind.starts_with("stream") {
            Kind::Stream(Streams::default())
        } else {
            return;
        };
        let id = self.next_id;
        self.next_id = id.wrapping_add(1);
        let plugin = self.plugin;
        game.view.list.add(Id::DynRpg { plugin, id });
        self.names.insert(name.to_owned(), id);
        self.effects.insert(id, Effect::new(kind, self.bugfix));
    }

    /// False if the function is not one of this plugin.
    pub fn invoke(&mut self, game: &mut Game, call: &mut Call) -> bool {
        self.try_invoke(game, call).unwrap_or(true)
    }

    /// `None` after a wrong argument
    fn try_invoke(&mut self, game: &mut Game, call: &Call) -> Option<bool> {
        match call.function {
            "pfx_destroy_all" => {
                self.names.clear();
                self.effects.clear();
            }
            "pfx_load_effect" => {}
            "pfx_create_effect" => {
                let (name, kind) = call.args::<(&str, &str)>(0)?;
                if !self.names.contains_key(name) {
                    self.create(game, name, kind);
                }
            }
            "pfx_destroy_effect" => {
                if let Some(id) = self.names.remove(call.text(0)?) {
                    self.effects.remove(&id);
                }
            }
            "pfx_does_effect_exist" => {
                let (name, switch) = call.args::<(&str, i32)>(0)?;
                set_switch(game, switch, self.names.contains_key(name));
            }
            function if !function.starts_with("pfx_") => return Some(false),
            _ => {
                let name = call.text(0)?;
                let used = self.effects.values().map(Effect::particle_count).sum();
                let effect = (self.names.get(name)).and_then(|id| self.effects.get_mut(id));
                let Some(effect) = effect else {
                    output::debug(format_args!(
                        "DynParticle: Particle effect with tag '{name}' not found."
                    ));
                    return Some(true);
                };
                return invoke_effect(effect, &self.sines, game, call, used);
            }
        }
        Some(true)
    }

    pub fn update(&mut self, game: &mut Game) {
        // The map moves once more when a menu is opened. Its particles do not
        if game.scenes.current() != SceneKind::Map && !game.is_battle_running() {
            return;
        }
        self.move_all(&mut game.rand);
    }

    fn move_all(&mut self, rand: &mut Rand) {
        for id in self.names.values() {
            let Some(Effect { base, kind }) = self.effects.get_mut(id) else {
                continue;
            };
            match kind {
                Kind::Burst(bursts) => bursts.update(base),
                Kind::Stream(streams) => streams.update(base, &self.sines, rand),
            }
        }
    }

    pub fn place(&self, id: u32) -> Option<(Z, bool)> {
        let exists = self.effects.contains_key(&id);
        exists.then_some((priority::FRAME + 1, true))
    }

    pub fn draw(&self, game: &Game, id: u32, screen: &mut Bitmap) {
        let Some(Effect { base, kind }) = self.effects.get(&id) else {
            return;
        };
        let camera = base.camera(game);
        match kind {
            Kind::Burst(bursts) => bursts.draw(base, camera, screen),
            Kind::Stream(streams) => streams.draw(base, camera, screen),
        }
    }
}

/// The part of `Invoke` for functions of one effect. `None` after a wrong argument, false if there
/// is no such function. Functions for the other kind of effects do nothing. `used` is the
/// `particle_count` of all effects.
fn invoke_effect(
    effect: &mut Effect,
    sines: &[f32; 32],
    game: &mut Game,
    call: &Call,
    used: usize,
) -> Option<bool> {
    let Effect { base, kind } = effect;
    match call.function {
        "pfx_burst" => {
            let place = call.args(1)?;
            if let Kind::Burst(bursts) = kind {
                bursts.add(base, sines, &mut game.rand, used, place);
            }
        }
        "pfx_start" => {
            let (name, x, y) = call.args(1)?;
            if let Kind::Stream(streams) = kind {
                streams.start(base, used, (x, y), name);
            }
        }
        "pfx_stop" => {
            let name = call.text(1)?;
            if let Kind::Stream(streams) = kind {
                streams.stop(name);
            }
        }
        "pfx_stopall" => {
            if let Kind::Stream(streams) = kind {
                streams.stop_all();
            }
        }
        "pfx_set_simul_effects" => {
            let count = call.int(1)?;
            if let Kind::Stream(streams) = kind {
                streams.max = usize::from(count as u16);
            }
            effect.reallocate();
        }
        "pfx_set_amount" => {
            base.amount = call.int(1)? as u16;
            effect.reallocate();
        }
        "pfx_set_timeout" => {
            let (fade, delay) = call.args(1)?;
            base.set_timeout(fade, delay);
            effect.reallocate();
        }
        "pfx_set_initial_color" => {
            let (red, green, blue): (i32, i32, i32) = call.args(1)?;
            base.first_color = [red as u8, green as u8, blue as u8];
            base.update_color();
        }
        "pfx_set_final_color" => {
            let (red, green, blue): (i32, i32, i32) = call.args(1)?;
            base.last_color = [red as u8, green as u8, blue as u8];
            base.update_color();
        }
        "pfx_set_growth" => {
            let (first, last) = call.args(1)?;
            base.set_growth(first, last);
        }
        "pfx_set_position" => {
            let (name, x, y) = call.args(1)?;
            if let Kind::Stream(streams) = kind {
                streams.set_position(base, name, x, y);
            }
        }
        "pfx_set_random_position" => {
            let (x, y): (i32, i32) = call.args(1)?;
            (base.rand_x, base.rand_y) = (x.wrapping_abs(), y.wrapping_abs());
        }
        "pfx_set_random_radius" => base.rand_radius = call.int(1)?.wrapping_abs(),
        "pfx_set_radius" => base.radius = call.int(1)?,
        "pfx_set_texture" => base.set_texture(game, call.text(1)?),
        "pfx_set_acceleration_point" => {
            let (x, y, force): (f32, f32, f32) = call.args(1)?;
            base.acceleration = force / 600.0;
            base.acceleration_point = (x, y);
        }
        "pfx_set_gravity_direction" => {
            let (angle, force) = call.args(1)?;
            base.set_gravity_direction(angle, force);
        }
        "pfx_set_velocity" => {
            let (speed, rand_speed): (f32, f32) = call.args(1)?;
            (base.speed, base.rand_speed) = (speed / 60.0, rand_speed / 60.0);
        }
        "pfx_set_angle" => {
            let (middle, range) = call.args(1)?;
            base.set_angle(middle, range);
        }
        "pfx_set_secondary_angle" => base.set_secondary_angle(call.float(1)?),
        "pfx_set_generating_function" => {
            let name = call.text(1)?.to_ascii_lowercase();
            if name.starts_with("standard") {
                base.is_radial = false;
            } else if name.starts_with("radial") {
                base.is_radial = true;
            }
        }
        "pfx_use_screen_relative" => {
            base.is_screen_relative = call.text(1)?.starts_with(['t', 'T']);
        }
        "pfx_unload_texture" => {
            base.texture = None;
            base.update_color();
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

    const SINES: [f32; 32] = [0.0; 32];

    fn streams(base: &Base) -> Streams {
        let mut streams = Streams::default();
        streams.reallocate(base);
        streams
    }

    /// The original writes to memory that is not its own, or never ends.
    #[test]
    fn numbers_that_break_the_original_are_harmless() {
        let mut rand = testing::game(vec![]).rand;
        let mut base = Base::new(false, 10);
        for angle in [1e30, -1e30, f32::MAX, f32::MIN] {
            base.set_secondary_angle(angle);
        }
        base.set_secondary_angle(-725.0);
        assert_eq!(base.secondary_angle, -5.0 * RADIANS_PER_DEGREE);

        let mut streams = streams(&base);
        streams.max = 0;
        for name in ["a", "b", "c"] {
            streams.start(&base, 0, (1, 2), name);
            streams.update(&base, &SINES, &mut rand);
        }
        assert_eq!((streams.count, streams.max), (3, 4));
    }

    /// Of a lot of streams only the lowest byte of the number is compared.
    #[test]
    fn stopping_one_of_many_streams_stops_another() {
        let mut rand = testing::game(vec![]).rand;
        let mut base = Base::new(false, 1);
        base.set_timeout(3, 0);
        let mut streams = streams(&base);
        for number in 0..300 {
            streams.start(&base, 0, (number, 0), &number.to_string());
        }
        let name_of_257 = (streams.names.iter().find(|(_, number)| **number == 257))
            .map(|(name, _)| name.clone())
            .unwrap();
        streams.stop(&name_of_257);
        assert_eq!(streams.order[streams.running_end], 1);
        // Its own name still stops the same one, though it has stopped already
        let name_of_1 = (streams.names.iter().find(|(_, number)| **number == 1))
            .map(|(name, _)| name.clone())
            .unwrap();
        streams.stop(&name_of_1);
        for _ in 0..10 {
            streams.update(&base, &SINES, &mut rand);
        }
        assert_eq!(streams.running_end, 298);
        streams.stop_all();
        for _ in 0..10 {
            streams.update(&base, &SINES, &mut rand);
        }
        assert_eq!(streams.count, 0);
    }

    #[test]
    fn memory_has_a_limit() {
        let mut rand = testing::game(vec![]).rand;
        let mut base = Base::new(false, u16::MAX);
        base.set_timeout(255, 0);
        let mut streams = streams(&base);
        streams.start(&base, 0, (0, 0), "too large");
        assert_eq!(streams.count, 0);

        let mut bursts = Bursts::default();
        for _ in 0..40 {
            let used = bursts.particle_count;
            bursts.add(&base, &SINES, &mut rand, used, (0, 0));
        }
        assert_eq!(bursts.bursts.len(), MAX_PARTICLES / (1 << 16));
        for _ in 0..256 {
            bursts.update(&base);
        }
        assert_eq!((bursts.bursts.len(), bursts.particle_count), (0, 0));

        // All effects together
        let mut game = testing::game(vec![]);
        let mut plugin = ParticlesV2::new(&mut game, 0);
        for number in 0..=MAX_EFFECTS {
            let kind = if number % 2 == 0 { "stream" } else { "burst" };
            plugin.create(&mut game, &number.to_string(), kind);
        }
        assert_eq!(plugin.effects.len(), MAX_EFFECTS);
        for effect in plugin.effects.values_mut() {
            (effect.base.amount, effect.base.fade) = (u16::MAX, 1);
        }
        for number in 0..40 {
            let call = match number % 2 {
                0 => format!("@pfx_start {number}, a, 1, 1"),
                _ => format!("@pfx_burst {number}, 1, 1"),
            };
            let (function, args) = parse::command(&game, &call).unwrap();
            let mut call = Call {
                function: &function,
                args: &args,
                comment: &call,
                interpreter: InterpreterId::Foreground,
                yields: false,
            };
            assert!(plugin.invoke(&mut game, &mut call));
        }
        let count: usize = plugin.effects.values().map(Effect::particle_count).sum();
        assert!((MAX_PARTICLES - 0xffff..=MAX_PARTICLES).contains(&count));
    }

    /// Many of these calls make the original write to memory that is not its own.
    #[test]
    fn no_call_is_harmful() {
        const FUNCTIONS: [&str; 30] = [
            "start",
            "start",
            "start",
            "start",
            "start",
            "stop",
            "stop",
            "stopall",
            "burst",
            "burst",
            "set_simul_effects",
            "set_amount",
            "set_timeout",
            "set_initial_color",
            "set_final_color",
            "set_growth",
            "set_position",
            "set_random_position",
            "set_random_radius",
            "set_radius",
            "set_acceleration_point",
            "set_gravity_direction",
            "set_velocity",
            "set_angle",
            "set_secondary_angle",
            "set_generating_function",
            "use_screen_relative",
            "set_texture",
            "unload_texture",
            "set_timeout",
        ];
        const NUMBERS: [&str; 14] = [
            "0",
            "1",
            "2",
            "5",
            "-3",
            "77.5",
            "300",
            "65535",
            "65536",
            "2147483647",
            "-2147483648",
            "1e30",
            "-1e38",
            "radial",
        ];
        let mut game = testing::game(vec![]);
        let mut plugin = ParticlesV2::new(&mut game, 0);
        let mut screen = Bitmap::new(32, 24, true).unwrap();
        for (name, kind) in [("a", "stream"), ("b", "burst"), ("c", "stream")] {
            plugin.create(&mut game, name, kind);
        }
        let mut rand = Rand::default();
        rand.seed(3);
        for _ in 0..2_000 {
            let mut one_of = |list: &[&str]| {
                let index = rand.number(0, list.len() as i32 - 1);
                list[index as usize].to_owned()
            };
            let function = format!("pfx_{}", one_of(&FUNCTIONS));
            let mut args = vec![one_of(&["a", "a", "a", "b", "c"])];
            args.extend((0..3).map(|_| one_of(&NUMBERS)));
            // More of them would only take long
            if function == "pfx_set_amount" {
                args[1] = one_of(&["0", "1", "3", "65537"]);
            }
            plugin.invoke(
                &mut game,
                &mut Call {
                    function: &function,
                    args: &args,
                    comment: "",
                    interpreter: InterpreterId::Foreground,
                    yields: false,
                },
            );
            if rand.number(0, 3) == 0 {
                plugin.move_all(&mut game.rand);
                for id in 0..3 {
                    plugin.draw(&game, id, &mut screen);
                }
            }
        }
    }
}
