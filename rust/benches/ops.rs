//! Speed of the ported operations, in the same shape as the original `bench/*.cpp`.
//!
//! `cargo bench --bench ops -- [FILTER]` prints one line `NAME ns` per benchmark
//! whose name contains FILTER. `reference/bench_ops.py` compares with the original.

use std::hint::black_box;
use std::time::{Duration, Instant};

use easyrpg::engine::output;
use easyrpg::engine::rand::Rand;
use easyrpg::engine::switches::Switches;
use easyrpg::engine::variables::{Op, Variables};
use easyrpg::gfx::bitmap::{Bitmap, Color};
use easyrpg::gfx::opacity::Opacity;
use easyrpg::gfx::rect::Rect;

const REPETITIONS: usize = 7;
const TIME: Duration = Duration::from_millis(20);

struct Bench {
    filter: String,
}

impl Bench {
    /// Prints the median time of one call of `f` over all repetitions.
    fn run(&self, name: &str, mut f: impl FnMut()) {
        if !name.contains(&self.filter) {
            return;
        }
        let mut measure = |count: u64| {
            let start = Instant::now();
            for _ in 0..count {
                f();
            }
            start.elapsed()
        };
        let mut count = 1;
        while measure(count) < TIME / 2 {
            count *= 2;
        }
        let mut times: Vec<_> = (0..REPETITIONS)
            .map(|_| measure(count).as_nanos() as f64 / count as f64)
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{name} {:.2}", times[REPETITIONS / 2]);
    }
}

/// Number of variables and switches.
const SIZE: i32 = 1024;

fn main() {
    // Creating the variables and switches is an invalid write, which is a message
    output::set_callback(|_, _| {});
    // cargo passes --bench
    let filter = std::env::args().skip(1).find(|arg| !arg.starts_with("--"));
    let bench = Bench {
        filter: filter.unwrap_or_default(),
    };
    variables(&bench);
    switches(&bench);
    bitmaps(&bench);
    blending(&bench);
}

/// Calls `op` with the numbers from 1 to [`SIZE`] in turn.
fn variable(bench: &Bench, name: &str, mut op: impl FnMut(&mut Variables, i32)) {
    let mut v = Variables::new(Variables::MIN_2K3, Variables::MAX_2K3).unwrap();
    v.op_range(1, SIZE, Op::Set, 1);
    let mut i = 0;
    bench.run(name, || {
        // The compiler must neither leave out writes nor use the limits it knows
        op(black_box(&mut v), i + 1);
        i = (i + 1) % SIZE;
    });
}

fn variables(bench: &Bench) {
    variable(bench, "BM_VariableGet", |v, id| {
        black_box(v.get(id));
    });
    // One closure for every operation, like the functions of the original
    macro_rules! ops {
        ($($name:literal $op:ident)*) => {$(
            variable(bench, concat!("BM_Variable", $name), |v, id| {
                black_box(v.op(id, Op::$op, id));
            });
            variable(bench, concat!("BM_Variable", $name, "Range"), |v, value| {
                v.op_range(1, SIZE, Op::$op, value)
            });
        )*};
    }
    ops!("Set" Set "Add" Add "Sub" Sub "Mult" Mult "Div" Div "Mod" Mod);
    variable(bench, "BM_VariableSetRangeVariable", |v, id| {
        v.op_range_variable(1, SIZE, Op::Set, id)
    });
    variable(bench, "BM_VariableSetRangeVariableIndirect", |v, id| {
        v.op_range_indirect(1, SIZE, Op::Set, id)
    });
    let mut rand = Rand::default();
    variable(bench, "BM_VariableSetRangeRandom", |v, _| {
        v.op_range_random(1, SIZE, Op::Set, (-100, 100), &mut rand)
    });
}

fn switch(bench: &Bench, name: &str, mut op: impl FnMut(&mut Switches, i32, bool)) {
    let mut s = Switches::default();
    s.set(SIZE, false);
    let mut i = 0;
    bench.run(name, || {
        op(black_box(&mut s), i + 1, i != 0);
        i = (i + 1) % SIZE;
    });
}

fn switches(bench: &Bench) {
    switch(bench, "BM_SwitchGetUsed", |s, id, _| {
        black_box(s.get(id));
    });
    switch(bench, "BM_SwitchSet", |s, id, value| {
        black_box(s.set(id, value));
    });
    switch(bench, "BM_SwitchFlip", |s, id, _| {
        black_box(s.flip(id));
    });
    switch(bench, "BM_SwitchSetRange", |s, _, value| {
        s.set_range(1, SIZE, value)
    });
    switch(bench, "BM_SwitchFlipRange", |s, _, _| s.flip_range(1, SIZE));
}

fn new(width: i32, height: i32) -> Bitmap {
    Bitmap::new(width, height, true).unwrap()
}

/// The pictures are empty like in the original. That makes blits as fast as they
/// can be, see [`blending`] for real contents.
fn bitmaps(bench: &Bench) {
    let opacity = black_box(Opacity::OPAQUE);
    let screen = new(320, 240);
    let rect = screen.rect();
    bench.run("BM_ComputeImageOpacity", || {
        black_box(black_box(&screen).compute_opacity(&rect));
    });
    let chipset = new(480, 256);
    bench.run("BM_ComputeImageOpacityChipset", || {
        for y in (0..256).step_by(16) {
            for x in (0..480).step_by(16) {
                black_box(black_box(&chipset).compute_opacity(&Rect::new(x, y, 16, 16)));
            }
        }
    });
    bench.run("BM_Create", || {
        black_box(new(320, 240));
    });

    let mut dst = new(320, 240);
    let src = new(320, 240);
    bench.run("BM_Blit", || {
        black_box(&mut dst).blit(0, 0, black_box(&src), &rect, opacity)
    });
    bench.run("BM_BlitFast", || {
        black_box(&mut dst).blit_fast(0, 0, black_box(&src), &rect, opacity)
    });
    let src = new(16, 16);
    bench.run("BM_TiledBlit", || {
        black_box(&mut dst).tiled_blit((0, 0), &src.rect(), black_box(&src), &src.rect(), opacity)
    });
    let src = new(64, 64);
    let part = Rect::new(32, 32, 16, 16);
    bench.run("BM_TiledBlitOffset", || {
        black_box(&mut dst).tiled_blit((32, 32), &part, black_box(&src), &src.rect(), opacity)
    });

    let white = Color::new(255, 255, 255, 255);
    bench.run("BM_Fill", || black_box(&mut dst).fill(white));
    bench.run("BM_FillRectOpaque", || {
        black_box(&mut dst).fill_rect(&rect, white)
    });
    bench.run("BM_Clear", || black_box(&mut dst).clear());
    bench.run("BM_ClearRect", || black_box(&mut dst).clear_rect(&rect));
}

/// Pictures with contents. The original side is `reference/bench_host/extra.cpp`.
fn blending(bench: &Bench) {
    let mut dst = new(320, 240);
    let rect = dst.rect();
    dst.fill(Color::new(200, 100, 50, 255));
    let mut mixed = new(320, 240);
    for (i, pixel) in mixed.pixels_mut().iter_mut().enumerate() {
        let alpha = 1 + (i as u32 * 37) % 254;
        *pixel = alpha << 24 | (alpha / 2) << 16 | (alpha / 3) << 8 | (alpha / 4);
    }
    // Like characters and tiles: 8 opaque pixels, then 8 empty ones
    let mut sprite = new(320, 240);
    for (i, pixel) in sprite.pixels_mut().iter_mut().enumerate() {
        *pixel = if i / 8 % 2 == 0 { 0xff80_4020 } else { 0 };
    }
    let mut run = |name: &str, src: &Bitmap, opacity: Opacity| {
        bench.run(name, || {
            black_box(&mut dst).blit(0, 0, black_box(src), &rect, black_box(opacity))
        });
    };
    let half = Opacity::new(128);
    run("BM_BlitMixed", &mixed, Opacity::OPAQUE);
    run("BM_BlitMixedHalf", &mixed, half);
    run("BM_BlitMixedSplit", &mixed, Opacity::split(255, 128, 8));
    run("BM_BlitSprite", &sprite, Opacity::OPAQUE);
    run("BM_BlitSpriteHalf", &sprite, half);
    let mut run = |name: &str, src: &Bitmap| {
        bench.run(name, || {
            black_box(&mut dst).tiled_blit(
                (5, 5),
                &Rect::new(0, 0, 32, 32),
                black_box(src),
                &rect,
                Opacity::OPAQUE,
            )
        });
    };
    run("BM_TiledBlitMixed", &mixed);
    let color = Color::new(200, 100, 50, 128);
    bench.run("BM_FillRectHalf", || {
        black_box(&mut dst).fill_rect(&rect, color)
    });
}
