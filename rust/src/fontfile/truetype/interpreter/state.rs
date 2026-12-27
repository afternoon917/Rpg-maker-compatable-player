//! What the instructions work on: the points and the graphics state

use super::super::math::{Direction, Point, ceil, dot_fix14, floor, mul_fix, round};

/// `FT_CURVE_TAG_ON`
pub const ON_CURVE: u8 = 1;
/// `FT_CURVE_TAG_TOUCH_X`: a program has placed the point.
pub const TOUCHED_X: u8 = 8;
/// `FT_CURVE_TAG_TOUCH_Y`
pub const TOUCHED_Y: u8 = 16;

/// `backward_compatibility` after `IUP` has run for both directions: most instructions for points
/// do nothing any more.
pub const FINISHED: u8 = 7;

/// `TT_GlyphZoneRec`: points that a program can move. All lists of points have the same length.
#[derive(Default)]
pub struct Zone<'a> {
    /// `org`: scaled, before the program
    pub original: &'a mut [Point],
    /// `cur`
    pub current: &'a mut [Point],
    /// `orus`: font units
    pub unscaled: &'a [Point],
    pub tags: &'a mut [u8],
    /// `contours`: the last point of each, counted from `first_point` points before this zone
    pub ends: &'a [u16],
    pub first_point: usize,
}

impl Zone<'_> {
    pub fn len(&self) -> usize {
        self.current.len()
    }
}

/// `TT_GraphicsState`. How to round and which zones are used does not stay after a program, so
/// it is not here. FreeType never uses `compensation`.
#[derive(Clone, Copy, Debug)]
pub struct Graphics {
    pub rp0: u16,
    pub rp1: u16,
    pub rp2: u16,
    /// `dualVector`, `projVector`, `freeVector`
    pub dual: Direction,
    pub projection: Direction,
    pub freedom: Direction,
    /// `loop`: how often the next instruction for points works
    pub repeat: i64,
    pub minimum_distance: i64,
    pub control_value_cut_in: i64,
    pub single_width_cut_in: i64,
    pub single_width_value: i64,
    pub delta_base: u16,
    pub delta_shift: u16,
    pub auto_flip: bool,
    /// `instruct_control`: 1 for no hints, 2 for the default state in glyphs
    pub instruct_control: u8,
    /// If thin lines are kept, and how
    pub scan_control: bool,
    pub scan_type: i32,
}

const X_AXIS: Direction = Direction { x: 0x4000, y: 0 };

/// `tt_default_graphics_state`
impl Default for Graphics {
    fn default() -> Self {
        Self {
            rp0: 0,
            rp1: 0,
            rp2: 0,
            dual: X_AXIS,
            projection: X_AXIS,
            freedom: X_AXIS,
            repeat: 1,
            minimum_distance: 64,
            control_value_cut_in: 68,
            single_width_cut_in: 0,
            single_width_value: 0,
            delta_base: 9,
            delta_shift: 3,
            auto_flip: true,
            instruct_control: 0,
            scan_control: false,
            scan_type: 0,
        }
    }
}

impl Graphics {
    /// `TT_Save_Context`: what the programs of the glyphs find
    pub fn for_glyphs(&self) -> Self {
        Self {
            minimum_distance: self.minimum_distance,
            control_value_cut_in: self.control_value_cut_in,
            single_width_cut_in: self.single_width_cut_in,
            single_width_value: self.single_width_value,
            delta_base: self.delta_base,
            delta_shift: self.delta_shift,
            auto_flip: self.auto_flip,
            instruct_control: self.instruct_control,
            scan_control: self.scan_control,
            scan_type: self.scan_type,
            ..Self::default()
        }
    }
}

/// `func_project`: a direction in which distances are measured
#[derive(Clone, Copy)]
pub enum Projection {
    X,
    Y,
    Any(Direction),
}

impl Projection {
    pub fn new(direction: Direction) -> Self {
        match direction {
            Direction { x: 0x4000, .. } => Self::X,
            Direction { y: 0x4000, .. } => Self::Y,
            _ => Self::Any(direction),
        }
    }

    #[inline]
    pub fn of(self, distance: Point) -> i64 {
        match self {
            Self::X => distance.x,
            Self::Y => distance.y,
            Self::Any(direction) => dot_fix14(distance, direction),
        }
    }
}

/// `func_move`: how points are moved so that their projection changes by a distance
#[derive(Clone, Copy)]
pub struct Movement {
    axis: Axis,
    /// `moveVector`, 0x10000 is 1
    pub vector: Point,
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
    Any,
}

impl Movement {
    /// `Compute_Funcs`
    pub fn new(projection: Direction, freedom: Direction) -> Self {
        let (px, py) = (i64::from(projection.x), i64::from(projection.y));
        let (fx, fy) = (i64::from(freedom.x), i64::from(freedom.y));
        let dot = (px * fx + py * fy + 0x2000) >> 14;
        let axis = match dot {
            0x3ffe.. if fx == 0x4000 => Axis::X,
            0x3ffe.. if fy == 0x4000 => Axis::Y,
            _ => Axis::Any,
        };
        let along = |part: i64| match dot {
            0x3ffe.. => part * 4,
            // Almost at a right angle: FreeType does not move the points at all.
            -0x1554..=0x1554 => 0,
            _ => part * 0x10000 / dot,
        };
        let vector = Point {
            x: along(fx),
            y: along(fy),
        };
        Self { axis, vector }
    }

    pub fn is_along_axis(&self) -> bool {
        !matches!(self.axis, Axis::Any)
    }

    /// `Direct_Move_Orig`: which way a point goes, and what to add to its tag
    #[inline]
    pub fn of(self, distance: i64) -> (Point, u8) {
        match self.axis {
            Axis::X => (Point { x: distance, y: 0 }, TOUCHED_X),
            Axis::Y => (Point { x: 0, y: distance }, TOUCHED_Y),
            Axis::Any => (
                Point {
                    x: mul_fix(distance, self.vector.x),
                    y: mul_fix(distance, self.vector.y),
                },
                touch(self.vector.x != 0, self.vector.y != 0),
            ),
        }
    }
}

pub fn touch(x: bool, y: bool) -> u8 {
    (u8::from(x) * TOUCHED_X) | (u8::from(y) * TOUCHED_Y)
}

/// `func_round`
#[derive(Clone, Copy)]
pub enum Rounding {
    Off,
    ToGrid,
    ToHalfGrid,
    ToDoubleGrid,
    Down,
    Up,
    Super(SuperRounding),
    Super45(SuperRounding),
}

#[derive(Clone, Copy)]
pub struct SuperRounding {
    period: i64,
    phase: i64,
    threshold: i64,
}

impl SuperRounding {
    /// `SetSuperRound`. `grid` is 0x4000 for one pixel.
    pub fn new(grid: i64, selector: i64) -> Self {
        let period = match selector & 0xc0 {
            0 => grid / 2,
            0x80 => grid * 2,
            _ => grid,
        };
        let phase = match selector & 0x30 {
            0 => 0,
            0x10 => period / 4,
            0x20 => period / 2,
            _ => period * 3 / 4,
        };
        let threshold = match selector & 0x0f {
            0 => period - 1,
            eighths => (eighths - 4) * period / 8,
        };
        Self {
            period: period >> 8,
            phase: phase >> 8,
            threshold: threshold >> 8,
        }
    }

    fn start(&self, distance: i64) -> i64 {
        distance.wrapping_add(self.threshold - self.phase)
    }
}

impl Rounding {
    #[inline]
    pub fn round(self, distance: i64) -> i64 {
        match self {
            Self::Off => distance,
            Self::ToGrid => symmetric(distance, 0, round),
            Self::ToHalfGrid => symmetric(distance, 32, |value| floor(value).wrapping_add(32)),
            Self::ToDoubleGrid => symmetric(distance, 0, |value| value.wrapping_add(16) & !31),
            Self::Down => symmetric(distance, 0, floor),
            Self::Up => symmetric(distance, 0, ceil),
            Self::Super(super_) => symmetric(distance, super_.phase, |value| {
                (super_.start(value) & -super_.period).wrapping_add(super_.phase)
            }),
            Self::Super45(super_) => symmetric(distance, super_.phase, |value| {
                (super_.start(value) / super_.period * super_.period).wrapping_add(super_.phase)
            }),
        }
    }
}

/// The same for positive and negative distances. The sign never changes: `smallest` is used
/// instead.
#[inline]
fn symmetric(distance: i64, smallest: i64, round: impl Fn(i64) -> i64) -> i64 {
    if distance >= 0 {
        let rounded = round(distance);
        if rounded < 0 { smallest } else { rounded }
    } else {
        let rounded = round(distance.wrapping_neg()).wrapping_neg();
        if rounded > 0 { -smallest } else { rounded }
    }
}
