/*
 * headless play: runs a game in the original EasyRPG Player without a screen.
 *
 * Links the unmodified engine (libretro target), drives it with a virtual clock
 * and writes one line of state per logical frame. The Rust engine has a driver
 * with the same command line and the same output, so both can be compared.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 *
 * Usage: headless play [driver options] [EasyRPG Player options]
 *   --trace FILE       per-frame trace
 *   --layers LIST      state, pixels or state,pixels (default: state)
 *   --state-every N    write the save data hashes only every N frames (default: 1)
 *   --max-frames N     stop with exit code 3 after N frames (default: 20000)
 *   --dump-frame N     write FILE.N.xml (state) and FILE.N.ppm (screen); repeatable
 *   --save-frame N     write FILE.N.lsd, the saved game 1 as after this frame; repeatable
 *   --coverage FILE    event command codes that were executed, with counts
 *   --keys FILE        keys and the mouse, which a replay log does not have. A line is
 *                      "FRAME X,Y [KEY...]", keys with the names of config.ini, and holds from
 *                      this frame on until that of the next line
 *   --timing FILE      CPU time per frame in microseconds (not deterministic)
 *   --log FILE         engine log
 *   --follow           one line per frame on standard output, written at once: what a program that
 *                      plays the game needs to choose its next buttons (reference/walker.py). It can
 *                      give them one line at a time when --replay-input names a pipe.
 */
#include "host.h"
#include "platform/libretro/audio.h"
#include "platform/libretro/ui.h"
#include "platform/libretro/clock.h"
#include "bitmap.h"
#include "game_actor.h"
#include "game_actors.h"
#include "game_battle.h"
#include "game_battlealgorithm.h"
#include "game_enemy.h"
#include "game_enemyparty.h"
#include "game_interpreter_map.h"
#include "game_message.h"
#include "game_map.h"
#include "game_party.h"
#include "game_pictures.h"
#include "sprite_picture.h"
#include "game_player.h"
#include "game_screen.h"
#include "game_strings.h"
#include "game_switches.h"
#include "game_system.h"
#include "game_targets.h"
#include "game_variables.h"
#include "game_windows.h"
#include "input.h"
#include "main_data.h"
#include "output.h"
#include "player.h"
#include "rand.h"
#include "scene.h"
#include "scene_name.h"
#include "scene_save.h"
#include <lcf/lsd/reader.h>
#include <lcf/rpg/save.h>

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <fstream>
#include <functional>
#include <map>
#include <set>
#include <sstream>
#include <string>
#include <vector>
#include <unistd.h>

// 2020-01-01 00:00:00 UTC. The executable's definition wins over libc's, so
// saves, the logo and date variables see the same moment in every run.
extern "C" time_t time(time_t* out) noexcept {
	constexpr time_t fixed = 1577836800;
	if (out) *out = fixed;
	return fixed;
}

// Set by reference/patches/0001-reference-hooks.patch
extern void (*g_reference_command_hook)(int code);
// Changes the keys and the mouse of a replay log, which has none
extern void (*g_reference_input_hook)(Input::KeyStatus& keys, Point& mouse);
// Samples in a second, see reference/patches/0004-sound.patch
extern int g_reference_audio_rate;

namespace {
constexpr int64_t kFrameUsec = 16666;
constexpr int kExitFrameLimit = 3;

std::ofstream trace, timing, log_out, sound_out;
std::map<int, uint64_t> coverage;
bool shutdown_requested = false;
bool layer_state = true, layer_pixels = false, layer_sound = false;
int state_every = 1;
std::string trace_path, coverage_path;
char config_dir[] = "/tmp/rpg-headless-XXXXXX";

struct Screen {
	const uint8_t* data = nullptr;
	unsigned w = 0, h = 0;
	size_t pitch = 0;
} screen;

struct Fnv {
	uint64_t h = 0xcbf29ce484222325ull;
	void Add(const void* p, size_t n) {
		auto* b = static_cast<const uint8_t*>(p);
		for (size_t i = 0; i < n; ++i) h = (h ^ b[i]) * 0x100000001b3ull;
	}
	void AddWord(uint32_t v) { h = (h ^ v) * 0x100000001b3ull; }
};

bool Environment(unsigned cmd, void* data) {
	switch (cmd) {
		case RETRO_ENVIRONMENT_GET_VARIABLE:
			static_cast<retro_variable*>(data)->value = "Disabled";
			return true;
		case RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE:
			*static_cast<bool*>(data) = false;
			return true;
		case RETRO_ENVIRONMENT_SET_GEOMETRY:
			return true;
		case RETRO_ENVIRONMENT_SHUTDOWN:
			shutdown_requested = true;
			return true;
	}
	return false;
}

void Video(const void* data, unsigned w, unsigned h, size_t pitch) {
	screen = {static_cast<const uint8_t*>(data), w, h, pitch};
}
int16_t InputState(unsigned, unsigned, unsigned, unsigned) { return 0; }
void InputPoll() {}

void Log(LogLevel lvl, std::string const& msg, LogCallbackUserData) {
	if (log_out) log_out << static_cast<int>(lvl) << ' ' << msg << '\n';
	if (lvl == LogLevel::Error && trace) trace << "ERROR " << msg << '\n' << std::flush;
}

lcf::EngineVersion Engine() {
	return Player::IsRPG2k3() ? lcf::EngineVersion::e2k3 : lcf::EngineVersion::e2k;
}

// A picture that was changed (Maniac patch) has no image between loading and the start of the map,
// and none later when the file is damaged. Saving it then would crash.
std::vector<lcf::rpg::SavePicture> Pictures() {
	auto& pictures = *Main_Data::game_pictures;
	const auto canvas = lcf::rpg::SavePicture::EasyRpgType_canvas;
	std::vector<int> changed;
	for (int id = 1; id <= pictures.GetPictureCount(); ++id) {
		auto* pic = pictures.GetPicturePtr(id);
		if (pic->IsCanvas() && (!pic->sprite || !pic->sprite->GetBitmap())) {
			pic->data.easyrpg_type = lcf::rpg::SavePicture::EasyRpgType_default;
			changed.push_back(id);
		}
	}
	auto data = pictures.GetSaveData();
	for (int id : changed) {
		pictures.GetPicturePtr(id)->data.easyrpg_type = canvas;
		data[id - 1].easyrpg_type = canvas;
	}
	return data;
}

void FillAll(lcf::rpg::Save& s) {
	s.party_location = Main_Data::game_player->GetSaveData();
	Game_Map::PrepareSave(s);
	s.targets = Main_Data::game_targets->GetSaveData();
	s.system = Main_Data::game_system->GetSaveData();
	s.system.switches = Main_Data::game_switches->GetData();
	s.system.variables = Main_Data::game_variables->GetData();
	s.system.maniac_strings = Main_Data::game_strings->GetLcfData();
	s.inventory = Main_Data::game_party->GetSaveData();
	s.actors = Main_Data::game_actors->GetSaveData();
	s.screen = Main_Data::game_screen->GetSaveData();
	s.pictures = Pictures();
	s.easyrpg_data.windows = Main_Data::game_windows->GetSaveData();
}

// The state is written like a saved game, once per frame, and every top level
// chunk of that file gets its own hash. The bytes are fully defined by the file
// format and the chunk number tells which subsystem went wrong:
//   65 system (switches, variables)  66 screen     67 pictures   68 party position
//   69 6a 6b vehicles                6c actors     6d inventory  6e teleport targets
//   6f map events                    71 foreground 72 common events        c8 EasyRPG extras
void TraceSave() {
	lcf::rpg::Save save;
	FillAll(save);
	std::ostringstream os;
	lcf::LSD_Reader::Save(os, save, Engine(), "UTF-8");
	const auto bytes = os.str();
	size_t pos = 0;
	auto number = [&]() {
		uint32_t v = 0;
		while (pos < bytes.size()) {
			auto c = static_cast<uint8_t>(bytes[pos++]);
			v = (v << 7) | (c & 0x7f);
			if (!(c & 0x80)) break;
		}
		return v;
	};
	pos += number(); // file header
	trace << std::hex;
	while (pos < bytes.size()) {
		auto id = number();
		if (id == 0) break;
		size_t size = std::min<size_t>(number(), bytes.size() - pos);
		Fnv f;
		f.Add(bytes.data() + pos, size);
		pos += size;
		trace << ' ' << id << '=' << f.h;
	}
	trace << std::dec;
}

// hp/sp/gauge/hidden/hash of the states, then what only a battle has: turn, bits (defending,
// charged, looks to the other side), changes of atk,def,spi,agi and of attributes (id:shift),
// combo and last command, place on the screen, kind of the chosen action with its targets.
void TraceBattler(const char* tag, int id, Game_Battler& b) {
	Fnv st;
	for (int16_t v : b.GetStates()) st.Add(&v, sizeof v);
	trace << ' ' << tag << id << '=' << b.GetHp() << '/' << b.GetSp() << '/' << b.GetAtbGauge()
		<< '/' << b.IsHidden() << '/' << std::hex << (st.h & 0xffffffff) << std::dec;
	trace << '/' << b.GetBattleTurn() << '/' << b.IsDefending() << b.IsCharged() << b.IsDirectionFlipped()
		<< '/' << b.GetAtkModifier() << ',' << b.GetDefModifier() << ',' << b.GetSpiModifier() << ',' << b.GetAgiModifier() << '/';
	for (int i = 1; i <= static_cast<int>(lcf::Data::attributes.size()); ++i) {
		if (int shift = b.GetAttributeRateShift(i)) trace << i << ':' << shift << ',';
	}
	trace << '/' << b.GetBattleComboCommand() << ',' << b.GetBattleComboTimes() << ',' << b.GetLastBattleAction()
		<< '/' << b.GetDisplayX() << ',' << b.GetDisplayY() << '/';
	if (auto algo = b.GetBattleAlgorithm()) {
		trace << static_cast<int>(algo->GetType());
		for (auto* t : algo->GetOriginalTargets()) trace << (t->GetType() == Game_Battler::Type_Ally ? 'a' : 'e') << t->GetPartyIndex();
	}
}

void TraceState(int frame) {
	auto rng = Rand::GetRNG();
	trace << " scene=" << (Scene::instance ? Scene::scene_names[Scene::instance->type] : "-");
	trace << " rng=" << std::hex << rng() << std::dec;
	if (!Main_Data::game_system || !Main_Data::game_player) return;
	// A test battle has no map
	const bool in_battle = Game_Battle::IsBattleRunning();
	if (!Scene::Find(Scene::Map) && !in_battle) return;

	trace << " gf=" << Main_Data::game_system->GetFrameCounter();
	trace << " map=" << Game_Map::GetMapId() << ':' << Main_Data::game_player->GetX() << ',' << Main_Data::game_player->GetY();
	if (frame % state_every == 0) TraceSave();

	if (in_battle) {
		for (auto* a : Main_Data::game_party->GetActors()) TraceBattler("a", a->GetId(), *a);
		int i = 0;
		for (auto* e : Main_Data::game_enemyparty->GetEnemies()) {
			TraceBattler("e", ++i, *e);
			trace << '/' << e->GetId();
		}
	}
}

void TracePixels() {
	Fnv f;
	for (unsigned y = 0; y < screen.h && screen.data; ++y) {
		auto* row = reinterpret_cast<const uint32_t*>(screen.data + y * screen.pitch);
		for (unsigned x = 0; x < screen.w; ++x) {
			f.AddWord(row[x] & 0xffffff);
		}
	}
	trace << " px=" << screen.w << 'x' << screen.h << ':' << std::hex << f.h << std::dec;
}

// What the loudspeaker gets for this frame
size_t PlaySound(const int16_t* data, size_t frames) {
	Fnv f;
	f.Add(data, frames * 4);
	trace << " snd=" << std::hex << f.h << std::dec;
	if (sound_out) sound_out.write(reinterpret_cast<const char*>(data), frames * 4);
	return frames;
}

void Dump(int frame) {
	auto base = trace_path + "." + std::to_string(frame);
	// A test battle has no map
	if (Main_Data::game_player && (Scene::Find(Scene::Map) || Scene::Find(Scene::Battle))) {
		lcf::rpg::Save save;
		FillAll(save);
		std::ofstream xml(base + ".xml", std::ios::binary);
		lcf::LSD_Reader::SaveXml(xml, save, Engine());
	}
	std::ofstream ppm(base + ".ppm", std::ios::binary);
	ppm << "P6\n" << screen.w << ' ' << screen.h << "\n255\n";
	for (unsigned y = 0; y < screen.h && screen.data; ++y) {
		auto* row = reinterpret_cast<const uint32_t*>(screen.data + y * screen.pitch);
		for (unsigned x = 0; x < screen.w; ++x) {
			char rgb[3] = {char(row[x] >> 16), char(row[x] >> 8), char(row[x])};
			ppm.write(rgb, 3);
		}
	}
}

// As if the player had opened the menu to save, but without a sound or a scene.
void SaveGame(int frame) {
	if (!Main_Data::game_player || !Scene::Find(Scene::Map)) return;
	std::ofstream lsd(trace_path + "." + std::to_string(frame) + ".lsd", std::ios::binary);
	Scene_Save::Save(lsd, 1, true);
}

int64_t CpuUsec() {
	timespec ts;
	clock_gettime(CLOCK_THREAD_CPUTIME_ID, &ts);
	return ts.tv_sec * 1000000ll + ts.tv_nsec / 1000;
}

// The page of the keyboard that the name input shows, which the scene keeps to itself and its heirs
struct NamePage : Scene_Name {
	static int Of(Scene& scene) { return static_cast<Scene_Name&>(scene).*(&NamePage::layout_index); }
};

// Scene (with the page for the name input), frame counter, map:x,y, is something running on the map, gold, items as id:count and
// for every actor of the party id/hp/sp/level/skills/equipment/states.
void Follow(int frame) {
	std::printf("%d %s", frame, Scene::instance ? Scene::scene_names[Scene::instance->type] : "-");
	if (Scene::instance && Scene::instance->type == Scene::Name) std::printf(":%d", NamePage::Of(*Scene::instance));
	std::printf(" %d", Main_Data::game_system ? Main_Data::game_system->GetFrameCounter() : -1);
	if (Main_Data::game_system && Main_Data::game_player && Scene::Find(Scene::Map)) {
		const bool busy = Game_Message::IsMessageActive() || Game_Map::GetInterpreter().IsRunning();
		std::printf(" %d:%d,%d %d %d ", Game_Map::GetMapId(), Main_Data::game_player->GetX(), Main_Data::game_player->GetY(),
			static_cast<int>(busy), Main_Data::game_party->GetGold());
		std::vector<int> items;
		Main_Data::game_party->GetItems(items);
		std::printf("I");
		for (int id : items) std::printf("%d:%d,", id, Main_Data::game_party->GetItemCount(id));
		for (auto* a : Main_Data::game_party->GetActors()) {
			std::printf(" A%d/%d/%d/%d/", a->GetId(), a->GetHp(), a->GetSp(), a->GetLevel());
			for (int id : a->GetSkills()) std::printf("%d,", id);
			std::printf("/");
			for (int i = 1; i <= 5; ++i) std::printf("%d,", a->GetEquipment(i) ? a->GetEquipment(i)->ID : 0);
			std::printf("/");
			for (int id : a->GetInflictedStates()) std::printf("%d,", id);
		}
	}
	std::printf("\n");
	std::fflush(stdout);
}

// What --keys gives, by the frame from which on it holds
struct RawInput {
	Point mouse;
	Input::KeyStatus keys;
};
std::map<int, RawInput> raw_input;
int current_frame = 0;

bool ReadKeys(const std::string& path) {
	std::ifstream in(path);
	if (!in) return false;
	std::string line;
	while (std::getline(in, line)) {
		std::istringstream words(line);
		int frame;
		RawInput raw;
		char comma;
		if (!(words >> frame >> raw.mouse.x >> comma >> raw.mouse.y)) continue;
		std::string name;
		while (words >> name) {
			Input::Keys::InputKey key;
			if (Input::Keys::kInputKeyNames.etag(name.c_str(), key)) raw.keys[key] = true;
		}
		raw_input[frame] = raw;
	}
	g_reference_input_hook = [](Input::KeyStatus& keys, Point& mouse) {
		auto next = raw_input.upper_bound(current_frame);
		if (next == raw_input.begin()) return;
		const RawInput& raw = std::prev(next)->second;
		keys = raw.keys;
		mouse = raw.mouse;
	};
	return true;
}

// Also runs when the engine ends the process itself after a fatal error.
void Finish() {
	trace.flush();
	timing.flush();
	log_out.flush();
	sound_out.flush();
	if (!coverage_path.empty()) {
		std::ofstream out(coverage_path);
		for (auto& [code, n] : coverage) out << code << ' ' << n << '\n';
	}
	// The player has made an empty configuration file and a log there
	for (const char* name : {"/config.ini", "/EasyRPG-Player.log"}) {
		unlink((std::string(config_dir) + name).c_str());
	}
	rmdir(config_dir);
}

int Usage(const char* why) {
	std::fprintf(stderr, "headless: %s\nusage: headless play --trace FILE [--layers state,pixels,sound] [player options]\n", why);
	return 2;
}
} // namespace

int PlayMain(int argc, char** argv) {
	int max_frames = 20000;
	bool follow = false;
	std::string keys_path;
	std::set<int> dumps, saves;
	std::vector<std::string> args{"easyrpg-player"};
	for (int i = 0; i < argc; ++i) {
		std::string a = argv[i];
		auto value = [&]() -> std::string {
			if (i + 1 >= argc) std::exit(Usage((a + " needs a value").c_str()));
			return argv[++i];
		};
		if (a == "--trace") trace_path = value();
		else if (a == "--layers") {
			auto v = value();
			layer_state = v.find("state") != std::string::npos;
			layer_pixels = v.find("pixels") != std::string::npos;
			layer_sound = v.find("sound") != std::string::npos;
		}
		else if (a == "--state-every") state_every = std::max(1, std::atoi(value().c_str()));
		else if (a == "--max-frames") max_frames = std::atoi(value().c_str());
		else if (a == "--dump-frame") dumps.insert(std::atoi(value().c_str()));
		else if (a == "--save-frame") saves.insert(std::atoi(value().c_str()));
		else if (a == "--coverage") coverage_path = value();
		else if (a == "--timing") timing.open(value());
		else if (a == "--log") log_out.open(value());
		else if (a == "--sound-out") sound_out.open(value(), std::ios::binary);
		else if (a == "--sound-rate") g_reference_audio_rate = std::atoi(value().c_str());
		else if (a == "--keys") keys_path = value();
		else if (a == "--follow") follow = true;
		else args.push_back(a);
	}
	if (trace_path.empty()) return Usage("--trace is required");
	trace.open(trace_path, std::ios::binary);
	if (!trace) return Usage("cannot write the trace file");

	// An empty configuration folder of its own keeps the user's settings out.
	std::atexit(Finish);
	if (std::find(args.begin(), args.end(), "--config-path") == args.end()) {
		if (!mkdtemp(config_dir)) return Usage("cannot create a configuration folder");
		args.insert(args.end(), {"--config-path", config_dir});
	}
	// --audio keeps the sound, for the layer `sound` and the settings of the audio
	auto audio = std::find(args.begin(), args.end(), "--audio");
	if (audio != args.end()) args.erase(audio);
	else args.push_back("--no-audio");
	args.push_back("--no-log-color");

	LibretroUi::environ_cb = Environment;
	LibretroUi::input_poll_cb = InputPoll;
	LibretroUi::SetRetroVideoCallback(Video);
	LibretroUi::SetRetroInputStateCallback(InputState);
	LibretroAudio::SetRetroAudioCallback(PlaySound);
	LibretroAudio::EnableAudio(layer_sound);
	Output::SetLogCallback(Log);
	Output::IgnorePause(true);
	g_reference_command_hook = [](int code) { ++coverage[code]; };
	if (!keys_path.empty() && !ReadKeys(keys_path)) return Usage("cannot read the file of --keys");

	Player::Init(args);
	Player::Run(); // returns at once on this target

	int exit_code = 0;
	int frame = 0;
	while (true) {
		if (frame >= max_frames) {
			trace << "FRAME LIMIT\n";
			exit_code = kExitFrameLimit;
			break;
		}
		LibretroClock::time_in_microseconds += kFrameUsec;
		current_frame = frame + 1;
		auto begin = CpuUsec();
		Player::MainLoop();
		auto used = CpuUsec() - begin;
		if (!DisplayUi || shutdown_requested) break;
		++frame;
		trace << "F " << frame;
		if (layer_state) TraceState(frame);
		if (layer_pixels) TracePixels();
		LibretroAudio::AudioThreadCallback();
		trace << '\n';
		if (follow) Follow(frame);
		if (timing) timing << frame << ' ' << Scene::scene_names[Scene::instance->type] << ' ' << used << '\n';
		if (dumps.count(frame)) Dump(frame);
		if (saves.count(frame)) SaveGame(frame);
	}
	trace << "END " << frame << '\n';
	Finish();
	// Skip static destructors: the engine is already shut down.
	std::_Exit(exit_code);
}
