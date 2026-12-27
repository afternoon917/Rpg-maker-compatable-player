//! Speed of the ported operations, in the same shape as the original `bench/*.cpp`.
//!
//! `cargo bench --bench ops -- [FILTER]` prints one line `NAME ns` per benchmark
//! whose name contains FILTER. `reference/bench_ops.py` compares with the original.
//! With `COUNT=N` in the environment only the benchmark FILTER runs, N times, for valgrind.

use std::f64::consts::PI;
use std::hint::black_box;
use std::time::{Duration, Instant};

use easyrpg::engine::font::{Font, Ink, Unit};
use easyrpg::engine::output;
use easyrpg::engine::rand::Rand;
use easyrpg::engine::switches::Switches;
use easyrpg::engine::text_draw::{self, Align};
use easyrpg::engine::variables::{Op, Variables};
use easyrpg::gfx::bitmap::Bitmap;
use easyrpg::gfx::color::{Color, Tone};
use easyrpg::gfx::mask::AlphaMask;
use easyrpg::gfx::opacity::Opacity;
use easyrpg::gfx::rect::Rect;
use easyrpg::gfx::transform::Effects;

const REPETITIONS: usize = 7;
const TIME: Duration = Duration::from_millis(20);

struct Bench {
    filter: String,
    count: Option<u64>,
}

impl Bench {
    /// Prints the median time of one call of `f` over all repetitions.
    fn run(&self, name: &str, mut f: impl FnMut()) {
        if !name.contains(&self.filter) {
            return;
        }
        if let Some(count) = self.count {
            if name == self.filter {
                (0..count).for_each(|_| f());
            }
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
        count: std::env::var("COUNT").ok().and_then(|n| n.parse().ok()),
    };
    variables(&bench);
    switches(&bench);
    bitmaps(&bench);
    blending(&bench);
    texts(&bench);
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

    let src = new(20, 20);
    bench.run("BM_StretchBlitRect", || {
        black_box(&mut dst).stretch_blit(&rect, black_box(&src), &src.rect(), opacity)
    });
    let src = new(60, 60);
    let (part, corner, center, zoom) = (src.rect(), (0, 0), (30, 30), (2.0, 2.0));
    bench.run("BM_ZoomOpacityBlit", || {
        let src = black_box(&src);
        black_box(&mut dst).zoom_opacity_blit(corner, center, src, &part, zoom, opacity)
    });
    bench.run("BM_RotateZoomOpacityBlit", || {
        let src = black_box(&src);
        black_box(&mut dst).rotate_zoom_opacity_blit(corner, center, src, &part, PI, zoom, opacity)
    });
    let src = new(320, 240);
    bench.run("BM_FlipBlit", || {
        black_box(&mut dst).flip_blit(0, 0, black_box(&src), &rect, true, true, opacity)
    });
    bench.run("BM_WaverBlit", || {
        black_box(&mut dst).waver_blit((0, 0), (2.0, 2.0), black_box(&src), &rect, 2, PI, opacity)
    });
    bench.run("BM_HueChangeBlit", || {
        black_box(&mut dst).hue_change_blit(0, 0, black_box(&src), &rect, 1.0)
    });
    let effects = Effects {
        zoom_x: 2.0,
        zoom_y: 2.0,
        angle: PI,
        waver_depth: 2,
        waver_phase: PI,
        ..Effects::default()
    };
    bench.run("BM_EffectsBlit", || {
        black_box(&mut dst).effects_blit(corner, corner, black_box(&src), &rect, opacity, &effects)
    });
    let tone = Tone::new(255, 255, 255, 128);
    bench.run("BM_ToneBlit", || {
        black_box(&mut dst).tone_blit(0, 0, black_box(&src), &rect, tone, opacity)
    });
    let white = Color::new(255, 255, 255, 255);
    bench.run("BM_BlendBlit", || {
        black_box(&mut dst).blend_blit(0, 0, black_box(&src), &rect, white, opacity)
    });
    bench.run("BM_Flip", || black_box(&mut dst).flip(true, true));
    let mask = AlphaMask::new(320, 240);
    bench.run("BM_MaskedBlit", || {
        black_box(&mut dst).masked_blit(&rect, black_box(&mask), (0, 0), &src, (0, 0))
    });
    bench.run("BM_MaskedColorBlit", || {
        black_box(&mut dst).masked_fill(&rect, black_box(&mask), (0, 0), white)
    });
    bench.run("BM_Blit2x", || {
        black_box(&mut dst).blit_2x(&rect, black_box(&src), &rect)
    });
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
    effects(bench, &mut dst, &mut mixed, &mut sprite);
    let color = Color::new(200, 100, 50, 128);
    bench.run("BM_FillRectHalf", || {
        black_box(&mut dst).fill_rect(&rect, color)
    });
}

/// The operations that change more than the position of the pixels.
fn effects(bench: &Bench, dst: &mut Bitmap, mixed: &mut Bitmap, sprite: &mut Bitmap) {
    mixed.detect_opacity();
    sprite.detect_opacity();
    let (rect, center) = (dst.rect(), (160, 120));
    let (opaque, half) = (Opacity::OPAQUE, Opacity::new(128));
    let mut run = |name: &str, src: &Bitmap, draw: &dyn Fn(&mut Bitmap, &Bitmap)| {
        bench.run(name, || draw(black_box(dst), black_box(src)));
    };
    let tiles = |size: i32| {
        (0..240).step_by(size as usize).flat_map(move |y| {
            let columns = (0..320).step_by(size as usize);
            columns.map(move |x| Rect::new(x, y, size, size))
        })
    };
    run("BM_BlitTiles", sprite, &|dst, src| {
        tiles(16).for_each(|tile| dst.blit(tile.x, tile.y, src, &tile, opaque));
    });
    run("BM_BlitFastTiles", sprite, &|dst, src| {
        tiles(16).for_each(|tile| dst.blit_fast(tile.x, tile.y, src, &tile, opaque));
    });
    run("BM_ZoomMixed", mixed, &|dst, src| {
        dst.zoom_opacity_blit(center, center, src, &rect, (1.5, 1.5), opaque);
    });
    run("BM_ZoomMixedHalf", mixed, &|dst, src| {
        dst.zoom_opacity_blit(center, center, src, &rect, (1.5, 1.5), half);
    });
    run("BM_ZoomSprite", sprite, &|dst, src| {
        dst.zoom_opacity_blit(center, center, src, &rect, (0.8, 0.8), opaque);
    });
    run("BM_RotateMixed", mixed, &|dst, src| {
        dst.rotate_zoom_opacity_blit(center, center, src, &rect, 0.5, (1.0, 1.0), opaque);
    });
    run("BM_RotateSpriteHalf", sprite, &|dst, src| {
        dst.rotate_zoom_opacity_blit(center, center, src, &rect, 0.5, (1.5, 1.5), half);
    });
    run("BM_WaverMixed", mixed, &|dst, src| {
        dst.waver_blit((0, 0), (1.0, 1.0), src, &rect, 5, 1.0, opaque);
    });
    run("BM_FlipMixed", mixed, &|dst, src| {
        dst.flip_blit(0, 0, src, &rect, true, false, opaque);
    });
    let mut tint = |name: &str, src: &Bitmap, [red, green, blue, gray]: [i32; 4]| {
        let tone = Tone::new(red, green, blue, gray);
        run(name, src, &|dst, src| {
            dst.tone_blit(0, 0, src, &rect, tone, opaque);
        });
    };
    tint("BM_ToneMixed", mixed, [100, 150, 200, 128]);
    tint("BM_ToneMixedGray", mixed, [100, 150, 200, 50]);
    tint("BM_ToneSprite", sprite, [100, 150, 200, 128]);
    tint("BM_ToneSpriteOnlyGray", sprite, [128, 128, 128, 50]);
    run("BM_ToneScreen", mixed, &|dst, _| {
        dst.tone(Tone::new(100, 150, 200, 100));
    });
    run("BM_BlendMixed", mixed, &|dst, src| {
        dst.blend_blit(0, 0, src, &rect, Color::new(200, 100, 50, 128), opaque);
    });
    run("BM_HueChangeMixed", mixed, &|dst, src| {
        dst.hue_change_blit(0, 0, src, &rect, 100.0);
    });
    let mut mask = AlphaMask::new(320, 240);
    for (i, alpha) in mask.alpha_mut().iter_mut().enumerate() {
        *alpha = if i * 7919 % 64 < 20 { 255 } else { 0 };
    }
    run("BM_MaskedGlyphs", mixed, &|dst, src| {
        for part in tiles(12) {
            let pos = (part.x, part.y);
            dst.masked_blit(&part, &mask, pos, src, pos);
        }
    });
}

/// `font.cpp` and `text.cpp` of the original
fn texts(bench: &Bench) {
    let font = Font::new(None, false);
    let unit = |character| Unit {
        glyph: u32::from(character),
        is_exfont: false,
    };
    bench.run("BM_FontSizeStr", || {
        let text = black_box("Alex landed a critical hit on Slime!");
        black_box(text_draw::size(black_box(&font), text));
    });
    bench.run("BM_FontSizeChar", || {
        black_box(black_box(&font).size(black_box(unit('\\'))));
    });

    let mut surface = new(240, 80);
    let system = Bitmap::new(160, 80, false).unwrap();
    let white = Color::new(255, 255, 255, 255);
    let mut character = |name: &str, letter, ink| {
        bench.run(name, || {
            black_box(font.render(
                black_box(&mut surface),
                (0, 0),
                black_box(unit(letter)),
                ink,
            ));
        });
    };
    character("BM_Render", '\\', Ink::System(&system, 0));
    character("BM_TextDrawCharSystem", 'X', Ink::System(&system, 0));
    character("BM_TextDrawCharColor", 'X', Ink::Color(white));

    let text = black_box("Alex $A landed a critical hit on Slime $B!");
    let ink = (&system, 0);
    bench.run("BM_TextDrawStrSystem", || {
        text_draw::draw(
            black_box(&mut surface),
            (0, 0),
            &font,
            ink,
            text,
            Align::Left,
        );
    });
    bench.run("BM_TextDrawStrColor", || {
        text_draw::draw_color(black_box(&mut surface), 0, 0, &font, white, text);
    });
}
