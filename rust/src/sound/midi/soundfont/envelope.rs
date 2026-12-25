//! Envelopes and slow oscillators: how the volume, pitch and filter of a note change with time.
//! They have a new value for each block of 64 frames. From FluidSynth 2.6.4
//! (`src/rvoice/fluid_adsr_env.h`, `fluid_lfo.h`), Copyright (C) 2003 Peter Hanappe and others,
//! LGPL 2.1 or later.

/// `fluid_adsr_env_section_t`
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Delay,
    Attack,
    Hold,
    Decay,
    Sustain,
    Release,
    Finished,
}

impl Section {
    fn next(self) -> Self {
        match self {
            Self::Delay => Self::Attack,
            Self::Attack => Self::Hold,
            Self::Hold => Self::Decay,
            Self::Decay => Self::Sustain,
            Self::Sustain => Self::Release,
            Self::Release | Self::Finished => Self::Finished,
        }
    }
}

/// How the value changes in a section: with each block it is multiplied with `factor` and
/// `step` is added, until `blocks` have passed or it leaves the limits.
#[derive(Clone, Copy, Debug)]
pub struct Course {
    pub blocks: u32,
    pub factor: f64,
    pub step: f64,
    pub min: f64,
    pub max: f64,
}

impl Course {
    const fn new(blocks: u32, factor: f64, step: f64, min: f64, max: f64) -> Self {
        Self {
            blocks,
            factor,
            step,
            min,
            max,
        }
    }

    pub const fn delay(blocks: u32) -> Self {
        Self::new(blocks, 0.0, 0.0, -1.0, 1.0)
    }

    /// The steps are single numbers in FluidSynth, so they are rounded to them.
    pub fn attack(blocks: u32) -> Self {
        Self::new(blocks, 1.0, f64::from(1.0 / blocks as f32), -1.0, 1.0)
    }

    pub const fn hold(blocks: u32) -> Self {
        Self::new(blocks, 1.0, 0.0, -1.0, 2.0)
    }

    pub fn decay(blocks: u32, sustain: f64) -> Self {
        let step = if blocks > 0 { down(blocks) } else { 0.0 };
        Self::new(blocks, 1.0, step, sustain, 2.0)
    }

    pub fn release(blocks: u32, max: f64) -> Self {
        Self::new(blocks, 1.0, down(blocks), 0.0, max)
    }
}

fn down(blocks: u32) -> f64 {
    f64::from(-1.0 / blocks as f32)
}

/// `fluid_adsr_env_t`
#[derive(Clone, Debug)]
pub struct Envelope {
    courses: [Course; 7],
    section: Section,
    /// Blocks since the start of the section
    blocks: u32,
    pub value: f64,
}

impl Default for Envelope {
    fn default() -> Self {
        let mut courses = [Course::delay(0); 7];
        courses[Section::Sustain as usize] = Course::hold(u32::MAX);
        courses[Section::Finished as usize] = Course::delay(u32::MAX);
        Self {
            courses,
            section: Section::Delay,
            blocks: 0,
            value: 0.0,
        }
    }
}

impl Envelope {
    pub fn reset(&mut self) {
        self.enter(Section::Delay);
        self.value = 0.0;
    }

    pub fn section(&self) -> Section {
        self.section
    }

    /// `fluid_adsr_env_set_section`. The value stays.
    pub fn enter(&mut self, section: Section) {
        self.section = section;
        self.blocks = 0;
    }

    pub fn set_course(&mut self, section: Section, course: Course) {
        self.courses[section as usize] = course;
    }

    /// `fluid_adsr_env_calc`: the value for the next block
    pub fn advance(&mut self) {
        let mut course = self.courses[self.section as usize];
        while self.blocks >= course.blocks {
            if self.section == Section::Decay {
                self.value = course.min * course.factor;
            }
            self.enter(self.section.next());
            course = self.courses[self.section as usize];
        }
        let value = course.factor * self.value + course.step;
        if value < course.min {
            self.value = course.min;
            self.enter(self.section.next());
        } else if value > course.max {
            self.value = course.max;
            self.enter(self.section.next());
        } else {
            self.value = value;
            self.blocks += 1;
        }
    }

    /// A part of `fluid_rvoice_local_retrigger_attack`: another attack that goes on from the
    /// value now, which can be more than 1
    pub fn attack_again(&mut self) {
        self.enter(Section::Attack);
        let course = &mut self.courses[Section::Attack as usize];
        if self.value <= 1.0 {
            *course = Course::attack(course.blocks);
        } else {
            course.step = -self.value / f64::from(course.blocks);
            course.min = 1.0;
            course.max = self.value;
        }
    }
}

/// `fluid_lfo_t`: a triangle wave from -1 to 1
#[derive(Clone, Debug, Default)]
pub struct Oscillator {
    /// Frames before it starts
    pub delay: u32,
    /// For each block
    step: f64,
    pub value: f64,
}

impl Oscillator {
    pub fn reset(&mut self) {
        self.value = 0.0;
        self.step = 0.0;
    }

    /// `fluid_lfo_set_incr`: another speed in the same direction
    pub fn set_step(&mut self, step: f64) {
        self.step = if self.step < 0.0 { -step } else { step };
    }

    /// `fluid_lfo_calc`, for the block that starts at `frame`
    pub fn advance(&mut self, frame: u32) {
        if frame < self.delay {
            return;
        }
        self.value += self.step;
        if self.value > 1.0 {
            self.step = -self.step;
            self.value = 2.0 - self.value;
        } else if self.value < -1.0 {
            self.step = -self.step;
            self.value = -2.0 - self.value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_follow_each_other() {
        let mut envelope = Envelope::default();
        envelope.set_course(Section::Delay, Course::delay(1));
        envelope.set_course(Section::Attack, Course::attack(2));
        envelope.set_course(Section::Hold, Course::hold(1));
        envelope.set_course(Section::Decay, Course::decay(4, 0.5));
        envelope.set_course(Section::Release, Course::release(2, 1.0));
        let mut next = || {
            envelope.advance();
            envelope.value
        };
        let values: Vec<f64> = (0..9).map(|_| next()).collect();
        // The decay ends one block after it has reached its lowest value.
        assert_eq!(values, [0.0, 0.5, 1.0, 1.0, 0.75, 0.5, 0.5, 0.5, 0.5]);
        envelope.enter(Section::Release);
        let values: Vec<_> = (0..3)
            .map(|_| {
                envelope.advance();
                (envelope.value, envelope.section())
            })
            .collect();
        assert_eq!(
            values,
            [
                (0.0, Section::Release),
                (0.0, Section::Finished),
                (0.0, Section::Finished)
            ]
        );
    }

    #[test]
    fn oscillator_turns_at_its_limits() {
        let mut oscillator = Oscillator {
            delay: 64,
            step: 0.75,
            value: 0.0,
        };
        let values: Vec<f64> = (0..6)
            .map(|block| {
                oscillator.advance(block * 64);
                oscillator.value
            })
            .collect();
        assert_eq!(values, [0.0, 0.75, 0.5, -0.25, -1.0, -0.25]);
    }
}
