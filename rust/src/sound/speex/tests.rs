use super::*;

/// All output of a stereo sound whose channels are the same
fn resample(speex: &mut Speex, input: &[i16], step: usize) -> Vec<i16> {
    let mut rest = input;
    let mut all = Vec::new();
    loop {
        let mut output = vec![0; step * 2];
        let (used, written) = speex.process(rest, &mut output);
        rest = &rest[used * 2..];
        all.extend_from_slice(&output[..written * 2]);
        if used == 0 && written == 0 {
            return all;
        }
    }
}

fn constant(frames: usize) -> Vec<i16> {
    vec![1000; frames * 2]
}

#[test]
fn a_constant_stays_one() {
    for quality in 0..=10 {
        for (input_rate, output_rate) in [(44100, 44100), (8000, 44100), (96000, 44100)] {
            let mut speex = Speex::new(2, input_rate, output_rate, quality).unwrap();
            speex.skip_zeros();
            let output = resample(&mut speex, &constant(2000), 100);
            let expected = 2000 * u64::from(output_rate) / u64::from(input_rate);
            let frames = output.len() as u64 / 2;
            assert!(frames.abs_diff(expected) < 1200, "{frames} of {expected}");
            // Away from the edges it is the constant again
            let middle = &output[output.len() / 2..][..20];
            assert!(middle.iter().all(|sample| sample.abs_diff(1000) < 20));
        }
    }
}

#[test]
fn nothing_to_do() {
    for (channels, input_rate, output_rate) in [(0, 1, 1), (1, 0, 1), (1, 1, 0)] {
        assert!(Speex::new(channels, input_rate, output_rate, 0).is_none());
    }
    assert!(Speex::new(usize::MAX, 1, 1, 0).is_none());
    assert!(Speex::new(1, 1, 1, 11).is_none());
}

/// Rates that change in all directions, up to ones that no filter can be made for
#[test]
fn odd_rates() {
    let rates = [
        1,
        7,
        100,
        4410000,
        12345 * 150,
        1 << 20,
        u32::MAX,
        3999999979,
    ];
    for quality in [0, 3, 9] {
        let mut speex = Speex::new(2, 44100, 44100, quality).unwrap();
        for step in 0..200 {
            let numerator = rates[step % rates.len()];
            let denominator = rates[step / 3 % rates.len()];
            speex.set_rate(numerator, denominator, numerator, denominator);
            let mut output = [0; 64];
            let (used, written) = speex.process(&constant(step % 50), &mut output);
            assert!(used <= step % 50 && written <= 32);
        }
    }
}

#[test]
fn a_shorter_filter_keeps_its_samples() {
    let mut speex = Speex::new(2, 44100, 44100, 3).unwrap();
    for rate in [44100, 400_000, 44100, 90_000, 500_000, 8000] {
        speex.set_rate(rate, 44100, rate, 44100);
        let mut output = [0; 20];
        speex.process(&constant(300), &mut output);
    }
    assert!(!speex.has_failed());
}

#[test]
fn halves_are_rounded_up() {
    let rounded = [
        -32767.6, -32767.0, -1.5, -1.4, -0.5, 0.4, 0.5, 32766.4, 32766.6,
    ]
    .map(to_sample);
    assert_eq!(rounded, [-32768, -32767, -1, -1, 0, 0, 1, 32766, 32767]);
}
