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
BENCHMARK(BM_FillRectOpaque);
BENCHMARK(BM_FillRectHalf);
BENCHMARK(BM_SwitchGetUsed);
