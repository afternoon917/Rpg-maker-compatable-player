//! Fading the screen in and out: `src/transition.cpp`. It takes time and random numbers. The
//! drawing is in `view::transition`.

use super::character;
use super::flash;
use super::game::{CharId, Game};
use super::rand::Rand;
use super::scene::SceneKind;
use super::view::transition::{BLOCK, Blocks, TransitionImages};
use super::view::{self, spriteset_battle, spriteset_map};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;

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
    /// Red, green and blue, up to 31
    pub flash_color: [i32; 3],
    pub flash_power: i32,
    pub flash_level: f64,
    pub flash_iterations: i32,
    pub flash_duration: i32,
    pub flash_time_left: i32,
    /// The first frame was done: the transition is visible.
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
            flash_color: [0; 3],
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
    game.view.transition = TransitionImages {
        // What the player sees now
        screen1: (!erase).then(|| game.view.screen().cloned()).flatten(),
        ..Default::default()
    };
    // Only waits
    if kind == Type::None {
        return;
    }
    transition.to_erase = erase;
    set_attributes(game);
}

/// `SetAttributesTransitions`: what a kind needs, with its random numbers
fn set_attributes(game: &mut Game) {
    let (width, height) = (game.env.screen_width, game.env.screen_height);
    match game.transition.kind {
        kind @ (Type::RandomBlocks | Type::RandomBlocksDown | Type::RandomBlocksUp) => {
            let order = random_blocks(&mut game.rand, kind, width, height);
            game.view.transition.blocks = Blocks::new(width, height, order);
        }
        Type::ZoomIn | Type::ZoomOut => {
            let map = game.view.map.as_ref();
            let map = map.filter(|_| game.scenes.shown == SceneKind::Map);
            game.view.transition.zoom_position = match map {
                Some(map) => {
                    let (map_x, map_y) = map.render_offset();
                    let x = character::screen_x(game, CharId::Player).wrapping_add(map_x);
                    let y = character::screen_y(game, CharId::Player, true).wrapping_add(map_y);
                    (x.min(width).max(0), (y - 8).min(height).max(0))
                }
                None => (width / 2, height / 2),
            };
        }
        Type::MosaicIn | Type::MosaicOut => {
            let frames = 0..game.transition.total_frames;
            let offsets = frames.map(|frame| game.rand.number(0, frame));
            game.view.transition.mosaic_offsets = offsets.collect();
        }
        _ => {}
    }
}

/// The order in which the blocks of the screen appear
fn random_blocks(rand: &mut Rand, kind: Type, width: i32, height: i32) -> Vec<u32> {
    let count = width.saturating_mul(height) / (BLOCK * BLOCK);
    let mut blocks: Vec<u32> = (0..count.max(0) as u32).collect();
    if kind == Type::RandomBlocks {
        shuffle(rand, &mut blocks);
        return blocks;
    }
    /// How many rows are mixed with each other
    const LENGTH: i32 = 10;
    let (columns, rows) = ((width / BLOCK) as usize, height / BLOCK);
    for row in 0..rows - 1 {
        let end = if row < LENGTH {
            2 * row + 1
        } else if row <= rows - LENGTH {
            row + LENGTH
        } else {
            (row + rows) / 2
        };
        // Only a screen of a few rows is too short for that
        let end = (end as usize * columns).min(blocks.len());
        let start = row as usize * columns;
        shuffle(rand, &mut blocks[start..end.max(start)]);
        let start = start + if row % 2 == 0 { 0 } else { 2 };
        let first = if row > rows * 2 / 3 { 4 } else { 1 };
        // Sic: on a narrow screen the first ones go on in the next row
        let end = end.max(start + first).min(blocks.len());
        if let Some(blocks) = blocks.get_mut(start..end) {
            partial_sort(blocks, first);
        }
    }
    if kind == Type::RandomBlocksUp {
        // The original does the same with the list and the order turned around
        for block in &mut blocks {
            *block = count as u32 - 1 - *block;
        }
    }
    blocks
}

/// `PortableShuffle`
fn shuffle(rand: &mut Rand, list: &mut [u32]) {
    for index in (1..list.len()).rev() {
        list.swap(index, rand.next_u32() as usize % (index + 1));
    }
}

/// `std::partial_sort`: puts the smallest `count` numbers to the start, in order. The standard
/// does not say how the others are left, but all libraries do it like this.
fn partial_sort(list: &mut [u32], count: usize) {
    let (first, others) = list.split_at_mut(count.min(list.len()));
    first.sort_unstable();
    for other in others {
        if let Some(largest) = first.last_mut()
            && *other < *largest
        {
            std::mem::swap(other, largest);
            first.sort_unstable();
        }
    }
}

/// `PrependFlashes`: the start of a battle.
pub fn prepend_flashes(
    game: &mut Game,
    color: [i32; 3],
    power: i32,
    duration: i32,
    iterations: i32,
) {
    let transition = &mut game.transition;
    transition.flash_color = color;
    transition.flash_power = power;
    transition.flash_level = 0.0;
    transition.flash_time_left = 0;
    transition.flash_duration = duration.max(1);
    transition.flash_iterations = iterations.max(1);
}

/// One frame. The first one makes the pictures before and after the transition.
pub fn update(game: &mut Game) {
    if !game.transition.is_active() {
        return;
    }
    let is_first = !std::mem::replace(&mut game.transition.started, true);
    if game.transition.kind != Type::None && is_first {
        // `UpdateGraphics` of the scene
        match game.scenes.shown {
            SceneKind::Map => spriteset_map::update(game),
            SceneKind::Battle => spriteset_battle::update(game),
            _ => {}
        }
        let (width, height) = (game.env.screen_width, game.env.screen_height);
        let scene = view::draw_scene(game);
        if scene.is_none() {
            game.error(format_args!("Couldn't create {width}x{height} image."));
            return;
        }
        // The display can refuse the size that the game wants
        let has_other_size = (game.view.screen())
            .is_some_and(|screen| (screen.width(), screen.height()) != (width, height));
        let images = &mut game.view.transition;
        if game.transition.to_erase {
            images.screen1 = scene;
            // Without transparency it is faster, but then nothing stays of what is beside of it
            images.screen2 = Bitmap::new(width, height, has_other_size).map(|mut black| {
                black.fill(Color::new(0, 0, 0, 255));
                black
            });
        } else {
            images.screen2 = scene;
        }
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
