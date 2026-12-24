/*
 * headless exe: what the engine finds out about a RPG_RT.exe.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 *
 * Usage: headless exe FILE
 *
 * Prints what the resources and sections say, the engine and the version of the
 * Maniac patch, limits changed by known patches, size and checksum of the logos and of
 * the extra font.
 */
#include "host.h"
#include "exe_reader.h"
#include "filefinder.h"
#include "output.h"

#include <cstdio>
#include <map>

int ExeMain(int argc, char** argv) {
	if (argc != 1) {
		std::fputs("usage: headless exe FILE\n", stderr);
		return 2;
	}
	// Messages need parts of the engine that do not run here
	Output::SetLogLevel(LogLevel::Error);
	auto stream = FileFinder::Root().OpenInputStream(argv[0]);
	if (!stream) {
		std::fputs("Cannot open the file\n", stderr);
		return 1;
	}
	EXEReader exe(std::move(stream));
	auto& info = exe.GetFileInfo();
	std::printf("version %llx %s\n", static_cast<unsigned long long>(info.version), info.version_str.c_str());
	std::printf("logos %d\n", info.logos);
	std::printf("sections %x %x %x\n", info.code_size, info.cherry_size, info.geep_size);
	std::printf("machine %s\n", EXEReader::kMachineTypes[info.machine_type]);
	std::printf("player %d\n", info.is_easyrpg_player);
	int maniac = 0;
	int engine = info.GetEngineType(maniac);
	std::printf("engine %d %d\n", engine, maniac);

	auto overridden = exe.GetOverriddenGameConstants();
	std::map<Game_Constants::ConstantType, int32_t> constants(overridden.begin(), overridden.end());
	for (auto [type, value] : constants) {
		std::printf("%s %d\n", Game_Constants::kConstantType[type], value);
	}
	for (auto& logo : exe.GetLogos()) {
		std::printf("logo %zu %016llx\n", logo.size(), static_cast<unsigned long long>(Fnv1a(logo.data(), logo.size())));
	}
	const auto exfont = exe.GetExFont();
	if (!exfont.empty()) {
		std::printf("exfont %zu %016llx\n", exfont.size(), static_cast<unsigned long long>(Fnv1a(exfont.data(), exfont.size())));
	}
	return 0;
}
