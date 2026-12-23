//! Fading the screen in and out: `src/transition.cpp` without the drawing. It takes time and
//! random numbers.

use super::game::Game;
use super::{flash, screen};
use crate::gfx::bitmap::Bitmap;

/// `Transition::Type`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    FadeIn,
    FadeOut,
    RandomBlocks,
    RandomBlocksDown,
    RandomBlocksUp,
    BlindOpen,
    BlindClose,
    VerticalStripesIn,
    VerticalStripesOut,
    HorizontalStripesIn,
    HorizontalStripesOut,
    BorderToCenterIn,
    BorderToCenterOut,
    CenterToBorderIn,
    CenterToBorderOut,
    ScrollUpIn,
    ScrollDownIn,
    ScrollLeftIn,
    ScrollRightIn,
    ScrollUpOut,
    ScrollDownOut,
    ScrollLeftOut,
    ScrollRightOut,
    VerticalCombine,
    VerticalDivision,
    HorizontalCombine,
    HorizontalDivision,
    CrossCombine,
    CrossDivision,
    ZoomIn,
    ZoomOut,
    MosaicIn,
    MosaicOut,
    WaveIn,
    WaveOut,
    CutIn,
    CutOut,
    None,
}

#[derive(Debug)]
pub struct Transition {
    pub kind: Type,
    pub current_frame: i32,
    pub total_frames: i32,
    pub from_erase: bool,
    /// The screen is black after the transition.
    pub to_erase: bool,
    pub flash_power: i32,
    pub flash_level: f64,
    pub flash_iterations: i32,
    pub flash_duration: i32,
    pub flash_time_left: i32,
    /// `screen2` exists: the first frame was done.
    pub started: bool,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            kind: Type::None,
            current_frame: 0,
            total_frames: 0,
            from_erase: false,
            to_erase: false,
            flash_power: 0,
            flash_level: 0.0,
            flash_iterations: 0,
            flash_duration: 0,
            flash_time_left: 0,
            started: false,
        }
    }
}

/// Numbers that events and the database have for a transition; 20 is none.
pub const TYPES: i32 = 21;

/// The number of the editor for a transition that hides the screen.
pub fn erase_type(number: i32) -> Type {
    use Type::*;
    const LIST: [Type; TYPES as usize - 1] = [
        FadeOut,
        RandomBlocks,
        RandomBlocksDown,
        RandomBlocksUp,
        BlindClose,
        VerticalStripesOut,
        HorizontalStripesOut,
        BorderToCenterOut,
        CenterToBorderOut,
        ScrollUpOut,
        ScrollDownOut,
        ScrollLeftOut,
        ScrollRightOut,
        VerticalDivision,
        HorizontalDivision,
        CrossDivision,
        ZoomIn,
        MosaicOut,
        WaveOut,
        CutOut,
    ];
    at(&LIST, number)
}

/// The number of the editor for a transition that shows the screen.
pub fn show_type(number: i32) -> Type {
    use Type::*;
    const LIST: [Type; TYPES as usize - 1] = [
        FadeIn,
        RandomBlocks,
        RandomBlocksDown,
        RandomBlocksUp,
        BlindOpen,
        VerticalStripesIn,
        HorizontalStripesIn,
        BorderToCenterIn,
        CenterToBorderIn,
        ScrollUpIn,
        ScrollDownIn,
        ScrollLeftIn,
        ScrollRightIn,
        VerticalCombine,
        HorizontalCombine,
        CrossCombine,
        ZoomOut,
        MosaicIn,
        WaveIn,
        CutIn,
    ];
    at(&LIST, number)
}

fn at(list: &[Type], number: i32) -> Type {
    let index = usize::try_from(number).ok();
    index
        .and_then(|index| list.get(index))
        .copied()
        .unwrap_or(Type::None)
}

impl Transition {
    pub fn is_active(&self) -> bool {
        self.current_frame < self.total_frames || self.flash_iterations != 0
    }

    pub fn is_erased_not_active(&self) -> bool {
        self.to_erase && !self.is_active()
    }
}

/// `InitShow`; `duration` is `None` for the default of the type.
pub fn init_show(game: &mut Game, kind: Type, duration: Option<i32>) {
    init(game, kind, duration, false);
}

/// `InitErase`. If the screen is dark already it takes one frame.
pub fn init_erase(game: &mut Game, kind: Type, duration: Option<i32>) {
    init(game, kind, duration, true);
}

fn init(game: &mut Game, kind: Type, duration: Option<i32>, erase: bool) {
    let default = match kind {
        Type::FadeIn | Type::FadeOut => 35,
        Type::CutIn | Type::CutOut => 1,
        Type::None => 0,
        _ => 41,
    };
    let from_erase = game.transition.to_erase;
    let is_skipped = kind != Type::None && from_erase && erase;
    let transition = &mut game.transition;
    *transition = Transition {
        kind: if is_skipped { Type::None } else { kind },
        // The first update comes before the first drawing
        current_frame: -1,
        from_erase,
        to_erase: from_erase,
        ..Default::default()
    };
    if is_skipped {
        return;
    }
    transition.total_frames = duration.unwrap_or(default);
    // Only waits
    if kind == Type::None {
        return;
    }
    transition.to_erase = erase;
    draw_random_numbers(game);
}

/// `SetAttributesTransitions`. M3 keeps what is made with the numbers here.
fn draw_random_numbers(game: &mut Game) {
    /// Size of a block in pixels
    const BLOCK: i32 = 4;
    let pixels = (game.env.screen_width).saturating_mul(game.env.screen_height);
    let width = game.env.screen_width / BLOCK;
    let height = game.env.screen_height / BLOCK;
    // `PortableShuffle` takes the number for each position but the first. The range does not
    // matter for how many are taken.
    let mut shuffle = |count: i32| {
        for _ in 1..count {
            game.rand.next_u32();
        }
    };
    match game.transition.kind {
        // A rest of the width counts too
        Type::RandomBlocks => shuffle(pixels / (BLOCK * BLOCK)),
        Type::RandomBlocksDown | Type::RandomBlocksUp => {
            const LENGTH: i32 = 10;
            for row in 0..height - 1 {
                let end = if row < LENGTH {
                    2 * row + 1
                } else if row <= height - LENGTH {
                    row + LENGTH
                } else {
                    (row + height) / 2
                };
                shuffle((end - row) * width);
            }
        }
        Type::MosaicIn | Type::MosaicOut => {
            for frame in 0..game.transition.total_frames {
                game.rand.number(0, frame);
            }
        }
        _ => {}
    }
}

/// `PrependFlashes`: the start of a battle. The colour is for the drawing (M3).
pub fn prepend_flashes(game: &mut Game, power: i32, duration: i32, iterations: i32) {
    let transition = &mut game.transition;
    transition.flash_power = power;
    transition.flash_level = 0.0;
    transition.flash_time_left = 0;
    transition.flash_duration = duration.max(1);
    transition.flash_iterations = iterations.max(1);
}

/// One frame. The first one draws the screen before and after for itself, and with that the
/// numbers of the weather.
pub fn update(game: &mut Game) {
    if !game.transition.is_active() {
        return;
    }
    if game.transition.kind != Type::None && !game.transition.started {
        game.transition.started = true;
        // M3 keeps these pictures
        let (width, height) = (game.env.screen_width, game.env.screen_height);
        if Bitmap::new(width, height, false).is_none() {
            game.error(format_args!("Couldn't create {width}x{height} image."));
            return;
        }
        screen::create_weather_overlay(game);
    }
    let transition = &mut game.transition;
    if transition.flash_iterations > 0 {
        if transition.flash_time_left > 0 {
            flash::update(&mut transition.flash_level, &mut transition.flash_time_left);
            if transition.flash_time_left > 0 {
                return;
            }
            transition.flash_iterations -= 1;
        }
        if transition.flash_iterations > 0 {
            transition.flash_level = f64::from(transition.flash_power);
            transition.flash_time_left = transition.flash_duration;
            return;
        }
    }
    transition.current_frame += 1;
}
