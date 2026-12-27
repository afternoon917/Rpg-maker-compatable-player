//! `src/period.c`.

use super::format::PeriodType;

const BASE: f64 = 13696.0;

fn round(value: f64) -> f64 {
    if value >= 0.0 {
        (value + 0.5).floor()
    } else {
        (value - 0.5).ceil()
    }
}

/// `libxmp_note_to_period`
pub fn note_to_period(kind: PeriodType, note: i32, finetune: i32) -> f64 {
    let d = f64::from(note) + f64::from(finetune) / 128.0;
    match kind {
        PeriodType::Linear => (240.0 - d) * 16.0,
        PeriodType::Amiga | PeriodType::ModRange => BASE / 2.0f64.powf(d / 12.0),
    }
}

/// `libxmp_note_to_period_mix`
pub fn note_to_period_mix(note: i32, bend: i32) -> f64 {
    let d = f64::from(note) + f64::from(bend) / 12800.0;
    BASE / 2.0f64.powf(d / 12.0)
}

/// `libxmp_period_to_note`
pub fn period_to_note(period: i32) -> i32 {
    if period <= 0 {
        return 0;
    }
    let note = 12.0 * (BASE / f64::from(period)).ln() / std::f64::consts::LN_2;
    round(note) as i32 + 1
}

/// `libxmp_period_to_bend`
pub fn period_to_bend(kind: PeriodType, period: f64, note: i32) -> i32 {
    if note == 0 || period < 0.1 {
        return 0;
    }
    match kind {
        PeriodType::Linear => {
            (100.0 * (8.0 * (f64::from((240 - note).wrapping_mul(16)) - period))) as i32
        }
        PeriodType::Amiga | PeriodType::ModRange => {
            let base = note_to_period(kind, note, 0);
            round(100.0 * (1536.0 / std::f64::consts::LN_2) * (base / period).ln()) as i32
        }
    }
}
