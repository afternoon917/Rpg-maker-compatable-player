/*
 * headless text: encodings, text normalisation and INI files.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 *
 * Usage: headless text COMMAND, the cases come line by line on stdin, texts and
 * bytes as hex in both directions
 *   decode ENC      bytes in the encoding -> UTF-8 (lcf::Encoder)
 *   encode ENC      UTF-8 -> bytes in the encoding
 *   normalize       UTF-8 -> lcf::ReaderUtil::Normalize
 *   characters      bytes -> all characters that Utils::UTF8Next finds, but NUL
 *   lines           bytes -> one line for each Utils::ReadLine, then "end"
 *   placeholders    template, letters, value of each letter -> Utils::ReplacePlaceholders;
 *                   separated by tabs, the letters are not in hex
 *   detect          bytes -> name=confidence of every match that ucsdet_detectAll finds, then
 *                   ">" and the names from lcf::ReaderUtil::DetectEncodings
 *   detect-database content of an RPG_RT.ldb -> the names from DetectEncodings for it
 *   ini FILE        kind, section, name, default; separated by tabs and not in hex.
 *                   get and string print hex, integer, boolean, has, section and error
 *                   (number of the first bad line) a number
 *   encoding FILE   no stdin; prints the encoding that an RPG_RT.ini sets and the title
 *                   of the game in it (read as 1252 when no encoding is set)
 *
 *   draw [EXFONT]   draws texts (Text::Draw), with the file as the extra font of the game.
 *                   Each line is a command with numbers and texts in hex ("-" for none):
 *                     dest W H TRANSPARENT SEED      a new picture to draw on
 *                     system W H TRANSPARENT SEED    a new system graphic
 *                     font ENCODING MINCHO           the default font
 *                     glyph X Y COLOR CODE EXFONT    prints advance and hash
 *                     glyphc X Y R G B A CODE EXFONT
 *                     text X Y COLOR ALIGN TEXT      prints width, height and hash
 *                     textc X Y R G B A TEXT
 *                     rectc X Y W H R G B A ALIGN TEXT   Bitmap::TextDraw in a rectangle
 *                     size TEXT                      prints width and height
 *                     glyphsize CODE EXFONT
 *                     wrap LIMIT TEXT                prints every line of
 *                                                    Game_Message::WordWrap and their number
 *                     chars FIRST COUNT COLOR EXFONT each code on the picture as it was
 *                                                    before; prints one hash of all
 *                     bench N X Y COLOR TEXT         the text N times, for measurements
 *                   The hash is FNV-1a over all pixels of the picture.
 */
#include "host.h"

#include "bitmap.h"
#include "cache.h"
#include "font.h"
#include "game_message.h"
#include "options.h"
#include "output.h"
#include "player.h"
#include "text.h"
#include "utils.h"
#include <lcf/encoder.h>
#include <lcf/inireader.h>
#include <lcf/ldb/reader.h>
#include <lcf/reader_util.h>
#include <unicode/ucsdet.h>

#include <cstdio>
#include <algorithm>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>

namespace {
int Digit(char c) {
	if (c >= '0' && c <= '9') return c - '0';
	if (c >= 'a' && c <= 'f') return c - 'a' + 10;
	return -1;
}

bool FromHex(const std::string& hex, std::string& out) {
	out.clear();
	if (hex.size() % 2) return false;
	for (size_t i = 0; i < hex.size(); i += 2) {
		int hi = Digit(hex[i]), lo = Digit(hex[i + 1]);
		if (hi < 0 || lo < 0) return false;
		out += static_cast<char>(hi << 4 | lo);
	}
	return true;
}

void PrintHex(std::string_view bytes) {
	static std::string line;
	line.clear();
	for (unsigned char c : bytes) {
		line += "0123456789abcdef"[c >> 4];
		line += "0123456789abcdef"[c & 15];
	}
	line += '\n';
	std::fwrite(line.data(), 1, line.size(), stdout);
}

int Refused(const char* why) {
	std::fprintf(stderr, "%s\n", why);
	return 1;
}

// Calls f(line) for every line of stdin until one returns false.
template <typename F>
int EachLine(F&& f) {
	std::ios::sync_with_stdio(false);
	std::string line;
	while (std::getline(std::cin, line)) {
		if (!f(line)) return Refused("bad line");
	}
	return 0;
}

// Calls f(bytes) for every line of stdin.
template <typename F>
int EachHexLine(F&& f) {
	std::string bytes;
	return EachLine([&](const std::string& line) {
		if (!FromHex(line, bytes)) return false;
		f(bytes);
		return true;
	});
}

std::vector<std::string> Fields(const std::string& line) {
	std::vector<std::string> fields(1);
	for (char c : line) {
		if (c == '\t') {
			fields.emplace_back();
		} else {
			fields.back() += c;
		}
	}
	return fields;
}

void Characters(const std::string& text) {
	std::u32string found;
	const char* iter = text.data();
	const char* const end = iter + text.size();
	while (iter != end) {
		auto next = Utils::UTF8Next(iter, end);
		if (next) found += static_cast<char32_t>(next.ch);
		iter = next.next;
	}
	PrintHex(Utils::EncodeUTF(found));
}

void Lines(const std::string& data) {
	std::istringstream stream(data);
	std::string line;
	while (Utils::ReadLine(stream, line)) PrintHex(line);
	std::puts("end");
}

bool Placeholders(const std::string& line) {
	auto fields = Fields(line);
	if (fields.size() < 2) fields.resize(2);
	std::string text;
	if (!FromHex(fields[0], text)) return false;
	std::vector<std::string> values(fields.size() - 2);
	for (size_t i = 0; i < values.size(); ++i) {
		if (!FromHex(fields[i + 2], values[i])) return false;
	}
	const std::vector<std::string_view> views(values.begin(), values.end());
	PrintHex(Utils::ReplacePlaceholders(text, Span<const char>(fields[1].data(), fields[1].size()),
		Span<const std::string_view>(views.data(), views.size())));
	return true;
}

bool Query(const lcf::INIReader& ini, const std::string& line) {
	const auto fields = Fields(line);
	if (fields.size() != 4) return false;
	const auto &kind = fields[0], &section = fields[1], &name = fields[2], &def = fields[3];
	if (kind == "get") {
		PrintHex(ini.Get(section, name, def));
	} else if (kind == "string") {
		PrintHex(ini.GetString(section, name, def));
	} else if (kind == "integer") {
		std::printf("%ld\n", ini.GetInteger(section, name, std::strtol(def.c_str(), nullptr, 10)));
	} else if (kind == "boolean") {
		std::printf("%d\n", ini.GetBoolean(section, name, def == "1"));
	} else if (kind == "has") {
		std::printf("%d\n", ini.HasValue(section, name));
	} else if (kind == "section") {
		std::printf("%d\n", ini.HasSection(section));
	} else if (kind == "error") {
		std::printf("%d\n", ini.ParseError());
	} else {
		return false;
	}
	return true;
}

void PrintNames(const std::vector<std::string>& names) {
	for (size_t i = 0; i < names.size(); ++i) std::printf("%s%s", i ? " " : "", names[i].c_str());
	std::puts("");
}

void Detect(const std::string& bytes) {
	UErrorCode status = U_ZERO_ERROR;
	auto* detector = ucsdet_open(&status);
	ucsdet_setText(detector, bytes.data(), bytes.size(), &status);
	int32_t count = 0;
	auto** matches = ucsdet_detectAll(detector, &count, &status);
	for (int32_t i = 0; matches && i < count; ++i) {
		std::printf("%s=%d ", ucsdet_getName(matches[i], &status), ucsdet_getConfidence(matches[i], &status));
	}
	ucsdet_close(detector);
	std::printf("> ");
	PrintNames(lcf::ReaderUtil::DetectEncodings(bytes));
}

bool DetectDatabase(const std::string& line) {
	std::string bytes;
	if (!FromHex(line, bytes)) return false;
	std::istringstream file(bytes);
	auto db = lcf::LDB_Reader::Load(file);
	if (!db) return false;
	PrintNames(lcf::ReaderUtil::DetectEncodings(*db));
	return true;
}

// Pixels that both programs make from the same numbers
void Pattern(Bitmap& bitmap, uint32_t seed) {
	auto* pixels = static_cast<uint32_t*>(bitmap.pixels());
	for (int y = 0; y < bitmap.height(); ++y) {
		for (int x = 0; x < bitmap.width(); ++x) {
			uint32_t h = seed * 2654435761u ^ static_cast<uint32_t>(x) * 73856093u ^ static_cast<uint32_t>(y) * 19349663u;
			h ^= h >> 13;
			h *= 0x5bd1e995u;
			h ^= h >> 15;
			const uint32_t kind = (h >> 24) % 8;
			const uint32_t a = kind == 0 ? 0 : kind == 1 ? 128 : 255;
			const uint32_t r = std::min(h & 255, a), g = std::min((h >> 8) & 255, a), b = std::min((h >> 16) & 255, a);
			pixels[y * (bitmap.pitch() / 4) + x] = a << 24 | r << 16 | g << 8 | b;
		}
	}
}

uint64_t Hash(const Bitmap& bitmap, uint64_t hash = 0xcbf29ce484222325ull) {
	auto* pixels = static_cast<const uint8_t*>(bitmap.pixels());
	for (int y = 0; y < bitmap.height(); ++y) {
		hash = Fnv1a(pixels + y * bitmap.pitch(), bitmap.width() * 4, hash);
	}
	return hash;
}

struct Canvas {
	BitmapRef dest, system;
	FontRef font;
};

bool Draw(Canvas& canvas, const std::string& line) {
	std::istringstream in(line);
	std::string command;
	in >> command;
	auto number = [&]() {
		long value = 0;
		in >> value;
		return static_cast<int>(value);
	};
	auto text = [&]() {
		std::string hex, result;
		in >> hex;
		if (hex != "-" && !FromHex(hex, result)) in.setstate(std::ios::failbit);
		return result;
	};
	auto color = [&]() {
		const int r = number(), g = number(), b = number(), a = number();
		return Color(r, g, b, a);
	};
	auto picture = [&](BitmapRef& bitmap) {
		const int width = number(), height = number(), transparent = number(), seed = number();
		bitmap = Bitmap::Create(width, height, transparent != 0);
		Pattern(*bitmap, seed);
	};
	if (command == "dest") {
		picture(canvas.dest);
		return !in.fail();
	}
	if (command == "system") {
		picture(canvas.system);
		return !in.fail();
	}
	if (command == "font") {
		std::string encoding;
		in >> encoding;
		const int mincho = number();
		Player::encoding = encoding;
		canvas.font = Font::DefaultBitmapFont(mincho != 0);
		return !in.fail();
	}
	if (!canvas.font || !canvas.dest || !canvas.system) return false;
	Bitmap& dest = *canvas.dest;
	const Bitmap& system = *canvas.system;
	const Font& font = *canvas.font;
	auto print = [&](Point point) {
		std::printf("%d %d %016llx\n", point.x, point.y, static_cast<unsigned long long>(Hash(dest)));
	};
	if (command == "glyph") {
		const int x = number(), y = number(), c = number();
		const auto code = static_cast<char32_t>(number());
		print(Text::Draw(dest, x, y, font, system, c, code, number() != 0));
	} else if (command == "glyphc") {
		const int x = number(), y = number();
		const Color c = color();
		const auto code = static_cast<char32_t>(number());
		print(Text::Draw(dest, x, y, font, c, code, number() != 0));
	} else if (command == "text") {
		const int x = number(), y = number(), c = number(), align = number();
		print(Text::Draw(dest, x, y, font, system, c, text(), static_cast<Text::Alignment>(align)));
	} else if (command == "bench") {
		const int count = number(), x = number(), y = number(), c = number();
		const std::string all = text();
		Point point;
		for (int i = 0; i < count; ++i) point = Text::Draw(dest, x, y, font, system, c, all);
		print(point);
	} else if (command == "textc") {
		const int x = number(), y = number();
		const Color c = color();
		print(Text::Draw(dest, x, y, font, c, text()));
	} else if (command == "rectc") {
		const int x = number(), y = number(), width = number(), height = number();
		const Color c = color();
		const int align = number();
		dest.SetFont(canvas.font);
		print(dest.TextDraw(Rect(x, y, width, height), c, text(), static_cast<Text::Alignment>(align)));
	} else if (command == "size") {
		const Rect size = Text::GetSize(font, text());
		std::printf("%d %d\n", size.width, size.height);
	} else if (command == "glyphsize") {
		const auto code = static_cast<char32_t>(number());
		const Rect size = Text::GetSize(font, code, number() != 0);
		std::printf("%d %d\n", size.width, size.height);
	} else if (command == "wrap") {
		const int limit = number();
		const std::string all = text();
		const int count = Game_Message::WordWrap(all, limit, [](std::string_view part) {
			for (unsigned char c : part) std::printf("%02x", c);
			std::printf(";");
		}, font);
		std::printf("%d\n", count);
	} else if (command == "chars") {
		const int first = number(), count = number(), c = number();
		const bool exfont = number() != 0;
		const BitmapRef clean = Bitmap::Create(dest, dest.GetRect(), dest.GetTransparent());
		const size_t size = static_cast<size_t>(dest.pitch()) * dest.height();
		std::vector<uint8_t> before(size);
		std::memcpy(before.data(), dest.pixels(), size);
		uint64_t hash = 0xcbf29ce484222325ull;
		for (int i = 0; i < count; ++i) {
			std::memcpy(dest.pixels(), before.data(), size);
			const int code = exfont ? (0xff0000 | first + i) : first + i;
			const Point advance = Text::Draw(dest, 1, 1, font, system, c, static_cast<char32_t>(code), exfont);
			const int plain = Text::GetSize(font, static_cast<char32_t>(code), exfont).width;
			hash = Fnv1a(&advance.x, sizeof(advance.x), hash);
			hash = Fnv1a(&plain, sizeof(plain), hash);
			hash = Hash(dest, hash);
		}
		std::memcpy(dest.pixels(), before.data(), size);
		std::printf("%016llx\n", static_cast<unsigned long long>(hash));
	} else {
		return false;
	}
	return !in.fail();
}

int DrawTexts(int argc, char** argv) {
	// The same as LibretroUi: 0xAARRGGBB
	Bitmap::SetFormat(Bitmap::ChooseFormat(
		DynamicFormat(32, 0x00FF0000, 0x0000FF00, 0x000000FF, 0xFF000000, PF::NoAlpha)));
	if (argc == 2) {
		std::ifstream file(argv[1], std::ios::binary);
		if (!file) return Refused("cannot open the file");
		Cache::exfont_custom.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
	}
	// Glyphs that no font has are only worth a note, which would need a running game
	Output::SetLogLevel(LogLevel::Error);
	Canvas canvas;
	return EachLine([&](const std::string& line) { return Draw(canvas, line); });
}

int EncodingAndTitle(std::istream& file) {
	const auto encoding = lcf::ReaderUtil::GetEncoding(file);
	file.clear();
	file.seekg(0);
	// As in Player::CreateGameObjects
	lcf::INIReader ini(file);
	const auto title = lcf::ReaderUtil::Recode(
		ini.Get("RPG_RT", "GameTitle", GAME_TITLE), encoding.empty() ? "1252" : encoding);
	std::printf("%s\n%s\n", encoding.c_str(), title.c_str());
	return 0;
}
} // namespace

int TextMain(int argc, char** argv) {
	const std::string command = argc > 0 ? argv[0] : "";
	if (argc == 2 && (command == "decode" || command == "encode")) {
		lcf::Encoder encoder(argv[1]);
		if (!encoder.IsOk()) return Refused("unknown encoding");
		// The names in liblcf are the other way round: Encode is "to UTF-8".
		const bool decode = command == "decode";
		return EachHexLine([&](std::string& text) {
			if (decode) {
				encoder.Encode(text);
			} else {
				encoder.Decode(text);
			}
			PrintHex(text);
		});
	}
	if (argc == 1 && command == "normalize") {
		return EachHexLine([](const std::string& text) { PrintHex(lcf::ReaderUtil::Normalize(text)); });
	}
	if ((argc == 1 || argc == 2) && command == "draw") return DrawTexts(argc, argv);
	if (argc == 1 && command == "characters") return EachHexLine(Characters);
	if (argc == 1 && command == "lines") return EachHexLine(Lines);
	if (argc == 1 && command == "placeholders") return EachLine(Placeholders);
	if (argc == 1 && command == "detect") return EachHexLine(Detect);
	if (argc == 1 && command == "detect-database") return EachLine(DetectDatabase);
	if (argc == 2 && (command == "ini" || command == "encoding")) {
		std::ifstream file(argv[1], std::ios::binary);
		if (!file) return Refused("cannot open the file");
		if (command == "encoding") return EncodingAndTitle(file);
		const lcf::INIReader ini(file);
		return EachLine([&](const std::string& line) { return Query(ini, line); });
	}
	std::fputs("usage: headless text decode|encode ENC\n"
		"       headless text normalize|characters|lines|placeholders\n"
		"       headless text detect|detect-database\n"
		"       headless text ini|encoding FILE\n"
		"       headless text draw [EXFONT]\n", stderr);
	return 2;
}
