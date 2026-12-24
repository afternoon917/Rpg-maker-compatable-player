/*
 * Additions to the original's benchmarks. In bench/bitmap.cpp all pictures are empty,
 * and its pixel format, unlike the one the Android app uses, has no fast way to fill
 * a rectangle. In bench/switches.cpp the compiler leaves out the read of a switch.
 * The Rust side with the same names is in rust/benches/ops.rs.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 */
#include <benchmark/benchmark.h>
#include "bitmap.h"
#include "game_switches.h"
#include "tone.h"

namespace {
template <typename F>
BitmapRef Picture(F&& pixel) {
	Bitmap::SetFormat(Bitmap::ChooseFormat(
		DynamicFormat(32, 0x00FF0000, 0x0000FF00, 0x000000FF, 0xFF000000, PF::NoAlpha)));
	auto picture = Bitmap::Create(320, 240);
	auto* pixels = static_cast<uint32_t*>(picture->pixels());
	for (uint32_t i = 0; i < 320 * 240; ++i) pixels[i] = pixel(i);
	return picture;
}

uint32_t Mixed(uint32_t i) {
	const uint32_t alpha = 1 + (i * 37) % 254;
	return alpha << 24 | (alpha / 2) << 16 | (alpha / 3) << 8 | (alpha / 4);
}

uint32_t Sprite(uint32_t i) {
	return i / 8 % 2 == 0 ? 0xff804020 : 0;
}

template <typename F>
void Run(benchmark::State& state, F&& draw) {
	auto dst = Picture([](uint32_t) { return 0; });
	dst->Fill(Color(200, 100, 50, 255));
	for (auto _ : state) draw(*dst);
}

void BlitPicture(benchmark::State& state, uint32_t (*pixel)(uint32_t), Opacity opacity) {
	auto src = Picture(pixel);
	Run(state, [&](Bitmap& dst) { dst.Blit(0, 0, *src, src->GetRect(), opacity); });
}

void BM_BlitMixed(benchmark::State& state) { BlitPicture(state, Mixed, Opacity::Opaque()); }
void BM_BlitMixedHalf(benchmark::State& state) { BlitPicture(state, Mixed, Opacity(128)); }
void BM_BlitMixedSplit(benchmark::State& state) { BlitPicture(state, Mixed, Opacity(255, 128, 8)); }
void BM_BlitSprite(benchmark::State& state) { BlitPicture(state, Sprite, Opacity::Opaque()); }
void BM_BlitSpriteHalf(benchmark::State& state) { BlitPicture(state, Sprite, Opacity(128)); }

void BM_TiledBlitMixed(benchmark::State& state) {
	auto src = Picture(Mixed);
	Run(state, [&](Bitmap& dst) {
		dst.TiledBlit(5, 5, Rect(0, 0, 32, 32), *src, dst.GetRect(), Opacity::Opaque());
	});
}

/** An operation with a picture of 320 x 240 pixels that is drawn often */
template <typename F>
void Draw(benchmark::State& state, uint32_t (*pixel)(uint32_t), F&& draw) {
	auto src = Picture(pixel);
	src->CheckPixels(Bitmap::Flag_ReadOnly);
	Run(state, [&](Bitmap& dst) { draw(dst, *src, src->GetRect()); });
}

// A map has 21 x 16 tiles
void BM_BlitTiles(benchmark::State& state) {
	Draw(state, Sprite, [](Bitmap& dst, Bitmap& src, Rect) {
		for (int y = 0; y < 240; y += 16) {
			for (int x = 0; x < 320; x += 16) dst.Blit(x, y, src, Rect(x, y, 16, 16), Opacity::Opaque());
		}
	});
}

void BM_BlitFastTiles(benchmark::State& state) {
	Draw(state, Sprite, [](Bitmap& dst, Bitmap& src, Rect) {
		for (int y = 0; y < 240; y += 16) {
			for (int x = 0; x < 320; x += 16) dst.BlitFast(x, y, src, Rect(x, y, 16, 16), Opacity::Opaque());
		}
	});
}

void BM_ZoomMixed(benchmark::State& state) {
	Draw(state, Mixed, [](Bitmap& dst, Bitmap& src, Rect rect) {
		dst.ZoomOpacityBlit(160, 120, 160, 120, src, rect, 1.5, 1.5, Opacity::Opaque());
	});
}

void BM_ZoomMixedHalf(benchmark::State& state) {
	Draw(state, Mixed, [](Bitmap& dst, Bitmap& src, Rect rect) {
		dst.ZoomOpacityBlit(160, 120, 160, 120, src, rect, 1.5, 1.5, Opacity(128));
	});
}

void BM_ZoomSprite(benchmark::State& state) {
	Draw(state, Sprite, [](Bitmap& dst, Bitmap& src, Rect rect) {
		dst.ZoomOpacityBlit(160, 120, 160, 120, src, rect, 0.8, 0.8, Opacity::Opaque());
	});
}

void BM_RotateMixed(benchmark::State& state) {
	Draw(state, Mixed, [](Bitmap& dst, Bitmap& src, Rect rect) {
		dst.RotateZoomOpacityBlit(160, 120, 160, 120, src, rect, 0.5, 1.0, 1.0, Opacity::Opaque());
	});
}

void BM_RotateSpriteHalf(benchmark::State& state) {
	Draw(state, Sprite, [](Bitmap& dst, Bitmap& src, Rect rect) {
		dst.RotateZoomOpacityBlit(160, 120, 160, 120, src, rect, 0.5, 1.5, 1.5, Opacity(128));
	});
}

void BM_WaverMixed(benchmark::State& state) {
	Draw(state, Mixed, [](Bitmap& dst, Bitmap& src, Rect rect) {
		dst.WaverBlit(0, 0, 1.0, 1.0, src, rect, 5, 1.0, Opacity::Opaque());
	});
}

void BM_FlipMixed(benchmark::State& state) {
	Draw(state, Mixed, [](Bitmap& dst, Bitmap& src, Rect rect) {
		dst.FlipBlit(0, 0, src, rect, true, false, Opacity::Opaque());
	});
}

void Tint(benchmark::State& state, uint32_t (*pixel)(uint32_t), Tone tone) {
	Draw(state, pixel, [&](Bitmap& dst, Bitmap& src, Rect rect) { dst.ToneBlit(0, 0, src, rect, tone, Opacity::Opaque()); });
}

void BM_ToneMixed(benchmark::State& state) { Tint(state, Mixed, Tone(100, 150, 200, 128)); }
void BM_ToneMixedGray(benchmark::State& state) { Tint(state, Mixed, Tone(100, 150, 200, 50)); }
void BM_ToneSprite(benchmark::State& state) { Tint(state, Sprite, Tone(100, 150, 200, 128)); }
void BM_ToneSpriteOnlyGray(benchmark::State& state) { Tint(state, Sprite, Tone(128, 128, 128, 50)); }

void BM_ToneScreen(benchmark::State& state) {
	Run(state, [](Bitmap& dst) {
		dst.ToneBlit(0, 0, dst, dst.GetRect(), Tone(100, 150, 200, 100), Opacity::Opaque());
	});
}

void BM_BlendMixed(benchmark::State& state) {
	Draw(state, Mixed, [](Bitmap& dst, Bitmap& src, Rect rect) {
		dst.BlendBlit(0, 0, src, rect, Color(200, 100, 50, 128), Opacity::Opaque());
	});
}

void BM_HueChangeMixed(benchmark::State& state) {
	Draw(state, Mixed, [](Bitmap& dst, Bitmap& src, Rect rect) { dst.HueChangeBlit(0, 0, src, rect, 100.0); });
}

// Like a glyph: only a part of the mask is not empty
void BM_MaskedGlyphs(benchmark::State& state) {
	auto mask = Picture([](uint32_t i) { return i * 7919 % 64 < 20 ? 0xff000000 : 0; });
	Draw(state, Mixed, [&](Bitmap& dst, Bitmap& src, Rect rect) {
		for (int y = 0; y < 240; y += 12) {
			for (int x = 0; x < 320; x += 12) dst.MaskedBlit(Rect(x, y, 12, 12), *mask, x, y, src, x, y);
		}
	});
}

void BM_FillRectOpaque(benchmark::State& state) {
	Run(state, [](Bitmap& dst) { dst.FillRect(dst.GetRect(), Color(255, 255, 255, 255)); });
}

void BM_FillRectHalf(benchmark::State& state) {
	Run(state, [](Bitmap& dst) { dst.FillRect(dst.GetRect(), Color(200, 100, 50, 128)); });
}

void BM_SwitchGetUsed(benchmark::State& state) {
	constexpr int size = 1024;
	volatile int x = 0;
	Game_Switches switches;
	switches.Set(size, false);
	int i = 0;
	for (auto _ : state) {
		x = switches.Get(i + 1);
		i = (i + 1) % size;
	}
}
}

BENCHMARK(BM_BlitMixed);
BENCHMARK(BM_BlitMixedHalf);
BENCHMARK(BM_BlitMixedSplit);
BENCHMARK(BM_BlitSprite);
BENCHMARK(BM_BlitSpriteHalf);
BENCHMARK(BM_TiledBlitMixed);
BENCHMARK(BM_BlitTiles);
BENCHMARK(BM_BlitFastTiles);
BENCHMARK(BM_ZoomMixed);
BENCHMARK(BM_ZoomMixedHalf);
BENCHMARK(BM_ZoomSprite);
BENCHMARK(BM_RotateMixed);
BENCHMARK(BM_RotateSpriteHalf);
BENCHMARK(BM_WaverMixed);
BENCHMARK(BM_FlipMixed);
BENCHMARK(BM_ToneMixed);
BENCHMARK(BM_ToneMixedGray);
BENCHMARK(BM_ToneSprite);
BENCHMARK(BM_ToneSpriteOnlyGray);
BENCHMARK(BM_ToneScreen);
BENCHMARK(BM_BlendMixed);
BENCHMARK(BM_HueChangeMixed);
BENCHMARK(BM_MaskedGlyphs);
BENCHMARK(BM_FillRectOpaque);
BENCHMARK(BM_FillRectHalf);
BENCHMARK(BM_SwitchGetUsed);
