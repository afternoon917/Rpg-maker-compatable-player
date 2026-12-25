//! The numbers that make an instrument: `FMPARAMETER` and `DRUMPARAMETER` of `src/midisynth.h`.

/// One of the four sine waves of a voice, with the names of the Yamaha chips
#[derive(Clone, Copy, Debug)]
pub(super) struct OperatorTone {
    /// Attack, decay, sustain and release rate
    pub ar: u8,
    pub dr: u8,
    pub sr: u8,
    pub rr: u8,
    /// Sustain and total level
    pub sl: u8,
    pub tl: u8,
    /// How much higher keys are shorter
    pub ks: u8,
    /// Multiple of the frequency of the note
    pub ml: u8,
    /// Detune
    pub dt: u8,
    /// How much the low frequency oscillator changes its level
    pub ams: u8,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Tone {
    /// Which operators modulate which: 0 to 7
    pub algorithm: u8,
    /// How much the first operator modulates itself: 0 to 7
    pub feedback: u8,
    /// Frequency of the low frequency oscillator: 0 to 7
    pub lfo: u8,
    pub operators: [OperatorTone; 4],
}

#[derive(Clone, Copy, Debug)]
pub(super) struct DrumTone {
    /// The note that is played, whatever the key of the drum is
    pub key: u8,
    /// 0 is left and 16383 right.
    pub panpot: u16,
    /// A new drum silences those with the same number.
    pub group: u8,
    pub tone: Tone,
}

pub(super) const fn tone(algorithm: u8, feedback: u8, lfo: u8, rows: [[u8; 10]; 4]) -> Tone {
    const fn operator(row: [u8; 10]) -> OperatorTone {
        let [ar, dr, sr, rr, sl, tl, ks, ml, dt, ams] = row;
        OperatorTone {
            ar,
            dr,
            sr,
            rr,
            sl,
            tl,
            ks,
            ml,
            dt,
            ams,
        }
    }
    let [first, second, third, fourth] = rows;
    Tone {
        algorithm,
        feedback,
        lfo,
        operators: [
            operator(first),
            operator(second),
            operator(third),
            operator(fourth),
        ],
    }
}

pub(super) const fn drum(key: u8, panpot: u16, group: u8, tone: Tone) -> DrumTone {
    DrumTone {
        key,
        panpot,
        group,
        tone,
    }
}
