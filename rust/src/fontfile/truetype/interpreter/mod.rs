//! The machine that runs the programs of the font: `ttinterp.c`, for black and white glyphs.
//!
//! A program is a list of instructions of one byte, with a stack for numbers. The program of the
//! font defines functions, that of the size changes the table of distances, that of a glyph
//! moves its points. FreeType ignores most mistakes, like points that do not exist.

mod control;
mod distances;
mod instructions;
mod points;
mod shifts;
mod state;
mod untouched;

pub use state::{Graphics, ON_CURVE, TOUCHED_X, TOUCHED_Y, Zone};

use super::math::{Direction, Point};
use super::scaling::Scaling;
use super::tables::{Limits, Tables};
use state::{Movement, Projection, Rounding};

/// The program stopped with a mistake that FreeType does not ignore. The points stay where they
/// are then.
#[derive(Clone, Copy, Debug)]
pub struct Broken;

/// `TT_CONFIG_OPTION_MAX_RUNNABLE_OPCODES`
const MAX_INSTRUCTIONS: u32 = 1_000_000;
/// `callSize`
const MAX_CALLS: usize = 32;
/// `TT_INTERPRETER_VERSION_40`
const VERSION: i64 = 40;

/// Limits the time for one glyph, or for one program of the font. FreeType counts only
/// instructions, but one of them can move 65535 points or skip a whole program: a bad file could
/// keep it busy for minutes.
pub struct Work {
    left: u32,
}

impl Work {
    /// 200 times what the longest real program needs. Takes less than a tenth of a second.
    const FOR_ONE: u32 = 1 << 24;

    pub fn new() -> Self {
        Self {
            left: Self::FOR_ONE,
        }
    }

    #[inline]
    pub fn take(&mut self, steps: usize) -> Result<(), Broken> {
        let left = u32::try_from(steps)
            .ok()
            .and_then(|steps| self.left.checked_sub(steps));
        self.left = left.unwrap_or(0);
        left.map(|_| ()).ok_or(Broken)
    }

    /// The glyph is given up.
    pub fn is_used_up(&self) -> bool {
        self.left == 0
    }
}

/// `TT_CodeRange`: which program an instruction belongs to
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// `fpgm`
    Font,
    /// `prep`
    Size,
    Glyph,
}

/// The code of all three
#[derive(Clone, Copy)]
pub struct Programs<'a> {
    font: &'a [u8],
    size: &'a [u8],
    glyph: &'a [u8],
}

impl<'a> Programs<'a> {
    pub fn new(tables: &Tables<'a>, glyph: &'a [u8]) -> Self {
        Self {
            font: tables.fpgm.inside(),
            size: tables.prep.inside(),
            glyph,
        }
    }

    fn of(&self, owner: Owner) -> &'a [u8] {
        match owner {
            Owner::Font => self.font,
            Owner::Size => self.size,
            Owner::Glyph => self.glyph,
        }
    }
}

/// `TT_DefRecord`: a function, or an instruction that the font has added
#[derive(Clone, Copy)]
struct Definition {
    number: u32,
    owner: Owner,
    start: usize,
    /// Where `ENDF` is
    end: usize,
    is_active: bool,
}

/// `TT_CallRec`
#[derive(Clone, Copy)]
struct Call {
    caller: Owner,
    /// Where it goes on afterwards
    back: usize,
    times: i64,
    callee: Callee,
}

#[derive(Clone, Copy)]
enum Callee {
    Function(usize),
    Instruction(usize),
}

/// Numbers that the programs of the font and of the size write. What the program of a glyph
/// writes is only for this glyph.
#[derive(Default)]
struct Numbers {
    shared: Vec<i64>,
    /// `glyfStorage`, `glyfCvt`
    of_glyph: Vec<i64>,
    is_of_glyph: bool,
}

impl Numbers {
    fn new(count: usize) -> Self {
        Self {
            shared: vec![0; count],
            ..Self::default()
        }
    }

    fn len(&self) -> usize {
        self.shared.len()
    }

    #[inline]
    fn get(&self, index: i64) -> Option<i64> {
        let numbers = if self.is_of_glyph {
            &self.of_glyph
        } else {
            &self.shared
        };
        numbers.get(usize::try_from(index).ok()?).copied()
    }

    /// `Modify_CVT_Check`
    fn get_mut(&mut self, index: i64, owner: Owner) -> Option<&mut i64> {
        let index = usize::try_from(index).ok()?;
        if index >= self.shared.len() {
            return None;
        }
        if owner != Owner::Glyph {
            return self.shared.get_mut(index);
        }
        if !self.is_of_glyph {
            self.of_glyph.clone_from(&self.shared);
            self.is_of_glyph = true;
        }
        self.of_glyph.get_mut(index)
    }
}

/// `TT_ExecContext`: what stays from one program to the next
pub struct Machine {
    stack: Vec<i64>,
    storage: Numbers,
    /// `cvt`: distances of the font, scaled
    control_values: Numbers,
    functions: Vec<Definition>,
    instructions: Vec<Definition>,
    max_functions: usize,
    max_instructions: usize,
    /// `twilight`: points that belong to no glyph
    twilight_original: Vec<Point>,
    twilight_current: Vec<Point>,
    /// Always 0
    twilight_unscaled: Vec<Point>,
    twilight_tags: Vec<u8>,
    /// How many of them can be used
    twilight_count: usize,
    /// `GS`: of the program that ran last
    pub graphics: Graphics,
    /// `backward_compatibility`: 0, or 4 with 1 and 2 for the directions of `IUP`
    pub compatibility: u8,
}

/// What a program works for
pub struct Task<'a> {
    pub owner: Owner,
    pub programs: Programs<'a>,
    pub scaling: Scaling,
    /// If the glyph has parts and this is the program for all of them
    pub is_composite: bool,
    /// From the font units of the zone to its scaled points
    pub zone_scale: (i64, i64),
    /// `size->GS`
    pub graphics: Graphics,
    pub glyph_count: u32,
    /// `num_axis` if the font is variable
    pub axes: Option<u16>,
}

impl Machine {
    /// `tt_size_init_bytecode`
    pub fn new(limits: &Limits, control_value_count: usize) -> Self {
        // Some fonts need more than they say.
        let stack = limits.stack + (limits.stack / 2).max(128);
        let twilight = limits.twilight_points + 4;
        Self {
            stack: vec![0; stack],
            storage: Numbers::new(limits.storage),
            control_values: Numbers::new(control_value_count),
            functions: Vec::new(),
            instructions: Vec::new(),
            max_functions: limits.functions,
            max_instructions: limits.instructions,
            twilight_original: vec![Point::default(); twilight],
            twilight_current: vec![Point::default(); twilight],
            twilight_unscaled: vec![Point::default(); twilight],
            twilight_tags: vec![0; twilight],
            twilight_count: twilight,
            graphics: Graphics::default(),
            compatibility: 0,
        }
    }

    /// `TT_Load_Context`: before a glyph with all its parts, or another program
    pub fn begin(&mut self) {
        self.compatibility = 0;
        self.storage.is_of_glyph = false;
        self.control_values.is_of_glyph = false;
        self.twilight_count = self.twilight_original.len();
    }

    /// The first part of `tt_size_run_prep`. `control_values` are already scaled.
    pub fn reset(&mut self, control_values: impl Iterator<Item = i64>) {
        self.begin();
        self.twilight_original.fill(Point::default());
        self.twilight_current.fill(Point::default());
        self.storage.shared.fill(0);
        for (value, scaled) in self.control_values.shared.iter_mut().zip(control_values) {
            *value = scaled;
        }
    }

    /// `TT_Run_Context`, `TT_RunIns`. `glyph` are the points of the glyph, or nothing.
    pub fn run(&mut self, task: &Task, glyph: Zone, work: &mut Work) -> Result<(), Broken> {
        let values = self.control_values.len();
        let twilight_limit = (2 * (glyph.len() + values)).max(30);
        if self.twilight_count > twilight_limit {
            self.twilight_count = twilight_limit;
        }
        let count = self.twilight_count;
        let repeats = if glyph.len() > 0 {
            (10 * glyph.len()).max(50) + (values / 10).max(50)
        } else {
            300 + 22 * values
        };
        let repeats = repeats.min(100 * task.glyph_count as usize) as i64;
        let twilight = Zone {
            original: self.twilight_original.get_mut(..count).unwrap_or_default(),
            current: self.twilight_current.get_mut(..count).unwrap_or_default(),
            unscaled: self.twilight_unscaled.get(..count).unwrap_or_default(),
            tags: self.twilight_tags.get_mut(..count).unwrap_or_default(),
            ends: &[],
            first_point: 0,
        };
        let graphics = task.graphics;
        let mut interpreter = Interpreter {
            task,
            work,
            code: task.programs.of(task.owner),
            code_owner: task.owner,
            position: 0,
            length: 1,
            stack: &mut self.stack,
            arguments: 0,
            top: 0,
            storage: &mut self.storage,
            control_values: &mut self.control_values,
            functions: &mut self.functions,
            instructions: &mut self.instructions,
            max_functions: self.max_functions,
            max_instructions: self.max_instructions,
            calls: Vec::new(),
            repeats_left: repeats,
            jumps_left: repeats,
            zones: [twilight, glyph],
            zone0: GLYPH,
            zone1: GLYPH,
            zone2: GLYPH,
            graphics,
            compatibility: self.compatibility & 4,
            rounding: Rounding::ToGrid,
            projection: Projection::new(graphics.projection),
            dual: Projection::new(graphics.dual),
            movement: Movement::new(graphics.projection, graphics.freedom),
        };
        let result = interpreter.run();
        self.graphics = interpreter.graphics;
        self.compatibility = interpreter.compatibility;
        result
    }
}

/// Values of `gep0`, `gep1` and `gep2`: places in [`Interpreter::zones`]
const TWILIGHT: usize = 0;
const GLYPH: usize = 1;

/// A program that is running
struct Interpreter<'a> {
    task: &'a Task<'a>,
    work: &'a mut Work,
    code: &'a [u8],
    /// `curRange`
    code_owner: Owner,
    /// `IP`
    position: usize,
    /// Of the instruction. 0 after a jump.
    length: usize,
    stack: &'a mut [i64],
    /// `args`: where the numbers are that the instruction takes from the stack
    arguments: usize,
    /// `new_top`: how many numbers the stack has after the instruction
    top: usize,
    storage: &'a mut Numbers,
    control_values: &'a mut Numbers,
    functions: &'a mut Vec<Definition>,
    instructions: &'a mut Vec<Definition>,
    max_functions: usize,
    max_instructions: usize,
    calls: Vec<Call>,
    /// `loopcall_counter_max`: how many calls `LOOPCALL` can still make
    repeats_left: i64,
    /// `neg_jump_counter_max`: how many jumps can still go back
    jumps_left: i64,
    zones: [Zone<'a>; 2],
    zone0: usize,
    zone1: usize,
    zone2: usize,
    graphics: Graphics,
    compatibility: u8,
    rounding: Rounding,
    projection: Projection,
    dual: Projection,
    movement: Movement,
}

/// `Pop_Push_Count`: how many numbers an instruction takes from the stack (upper digit) and how
/// many it leaves there
#[rustfmt::skip]
const STACK_CHANGES: [u8; 256] = {
    let mut changes = [0; 256];
    const FIRST: [u8; 0x93] = [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x02, 0x02, 0x00, 0x50,
        0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x00, 0x00, 0x10, 0x00, 0x10, 0x10, 0x10, 0x10,
        0x12, 0x10, 0x00, 0x22, 0x01, 0x11, 0x10, 0x20, 0x00, 0x10, 0x20, 0x10, 0x10, 0x00, 0x10, 0x10,
        0x00, 0x00, 0x00, 0x00, 0x10, 0x10, 0x10, 0x10, 0x10, 0x00, 0x20, 0x20, 0x00, 0x00, 0x20, 0x20,
        0x00, 0x00, 0x20, 0x11, 0x20, 0x11, 0x11, 0x11, 0x20, 0x21, 0x21, 0x01, 0x01, 0x00, 0x00, 0x10,
        0x21, 0x21, 0x21, 0x21, 0x21, 0x21, 0x11, 0x11, 0x10, 0x00, 0x21, 0x21, 0x11, 0x10, 0x10, 0x10,
        0x21, 0x21, 0x21, 0x21, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
        0x20, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x20, 0x20, 0x00, 0x00, 0x00, 0x00, 0x10, 0x10,
        0x00, 0x20, 0x20, 0x00, 0x00, 0x10, 0x20, 0x20, 0x11, 0x10, 0x33, 0x21, 0x21, 0x10, 0x20, 0x00,
        0x00, 0x00, 0x01,
    ];
    let mut code = 0;
    while code < 256 {
        changes[code] = match code {
            0..=0x92 => FIRST[code],
            // PUSHB, PUSHW
            0xb0..=0xbf => (code as u8 & 7) + 1,
            // MDRP
            0xc0..=0xdf => 0x10,
            // MIRP
            0xe0..=0xff => 0x20,
            _ => 0,
        };
        code += 1;
    }
    changes
};

impl<'a> Interpreter<'a> {
    /// `TT_RunIns`
    fn run(&mut self) -> Result<(), Broken> {
        for _ in 0..MAX_INSTRUCTIONS {
            self.work.take(1)?;
            let code = *self.code.get(self.position).ok_or(Broken)?;
            self.length = 1;
            let change = STACK_CHANGES[usize::from(code)];
            let (taken, left) = (usize::from(change >> 4), usize::from(change & 15));
            self.arguments = match self.top.checked_sub(taken) {
                Some(arguments) => arguments,
                None => {
                    // Numbers that are missing are 0.
                    self.stack.get_mut(..taken).ok_or(Broken)?.fill(0);
                    0
                }
            };
            let depth = self.top;
            self.top = self.arguments + left;
            if self.top > self.stack.len() {
                return Err(Broken);
            }
            self.execute(code, depth)?;
            self.position += self.length;
            if self.position >= self.code.len() {
                return if self.calls.is_empty() {
                    Ok(())
                } else {
                    Err(Broken)
                };
            }
        }
        Err(Broken)
    }

    /// `args[index]`
    #[inline]
    fn argument(&self, index: usize) -> i64 {
        let place = self.arguments + index;
        self.stack.get(place).copied().unwrap_or(0)
    }

    #[inline]
    fn put(&mut self, index: usize, value: i64) {
        if let Some(place) = self.stack.get_mut(self.arguments + index) {
            *place = value;
        }
    }

    /// Takes one number more from the stack, `*(--args)`.
    #[inline]
    fn next_argument(&mut self) -> i64 {
        self.arguments = self.arguments.saturating_sub(1);
        self.argument(0)
    }

    /// Replaces the only argument.
    #[inline]
    fn change(&mut self, function: impl Fn(i64) -> i64) {
        self.put(0, function(self.argument(0)));
    }

    /// Replaces two arguments with one number.
    #[inline]
    fn join(&mut self, function: impl Fn(i64, i64) -> i64) {
        self.put(0, function(self.argument(0), self.argument(1)));
    }

    /// `func_cur_ppem`
    fn ppem(&self) -> i64 {
        let scaling = &self.task.scaling;
        if scaling.is_stretched() {
            scaling.ppem_in(self.graphics.projection)
        } else {
            scaling.ppem.into()
        }
    }

    /// `func_read_cvt`
    #[inline]
    fn control_value(&self, index: i64) -> Option<i64> {
        let value = self.control_values.get(index)?;
        let scaling = &self.task.scaling;
        Some(if scaling.is_stretched() {
            super::math::mul_fix(value, scaling.ratio(self.graphics.projection))
        } else {
            value
        })
    }

    /// How `func_write_cvt` and `func_move_cvt` change a value first
    fn for_control_values(&self, value: i64) -> i64 {
        let scaling = &self.task.scaling;
        if scaling.is_stretched() {
            super::math::div_fix(value, scaling.ratio(self.graphics.projection))
        } else {
            value
        }
    }

    fn set_control_value(&mut self, index: i64, change: impl Fn(i64) -> i64) {
        if let Some(value) = self.control_values.get_mut(index, self.task.owner) {
            *value = change(*value);
        }
    }

    /// `Compute_Funcs`
    fn update_directions(&mut self) {
        self.projection = Projection::new(self.graphics.projection);
        self.dual = Projection::new(self.graphics.dual);
        self.movement = Movement::new(self.graphics.projection, self.graphics.freedom);
    }

    fn set_projection(&mut self, direction: Option<Direction>) {
        if let Some(direction) = direction {
            self.graphics.projection = direction;
        }
        self.graphics.dual = self.graphics.projection;
        self.update_directions();
    }

    fn set_freedom(&mut self, direction: Option<Direction>) {
        if let Some(direction) = direction {
            self.graphics.freedom = direction;
        }
        self.update_directions();
    }
}
