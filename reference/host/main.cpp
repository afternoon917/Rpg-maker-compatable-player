/*
 * Reference driver: runs parts of the original EasyRPG Player and liblcf from the
 * command line. The Rust port has a program with the same commands and the same
 * output (rust/src/bin/headless.rs), so both can be compared byte for byte.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 */
#include "host.h"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>

int main(int argc, char** argv) {
	setenv("TZ", "UTC", 1);
	tzset();

	static const struct {
		const char* name;
		int (*run)(int, char**);
	} commands[] = {
		{"play", PlayMain}, {"lcf", LcfMain}, {"text", TextMain}, {"files", FilesMain}, {"ops", OpsMain},
		{"exe", ExeMain}, {"sound", SoundMain}, {"rules", RulesMain},
	};
	for (auto& c : commands) {
		if (argc > 1 && std::strcmp(argv[1], c.name) == 0) return c.run(argc - 2, argv + 2);
	}
	std::fputs("usage: headless play|lcf|text|files|ops|exe|sound|rules ...\n", stderr);
	return 2;
}
