//! How many frames of the game are due in each picture: `src/game_clock.cpp`.

use std::time::Duration;

use crate::engine::env::FPS;

/// What is made up for in one picture. After a longer break the game goes on where it was.
const MAX_ACCUMULATED: Duration = Duration::from_millis(200);
/// Damping of the measured pictures in a second
const FPS_SMOOTH: f32 = 2.0 / 121.0;

/// Times are those since any fixed moment.
#[derive(Debug, Default)]
pub struct Clock {
    frame_time: Duration,
    accumulator: Duration,
    /// Frames of the game in a second. The Maniac patch can change it.
    target_fps: u32,
    /// 1 or that of the fast forward keys
    speed: u32,
    fps: f32,
}

impl Clock {
    /// `now` is the start of the first picture.
    pub fn new(now: Duration) -> Self {
        Self {
            frame_time: now,
            target_fps: FPS as u32,
            speed: 1,
            ..Self::default()
        }
    }

    /// `ResetFrame`: nothing is due, whatever happened since the last picture.
    pub fn reset(&mut self, now: Duration) {
        self.frame_time = now;
        self.accumulator = Duration::ZERO;
    }

    /// `OnNextFrame`, called once in each picture
    pub fn next_picture(&mut self, now: Duration) {
        let passed = now.saturating_sub(self.frame_time);
        self.frame_time = now;
        self.accumulator = (self.accumulator + passed * self.speed)
            // Several frames of the fast forward are one of the game
            .min(MAX_ACCUMULATED * self.speed);
        // A picture at the moment of the reset says nothing
        if !passed.is_zero() {
            let fps = 1.0 / passed.as_secs_f32();
            self.fps = self.fps * FPS_SMOOTH + fps * (1.0 - FPS_SMOOTH);
        }
    }

    /// `NextGameTimeStep`: whether one more frame is due in this picture
    pub fn next_step(&mut self) -> bool {
        let step = Duration::from_nanos(1_000_000_000 / u64::from(self.target_fps.max(1)));
        let is_due = self.accumulator >= step;
        if is_due {
            self.accumulator -= step;
        }
        is_due
    }

    /// The start of this picture
    pub fn frame_time(&self) -> Duration {
        self.frame_time
    }

    pub fn speed(&self) -> u32 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: u32) {
        self.speed = speed;
    }

    pub fn target_fps(&self) -> u32 {
        self.target_fps
    }

    pub fn set_target_fps(&mut self, fps: u32) {
        self.target_fps = fps;
    }

    /// Pictures in a second
    pub fn fps(&self) -> f32 {
        self.fps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of the game in each picture of a display with `rate` pictures in a second.
    fn steps(clock: &mut Clock, start: Duration, rate: u32, pictures: u32) -> Vec<usize> {
        let picture = |number| start + Duration::from_secs(1) * number / rate;
        (1..=pictures)
            .map(|number| {
                clock.next_picture(picture(number));
                std::iter::from_fn(|| clock.next_step().then_some(())).count()
            })
            .collect()
    }

    #[test]
    fn sixty_frames_in_a_second_on_every_display() {
        for (rate, most) in [(24, 3), (30, 3), (60, 2), (90, 1), (120, 1), (144, 1)] {
            let mut clock = Clock::new(Duration::ZERO);
            let steps = steps(&mut clock, Duration::ZERO, rate, 10 * rate);
            let sum = steps.iter().sum::<usize>();
            assert!((599..=600).contains(&sum), "{rate}: {sum}");
            assert!(steps.iter().all(|&count| count <= most), "{rate}");
            assert!((clock.fps() - rate as f32).abs() < 0.5, "{rate}");
        }
    }

    #[test]
    fn a_long_break_is_not_made_up_for() {
        let mut clock = Clock::new(Duration::ZERO);
        let start = Duration::from_secs(60);
        assert_eq!(steps(&mut clock, start, 60, 3), [12, 1, 1]);
        clock.reset(Duration::from_secs(120));
        assert_eq!(steps(&mut clock, Duration::from_secs(120), 60, 2), [1, 1]);
        // A picture can start at the moment of the reset
        clock.reset(Duration::from_secs(180));
        clock.next_picture(Duration::from_secs(180));
        assert!((clock.fps() - 60.0).abs() < 1.0, "{}", clock.fps());
    }

    #[test]
    fn fast_forward() {
        let mut clock = Clock::new(Duration::ZERO);
        clock.set_speed(3);
        assert_eq!(
            steps(&mut clock, Duration::ZERO, 60, 60)
                .iter()
                .sum::<usize>(),
            180
        );
        let later = Duration::from_secs(10);
        assert_eq!(steps(&mut clock, later, 60, 1), [36]);
    }

    #[test]
    fn a_game_with_another_speed() {
        let mut clock = Clock::new(Duration::ZERO);
        clock.set_target_fps(90);
        let steps = steps(&mut clock, Duration::ZERO, 60, 60);
        assert_eq!(steps.iter().sum::<usize>(), 90);
        assert!(steps.iter().all(|&count| count <= 2));
    }
}
