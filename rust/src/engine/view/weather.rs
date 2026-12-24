//! Rain, snow, fog and sand: `src/weather.cpp`. The particles move in `engine::screen`.

use std::f64::consts::PI;

use super::View;
use crate::engine::env::Env;
use crate::engine::game::Game;
use crate::engine::map::TILE_SIZE;
use crate::engine::rand::Rand;
use crate::engine::scene::SceneKind;
use crate::engine::screen::{self, Screen};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::{Color, Tone};
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

/// Particles for the strengths 0, 1 and 2
const RAIN_OR_SNOW: [usize; 3] = [20, 60, 100];
const SAND: [usize; 3] = [128, 191, 255];

/// Opacity of the layers of fog and sand behind and in front, for the strengths 0 to 3. RPG_RT
/// knows only three; a game that is changed to have 3 gets a front layer without holes.
const LAYERS_OPACITY: [(i32, i32); 4] = [(32, 64), (64, 80), (96, 160), (0, 255)];

/// The three colors of the pixels of fog and sand
const FOG_COLORS: [Color; 3] = [
    Color::new(230, 230, 230, 255),
    Color::new(240, 240, 240, 255),
    Color::new(255, 255, 255, 255),
];
const SAND_COLORS: [Color; 3] = [
    Color::new(220, 220, 160, 255),
    Color::new(230, 230, 170, 255),
    Color::new(240, 240, 180, 255),
];
/// Yellow, orange, red and white
const GRAIN_COLORS: [Color; 4] = [
    Color::new(255, 255, 32, 255),
    Color::new(255, 180, 32, 255),
    Color::new(255, 32, 32, 255),
    Color::new(255, 255, 240, 255),
];

/// A new one for each map scene
#[derive(Default)]
pub struct Weather {
    /// Rain and snow of the whole screen
    surface: Option<Bitmap>,
    rain: Option<Particle>,
    snow: Option<Particle>,
    /// Both are made at once.
    fog: Option<Particle>,
    sand: Option<Particle>,
    /// Two pixels of each color, one below the other
    grains: Option<Particle>,
}

/// The only random numbers of the drawing, 256 for the picture of fog and sand. The original
/// takes them in `Weather::Draw`, which here has no access to them; nothing else in a drawing
/// takes any, so it can be done before.
pub(super) fn prepare(view: &mut View, game: &mut Game) {
    let shows_map = matches!(game.scenes.shown, SceneKind::Map | SceneKind::Battle);
    let weather = game.screen.data.weather;
    let has_overlay = matches!(weather, screen::FOG | screen::SANDSTORM);
    if let Some(weather) = &mut view.weather
        && shows_map
        && has_overlay
        && weather.fog.is_none()
    {
        weather.create_overlays(&mut game.rand);
    }
}

impl Weather {
    pub fn new(env: &Env) -> Self {
        let rect = Screen::default().effects_rect(env);
        Self {
            surface: Bitmap::new(rect.width, rect.height, true),
            ..Default::default()
        }
    }

    /// `CreateFogOverlay`
    fn create_overlays(&mut self, rand: &mut Rand) {
        let numbers: Vec<usize> = (0..TILE_SIZE * TILE_SIZE)
            .map(|_| rand.number(0, 2) as usize)
            .collect();
        let overlay = |colors: [Color; 3]| {
            let color = |x: i32, y: i32| Some(colors[numbers[(y * TILE_SIZE + x) as usize]]);
            Some(Particle::new(TILE_SIZE, TILE_SIZE, color))
        };
        self.fog = overlay(FOG_COLORS);
        self.sand = overlay(SAND_COLORS);
    }

    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let screen = &game.screen;
        let tone = screen.tone();
        let Self {
            surface,
            rain,
            snow,
            fog,
            sand,
            grains,
        } = self;
        match screen.data.weather {
            screen::RAIN => {
                const WHITE: Color = Color::new(255, 255, 255, 255);
                let line = |x: i32, y: i32| (x == 5 - y / 4).then_some(WHITE);
                let drop = rain.get_or_insert_with(|| Particle::new(6, 24, line));
                draw_particles(game, surface, drop.with_tone(tone), 5, 12, dst);
            }
            screen::SNOW => {
                const WHITE: Color = Color::new(255, 255, 255, 255);
                let flake = snow.get_or_insert_with(|| Particle::new(2, 2, |_, _| Some(WHITE)));
                draw_particles(game, surface, flake.with_tone(tone), 7, 30, dst);
            }
            screen::FOG => {
                if let Some(fog) = fog {
                    draw_overlay(screen, fog.with_tone(tone), dst);
                }
            }
            screen::SANDSTORM => {
                if let Some(sand) = sand {
                    draw_overlay(screen, sand.with_tone(tone), dst);
                }
                let color = |_, y: i32| GRAIN_COLORS.get(y as usize / 2).copied();
                let grains = grains.get_or_insert_with(|| Particle::new(1, 8, color));
                draw_grains(screen, grains.with_tone(tone), dst);
            }
            _ => {}
        }
    }
}

/// A small image, and the same with the tone of the screen
struct Particle {
    image: Bitmap,
    toned: Bitmap,
    tone: Tone,
}

impl Particle {
    fn new(width: i32, height: i32, color: impl Fn(i32, i32) -> Option<Color>) -> Self {
        let empty = || Bitmap::new(width, height, true).expect("the size is valid");
        let mut image = empty();
        let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        for (pixel, (x, y)) in image.pixels_mut().iter_mut().zip(places) {
            *pixel = color(x, y).map_or(0, Color::to_argb);
        }
        Self {
            image,
            toned: empty(),
            tone: Tone::NEUTRAL,
        }
    }

    /// `ApplyToneEffect`
    fn with_tone(&mut self, tone: Tone) -> &Bitmap {
        if tone == Tone::NEUTRAL {
            return &self.image;
        }
        if tone != self.tone {
            self.tone = tone;
            self.toned.clear();
            let rect = self.image.rect();
            (self.toned).tone_blit(0, 0, &self.image, &rect, tone, Opacity::OPAQUE);
        }
        &self.toned
    }
}

fn number_of_particles(numbers: [usize; 3], strength: i32) -> usize {
    numbers[strength.clamp(0, 2) as usize]
}

/// Rain and snow. A particle becomes weaker during its time and is not drawn as long as it has
/// more than `max_time`.
fn draw_particles(
    game: &Game,
    surface: &mut Option<Bitmap>,
    image: &Bitmap,
    base_opacity: i32,
    max_time: i16,
    dst: &mut Bitmap,
) {
    let Some(surface) = surface else {
        return;
    };
    let screen = &game.screen;
    let strength = screen.data.weather_strength;
    let opacity = base_opacity.wrapping_add(strength);
    surface.clear();
    let count = number_of_particles(RAIN_OR_SNOW, strength);
    let particles = screen.particles.iter().take(count);
    for particle in particles.filter(|particle| particle.t <= max_time) {
        let opacity = opacity.wrapping_mul(particle.t.into()).min(255);
        surface.edge_mirror_blit(
            particle.x.into(),
            particle.y.into(),
            image,
            &image.rect(),
            true,
            true,
            Opacity::new(opacity),
        );
    }
    let pan = screen.effects_rect(&game.env);
    let (x, y) = (
        screen.shake_offset_x().wrapping_sub(pan.x),
        screen.shake_offset_y().wrapping_sub(pan.y),
    );
    let whole = dst.rect();
    dst.tiled_blit((x, y), &surface.rect(), surface, &whole, Opacity::OPAQUE);
}

/// Both layers of fog and sand
fn draw_overlay(screen: &Screen, image: &Bitmap, dst: &mut Bitmap) {
    // The first two particles count the frames
    let &[back, front, ..] = screen.particles.as_slice() else {
        return;
    };
    let (back_frames, front_frames) = (i32::from(back.x), i32::from(front.x));
    let strength = screen.data.weather_strength.clamp(0, 3);
    let (back_opacity, front_opacity) = LAYERS_OPACITY[strength as usize];
    let (shake_x, shake_y) = (screen.shake_offset_x(), screen.shake_offset_y());

    const HEIGHT: i32 = TILE_SIZE;
    let wave = (f64::from(back_frames) * PI / 4096.0).sin() * f64::from(HEIGHT / 2);
    let front_y = wave.round_ties_even() as i32 + HEIGHT / 4;
    let (rect, whole) = (image.rect(), dst.rect());
    for (x, y, opacity) in [
        (-(back_frames / 4), 0, back_opacity),
        (front_frames / 8, -front_y, front_opacity),
    ] {
        let start = (shake_x.wrapping_add(x), shake_y.wrapping_add(y));
        dst.tiled_blit(start, &rect, image, &whole, Opacity::new(opacity));
    }
}

fn draw_grains(screen: &Screen, image: &Bitmap, dst: &mut Bitmap) {
    let count = number_of_particles(SAND, screen.data.weather_strength);
    for (index, particle) in screen.particles.iter().take(count).enumerate() {
        let rect = Rect::new(0, (index % GRAIN_COLORS.len()) as i32 * 2, 1, 2);
        let opacity = Opacity::new(particle.alpha.into());
        dst.blit(particle.x.into(), particle.y.into(), image, &rect, opacity);
    }
}
