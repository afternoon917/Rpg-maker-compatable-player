//! Device check: shows that picture, touch, keys, sound, the drawer menu, panic
//! handling and restarts work with Rust behind the original Java code. It makes
//! way for the engine once that can draw a map.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::Ordering;
use std::time::Instant;

use crate::sdl::{self, App, Event, HEIGHT, SAMPLE_RATE, WIDTH};
use crate::{REQUESTS, guard};

type Pixels = Box<[u32; WIDTH * HEIGHT]>;

struct Log(Option<File>);

impl Log {
    fn new(args: &[String]) -> Self {
        let path = args
            .iter()
            .position(|a| a == "--log-file")
            .and_then(|i| args.get(i + 1));
        Log(path.and_then(|p| File::create(p).ok()))
    }

    fn line(&mut self, text: &str) {
        sdl::log(text);
        if let Some(file) = &mut self.0 {
            // A full disk must not stop the check.
            let _ = writeln!(file, "{text}");
        }
    }
}

/// Middle, 99th percentile and longest of the last frames in microseconds.
#[derive(Default)]
struct FrameTimes {
    samples: Vec<u32>,
    summary: (u32, u32, u32),
}

impl FrameTimes {
    const WINDOW: usize = 120;

    fn add(&mut self, micros: u32) {
        self.samples.push(micros);
        if self.samples.len() == Self::WINDOW {
            self.samples.sort_unstable();
            let last = Self::WINDOW - 1;
            self.summary = (
                self.samples[last / 2],
                self.samples[last * 99 / 100],
                self.samples[last],
            );
            self.samples.clear();
        }
    }
}

/// A short tone, quieter at both ends so that it does not click.
fn tone(frequency: f32) -> Vec<i16> {
    let count = SAMPLE_RATE / 5;
    (0..count)
        .flat_map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let edge = (i.min(count - i) as f32 / 500.0).min(1.0);
            let value = (t * frequency * std::f32::consts::TAU).sin() * edge * 9000.0;
            [value as i16; 2]
        })
        .collect()
}

fn fill_rect(pixels: &mut Pixels, x: i32, y: i32, w: i32, h: i32, color: u32) {
    let columns = x.clamp(0, WIDTH as i32) as usize..(x + w).clamp(0, WIDTH as i32) as usize;
    for row in y.clamp(0, HEIGHT as i32)..(y + h).clamp(0, HEIGHT as i32) {
        let start = row as usize * WIDTH;
        pixels[start + columns.start..start + columns.end].fill(color);
    }
}

fn draw(pixels: &mut Pixels, frame: u32, fingers: &BTreeMap<u64, (f32, f32)>) {
    // One-pixel lines around the edge show whether anything is cut off.
    fill_rect(pixels, 0, 0, WIDTH as i32, HEIGHT as i32, 0x00FF_FFFF);
    fill_rect(
        pixels,
        1,
        1,
        WIDTH as i32 - 2,
        HEIGHT as i32 - 2,
        0x0018_2038,
    );
    for (i, color) in [0x00E0_4040, 0x0040_C060, 0x0040_80F0]
        .into_iter()
        .enumerate()
    {
        fill_rect(pixels, 8 + 24 * i as i32, 210, 20, 20, color);
    }
    // Moves two pixels per frame, so dropped frames are visible.
    let x = (frame * 2 % (WIDTH as u32 - 16)) as i32;
    fill_rect(pixels, x, 180, 16, 16, 0x00FF_D040);
    for &(x, y) in fingers.values() {
        fill_rect(pixels, x as i32 - 12, y as i32 - 12, 24, 24, 0x00FF_60C0);
    }
}

pub fn run(args: &[String], launch: u32) -> Result<(), String> {
    let mut log = Log::new(args);
    log.line(&format!("start {launch}, arguments {args:?}"));
    let mut app = App::new("EasyRPG Rust")?;
    if let Some(error) = &app.audio_error {
        log.line(&format!("no sound: {error}"));
    }

    let mut pixels: Pixels = vec![0; WIDTH * HEIGHT]
        .into_boxed_slice()
        .try_into()
        .map_err(|_| "picture buffer".to_owned())?;
    let mut fingers = BTreeMap::new();
    let mut last_key = "-".to_owned();
    let mut last_touch = "-".to_owned();
    let mut note = "-".to_owned();
    let (mut frame, mut resumes, mut show_times) = (0_u32, 0_u32, true);
    let (mut work, mut whole) = (FrameTimes::default(), FrameTimes::default());
    let mut previous = Instant::now();

    'main: loop {
        while let Some(event) = app.poll() {
            match event {
                Event::Quit => break 'main,
                Event::KeyDown(key) => {
                    app.play(&tone(660.0));
                    last_key = format!("{key} down");
                }
                Event::KeyUp(key) => last_key = format!("{key} up"),
                Event::Touch { finger, x, y, down } => {
                    if down {
                        app.play(&tone(440.0));
                    }
                    last_touch = format!("{x:.0},{y:.0}");
                    fingers.insert(finger, (x, y));
                }
                Event::TouchEnd { finger } => {
                    fingers.remove(&finger);
                }
                Event::EnterBackground => log.line("background"),
                Event::EnterForeground => {
                    resumes += 1;
                    previous = Instant::now();
                    log.line("foreground");
                }
                Event::Resized => log.line(&format!("window {:?}", app.window_size())),
                Event::Other => {}
            }
        }
        if REQUESTS.end_game.swap(false, Ordering::Relaxed) {
            log.line("end game");
            break;
        }
        if REQUESTS.reset_game.swap(false, Ordering::Relaxed) {
            frame = 0;
            note = "reset".to_owned();
        }
        if REQUESTS.toggle_fps.swap(false, Ordering::Relaxed) {
            show_times = !show_times;
        }
        if REQUESTS.open_settings.swap(false, Ordering::Relaxed) {
            // Proves on the device that a bug in Rust code cannot kill the app.
            let caught = guard(|| panic!("test panic"));
            note = match caught {
                Ok(()) => "panic was lost".to_owned(),
                Err(text) => format!("caught: {text}"),
            };
            log.line(&note);
        }

        let began = Instant::now();
        draw(&mut pixels, frame, &fingers);
        work.add(began.elapsed().as_micros() as u32);

        let (w, h) = app.window_size();
        let sound = app.audio_error.as_deref().unwrap_or("ready");
        let mut lines = vec![
            format!("EasyRPG Rust device check, start {launch}"),
            format!("frame {frame}  window {w}x{h}"),
            format!("touch {last_touch}  fingers {}", fingers.len()),
            format!("key {last_key}"),
            format!("sound {sound}"),
            format!("resumed {resumes}x"),
            format!("last {note}"),
        ];
        if show_times {
            let ((a, b, c), (d, e, f)) = (work.summary, whole.summary);
            lines.push(format!("draw  us {a} / {b} / {c}"));
            lines.push(format!("frame us {d} / {e} / {f}"));
        }
        let text: Vec<_> = lines
            .into_iter()
            .enumerate()
            .map(|(row, line)| (8.0, 10.0 + 14.0 * row as f32, line))
            .collect();
        app.present(&pixels, &text)?;

        let now = Instant::now();
        whole.add((now - previous).as_micros() as u32);
        previous = now;
        frame = frame.wrapping_add(1);
    }
    log.line(&format!("finished after {frame} frames"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Pixels {
        vec![0; WIDTH * HEIGHT]
            .into_boxed_slice()
            .try_into()
            .expect("size")
    }

    #[test]
    fn rectangles_are_clipped_to_the_picture() {
        let mut pixels = blank();
        fill_rect(&mut pixels, -5, -5, 10, 10, 1);
        fill_rect(&mut pixels, WIDTH as i32 - 5, HEIGHT as i32 - 5, 50, 50, 1);
        fill_rect(&mut pixels, 500, 500, 10, 10, 1);
        assert_eq!(pixels.iter().filter(|&&p| p == 1).count(), 25 + 25);
        assert_eq!(pixels[4 * WIDTH + 4], 1);
        assert_eq!(pixels[4 * WIDTH + 5], 0);
    }

    #[test]
    fn frame_times_report_middle_and_extremes() {
        let mut times = FrameTimes::default();
        for i in 1..=120 {
            times.add(i);
        }
        assert_eq!(times.summary, (60, 118, 120));
    }

    #[test]
    fn panics_become_text() {
        assert_eq!(guard(|| -> () { panic!("a {}", 1) }), Err("a 1".to_owned()));
        assert_eq!(guard(|| 5), Ok(5));
    }
}
