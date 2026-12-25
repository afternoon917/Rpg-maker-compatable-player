/*
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 */
#ifndef REFERENCE_HOST_H
#define REFERENCE_HOST_H

#include <cstddef>
#include <cstdint>

// One function per command. argv holds only the arguments after the command name.
// Return value: 0 fine, 1 the data was refused, 2 wrong usage.
int PlayMain(int argc, char** argv);
int LcfMain(int argc, char** argv);
int TextMain(int argc, char** argv);
int FilesMain(int argc, char** argv);
int OpsMain(int argc, char** argv);
int ExeMain(int argc, char** argv);
int SoundMain(int argc, char** argv);
int RulesMain(int argc, char** argv);

// 64 bit FNV-1a, the same as `easyrpg::probe::fnv1a` in the Rust port.
inline uint64_t Fnv1a(const void* data, size_t size, uint64_t hash = 0xcbf29ce484222325ull) {
	auto* bytes = static_cast<const uint8_t*>(data);
	for (size_t i = 0; i < size; ++i) hash = (hash ^ bytes[i]) * 0x100000001b3ull;
	return hash;
}

#endif
