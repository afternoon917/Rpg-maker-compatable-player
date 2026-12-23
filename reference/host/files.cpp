/*
 * headless files: folders, archives and the search for files.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 *
 * Usage: headless files list|find|read|project PATH [--encoding E]
 *
 * PATH is a folder, an archive or a path into an archive.
 *   list      files and folders below PATH with their sizes
 *   find      answers queries from stdin, one per line: kind, folder and name with
 *             tabs between them (see `Answer`)
 *   read      size and checksum of the files whose names are read from stdin
 *   project   what the engine finds out about a game
 *
 * E is the encoding of names in archives, UTF-8 or a Windows code page such as
 * 932. Without it the original detects the encoding, but the port takes UTF-8. That is
 * the same for archives in which all names are ASCII or marked as UTF-8.
 */
#include "host.h"
#include "fileext_guesser.h"
#include "filefinder.h"
#include "filesystem_lzh.h"
#include "filesystem_tar.h"
#include "filesystem_zip.h"
#include "meta.h"
#include "output.h"
#include "player.h"
#include "utils.h"
#include <lcf/encoder.h>
#include <sys/stat.h>

#include <cstdio>
#include <fstream>
#include <functional>
#include <iostream>
#include <string>
#include <vector>

namespace {
std::string encoding;

void Print(const std::string& line) {
	std::fwrite(line.data(), 1, line.size(), stdout);
	std::fputc('\n', stdout);
}

// Filesystem::Create, but with a fixed encoding for the names in archives. Without
// --encoding the function of the original is used.
FilesystemView Create(const Filesystem& fs, const std::string& path) {
	if (fs.IsDirectory(path, true)) return fs.Subtree(path);
	auto parts = FileFinder::SplitPathPrefixes(path);
	if (parts.empty() || !parts.front().empty()) parts.insert(parts.begin(), "");
	size_t at = parts.size();
	while (at > 1 && !fs.IsDirectory(parts[at - 1], true)) --at;
	if (at >= parts.size()) return {};
	auto name = FileFinder::GetPathAndFilename(parts[at]).second;
	if (!fs.IsFile(parts[at]) || !FileFinder::IsSupportedArchiveExtension(name)) return {};

	std::shared_ptr<Filesystem> archive = std::make_shared<ZipFilesystem>(name, fs.Subtree(parts[at - 1]), encoding);
	if (!archive->IsValid()) archive = std::make_shared<LzhFilesystem>(name, fs.Subtree(parts[at - 1]), encoding);
	if (!archive->IsValid()) archive = std::make_shared<TarFilesystem>(name, fs.Subtree(parts[at - 1]));
	if (!archive->IsValid()) return {};
	auto inner = FileFinder::GetPathInsidePath(parts[at], parts.back());
	if (!inner.empty()) return Create(*archive, inner);
	auto top = archive->Subtree("");
	auto* entries = top ? top.ListDirectory("") : nullptr;
	if (entries && entries->size() == 1 && entries->front().second.type == DirectoryTree::FileType::Directory) {
		return top.Subtree(entries->front().second.name);
	}
	return top;
}

FilesystemView Enter(const FilesystemView& view, const std::string& path) {
	if (encoding.empty()) return view.Create(path);
	return Create(view.GetOwner(), FileFinder::MakePath(view.GetSubPath(), path));
}

void List(const FilesystemView& view, const std::string& folder) {
	auto* entries = view.ListDirectory(folder);
	if (!entries) return;
	Print(folder + ": " + std::to_string(entries->size()));
	std::vector<std::string> folders;
	for (auto& [key, entry] : *entries) {
		auto path = FileFinder::MakePath(folder, entry.name);
		if (entry.type == DirectoryTree::FileType::Directory) {
			Print("d\t-\t" + path);
			folders.push_back(path);
		} else {
			auto size = view.Exists(path) ? std::to_string(view.GetFilesize(path)) : "-";
			Print("f\t" + size + "\t" + path);
		}
	}
	for (auto& path : folders) List(view, path);
}

// Size and checksum of a file.
std::string Describe(Filesystem_Stream::InputStream file) {
	if (!file) return "";
	auto bytes = Utils::ReadStream(file);
	char text[64];
	std::snprintf(text, sizeof(text), "%zu %016llx", bytes.size(), (unsigned long long)Fnv1a(bytes.data(), bytes.size()));
	return text;
}

// The answer to a query, empty if nothing was found.
std::string Answer(const FilesystemView& view, const std::string& kind, const std::string& folder, const std::string& name) {
	if (kind == "image") return FileFinder::FindImage(folder, name);
	if (kind == "music") return FileFinder::FindMusic(name);
	if (kind == "sound") return FileFinder::FindSound(name);
	if (kind == "font") return FileFinder::FindFont(name);
	if (kind == "file") return view.FindFile(FileFinder::MakePath(folder, name));
	if (kind == "pattern") {
		DirectoryTree::Args args;
		args.path = FileFinder::MakePath(folder, name);
		args.process_wildcards = true;
		return view.FindFile(args);
	}
	if (kind == "open-image") return Describe(FileFinder::OpenImage(folder, name));
	if (kind == "open-music") return Describe(FileFinder::OpenMusic(name));
	if (kind == "open-sound") return Describe(FileFinder::OpenSound(name));
	if (kind == "open-font") return Describe(FileFinder::OpenFont(name));
	if (kind == "open-text") return Describe(FileFinder::OpenText(name));
	if (kind == "enter") {
		auto next = Enter(view, FileFinder::MakePath(folder, name));
		return next ? FileFinder::GetFullFilesystemPath(next) : "";
	}
	return "";
}

// Queries that have an answer in any case.
bool AnswerAlways(const FilesystemView& view, const std::string& kind, const std::string& folder, const std::string& name) {
	if (kind == "canonical") Print(FileFinder::MakeCanonical(name));
	else if (kind == "join") Print(FileFinder::MakePath(folder, name));
	else if (kind == "prefixes") {
		std::string all;
		for (auto& path : FileFinder::SplitPathPrefixes(name)) all += (all.empty() ? "" : "|") + path;
		Print(all);
	}
	else if (kind == "split") {
		auto parts = FileFinder::GetPathAndFilename(name);
		Print(parts.first + "|" + parts.second);
	}
	// Changes the disk behind the back of the cache.
	else if (kind == "create") {
		std::ofstream(name) << "new";
		Print("");
	}
	else if (kind == "mkdir") {
		mkdir(name.c_str(), 0777);
		Print("");
	}
	else if (kind == "remove") {
		std::remove(name.c_str());
		Print("");
	}
	else if (kind == "clear") {
		if (auto sub = view.Subtree(folder)) sub.ClearCache();
		Print("");
	}
	else return false;
	return true;
}

void Queries(const std::function<void(const std::string&)>& answer) {
	std::string line;
	while (std::getline(std::cin, line)) answer(line);
}

void Find(const FilesystemView& view) {
	Queries([&](const std::string& line) {
		auto first = line.find('\t');
		auto second = first == std::string::npos ? first : line.find('\t', first + 1);
		auto kind = line.substr(0, first);
		auto folder = first == std::string::npos ? "" : line.substr(first + 1, second - first - 1);
		auto name = second == std::string::npos ? "" : line.substr(second + 1);
		if (AnswerAlways(view, kind, folder, name)) return;
		auto found = Answer(view, kind, folder, name);
		Print(found.empty() ? "-" : found);
	});
}

void Project(FilesystemView view) {
	auto yes_no = [](bool value) { return value ? "true" : "false"; };
	Print("folder " + FileFinder::GetFullFilesystemPath(view));
	Print(std::string("type ") + FileFinder::kProjectType.tag(FileFinder::GetProjectType(view)));
	Print(std::string("valid ") + yes_no(FileFinder::IsValidProject(view)));
	Print(std::string("2k ") + yes_no(FileFinder::IsRPG2kProject(view)));
	Print(std::string("easyrpg ") + yes_no(FileFinder::IsEasyRpgProject(view)));

	// Without a list of known games.
	Meta meta("");
	auto renamed = FileExtGuesser::GetRPG2kProjectWithRenames(view);
	if (renamed.Empty()) {
		Print("renamed -");
	} else {
		auto names = renamed.guessExtensions(meta);
		Print("renamed " + names.MakeFilename("", SUFFIX_LDB).substr(1) + " " + names.MakeFilename("", SUFFIX_LMT).substr(1));
	}
	FileExtGuesser::RPG2KFileExtRemap maps;
	FileExtGuesser::GuessAndAddLmuExtension(view, meta, maps);
	auto map = maps.extMap.find(SUFFIX_LMU);
	Print("maps " + (map == maps.extMap.end() ? "-" : map->second));

	for (int engine : {Player::EngineRpg2k, Player::EngineRpg2k3}) {
		for (const char* language : {"1252", "932"}) {
			Player::game_config.engine = engine;
			Player::encoding = language;
			Print(std::string("updated ") + yes_no(FileFinder::IsMajorUpdatedTree()));
		}
	}

	auto archive = view;
	Print("archive " + (FileFinder::OpenViewToEasyRpgFile(archive) ? FileFinder::GetFullFilesystemPath(archive) : "-"));
	for (auto& game : FileFinder::FindGames(view, 3, 5)) {
		Print("game " + FileFinder::GetFullFilesystemPath(game.fs) + " " + FileFinder::kProjectType.tag(game.type));
	}
}

int Usage() {
	std::fputs("usage: headless files list|find|read|project PATH [--encoding E]\n", stderr);
	return 2;
}
} // namespace

int FilesMain(int argc, char** argv) {
	if (argc == 4 && std::string(argv[2]) == "--encoding") encoding = argv[3];
	else if (argc != 2) return Usage();
	std::string command = argv[0];
	if (command != "list" && command != "find" && command != "read" && command != "project") return Usage();
	if (!encoding.empty() && !lcf::Encoder(encoding).IsOk()) return Usage();

	Output::SetLogLevel(LogLevel::Error);
	// Like Player::Init with --project-path.
	auto view = Enter(FileFinder::Root(), FileFinder::MakeCanonical(argv[1]));
	if (!view) {
		std::fprintf(stderr, "cannot open %s\n", argv[1]);
		return 1;
	}
	FileFinder::SetGameFilesystem(view);
	FileFinder::SetSaveFilesystem(view);
	Player::shared_game_and_save_directory = true;

	if (command == "list") List(view, "");
	else if (command == "find") Find(view);
	else if (command == "read") Queries([&](const std::string& name) {
		auto found = Describe(view.OpenFile(name));
		Print(found.empty() ? "-" : found);
	});
	else Project(view);
	return 0;
}
