/*
 * headless ops: variables, switches, random numbers and picture operations.
 *
 * Every command reads a script from stdin and prints the results. The format is
 * described in reference/check_ops.py. The Rust port has the same commands in
 * rust/src/probe/ops.rs.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 */
#include "host.h"
#include "bitmap.h"
#include "game_config.h"
#include "game_switches.h"
#include "game_variables.h"
#include "output.h"
#include "player.h"
#include "rand.h"

#include <array>
#include <cinttypes>
#include <cstdio>
#include <iostream>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

namespace {
struct Usage {};
struct Refused {};

/** One line of a script: a word followed by words and numbers */
struct Line {
	std::vector<std::string> words;
	size_t next = 0;

	const std::string& Word() {
		if (next >= words.size()) throw Usage();
		return words[next++];
	}

	int Int() {
		const std::string& word = Word();
		size_t used = 0;
		long long value = 0;
		try {
			value = std::stoll(word, &used);
		} catch (const std::exception&) {
			throw Usage();
		}
		if (used != word.size() || value < INT32_MIN || value > INT32_MAX) throw Usage();
		return static_cast<int>(value);
	}

	Rect Rectangle() {
		int x = Int(), y = Int(), w = Int(), h = Int();
		return Rect(x, y, w, h);
	}

	Opacity Opac() {
		int top = Int(), bottom = Int(), split = Int();
		return Opacity(top, bottom, split);
	}

	bool Done() const { return next >= words.size(); }
};

template <typename F>
void EachLine(F&& f) {
	std::string text;
	while (std::getline(std::cin, text)) {
		Line line;
		std::istringstream in(text);
		for (std::string word; in >> word;) line.words.push_back(word);
		if (line.words.empty()) continue;
		f(line);
		if (!line.Done()) throw Usage();
	}
}

void PrintLog(LogLevel, std::string const& message, LogCallbackUserData) {
	std::printf("log %s\n", message.c_str());
}

Game_Variables* hooked_variables = nullptr;
Game_Switches* hooked_switches = nullptr;

// Refuses some values and writes the same or another variable, which can make the storage grow
bool VariableHook(int id, Game_Variables::Var_t value) {
	std::printf("hook %d %d\n", id, value);
	if (id % 5 < 2) {
		auto hook = hooked_variables->SetWriteHook(nullptr);
		hooked_variables->Set(id % 5 == 0 ? id + 3 : id, value / 2);
		hooked_variables->SetWriteHook(hook);
	}
	return value % 3 != 0;
}

void SwitchHook(int id) {
	std::printf("hook %d\n", id);
	if (id % 5 < 2) {
		auto hook = hooked_switches->SetWriteHook(nullptr);
		hooked_switches->Flip(id % 5 == 0 ? id + 3 : id);
		hooked_switches->SetWriteHook(hook);
	}
}

/** Commands that change the random number generator. @return whether it was one */
bool RandomCommand(const std::string& name, Line& line) {
	if (name == "seed") Rand::SeedRandomNumberGenerator(line.Int());
	else if (name == "lock") Rand::LockRandom(line.Int());
	else if (name == "unlock") Rand::UnlockRandom();
	else return false;
	return true;
}

void Random() {
	EachLine([](Line& line) {
		const std::string name = line.Word();
		if (RandomCommand(name, line)) return;
		if (name == "raw") {
			std::printf("%" PRIu32 "\n", static_cast<uint32_t>(Rand::GetRNG()()));
		} else if (name == "number") {
			int from = line.Int(), to = line.Int();
			std::printf("%d\n", Rand::GetRandomNumber(from, to));
		} else {
			throw Usage();
		}
	});
}

using V = Game_Variables;
struct VariableOp {
	const char* name;
	int (V::*one)(int, int);
	void (V::*range)(int, int, int);
	void (V::*variable)(int, int, int);
	void (V::*indirect)(int, int, int);
	void (V::*random)(int, int, int, int);
	void (V::*array)(int, int, int);
};
#define VARIABLE_OP(name, op) { name, &V::op, &V::op##Range, &V::op##RangeVariable, \
	&V::op##RangeVariableIndirect, &V::op##RangeRandom, &V::op##Array }
const VariableOp variable_ops[] = {
	VARIABLE_OP("=", Set), VARIABLE_OP("+", Add), VARIABLE_OP("-", Sub), VARIABLE_OP("*", Mult),
	VARIABLE_OP("/", Div), VARIABLE_OP("%", Mod), VARIABLE_OP("|", BitOr), VARIABLE_OP("&", BitAnd),
	VARIABLE_OP("^", BitXor), VARIABLE_OP("<<", BitShiftLeft), VARIABLE_OP(">>", BitShiftRight),
};

const VariableOp& FindOp(const std::string& name) {
	for (auto& op : variable_ops) {
		if (name == op.name) return op;
	}
	throw Usage();
}

void Variables() {
	auto v = std::make_unique<V>(V::min_2k3, V::max_2k3);
	EachLine([&](Line& line) {
		const std::string name = line.Word();
		if (RandomCommand(name, line)) return;
		hooked_variables = v.get();
		int result = 0;
		if (name == "new") {
			int min = line.Int(), max = line.Int();
			// The constructor would wait for a key and end the program
			if (min >= max) throw Refused();
			v = std::make_unique<V>(min, max);
			hooked_variables = v.get();
			result = v->GetMaxDigits();
		} else if (name == "data") {
			std::vector<int> data;
			while (!line.Done()) data.push_back(line.Int());
			v->SetData(data);
		} else if (name == "limit") {
			v->SetLowerLimit(line.Int());
			result = v->GetSizeWithLimit();
		} else if (name == "warnings") {
			v->SetWarning(line.Int());
		} else if (name == "hook") {
			v->SetWriteHook(line.Int() ? VariableHook : nullptr);
		} else if (name == "get") {
			result = v->Get(line.Int());
		} else if (name == "getindirect") {
			result = v->GetIndirect(line.Int());
		} else if (name == "valid") {
			result = v->IsValid(line.Int());
		} else if (name == "getrange" || name == "putrange") {
			int id = line.Int(), length = line.Int();
			if (name == "getrange") {
				auto range = v->GetRange(id, length);
				result = static_cast<int>(Fnv1a(range.data(), range.size() * 4));
			} else {
				for (int& value : v->GetWritableRange(id, length)) value = ++result;
			}
		} else if (name == "one") {
			auto& op = FindOp(line.Word());
			int id = line.Int(), value = line.Int();
			result = (v.get()->*op.one)(id, value);
		} else if (name == "range" || name == "variable" || name == "indirect" || name == "array") {
			auto& op = FindOp(line.Word());
			auto run = name == "range" ? op.range : name == "variable" ? op.variable
				: name == "indirect" ? op.indirect : op.array;
			int first = line.Int(), last = line.Int(), value = line.Int();
			(v.get()->*run)(first, last, value);
		} else if (name == "random") {
			auto& op = FindOp(line.Word());
			int first = line.Int(), last = line.Int(), min = line.Int(), max = line.Int();
			(v.get()->*op.random)(first, last, min, max);
		} else if (name == "dump") {
			for (int value : v->GetData()) std::printf("%d ", value);
			std::printf("\n");
		} else {
			int first = line.Int(), last = line.Int();
			if (name == "shuffle") v->ShuffleRange(first, last);
			else if (name == "reverse") v->ReverseRange(first, last);
			else {
				int value = line.Int();
				if (name == "enumerate") v->EnumerateRange(first, last, value);
				else if (name == "sort") v->SortRange(first, last, value != 0);
				else if (name == "swap") v->SwapArray(first, last, value);
				else if (name == "deref") v->DerefArray(first, last, value);
				else if (name == "shufflesync") v->ShuffleSyncRange(first, last, value);
				else if (name == "sortsync") v->SortSyncRange(first, last, value, line.Int() != 0);
				else throw Usage();
			}
		}
		auto& data = v->GetData();
		std::printf("%d %d %016" PRIx64 "\n", result, v->GetSize(), Fnv1a(data.data(), data.size() * 4));
	});
}

void Switches() {
	auto s = std::make_unique<Game_Switches>();
	EachLine([&](Line& line) {
		const std::string name = line.Word();
		hooked_switches = s.get();
		int result = 0;
		if (name == "new") {
			s = std::make_unique<Game_Switches>();
			hooked_switches = s.get();
		} else if (name == "data") {
			std::vector<bool> data;
			while (!line.Done()) data.push_back(line.Int() != 0);
			s->SetData(data);
		} else if (name == "limit") {
			s->SetLowerLimit(line.Int());
			result = s->GetSizeWithLimit();
		} else if (name == "warnings") {
			s->SetWarning(line.Int());
		} else if (name == "hook") {
			s->SetWriteHook(line.Int() ? SwitchHook : nullptr);
		} else if (name == "get") {
			result = s->GetInt(line.Int());
		} else if (name == "valid") {
			result = s->IsValid(line.Int());
		} else if (name == "set") {
			int id = line.Int();
			result = s->Set(id, line.Int() != 0);
		} else if (name == "flip") {
			result = s->Flip(line.Int());
		} else if (name == "setrange") {
			int first = line.Int(), last = line.Int();
			s->SetRange(first, last, line.Int() != 0);
		} else if (name == "fliprange") {
			int first = line.Int(), last = line.Int();
			s->FlipRange(first, last);
		} else {
			throw Usage();
		}
		std::vector<uint8_t> data(s->GetData().begin(), s->GetData().end());
		std::printf("%d %d %016" PRIx64 "\n", result, s->GetSize(), Fnv1a(data.data(), data.size()));
	});
}

/** Fills an image with runs of pixels, for `random` in the blit scripts */
void RandomPixels(Bitmap& bitmap, const std::string& kind, uint32_t seed) {
	uint64_t state = seed;
	auto next = [&]() {
		state += 0x9e3779b97f4a7c15ull;
		uint64_t z = (state ^ (state >> 30)) * 0xbf58476d1ce4e5b9ull;
		z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
		return static_cast<uint32_t>((z ^ (z >> 31)) >> 32);
	};
	const int choice = kind == "opaque" ? 0 : kind == "clear" ? 1 : kind == "onebit" ? 2 : kind == "mixed" ? 3 : kind == "any" ? 4 : -1;
	if (choice < 0) throw Usage();

	auto* pixels = static_cast<uint32_t*>(bitmap.pixels());
	const int count = pixels ? bitmap.GetWidth() * bitmap.GetHeight() : 0;
	int run = 0;
	int type = 0;
	for (int i = 0; i < count; ++i, --run) {
		if (run == 0) {
			run = 1 + next() % 20;
			type = next() % 4;
		}
		uint32_t pixel = next();
		if (choice == 0 || (choice > 1 && type == 0)) {
			pixel |= 0xff000000;
		} else if (choice == 1 || (choice < 4 && type == 1) || choice == 2) {
			pixel = 0;
		} else if (choice == 3) {
			const uint32_t a = pixel >> 24;
			pixel = a << 24 | ((pixel >> 16 & 0xff) * a / 255) << 16 | ((pixel >> 8 & 0xff) * a / 255) << 8 | (pixel & 0xff) * a / 255;
		} else if (type == 1) {
			pixel &= 0x00ffffff;
		}
		pixels[i] = pixel;
	}
}

void Rectangles(Line& line) {
	const std::string name = line.Word();
	Rect a = line.Rectangle();
	if (name == "size") {
		int width = line.Int(), height = line.Int();
		a.Adjust(width, height);
		std::printf("%d %d %d %d\n", a.x, a.y, a.width, a.height);
		return;
	}
	Rect b = line.Rectangle();
	if (name == "adjust") {
		a.Adjust(b);
		std::printf("%d %d %d %d\n", a.x, a.y, a.width, a.height);
	} else if (name == "sub") {
		a = a.GetSubRect(b);
		std::printf("%d %d %d %d\n", a.x, a.y, a.width, a.height);
	} else if (name == "outside") {
		std::printf("%d %d\n", a.IsOutOfBounds(b), a.IsEmpty());
	} else if (name == "pair") {
		bool some = Rect::AdjustRectangles(a, b, line.Rectangle());
		std::printf("%d %d %d %d %d %d %d %d %d\n", some, a.x, a.y, a.width, a.height, b.x, b.y, b.width, b.height);
	} else {
		throw Usage();
	}
}

void Blit() {
	// The same as LibretroUi: 0xAARRGGBB
	Bitmap::SetFormat(Bitmap::ChooseFormat(
		DynamicFormat(32, 0x00FF0000, 0x0000FF00, 0x000000FF, 0xFF000000, PF::NoAlpha)));

	std::array<BitmapRef, 16> bitmaps;
	EachLine([&](Line& line) {
		auto slot = [&]() -> BitmapRef& {
			int i = line.Int();
			if (i < 0 || i >= static_cast<int>(bitmaps.size())) throw Usage();
			return bitmaps[i];
		};
		auto image = [&]() -> Bitmap& {
			auto& bitmap = slot();
			if (!bitmap) throw Usage();
			return *bitmap;
		};
		const std::string name = line.Word();
		if (name == "rect") {
			Rectangles(line);
			return;
		}
		if (name == "new") {
			auto& bitmap = slot();
			int width = line.Int(), height = line.Int();
			bitmap = Bitmap::Create(width, height, line.Int() != 0);
			return;
		}
		Bitmap& dst = image();
		if (name == "opacity") {
			std::printf("%d\n", static_cast<int>(dst.ComputeImageOpacity()));
			return;
		}
		if (name == "rectopacity") {
			std::printf("%d\n", static_cast<int>(dst.ComputeImageOpacity(line.Rectangle())));
			return;
		}
		if (name == "readonly") {
			dst.CheckPixels(Bitmap::Flag_ReadOnly);
			std::printf("%d\n", static_cast<int>(dst.GetImageOpacity()));
			return;
		}
		if (name == "random") {
			const std::string kind = line.Word();
			RandomPixels(dst, kind, line.Int());
		} else if (name == "clear") {
			dst.Clear();
		} else if (name == "clearrect") {
			dst.ClearRect(line.Rectangle());
		} else if (name == "fill" || name == "fillrect") {
			Rect rect = name == "fill" ? Rect() : line.Rectangle();
			int r = line.Int(), g = line.Int(), b = line.Int(), a = line.Int();
			if (name == "fill") dst.Fill(Color(r, g, b, a));
			else dst.FillRect(rect, Color(r, g, b, a));
		} else if (name == "blit" || name == "fast") {
			int x = line.Int(), y = line.Int();
			Bitmap& src = image();
			Rect rect = line.Rectangle();
			Opacity opacity = line.Opac();
			// The port cannot draw an image on itself
			if (&src == &dst) throw Usage();
			if (name == "blit") dst.Blit(x, y, src, rect, opacity);
			else dst.BlitFast(x, y, src, rect, opacity);
		} else if (name == "tiled") {
			int ox = line.Int(), oy = line.Int();
			Bitmap& src = image();
			Rect src_rect = line.Rectangle(), dst_rect = line.Rectangle();
			Opacity opacity = line.Opac();
			if (&src == &dst) throw Usage();
			dst.TiledBlit(ox, oy, src_rect, src, dst_rect, opacity);
		} else {
			throw Usage();
		}
		std::printf("%016" PRIx64 "\n", Fnv1a(dst.pixels(), dst.pixels() ? dst.GetSize() : 0));
	});
}
}

int OpsMain(int argc, char** argv) {
	const std::string name = argc == 1 ? argv[0] : "";
	void (*run)() = name == "variables" ? Variables : name == "switches" ? Switches
		: name == "random" ? Random : name == "blit" ? Blit : nullptr;
	if (!run) {
		std::fputs("usage: headless ops variables|switches|random|blit < SCRIPT\n", stderr);
		return 2;
	}
	Player::player_config.log_enabled.Set(false);
	Output::SetLogCallback(PrintLog);
	try {
		run();
	} catch (const Usage&) {
		std::fputs("headless ops: wrong line\n", stderr);
		return 2;
	} catch (const Refused&) {
		std::fputs("headless ops: refused\n", stderr);
		return 1;
	}
	return 0;
}
