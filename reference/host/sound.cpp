/*
 * headless sound SCRIPT [--out FILE] [--rate N]
 *
 * Plays sounds as a list of commands says, without a game. Every `decode` prints what the
 * program would have given to the loudspeaker. The commands are in Commands() below; a line
 * that starts with # is a comment.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 */
#include "host.h"

#include "audio.h"
#include "audio_decoder_midi.h"
#include "audio_generic.h"
#include "audio_midi.h"
#include "audio_resampler.h"
#include "audio_secache.h"
#include "decoder_fluidsynth.h"
#include "decoder_fmmidi.h"
#include "filefinder.h"
#include "graphics.h"
#include "output.h"
#include "player.h"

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

namespace {
int output_rate = 44100;
std::ofstream raw;

struct Speaker : GenericAudio {
	explicit Speaker(const Game_ConfigAudio& cfg) : GenericAudio(cfg) {
		SetFormat(output_rate, AudioDecoder::Format::S16, 2);
	}
	void LockMutex() const override {}
	void UnlockMutex() const override {}
};

// In place of a synthesizer: prints what the MIDI player sends
struct MessagePrinter : MidiDecoder {
	// Off while the player is destroyed: nobody hears its last reset, and the port sends none
	static inline bool is_on = true;

	void SendMidiMessage(uint32_t message) override {
		if (is_on) std::printf("M %06x\n", message);
	}
	void SendSysExMessage(const uint8_t* data, size_t size) override {
		if (!is_on) return;
		std::printf("X ");
		for (size_t i = 0; i < size; ++i) std::printf("%02x", data[i]);
		std::printf("\n");
	}
	int FillBuffer(uint8_t* buffer, int length) override {
		std::memset(buffer, 0, length);
		return length;
	}
	std::string GetName() override { return "printer"; }
};

Filesystem_Stream::InputStream OpenFile(const std::string& path) {
	return FileFinder::Root().OpenInputStream(path);
}

void Log(LogLevel lvl, std::string const& msg, LogCallbackUserData) {
	std::printf("LOG %d %s\n", static_cast<int>(lvl), msg.c_str());
}

void PrintSamples(const std::vector<int16_t>& samples) {
	std::printf("%016llx", static_cast<unsigned long long>(Fnv1a(samples.data(), samples.size() * 2)));
	if (raw) raw.write(reinterpret_cast<const char*>(samples.data()), samples.size() * 2);
}

std::vector<uint8_t> Bytes(const std::string& hex) {
	std::vector<uint8_t> bytes;
	for (size_t i = 0; i + 1 < hex.size(); i += 2) bytes.push_back(std::stoi(hex.substr(i, 2), nullptr, 16));
	return bytes;
}

class Commands {
public:
	~Commands() { CloseMidi(); }
	bool Run(const std::string& line);

private:
	std::unique_ptr<Speaker> speaker = std::make_unique<Speaker>(Game_ConfigAudio());
	std::unique_ptr<AudioDecoderBase> midi;
	std::unique_ptr<FmMidiDecoder> fm;
	std::unique_ptr<FluidSynthDecoder> sf;
	std::unique_ptr<AudioDecoderBase> decoder;

	void Decode(int frames);
	void CloseMidi();
};

void Commands::CloseMidi() {
	MessagePrinter::is_on = false;
	midi.reset();
	MessagePrinter::is_on = true;
}

// One buffer of the loudspeaker, and what the game can ask about the music then
void Commands::Decode(int frames) {
	std::vector<int16_t> samples(frames * 2);
	speaker->Decode(reinterpret_cast<uint8_t*>(samples.data()), frames * 4);
	std::printf("D ");
	PrintSamples(samples);
	std::printf(" ticks=%d once=%d playing=%d type=%s", speaker->BGM_GetTicks(), speaker->BGM_PlayedOnce(),
		speaker->BGM_IsPlaying(), speaker->BGM_GetType().c_str());
	int frequency = 0, channels = 0;
	AudioDecoder::Format format;
	if (speaker->BGM_GetFormat(frequency, format, channels)) std::printf(" format=%d/%d", frequency, channels);
	std::printf("\n");
}

bool Commands::Run(const std::string& line) {
	std::istringstream in(line);
	std::string name;
	in >> name;
	if (name.empty() || name[0] == '#') return true;
	// The last argument of the commands with a file, which can have spaces
	auto file = [&]() {
		std::string path;
		std::getline(in >> std::ws, path);
		return path;
	};
	auto number = [&]() {
		int value = 0;
		in >> value;
		return value;
	};

	// Everything as at the start of a game
	if (name == "reset") {
		speaker = std::make_unique<Speaker>(Game_ConfigAudio());
		AudioSeCache::Clear();
		MidiDecoder::Reset();
	}
	// The mixer. bgm VOLUME PITCH FADEIN BALANCE FILE, se VOLUME PITCH BALANCE FILE
	else if (name == "bgm") {
		int volume = number(), pitch = number(), fadein = number(), balance = number();
		speaker->BGM_Play(OpenFile(file()), volume, pitch, fadein, balance);
	}
	else if (name == "stop") speaker->BGM_Stop();
	else if (name == "pause") speaker->BGM_Pause();
	else if (name == "resume") speaker->BGM_Resume();
	else if (name == "fade") speaker->BGM_Fade(number());
	else if (name == "volume") speaker->BGM_Volume(number());
	else if (name == "pitch") speaker->BGM_Pitch(number());
	else if (name == "balance") speaker->BGM_Balance(number());
	else if (name == "se") {
		int volume = number(), pitch = number(), balance = number();
		std::string path = file();
		auto se = AudioSeCache::GetCachedSe(path);
		if (!se) se = AudioSeCache::Create(OpenFile(path), path);
		if (!se) std::printf("not supported\n");
		else speaker->SE_Play(std::move(se), volume, pitch, balance);
	}
	else if (name == "se-stop") speaker->SE_Stop();
	else if (name == "music-volume") speaker->BGM_SetGlobalVolume(number());
	else if (name == "sound-volume") speaker->SE_SetGlobalVolume(number());
	else if (name == "soundfont") Audio().SetFluidsynthSoundfont(file());
	// decode FRAMES COUNT
	else if (name == "decode") {
		int frames = number();
		for (int i = number(); i > 0; --i) Decode(frames);
	}
	// A decoder alone, without the mixer. open FILE, read SAMPLES COUNT, rewind
	else if (name == "open") {
		auto stream = OpenFile(file());
		decoder.reset();
		if (stream) decoder = AudioDecoder::Create(stream, false);
		if (decoder && !decoder->Open(std::move(stream))) decoder.reset();
		int frequency = 0, channels = 0;
		AudioDecoder::Format format;
		if (decoder) {
			decoder->GetFormat(frequency, format, channels);
			std::printf("O %s %d/%d\n", decoder->GetType().c_str(), frequency, channels);
		} else {
			std::printf("O -\n");
		}
	}
	else if (name == "read" && decoder) {
		int size = number();
		for (int i = number(); i > 0; --i) {
			std::vector<int16_t> samples(size);
			int res = decoder->Decode(reinterpret_cast<uint8_t*>(samples.data()), size * 2);
			std::printf("R ");
			PrintSamples(samples);
			std::printf(" %d ticks=%d finished=%d loops=%d\n", res < 0 ? -1 : res / 2, decoder->GetTicks(),
				decoder->IsFinished(), decoder->GetLoopCount());
		}
	}
	else if (name == "rewind" && decoder) decoder->Rewind();
	else if (name == "loop" && decoder) decoder->SetLooping(number() != 0);
	// The MIDI player with its messages in place of the sound. midi FILE, then midi-...
	else if (name == "midi") {
		CloseMidi();
		midi = std::make_unique<AudioDecoderMidi>(std::make_unique<MessagePrinter>());
		std::printf("O %d\n", midi->Open(OpenFile(file())));
		midi->SetLooping(true);
	}
	else if (name == "midi-volume") midi->SetVolume(number());
	else if (name == "midi-fade") {
		int end = number(), duration = number();
		midi->SetFade(end, std::chrono::milliseconds(duration));
	}
	else if (name == "midi-balance") midi->SetBalance(number());
	else if (name == "midi-pitch") midi->SetPitch(number());
	else if (name == "midi-close") CloseMidi();
	else if (name == "midi-decode") {
		int frames = number();
		for (int i = number(); i > 0; --i) {
			std::vector<uint8_t> samples(frames * 4);
			midi->Update(std::chrono::milliseconds(frames * 1000 / 44100));
			int res = midi->Decode(samples.data(), frames * 4);
			std::printf("T %d ticks=%d finished=%d loops=%d\n", res / 4, midi->GetTicks(), midi->IsFinished(),
				midi->GetLoopCount());
		}
	}
	// The FM synthesizer alone. fm, fm-message HEX, fm-sysex HEX, fm-decode FRAMES COUNT
	else if (name == "fm") fm = std::make_unique<FmMidiDecoder>();
	else if (name == "fm-message") {
		uint32_t message = 0;
		in >> std::hex >> message;
		fm->SendMidiMessage(message);
	}
	else if (name == "fm-sysex") {
		std::vector<uint8_t> bytes = Bytes(file());
		fm->SendSysExMessage(bytes.data(), bytes.size());
	}
	else if (name == "fm-decode") {
		int frames = number();
		for (int i = number(); i > 0; --i) {
			std::vector<int16_t> samples(frames * 2);
			fm->FillBuffer(reinterpret_cast<uint8_t*>(samples.data()), frames * 4);
			std::printf("F ");
			PrintSamples(samples);
			std::printf("\n");
		}
	}
	// FluidSynth alone. sf FILE, sf-message HEX, sf-sysex HEX, sf-decode FRAMES COUNT
	else if (name == "sf") {
		sf.reset();
		MidiDecoder::Reset();
		// Only for the path: it can load a soundfont only once
		Output::SetLogCallback([](LogLevel, std::string const&, LogCallbackUserData) {});
		Audio().SetFluidsynthSoundfont(file());
		Output::SetLogCallback(Log);
		FluidSynthDecoder::ResetState();
		std::string status;
		if (FluidSynthDecoder::Initialize(status)) {
			// The program always makes one more to see if the soundfont can be used
			sf = std::make_unique<FluidSynthDecoder>();
			sf.reset();
			sf = std::make_unique<FluidSynthDecoder>();
		}
		std::printf("O %d\n", sf != nullptr);
	}
	else if (name == "sf-message") {
		uint32_t message = 0;
		in >> std::hex >> message;
		if (sf) sf->SendMidiMessage(message);
	}
	else if (name == "sf-sysex") {
		std::vector<uint8_t> bytes = Bytes(file());
		if (sf) sf->SendSysExMessage(bytes.data(), bytes.size());
	}
	else if (name == "sf-decode") {
		int frames = number();
		for (int i = number(); sf && i > 0; --i) {
			std::vector<int16_t> samples(frames * 2);
			sf->FillBuffer(reinterpret_cast<uint8_t*>(samples.data()), frames * 4);
			std::printf("S ");
			PrintSamples(samples);
			std::printf("\n");
		}
	}
	else {
		std::fprintf(stderr, "sound: bad command: %s\n", line.c_str());
		return false;
	}
	return true;
}
} // namespace

int SoundMain(int argc, char** argv) {
	std::string script;
	for (int i = 0; i < argc; ++i) {
		std::string arg = argv[i];
		if (arg == "--out" && i + 1 < argc) raw.open(argv[++i], std::ios::binary);
		else if (arg == "--rate" && i + 1 < argc) output_rate = std::atoi(argv[++i]);
		else script = arg;
	}
	std::ifstream in(script);
	if (!in) {
		std::fputs("usage: headless sound SCRIPT [--out FILE] [--rate N]\n", stderr);
		return 2;
	}
	// Warnings go to the overlay of the screen too
	Player::player_config.log_enabled.Set(false);
	Graphics::Init();
	Output::SetLogCallback(Log);
	FileFinder::SetGameFilesystem(FileFinder::Root().Create("."));
	int exit_code = 0;
	{
		Commands commands;
		std::string line;
		while (exit_code == 0 && std::getline(in, line)) {
			if (!commands.Run(line)) exit_code = 2;
		}
	}
	std::fflush(stdout);
	raw.close();
	// Skip static destructors, like `play`
	std::_Exit(exit_code);
}
