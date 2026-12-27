//! Outlines of TrueType glyphs, moved to the pixels by the programs in the font: the `truetype`
//! driver of FreeType 2.15 for `FT_LOAD_TARGET_MONO`.
//!
//! The programs run without the rules for ClearType, which FreeType leaves out for black and
//! white text. So its list of "tricky" fonts is not needed: it only turns off what is off here.
//!
//! What a program leaves behind can change glyphs that are loaded later (points of the
//! "twilight" zone, how thin lines are kept), so the order of the calls matters. It has to be
//! that of the original: one [`TrueType`] for each `FT_Face`.

mod glyphs;
mod interpreter;
pub mod math;
mod scaling;
mod tables;
#[cfg(test)]
pub(crate) mod tests;

pub use scaling::PixelSize;
pub use tables::{FaceMetrics, Table, Tables, size_metrics};
pub(super) use tables::{Os2, bearing_and_advance};

use super::{Outline, PointKind, SizeMetrics};
use glyphs::{Loader, Shape};
use interpreter::{Broken, Graphics, Machine, ON_CURVE, Owner, Programs, Task, Work, Zone};
use math::{Point, mul_fix};
use scaling::Scaling;
use tables::{Bearings, DeviceWidths, Limits, Locations};

/// Points further away than this many 64ths of a pixel are moved closer. The rasterizer refuses
/// the glyph in both cases.
const FARTHEST: i64 = 1 << 30;

/// `TT_Face` and its only `TT_Size`
pub struct TrueType {
    metrics: FaceMetrics,
    limits: Limits,
    locations: Locations,
    bearings: Bearings,
    device_widths: DeviceWidths,
    scaling: Scaling,
    /// `size->context`, after the program of the font has run
    machine: Option<Machine>,
    /// `bytecode_ready`
    font_program: Readiness,
    /// `cvt_ready`
    size_program: Readiness,
    /// `size->GS`: what the program of the size leaves for the glyphs
    graphics: Graphics,
    /// Only to use its memory again
    shape: Shape,
}

/// If a program has run, and how it ended
#[derive(Clone, Copy, PartialEq, Eq)]
enum Readiness {
    Waiting,
    Ready,
    /// No glyph can be loaded.
    Broken,
}

impl From<Result<(), Broken>> for Readiness {
    fn from(result: Result<(), Broken>) -> Self {
        if result.is_ok() {
            Self::Ready
        } else {
            Self::Broken
        }
    }
}

/// `FT_GlyphSlot` with an outline
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// With `drop_out` for the start: `None` stands for `FT_OUTLINE_IGNORE_DROPOUTS`. FreeType
    /// also sets `FT_OUTLINE_HIGH_PRECISION` for less than 24 pixels per em.
    pub outline: Outline,
    /// Contours where `tags[0]` has another drop-out mode, for these and all later contours
    pub modes: Vec<(u16, u8)>,
    /// `advance.x`, 64 for each pixel. `advance.y` is always 0.
    pub advance: i32,
}

/// Some numbers of a glyph in font units
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Header {
    pub has_contours: bool,
    /// `left_bearing`
    pub left: i16,
    /// `yMin`
    pub bottom: i16,
    pub advance: u16,
}

impl TrueType {
    /// `tt_face_init`. `None` if FreeType refuses the file.
    pub fn open(tables: &Tables) -> Option<Self> {
        let limits = Limits::read(&tables.maxp);
        Some(Self {
            metrics: FaceMetrics::read(&tables.head, &tables.hhea, &tables.os2)?,
            limits,
            locations: Locations::read(tables, limits.glyphs)?,
            bearings: Bearings::read(tables)?,
            device_widths: DeviceWidths::read(&tables.hdmx, limits.glyphs),
            scaling: Scaling::default(),
            machine: None,
            font_program: Readiness::Waiting,
            size_program: Readiness::Waiting,
            graphics: Graphics::default(),
            shape: Shape::default(),
        })
    }

    /// `num_glyphs`. Can be less than in `maxp`; `FT_Get_Char_Index` gives 0 for glyphs beyond.
    pub fn glyph_count(&self) -> u32 {
        self.locations.glyphs
    }

    /// `num_locations`: more than there are glyphs
    pub fn location_count(&self) -> u32 {
        self.locations.count as u32
    }

    /// If `glyf` has something for a glyph. `tt_check_single_notdef` wants to know it for fonts
    /// that have bitmaps.
    pub fn has_outline(&self, tables: &Tables, glyph: u32) -> bool {
        self.locations.get(tables, glyph).1 > 0
    }

    /// `FT_Set_Pixel_Sizes`, `FT_Select_Size`: gives `face->size->metrics`.
    pub fn set_size(&mut self, size: PixelSize) -> SizeMetrics {
        self.scaling = Scaling::new(size, &self.metrics, self.scaling.point_size);
        self.size_program = Readiness::Waiting;
        let (x_scale, y_scale) = self.scales();
        size_metrics(&self.metrics, x_scale, y_scale)
    }

    /// `x_scale` and `y_scale` of `face->size->metrics`: from font units to 64 for each pixel, with
    /// `FT_MulFix`
    pub fn scales(&self) -> (i64, i64) {
        self.scaling.face_scales
    }

    /// FreeType runs the program for the size again when a glyph is loaded with another render
    /// mode than the one before. The program does that for fonts with colors (COLR): it loads
    /// each glyph with `FT_LOAD_COLOR` first. To be called instead of that, before
    /// [`Self::load`].
    pub fn change_render_mode(&mut self) {
        if self.size_program == Readiness::Ready {
            self.size_program = Readiness::Waiting;
        }
    }

    /// What `load_truetype_glyph` finds before it looks at the outline: for glyphs with a bitmap
    pub fn header(&self, tables: &Tables, glyph: u32) -> Header {
        let (start, length) = self.locations.get(tables, glyph);
        let mut header = Header::default();
        if length > 0 {
            let bytes = tables.glyf.bytes.get(start..).unwrap_or_default();
            let Some(bytes) = bytes.get(..length).filter(|_| length >= 10) else {
                return header;
            };
            let field = |at| tables::i16_at(bytes, at).unwrap_or(0);
            header.has_contours = field(0) > 0;
            header.bottom = field(4);
        }
        let metrics = self.bearings.of_glyph(tables, glyph, 0);
        (header.left, header.advance) = (metrics.left, metrics.advance);
        header
    }

    /// `FT_Load_Glyph` with `FT_LOAD_MONOCHROME | FT_LOAD_TARGET_MONO | FT_LOAD_NO_AUTOHINT`, for
    /// a glyph without a bitmap. `None` if FreeType returns an error.
    pub fn load(&mut self, tables: &Tables, glyph: u32) -> Option<Glyph> {
        let is_hinted = self.prepare(tables, glyph).ok()?;
        self.load_prepared(tables, glyph, is_hinted)
    }

    /// `TT_Load_Glyph` after `tt_loader_init`
    fn load_prepared(&mut self, tables: &Tables, glyph: u32, is_hinted: bool) -> Option<Glyph> {
        let widths = self.widths(tables, is_hinted);
        let machine = self.machine.as_mut()?;
        let mut shape = std::mem::take(&mut self.shape);
        shape.clear();
        let mut loader = Loader {
            tables,
            locations: &self.locations,
            bearings: &self.bearings,
            scaling: self.scaling,
            machine,
            graphics: self.graphics,
            is_hinted,
            work: Work::new(),
            shape,
        };
        let result = loader.glyph(glyph);
        let is_given_up = loader.work.is_used_up();
        self.shape = loader.shape;
        result.ok().filter(|()| !is_given_up)?;
        let [left, right, ..] = self.shape.phantoms;
        let advance = match widths {
            Some(widths) => width(tables, widths, glyph)?,
            None => math::round(right.x.wrapping_sub(left.x)),
        };
        let graphics = &self.machine.as_ref()?.graphics;
        Some(Glyph {
            outline: outline(&self.shape, left.x, graphics),
            modes: self.shape.modes.clone(),
            advance: within_reach(advance),
        })
    }

    /// `FT_Get_Advance` with the same flags, which HarfBuzz uses: as from [`Self::load`]. Does
    /// not run the program of the glyph if the font has a list of widths (`hdmx`).
    pub fn advance(&mut self, tables: &Tables, glyph: u32) -> Option<i32> {
        let is_hinted = self.prepare(tables, glyph).ok()?;
        match self.widths(tables, is_hinted) {
            Some(widths) => width(tables, widths, glyph).map(within_reach),
            None => {
                let glyph = self.load_prepared(tables, glyph, is_hinted)?;
                Some(glyph.advance)
            }
        }
    }

    /// `tt_loader_init`: runs the programs that come before that of the glyph. Gives if the glyph
    /// is hinted.
    fn prepare(&mut self, tables: &Tables, glyph: u32) -> Result<bool, Broken> {
        if glyph >= self.glyph_count() || self.scaling.is_empty() {
            return Err(Broken);
        }
        if self.font_program == Readiness::Waiting {
            // `tt_size_init_bytecode`
            let count = tables::control_values(&tables.cvt).count();
            self.machine = Some(Machine::new(&self.limits, count));
            let result = self.run(tables, Owner::Font);
            self.font_program = result.into();
        }
        if self.font_program == Readiness::Broken {
            return Err(Broken);
        }
        if self.size_program == Readiness::Waiting {
            // `tt_size_run_prep`
            let scale = self.scaling.scale;
            let values = tables::control_values(&tables.cvt);
            if let Some(machine) = &mut self.machine {
                machine.reset(values.map(|value| mul_fix(value, scale)));
            }
            let result = self.run(tables, Owner::Size);
            self.size_program = result.into();
        }
        if self.size_program == Readiness::Broken {
            return Err(Broken);
        }
        if let Some(machine) = &mut self.machine {
            machine.begin();
        }
        let is_hinted = self.graphics.instruct_control & 1 == 0;
        if self.graphics.instruct_control & 2 != 0 {
            self.graphics = Graphics::default();
        }
        Ok(is_hinted)
    }

    /// Runs `fpgm` or `prep`, which have no glyph.
    fn run(&mut self, tables: &Tables, owner: Owner) -> Result<(), Broken> {
        self.graphics = Graphics::default();
        let program = if owner == Owner::Font {
            &tables.fpgm
        } else {
            &tables.prep
        };
        let machine = self.machine.as_mut().ok_or(Broken)?;
        if program.is_missing() {
            return Ok(());
        }
        let task = Task {
            owner,
            programs: Programs::new(tables, &[]),
            scaling: self.scaling,
            is_composite: false,
            zone_scale: (0, 0),
            graphics: self.graphics,
            glyph_count: self.locations.glyphs,
            axes: tables.variation_axes,
        };
        machine.run(&task, Zone::default(), &mut Work::new())?;
        self.graphics = machine.graphics.for_glyphs();
        Ok(())
    }

    /// `widthp`: where the widths of all glyphs for this size are in `hdmx`, if they are used
    fn widths(&self, tables: &Tables, is_hinted: bool) -> Option<usize> {
        if is_hinted && !tables::is_fixed_pitch(&tables.post) {
            self.device_widths.for_size(self.scaling.x_ppem)
        } else {
            None
        }
    }
}

fn width(tables: &Tables, widths: usize, glyph: u32) -> Option<i64> {
    let width = tables.hdmx.bytes.get(widths + glyph as usize)?;
    Some(i64::from(*width) * 64)
}

fn within_reach(value: i64) -> i32 {
    value.clamp(-FARTHEST, FARTHEST) as i32
}

/// The end of `TT_Load_Glyph`: the glyph begins at x = 0.
fn outline(shape: &Shape, left: i64, graphics: &Graphics) -> Outline {
    let place = |point: &Point| {
        (
            within_reach(point.x.wrapping_sub(left)),
            within_reach(point.y),
        )
    };
    let kind = |tag: &u8| {
        if tag & ON_CURVE != 0 {
            PointKind::On
        } else {
            PointKind::Conic
        }
    };
    let is_known = graphics.scan_control && matches!(graphics.scan_type, 0 | 1 | 4 | 5);
    Outline {
        points: shape.points.iter().map(place).collect(),
        kinds: shape
            .tags
            .iter()
            .take(shape.points.len())
            .map(kind)
            .collect(),
        ends: shape.ends.clone(),
        is_even_odd: false,
        drop_out: is_known.then_some(graphics.scan_type as u8),
    }
}
