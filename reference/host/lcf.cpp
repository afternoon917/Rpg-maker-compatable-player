/*
 * headless lcf: reading and writing RPG Maker data files.
 *
 *   lcf dump [--encoding E] [--engine 2k|2k3] FILE       the file as XML
 *   lcf rewrite [--encoding E] [--engine 2k|2k3] IN OUT  reads a file and writes it again
 *   lcf new lmu|ldb|lmt|lsd [--engine 2k|2k3]            the default values of a file as XML
 *   lcf new-struct [NAME] [--engine 2k|2k3]              the default values of a structure as
 *                                                        XML, or the names of all structures
 *   lcf digest [--encoding E] FILE...                    per file: FNV-1a of the XML, of the
 *                                                        file rewritten for 2k and for 2k3
 *   lcf helpers NUMBER...                                results of the helper functions
 *
 * The kind of a file is taken from its header. Without --encoding it is 1252, without
 * --engine the one that a database says it is for, otherwise 2k3.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 */
#include "host.h"

#include <cinttypes>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <functional>
#include <iostream>
#include <map>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

#include "lcf/ldb/reader.h"
#include "lcf/lmt/reader.h"
#include "lcf/lmu/reader.h"
#include "lcf/log_handler.h"
#include "lcf/lsd/reader.h"
#include "reader_struct.h"

using lcf::EngineVersion;

namespace {

struct Options {
	std::string encoding = "1252";
	bool has_engine = false;
	EngineVersion engine = EngineVersion::e2k3;
	std::vector<std::string> args;
};

bool Parse(int argc, char** argv, Options& options) {
	for (int i = 0; i < argc; ++i) {
		const std::string arg = argv[i];
		if (arg == "--encoding" && i + 1 < argc) {
			options.encoding = argv[++i];
		} else if (arg == "--engine" && i + 1 < argc) {
			const std::string engine = argv[++i];
			if (engine != "2k" && engine != "2k3") return false;
			options.has_engine = true;
			options.engine = engine == "2k" ? EngineVersion::e2k : EngineVersion::e2k3;
		} else if (arg.compare(0, 2, "--") == 0) {
			return false;
		} else {
			options.args.push_back(arg);
		}
	}
	return true;
}

/** A file that was read. The functions return false when liblcf refuses to write it. */
struct File {
	std::function<bool(std::ostream&, const Options&)> xml, save;
};

void SetEngine(lcf::rpg::Database& db, const Options& options) {
	// There is no other way to choose the engine of a database.
	if (options.has_engine) db.system.ldb_id = options.engine == EngineVersion::e2k3 ? 2003 : 2000;
}

File MakeFile(std::shared_ptr<lcf::rpg::Map> map) {
	return {[=](auto& out, auto& o) { return lcf::LMU_Reader::SaveXml(out, *map, o.engine); },
			[=](auto& out, auto& o) { return lcf::LMU_Reader::Save(out, *map, o.engine, o.encoding); }};
}

File MakeFile(std::shared_ptr<lcf::rpg::TreeMap> tree) {
	return {[=](auto& out, auto& o) { return lcf::LMT_Reader::SaveXml(out, *tree, o.engine); },
			[=](auto& out, auto& o) { return lcf::LMT_Reader::Save(out, *tree, o.engine, o.encoding); }};
}

File MakeFile(std::shared_ptr<lcf::rpg::Database> db) {
	return {[=](auto& out, auto& o) { SetEngine(*db, o); return lcf::LDB_Reader::SaveXml(out, *db); },
			[=](auto& out, auto& o) { SetEngine(*db, o); return lcf::LDB_Reader::Save(out, *db, o.encoding); }};
}

File MakeFile(std::shared_ptr<lcf::rpg::Save> save) {
	return {[=](auto& out, auto& o) { return lcf::LSD_Reader::SaveXml(out, *save, o.engine); },
			[=](auto& out, auto& o) { return lcf::LSD_Reader::Save(out, *save, o.engine, o.encoding); }};
}

template <class T>
bool Take(std::unique_ptr<T> data, File& file) {
	if (!data) return false;
	file = MakeFile(std::shared_ptr<T>(std::move(data)));
	return true;
}

/** Finds out the kind of the file like tools/lcf2xml.cpp and reads it. */
bool Read(const std::string& path, const std::string& encoding, File& file) {
	std::ifstream stream(path, std::ios::binary);
	char start[11] = {};
	stream.read(start, sizeof(start));
	const std::string kind(start + 1, 10);
	stream.clear();
	stream.seekg(0);
	if (kind == "LcfMapUnit") return Take(lcf::LMU_Reader::Load(stream, encoding), file);
	if (kind == "LcfMapTree") return Take(lcf::LMT_Reader::Load(stream, encoding), file);
	if (kind == "LcfDataBas") return Take(lcf::LDB_Reader::Load(stream, encoding), file);
	if (kind == "LcfSaveDat") return Take(lcf::LSD_Reader::Load(stream, encoding), file);
	return false;
}

uint64_t Hash(const std::ostringstream& out) {
	const auto text = out.str();
	return Fnv1a(text.data(), text.size());
}

int Refused(const std::string& path) {
	std::fprintf(stderr, "headless lcf: %s was refused\n", path.c_str());
	return 1;
}

int Digest(const Options& options) {
	int result = 0;
	for (const auto& path : options.args) {
		File file;
		Options o = options;
		std::ostringstream xml, save_2k, save_2k3;
		bool ok = Read(path, options.encoding, file) && file.xml(xml, o);
		o.has_engine = true;
		o.engine = EngineVersion::e2k;
		ok = ok && file.save(save_2k, o);
		o.engine = EngineVersion::e2k3;
		ok = ok && file.save(save_2k3, o);
		if (ok) {
			std::printf("%s %016" PRIx64 " %016" PRIx64 " %016" PRIx64 "\n", path.c_str(), Hash(xml), Hash(save_2k), Hash(save_2k3));
		} else {
			std::printf("%s refused\n", path.c_str());
			result = 1;
		}
	}
	return result;
}

int New(const Options& options) {
	File file;
	const std::string kind = options.args.size() == 1 ? options.args[0] : "";
	if (kind == "lmu") file = MakeFile(std::make_shared<lcf::rpg::Map>());
	else if (kind == "ldb") file = MakeFile(std::make_shared<lcf::rpg::Database>());
	else if (kind == "lmt") file = MakeFile(std::make_shared<lcf::rpg::TreeMap>());
	else if (kind == "lsd") file = MakeFile(std::make_shared<lcf::rpg::Save>());
	else return 2;
	return file.xml(std::cout, options) ? 0 : 1;
}

using WriteDefault = std::function<void(lcf::XmlWriter&)>;

template <class T>
void WriteDefaultXml(lcf::XmlWriter& writer) {
	lcf::TypeReader<T>::WriteXml(T(), writer);
}

const std::map<std::string, WriteDefault>& Structs() {
#define STRUCT(name) {#name, WriteDefaultXml<lcf::rpg::name>}
	static const std::map<std::string, WriteDefault> structs = {
		STRUCT(Actor), STRUCT(Animation), STRUCT(AnimationCellData), STRUCT(AnimationFrame),
		STRUCT(AnimationTiming), STRUCT(Attribute), STRUCT(BattleCommand), STRUCT(BattleCommands),
		STRUCT(BattlerAnimation), STRUCT(BattlerAnimationItemSkill), STRUCT(BattlerAnimationPose),
		STRUCT(BattlerAnimationWeapon), STRUCT(Chipset), STRUCT(Class), STRUCT(CommonEvent),
		STRUCT(Database), STRUCT(Encounter), STRUCT(Enemy), STRUCT(EnemyAction), STRUCT(Equipment),
		STRUCT(Event), STRUCT(EventCommand), STRUCT(EventPage), STRUCT(EventPageCondition),
		STRUCT(Item), STRUCT(Learning), STRUCT(Map), STRUCT(MapInfo), STRUCT(MoveCommand),
		STRUCT(MoveRoute), STRUCT(Music), STRUCT(Parameters), STRUCT(Rect), STRUCT(Save),
		STRUCT(SaveActor), STRUCT(SaveCommonEvent), STRUCT(SaveEasyRpgData), STRUCT(SaveEasyRpgText),
		STRUCT(SaveEasyRpgWindow), STRUCT(SaveEventExecFrame), STRUCT(SaveEventExecState),
		STRUCT(SaveInventory), STRUCT(SaveMapEvent), STRUCT(SaveMapEventBase), STRUCT(SaveMapInfo),
		STRUCT(SavePanorama), STRUCT(SavePartyLocation), STRUCT(SavePicture), STRUCT(SaveScreen),
		STRUCT(SaveSystem), STRUCT(SaveTarget), STRUCT(SaveTitle), STRUCT(SaveVehicleLocation),
		STRUCT(Skill), STRUCT(Sound), STRUCT(Start), STRUCT(State), STRUCT(StringVariable),
		STRUCT(Switch), STRUCT(System), STRUCT(Terms), STRUCT(Terrain), STRUCT(TestBattler),
		STRUCT(TreeMap), STRUCT(Troop), STRUCT(TroopMember), STRUCT(TroopPage),
		STRUCT(TroopPageCondition), STRUCT(Variable)};
#undef STRUCT
	return structs;
}

int NewStruct(const Options& options) {
	if (options.args.empty()) {
		for (const auto& entry : Structs()) std::printf("%s\n", entry.first.c_str());
		return 0;
	}
	const auto it = Structs().find(options.args[0]);
	if (options.args.size() != 1 || it == Structs().end()) return 2;
	lcf::XmlWriter writer(std::cout, options.engine);
	it->second(writer);
	return 0;
}

uint64_t SetUpActor(int number, EngineVersion engine) {
	lcf::rpg::Actor actor;
	actor.final_level = actor.exp_base = number;
	actor.parameters.maxhp.assign(number & 127, 7);
	actor.parameters.agility.assign(number >> 8 & 127, 8);
	actor.Setup(engine == EngineVersion::e2k3);
	std::ostringstream out;
	lcf::XmlWriter writer(out, engine);
	lcf::TypeReader<lcf::rpg::Actor>::WriteXml(actor, writer);
	return Hash(out);
}

void Helpers(int number) {
	const double date = lcf::LSD_Reader::ToTDateTime(number);
	uint64_t bits;
	std::memcpy(&bits, &date, sizeof(bits));
	std::printf("%d date %016" PRIx64 " time %lld", number, bits,
			static_cast<long long>(lcf::LSD_Reader::ToUnixTimestamp(number / 1000.0)));
	std::printf(" actor %016" PRIx64 " %016" PRIx64, SetUpActor(number, EngineVersion::e2k), SetUpActor(number, EngineVersion::e2k3));

	lcf::rpg::Map map;
	map.save_count = number;
	lcf::LMU_Reader::PrepareSave(map);
	lcf::rpg::Database db;
	db.system.save_count = number;
	lcf::LDB_Reader::PrepareSave(db);
	lcf::rpg::Save save;
	save.system.save_count = number;
	lcf::LSD_Reader::PrepareSave(save, number, number / 2);
	std::printf(" save %d %d %d %d %d", map.save_count, db.system.save_count, save.system.save_count,
			save.easyrpg_data.version, save.easyrpg_data.codepage);

	const auto text = std::to_string(number);
	std::printf(" term %s %s\n", lcf::rpg::Terms::TermOrDefault(lcf::rpg::Terms().yes, text).c_str(),
			lcf::rpg::Terms::TermOrDefault(lcf::DBString(text), "x").c_str());
}

} // namespace

int LcfMain(int argc, char** argv) {
	lcf::LogHandler::SetHandler([](lcf::LogHandler::Level, std::string_view, void*) {});
	Options options;
	const std::string command = argc > 0 ? argv[0] : "";
	int result = 2;
	if (Parse(argc - 1, argv + 1, options)) {
		const auto& args = options.args;
		File file;
		if (command == "dump" && args.size() == 1) {
			const bool ok = Read(args[0], options.encoding, file) && file.xml(std::cout, options);
			result = ok ? 0 : Refused(args[0]);
		} else if (command == "rewrite" && args.size() == 2) {
			std::ostringstream out;
			const bool ok = Read(args[0], options.encoding, file) && file.save(out, options);
			if (ok) std::ofstream(args[1], std::ios::binary) << out.str();
			result = ok ? 0 : Refused(args[0]);
		} else if (command == "digest" && !args.empty()) {
			result = Digest(options);
		} else if (command == "new") {
			result = New(options);
		} else if (command == "new-struct") {
			result = NewStruct(options);
		} else if (command == "helpers" && !args.empty()) {
			for (const auto& number : args) Helpers(std::atoi(number.c_str()));
			result = 0;
		}
	}
	if (result == 2) std::fputs("headless lcf: wrong usage, see reference/host/lcf.cpp\n", stderr);
	return result;
}
