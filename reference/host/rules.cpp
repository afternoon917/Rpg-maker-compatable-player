/*
 * headless rules: the rules of battles without a scene.
 *
 * Loads a game, makes a party, starts Game_Battle::Init with a troop and then lets the enemy
 * AIs, the auto battle and a script of pseudo random actions play some rounds. Everything that
 * the rules compute is printed. The Rust port has the same command in rust/src/probe/rules.rs
 * with the same output; reference/check_rules.py compares them. Both make their choices with the
 * same generator (not that of the engine), so the order of its use must be the same as there.
 *
 * Usage: headless rules --project-path GAME --troop N [--condition C] [--formation F]
 *        [--terrain T] --seed S --rounds R [--party 1,2,3] [--level L] [player options]
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 */
#include "host.h"
#include "platform/libretro/ui.h"
#include "algo.h"
#include "autobattle.h"
#include "enemyai.h"
#include "game_actor.h"
#include "game_actors.h"
#include "game_battle.h"
#include "game_battlealgorithm.h"
#include "game_enemy.h"
#include "game_enemyparty.h"
#include "game_party.h"
#include "game_screen.h"
#include "game_switches.h"
#include "game_system.h"
#include "game_variables.h"
#include "main_data.h"
#include "output.h"
#include "player.h"
#include "rand.h"
#include <lcf/data.h>
#include <lcf/reader_util.h>

#include <algorithm>
#include <cinttypes>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <string>
#include <vector>
#include <unistd.h>

namespace {
namespace BA = Game_BattleAlgorithm;
using Weapon = Game_Battler::Weapon;

bool report_log = false;

void LogLine(LogLevel level, std::string const& message, LogCallbackUserData) {
	if (level == LogLevel::Error) {
		std::printf("ERROR %s\n", message.c_str());
		std::fflush(stdout);
	} else if (report_log && level == LogLevel::Warning && message.rfind("Image not found", 0) != 0) {
		// Missing pictures are a matter of drawing, not of rules
		std::printf("log %s\n", message.c_str());
	}
}

bool Environment(unsigned cmd, void* data) {
	switch (cmd) {
		case RETRO_ENVIRONMENT_GET_VARIABLE:
			static_cast<retro_variable*>(data)->value = "Disabled";
			return true;
		case RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE:
			*static_cast<bool*>(data) = false;
			return true;
		case RETRO_ENVIRONMENT_SET_GEOMETRY:
		case RETRO_ENVIRONMENT_SHUTDOWN:
			return true;
	}
	return false;
}

void Video(const void*, unsigned, unsigned, size_t) {}
int16_t InputState(unsigned, unsigned, unsigned, unsigned) { return 0; }
void InputPoll() {}

/** splitmix64, only for the choices of this program */
struct Choice {
	uint64_t state;

	uint64_t Next() {
		state += 0x9e3779b97f4a7c15ull;
		uint64_t z = state;
		z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
		z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
		return z ^ (z >> 31);
	}
	int Below(int n) {
		uint64_t v = Next();
		return n > 0 ? static_cast<int>(v % static_cast<uint64_t>(n)) : 0;
	}
	bool Chance(int percent) { return Below(100) < percent; }
};

struct Setup {
	int troop = 1;
	int condition = 0;
	int formation = -1;
	int terrain = -1;
	int seed = 1;
	int rounds = 3;
	int level = 0;
	std::vector<int> party;
} setup;

Choice pick;

int Rng() {
	auto copy = Rand::GetRNG();
	return static_cast<int>(copy());
}

void PrintRng(const char* where) {
	std::printf("rng %s %08x\n", where, static_cast<unsigned>(Rng()));
}

template <class T>
std::string Join(const T& values) {
	std::string out;
	for (const auto& v : values) {
		if (!out.empty()) out += ',';
		out += std::to_string(static_cast<long long>(v));
	}
	return out;
}

std::string Name(const Game_Battler& b) {
	if (b.GetType() == Game_Battler::Type_Ally) {
		return "a" + std::to_string(b.GetId());
	}
	return "e" + std::to_string(Main_Data::game_enemyparty->GetEnemyPositionInParty(static_cast<const Game_Enemy*>(&b)));
}

std::string Name(const Game_Battler* b) {
	return b ? Name(*b) : std::string("-");
}

/** The enemies and then the party */
std::vector<Game_Battler*> All() {
	std::vector<Game_Battler*> all;
	Main_Data::game_enemyparty->GetBattlers(all);
	Main_Data::game_party->GetBattlers(all);
	return all;
}

std::vector<Game_Battler*> SideOf(bool enemies) {
	std::vector<Game_Battler*> out;
	if (enemies) Main_Data::game_enemyparty->GetBattlers(out);
	else Main_Data::game_party->GetBattlers(out);
	return out;
}

Game_Party_Base* PartyOf(bool enemies) {
	if (enemies) return Main_Data::game_enemyparty.get();
	return Main_Data::game_party.get();
}

bool IsEnemy(const Game_Battler& b) { return b.GetType() == Game_Battler::Type_Enemy; }
Game_Actor* AsActor(Game_Battler* b) { return IsEnemy(*b) ? nullptr : static_cast<Game_Actor*>(b); }

int ItemCount() { return static_cast<int>(lcf::Data::items.size()); }
int SkillCount() { return static_cast<int>(lcf::Data::skills.size()); }
int StateCount() { return static_cast<int>(lcf::Data::states.size()); }
int AttributeCount() { return static_cast<int>(lcf::Data::attributes.size()); }

bool Has2k3Rules() { return Player::IsRPG2k3(); }

std::string Flags(const Game_Battler& b) {
	std::string s;
	s += b.IsDefending() ? 'D' : '-';
	s += b.IsCharged() ? 'C' : '-';
	s += b.IsHidden() ? 'H' : '-';
	s += b.IsDirectionFlipped() ? 'F' : '-';
	return s;
}

/** Everything that changes while a battle goes on, one line */
void Brief(Game_Battler& b) {
	std::vector<int> turns;
	for (size_t i = 0; i < b.GetStates().size(); ++i) {
		if (b.GetStates()[i] != 0) {
			turns.push_back(static_cast<int>(i + 1));
			turns.push_back(b.GetStates()[i]);
		}
	}
	std::vector<int> shifts;
	for (int i = 1; i <= AttributeCount(); ++i) {
		if (int shift = b.GetAttributeRateShift(i)) {
			shifts.push_back(i);
			shifts.push_back(shift);
		}
	}
	auto algo = b.GetBattleAlgorithm();
	std::printf("  %s id=%d hp=%d sp=%d st=%s mod=%d,%d,%d,%d shift=%s %s atb=%d turn=%d combo=%d,%d,%d pos=%d,%d algo=%d\n",
		Name(b).c_str(), b.GetId(), b.GetHp(), b.GetSp(), Join(turns).c_str(),
		b.GetAtkModifier(), b.GetDefModifier(), b.GetSpiModifier(), b.GetAgiModifier(), Join(shifts).c_str(),
		Flags(b).c_str(), b.GetAtbGauge(), b.GetBattleTurn(),
		b.GetBattleComboCommand(), b.GetBattleComboTimes(), b.GetLastBattleAction(),
		b.GetBattlePosition().x, b.GetBattlePosition().y,
		algo ? static_cast<int>(algo->GetType()) : -1);
}

void BriefAll() {
	for (auto* b : All()) Brief(*b);
}

/** Every value that somebody can be asked for */
void Values(Game_Battler& b) {
	const std::string name = Name(b);
	const char* n = name.c_str();
	std::printf("values %s name=%.*s id=%d index=%d\n", n, static_cast<int>(b.GetName().size()), b.GetName().data(),
		b.GetId(), b.GetPartyIndex());
	std::printf(" hp=%d/%d sp=%d/%d full=%d%d exists=%d dead=%d\n", b.GetHp(), b.GetMaxHp(), b.GetSp(), b.GetMaxSp(),
		b.HasFullHp(), b.HasFullSp(), b.Exists(), b.IsDead());
	const auto* significant = b.GetSignificantState();
	std::vector<int> by_priority;
	for (auto* s : b.GetInflictedStatesOrderedByPriority()) by_priority.push_back(s->ID);
	std::printf(" states=%s inflicted=%s priority=%s significant=%d restriction=%d\n", Join(b.GetStates()).c_str(),
		Join(b.GetInflictedStates()).c_str(), Join(by_priority).c_str(), significant ? significant->ID : 0,
		static_cast<int>(b.GetSignificantRestriction()));
	std::printf(" act=%d recover=%d evade_all=%d reflect=%d immune=%d\n", b.CanAct(), b.CanActOrRecoverable(),
		b.EvadesAllPhysicalAttacks(), b.HasReflectState(), b.IsImmuneToAttributeDownshifts());
	std::vector<int> probability;
	for (int i = 1; i <= StateCount(); ++i) probability.push_back(b.GetStateProbability(i));
	std::printf(" probability=%s\n", Join(probability).c_str());
	std::vector<int> rates, shifts, can_up, can_down;
	for (int i = 1; i <= AttributeCount(); ++i) {
		rates.push_back(b.GetAttributeRate(i));
		shifts.push_back(b.GetAttributeRateShift(i));
		can_up.push_back(b.CanShiftAttributeRate(i, 1));
		can_down.push_back(b.CanShiftAttributeRate(i, -1));
	}
	std::printf(" rate=%s shift=%s up=%s down=%s\n", Join(rates).c_str(), Join(shifts).c_str(), Join(can_up).c_str(),
		Join(can_down).c_str());
	for (int w = -1; w <= 2; ++w) {
		const auto weapon = static_cast<Weapon>(w);
		float crit = b.GetCriticalHitChance(weapon);
		uint32_t crit_bits;
		std::memcpy(&crit_bits, &crit, 4);
		std::printf(" w%d atk=%d/%d def=%d/%d spi=%d/%d agi=%d/%d hit=%d crit=%08x\n", w, b.GetAtk(weapon),
			b.GetBaseAtk(weapon), b.GetDef(weapon), b.GetBaseDef(weapon), b.GetSpi(weapon), b.GetBaseSpi(weapon),
			b.GetAgi(weapon), b.GetBaseAgi(weapon), b.GetHitChance(weapon), static_cast<unsigned>(crit_bits));
		std::printf(" w%d preemptive=%d attacks=%d all=%d ignore=%d sp_cost=%d\n", w, b.HasPreemptiveAttack(weapon),
			b.GetNumberOfAttacks(weapon), b.HasAttackAll(weapon), b.AttackIgnoresEvasion(weapon),
			b.CalculateWeaponSpCost(weapon));
	}
	std::printf(" change");
	for (int change : {-10000, -50, 50, 10000}) {
		std::printf(" %d,%d,%d,%d", b.CanChangeAtkModifier(change), b.CanChangeDefModifier(change),
			b.CanChangeSpiModifier(change), b.CanChangeAgiModifier(change));
	}
	std::printf("\n");
	std::printf(" hit_mod=%d strong=%d no_crit=%d evasion_up=%d\n", b.GetHitChanceModifierFromStates(),
		b.HasStrongDefense(), b.PreventsCritical(), b.HasPhysicalEvasionUp());
	std::vector<int> usable;
	for (int i = 1; i <= SkillCount(); ++i) {
		if (b.IsSkillUsable(i)) {
			usable.push_back(i);
			usable.push_back(b.CalculateSkillCost(i));
			usable.push_back(b.CalculateSkillHpCost(i));
		}
	}
	std::printf(" usable=%s\n", Join(usable).c_str());
	std::vector<int> costs;
	for (int i = 1; i <= std::min(SkillCount(), 40); ++i) costs.push_back(b.CalculateSkillCost(i));
	std::printf(" costs=%s\n", Join(costs).c_str());
	const Point original = b.GetOriginalPosition();
	// IsSpriteDirectionFlipped asks the sprite, which only a scene makes
	std::printf(" animation=%d original=%d,%d display=%d,%d fly=%d frame=%d atb_full=%d\n",
		b.GetBattleAnimationId(), original.x, original.y, b.GetDisplayX(), b.GetDisplayY(),
		b.GetFlyingOffset(), b.GetBattleFrameCounter(), b.IsAtbGaugeFull());
	Brief(b);
}

uint64_t Bits(double v) {
	uint64_t bits;
	std::memcpy(&bits, &v, 8);
	return bits;
}

/** The calculations of algo.cpp between two, without variance */
void Calculations(Game_Battler& source, Game_Battler& target) {
	const auto cond = Game_Battle::GetBattleCondition();
	const bool bug = pick.Chance(50);
	std::printf("calc %s %s bug=%d", Name(source).c_str(), Name(target).c_str(), bug);
	for (int w = -1; w <= 2; ++w) {
		const auto weapon = static_cast<Weapon>(w);
		std::printf(" | %d %d %d,%d,%d,%d", Algo::CalcNormalAttackToHit(source, target, weapon, cond, bug),
			Algo::CalcCriticalHitChance(source, target, weapon, -1),
			Algo::CalcNormalAttackEffect(source, target, weapon, false, false, false, cond, bug),
			Algo::CalcNormalAttackEffect(source, target, weapon, true, false, false, cond, bug),
			Algo::CalcNormalAttackEffect(source, target, weapon, false, true, false, cond, bug),
			Algo::CalcNormalAttackEffect(source, target, weapon, true, true, false, cond, bug));
	}
	std::printf("\n");
	std::printf(" row=%d%d%d%d self=%d defend=%d\n", Algo::IsRowAdjusted(source, cond, true, false),
		Algo::IsRowAdjusted(source, cond, true, true), Algo::IsRowAdjusted(target, cond, false, false),
		Algo::IsRowAdjusted(target, cond, false, true), Algo::CalcSelfDestructEffect(source, target, false),
		Algo::AdjustDamageForDefend(1000, target));
	for (int k = 0; k < 3 && SkillCount() > 0; ++k) {
		const int id = 1 + pick.Below(SkillCount());
		const auto& skill = lcf::Data::skills[id - 1];
		const bool crit = pick.Chance(30);
		std::printf(" skill %d hit=%d effect=%d\n", id, Algo::CalcSkillToHit(source, target, skill, cond, bug),
			Algo::CalcSkillEffect(source, target, skill, false, crit, cond, bug));
	}
}

void PageConditions() {
	const auto* troop = lcf::ReaderUtil::GetElement(lcf::Data::troops, setup.troop);
	auto all = All();
	for (size_t p = 0; p < troop->pages.size(); ++p) {
		const auto& condition = troop->pages[p].condition;
		std::string met;
		met += Game_Interpreter_Battle::AreConditionsMet(condition, nullptr) ? '1' : '0';
		for (auto* b : all) met += Game_Interpreter_Battle::AreConditionsMet(condition, b) ? '1' : '0';
		std::printf("page %d %s\n", static_cast<int>(p), met.c_str());
	}
}

/** Turns switches and variables of the page conditions, as events would */
void TurnPageSwitches() {
	const auto* troop = lcf::ReaderUtil::GetElement(lcf::Data::troops, setup.troop);
	for (const auto& page : troop->pages) {
		const auto& c = page.condition;
		if (c.flags.switch_a && pick.Chance(40)) Main_Data::game_switches->Set(c.switch_a_id, pick.Chance(75));
		if (c.flags.switch_b && pick.Chance(40)) Main_Data::game_switches->Set(c.switch_b_id, pick.Chance(75));
		if (c.flags.variable && pick.Chance(40)) {
			Main_Data::game_variables->Set(c.variable_id, c.variable_value - 1 + pick.Below(3));
		}
	}
}

void ItemUsability() {
	const auto actors = Main_Data::game_party->GetActors();
	for (int i = 1; i <= ItemCount(); ++i) {
		std::string usable;
		usable += Main_Data::game_party->IsItemUsable(i, nullptr) ? '1' : '0';
		for (auto* a : actors) {
			usable += Main_Data::game_party->IsItemUsable(i, a) ? '1' : '0';
			usable += a->IsItemUsable(i) ? '1' : '0';
		}
		std::printf("item %d %s\n", i, usable.c_str());
	}
}

void DescribeSound(const char* what, const lcf::rpg::Sound* sound) {
	if (!sound) {
		std::printf(" %s=-\n", what);
		return;
	}
	std::printf(" %s=%s,%d,%d,%d\n", what, sound->name.c_str(), static_cast<int>(sound->volume),
		static_cast<int>(sound->tempo), static_cast<int>(sound->balance));
}

/** What an action is, without running it */
void Describe(const char* what, const BA::AlgorithmBase* a) {
	if (!a) {
		std::printf("%s none\n", what);
		return;
	}
	std::printf("%s %s type=%d", what, Name(a->GetSource()).c_str(), static_cast<int>(a->GetType()));
	switch (a->GetType()) {
		case BA::Type::Normal: {
			auto* normal = static_cast<const BA::Normal*>(a);
			std::printf(" dual=%d charged=%d weapon=%d", normal->IsDualAttack(), normal->IsChargedAttack(),
				static_cast<int>(normal->GetWeapon()));
			break;
		}
		case BA::Type::Skill: {
			auto* skill = static_cast<const BA::Skill*>(a);
			std::printf(" skill=%d item=%d", skill->GetSkill().ID, skill->GetItem() ? skill->GetItem()->ID : 0);
			break;
		}
		case BA::Type::Item:
			std::printf(" item=%d", const_cast<BA::AlgorithmBase*>(a)->GetActionId());
			break;
		case BA::Type::Transform:
			std::printf(" enemy=%d", const_cast<BA::AlgorithmBase*>(a)->GetActionId());
			break;
		default:
			break;
	}
	std::string originals;
	for (auto* t : a->GetOriginalTargets()) originals += Name(t) + ";";
	auto* party = a->GetOriginalPartyTarget();
	std::printf(" targets=%s party=%d single=%s repeat=%d/%d\n", originals.c_str(),
		party ? (party == Main_Data::game_party.get() ? 0 : 1) : -1, Name(a->GetOriginalSingleTarget()).c_str(),
		a->GetCurrentRepeat(), a->GetTotalRepetitions());
}

/**
 * Without somebody to aim at the original has no target and crashes; a battle would be over
 * by then.
 */
bool BothSides() {
	for (bool enemies : {false, true}) {
		std::vector<Game_Battler*> active;
		PartyOf(enemies)->GetActiveBattlers(active);
		if (active.empty()) return false;
	}
	return true;
}

/** Brings somebody back if a whole side is gone */
void KeepSides() {
	for (bool enemies : {false, true}) {
		std::vector<Game_Battler*> active;
		PartyOf(enemies)->GetActiveBattlers(active);
		auto list = SideOf(enemies);
		if (!active.empty() || list.empty()) continue;
		auto* b = list[pick.Below(static_cast<int>(list.size()))];
		b->SetHidden(false);
		if (b->IsDead()) b->RemoveState(1, false);
		std::printf("keep %s\n", Name(b).c_str());
		Brief(*b);
	}
}

void EnemyChoices() {
	static const char* const names[] = {"RPG_RT", "RPG_RT+"};
	for (auto* enemy : Main_Data::game_enemyparty->GetEnemies()) {
		if (!enemy->Exists()) continue;
		for (int k = 0; k < 2; ++k) {
			const bool defending = enemy->IsDefending();
			auto ai = EnemyAi::CreateAlgorithm(names[k]);
			ai->SetEnemyAiAction(*enemy);
			auto algo = enemy->GetBattleAlgorithm();
			Describe("ai", algo.get());
			if (algo) std::printf(" possible=%d\n", algo->ActionIsPossible());
			PrintRng("ai");
			enemy->SetBattleAlgorithm(nullptr);
			enemy->SetIsDefending(defending);
		}
		std::vector<int> effective;
		for (int k = 0; k < 4 && SkillCount() > 0; ++k) {
			const int id = 1 + pick.Below(SkillCount());
			const auto& skill = lcf::Data::skills[id - 1];
			std::string bits;
			for (auto* t : All()) {
				bits += EnemyAi::IsSkillEffectiveOn(skill, *t, false) ? '1' : '0';
				bits += EnemyAi::IsSkillEffectiveOn(skill, *t, true) ? '1' : '0';
			}
			std::printf("effective %d %s\n", id, bits.c_str());
		}
	}
}

void Ranks(Game_Actor& actor) {
	const auto cond = Game_Battle::GetBattleCondition();
	const bool bug = pick.Chance(50);
	const bool variance = pick.Chance(30);
	for (int w = -1; w <= 2; ++w) {
		const auto weapon = static_cast<Weapon>(w);
		std::printf("rank normal %d %016" PRIx64, w,
			Bits(AutoBattle::CalcNormalAttackAutoBattleRank(actor, weapon, cond, variance, bug)));
		for (auto* t : SideOf(true)) {
			std::printf(" %016" PRIx64, Bits(AutoBattle::CalcNormalAttackAutoBattleTargetRank(actor, *t, weapon, cond, variance, bug)));
		}
		std::printf("\n");
	}
	std::vector<int> skills(actor.GetSkills().begin(), actor.GetSkills().end());
	for (int k = 0; k < 3 && SkillCount() > 0; ++k) skills.push_back(1 + pick.Below(SkillCount()));
	for (int id : skills) {
		const auto* skill = lcf::ReaderUtil::GetElement(lcf::Data::skills, id);
		if (!skill) continue;
		std::printf("rank skill %d %016" PRIx64, id,
			Bits(AutoBattle::CalcSkillAutoBattleRank(actor, *skill, cond, variance, bug)));
		for (auto* t : All()) {
			// Both can take random numbers
			const double heal = AutoBattle::CalcSkillHealAutoBattleTargetRank(actor, *t, *skill, cond, variance, bug);
			const double damage = AutoBattle::CalcSkillDmgAutoBattleTargetRank(actor, *t, *skill, cond, variance, bug);
			std::printf(" %016" PRIx64 ",%016" PRIx64, Bits(heal), Bits(damage));
		}
		std::printf("\n");
	}
	PrintRng("rank");
}

void ActorChoices() {
	static const char* const names[] = {"RPG_RT", "RPG_RT+", "ATTACK"};
	for (auto* actor : Main_Data::game_party->GetActors()) {
		if (!actor->Exists()) continue;
		for (int k = 0; k < 3; ++k) {
			const bool defending = actor->IsDefending();
			auto ai = AutoBattle::CreateAlgorithm(names[k]);
			ai->SetAutoBattleAction(*actor);
			auto algo = actor->GetBattleAlgorithm();
			Describe("auto", algo.get());
			if (algo) std::printf(" possible=%d\n", algo->ActionIsPossible());
			PrintRng("auto");
			actor->SetBattleAlgorithm(nullptr);
			actor->SetIsDefending(defending);
		}
		Ranks(*actor);
	}
}

/** `Scene_Battle::PrepareBattleAction` */
void Prepare(Game_Battler* battler) {
	if (battler->GetBattleAlgorithm() == nullptr) return;
	if (!battler->CanAct()) {
		if (battler->GetBattleAlgorithm()->GetType() != BA::Type::None) {
			battler->SetBattleAlgorithm(std::make_shared<BA::None>(battler));
		}
		return;
	}
	const auto restriction = battler->GetSignificantRestriction();
	if (restriction == lcf::rpg::State::Restriction_attack_ally || restriction == lcf::rpg::State::Restriction_attack_enemy) {
		const bool enemies = IsEnemy(*battler) == (restriction == lcf::rpg::State::Restriction_attack_ally);
		Game_Battler* target = PartyOf(enemies)->GetRandomActiveBattler();
		if (target) battler->SetBattleAlgorithm(std::make_shared<BA::Normal>(battler, target));
		return;
	}
	if (!battler->GetBattleAlgorithm()->ActionIsPossible()) {
		battler->SetBattleAlgorithm(std::make_shared<BA::None>(battler));
	}
}

Game_Battler* AnyOf(const std::vector<Game_Battler*>& list) {
	if (list.empty()) return nullptr;
	return list[pick.Below(static_cast<int>(list.size()))];
}

/** A target of the side; mostly one that exists */
Game_Battler* Aim(bool enemies) {
	auto list = SideOf(enemies);
	std::vector<Game_Battler*> existing;
	for (auto* b : list) {
		if (b->Exists()) existing.push_back(b);
	}
	const bool anyone = pick.Chance(20);
	auto* target = AnyOf(anyone || existing.empty() ? list : existing);
	return target;
}

BattleAlgorithmRef NormalAttack(Game_Battler* b) {
	bool enemies = !IsEnemy(*b);
	if (pick.Chance(10)) enemies = !enemies;
	const int which = pick.Below(3);
	const auto style = which == 0 ? BA::Normal::GetDefaultStyle()
		: (which == 1 ? BA::Normal::Style_Combined : BA::Normal::Style_MultiHit);
	const int hits = pick.Chance(10) ? 2 : 1;
	if (pick.Chance(8)) {
		return std::make_shared<BA::Normal>(b, PartyOf(enemies), hits, style);
	}
	auto* target = Aim(enemies);
	if (!target) return std::make_shared<BA::DoNothing>(b);
	return std::make_shared<BA::Normal>(b, target, hits, style);
}

BattleAlgorithmRef SkillAction(Game_Battler* b, const lcf::rpg::Skill& skill, const lcf::rpg::Item* item) {
	bool enemies = IsEnemy(*b) != Algo::SkillTargetsEnemies(skill);
	if (pick.Chance(8)) enemies = !enemies;
	if (skill.scope == lcf::rpg::Skill::Scope_self) {
		return std::make_shared<BA::Skill>(b, b, skill, item);
	}
	if (skill.scope == lcf::rpg::Skill::Scope_enemies || skill.scope == lcf::rpg::Skill::Scope_party) {
		return std::make_shared<BA::Skill>(b, PartyOf(enemies), skill, item);
	}
	auto* target = Aim(enemies);
	if (!target) return std::make_shared<BA::DoNothing>(b);
	return std::make_shared<BA::Skill>(b, target, skill, item);
}

BattleAlgorithmRef AnySkill(Game_Battler* b) {
	if (SkillCount() == 0) return NormalAttack(b);
	std::vector<int> usable;
	for (int i = 1; i <= SkillCount(); ++i) {
		if (b->IsSkillUsable(i)) usable.push_back(i);
	}
	const bool known = pick.Chance(55);
	int id;
	if (known && !usable.empty()) {
		id = usable[pick.Below(static_cast<int>(usable.size()))];
	} else {
		id = 1 + pick.Below(SkillCount());
	}
	return SkillAction(b, lcf::Data::skills[id - 1], nullptr);
}

BattleAlgorithmRef AnyItem(Game_Battler* b) {
	std::vector<int> items;
	for (const auto& item : lcf::Data::items) {
		const bool skill = (item.type == lcf::rpg::Item::Type_special || item.use_skill)
			&& lcf::ReaderUtil::GetElement(lcf::Data::skills, item.skill_id);
		if (item.type == lcf::rpg::Item::Type_medicine || item.type == lcf::rpg::Item::Type_switch || skill) {
			items.push_back(item.ID);
		}
	}
	if (items.empty()) return NormalAttack(b);
	const int id = items[pick.Below(static_cast<int>(items.size()))];
	const auto& item = lcf::Data::items[id - 1];
	if (item.type == lcf::rpg::Item::Type_switch) {
		return std::make_shared<BA::Item>(b, item);
	}
	if (item.type == lcf::rpg::Item::Type_medicine) {
		bool enemies = IsEnemy(*b);
		if (item.entire_party) {
			return std::make_shared<BA::Item>(b, PartyOf(enemies), item);
		}
		auto* target = AnyOf(SideOf(enemies));
		if (!target) return std::make_shared<BA::DoNothing>(b);
		return std::make_shared<BA::Item>(b, target, item);
	}
	const auto& skill = *lcf::ReaderUtil::GetElement(lcf::Data::skills, item.skill_id);
	return SkillAction(b, skill, &item);
}

/** Chooses an action for the battler; the AIs set it themselves and return nothing. */
BattleAlgorithmRef Choose(Game_Battler* b) {
	const int kind = pick.Below(100);
	if (kind < 24) return NormalAttack(b);
	if (kind < 54) return AnySkill(b);
	if (kind < 68) return AnyItem(b);
	if (kind < 73) return std::make_shared<BA::Defend>(b);
	if (kind < 76) return std::make_shared<BA::Observe>(b);
	if (kind < 81) return std::make_shared<BA::Charge>(b);
	if (kind < 84) return std::make_shared<BA::SelfDestruct>(b, PartyOf(!IsEnemy(*b)));
	if (kind < 86) return std::make_shared<BA::Escape>(b);
	if (kind < 89) {
		const int id = 1 + pick.Below(static_cast<int>(lcf::Data::enemies.size()));
		return std::make_shared<BA::Transform>(b, id);
	}
	if (kind < 91) return std::make_shared<BA::DoNothing>(b);
	if (kind < 92) return std::make_shared<BA::None>(b);
	if (IsEnemy(*b)) {
		auto ai = EnemyAi::CreateAlgorithm(pick.Chance(50) ? "RPG_RT" : "RPG_RT+");
		ai->SetEnemyAiAction(*static_cast<Game_Enemy*>(b));
	} else {
		static const char* const names[] = {"RPG_RT", "RPG_RT+", "ATTACK"};
		auto ai = AutoBattle::CreateAlgorithm(names[pick.Below(3)]);
		ai->SetAutoBattleAction(*static_cast<Game_Actor*>(b));
	}
	return nullptr;
}

void PrintEffect(BA::AlgorithmBase& a, bool result) {
	std::printf("execute %s ok=%d success=%d positive=%d critical=%d revived=%d\n", Name(a.GetTarget()).c_str(), result,
		a.IsSuccess(), a.IsPositive(), a.IsCriticalHit(), a.IsRevived());
	std::printf(" hp=%d,%d,%d sp=%d,%d,%d atk=%d,%d,%d def=%d,%d,%d spi=%d,%d,%d agi=%d,%d,%d switch=%d",
		a.GetAffectedHp(), a.IsAffectHp(), a.IsAbsorbHp(), a.GetAffectedSp(), a.IsAffectSp(), a.IsAbsorbSp(),
		a.GetAffectedAtk(), a.IsAffectAtk(), a.IsAbsorbAtk(), a.GetAffectedDef(), a.IsAffectDef(), a.IsAbsorbDef(),
		a.GetAffectedSpi(), a.IsAffectSpi(), a.IsAbsorbSpi(), a.GetAffectedAgi(), a.IsAffectAgi(), a.IsAbsorbAgi(),
		a.GetAffectedSwitch());
	std::printf(" states=");
	for (const auto& se : a.GetStateEffects()) std::printf("%d:%d,", se.state_id, static_cast<int>(se.effect));
	std::printf(" attributes=");
	for (const auto& ae : a.GetShiftedAttributes()) std::printf("%d:%d,", ae.attr_id, ae.shift);
	std::printf("\n");
}

/** `Scene_Battle_Rpg2k3::ProcessBattleActionApply`, or for 2000 the same without its bugs */
void Apply(BA::AlgorithmBase& a) {
	const bool was_absorb_hp = a.IsAbsorbHp();
	if (Has2k3Rules() && a.IsAbsorbHp() && a.GetAffectedHp() > 0) {
		a.SetIsAbsorbHp(false);
	}
	const int hp = a.ApplyHpEffect();
	int again = 0;
	if (Has2k3Rules() && !a.IsPositive() && !was_absorb_hp && a.IsAffectHp() && a.GetAffectedHp() > 0) {
		again = a.ApplyHpEffect();
	}
	const int sp = a.ApplySpEffect();
	const int atk = a.ApplyAtkEffect();
	const int def = a.ApplyDefEffect();
	const int spi = a.ApplySpiEffect();
	const int agi = a.ApplyAgiEffect();
	a.ApplyStateEffects();
	a.ApplyAttributeShiftEffects();
	std::printf("applied %d %d %d %d %d %d %d\n", hp, again, sp, atk, def, spi, agi);
}

/** Runs a chosen action as the scenes do */
void Run(BA::AlgorithmBase& a) {
	auto* source = a.GetSource();
	int steps = 0;
	while (true) {
		a.Start();
		const std::string first = a.GetStartMessage(0);
		const std::string second = a.GetStartMessage(1);
		std::printf("start target=%s repeat=%d/%d pose=%d movement=%d afterimage=%d\n", Name(a.GetTarget()).c_str(),
			a.GetCurrentRepeat(), a.GetTotalRepetitions(), a.GetSourcePose(), a.GetCBAMovement(), a.GetCBAAfterimage());
		std::printf(" message=%s|%s\n", first.c_str(), second.c_str());
		if (const auto* data = a.GetWeaponAnimationData()) {
			std::printf(" weapon_animation=%d,%d,%d,%d,%d\n", static_cast<int>(data->type), data->weapon_animation_id,
				static_cast<int>(data->ranged), data->ranged_animation_id, data->battle_animation_id);
		}
		if (const auto* weapon = a.GetWeaponData()) std::printf(" weapon=%d\n", weapon->ID);
		DescribeSound("start_se", a.GetStartSe());
		Brief(*source);
		PrintRng("start");

		const int animation = a.GetAnimationId(0);
		std::printf(" animation=%d,%d\n", animation, a.GetAnimationId(1));
		const bool invert = pick.Chance(30);
		if (animation) {
			const int frames = a.PlayAnimation(animation, false, -1, invert);
			std::printf(" frames=%d waiting=%d\n", frames, Game_Battle::IsBattleAnimationWaiting());
		}
		if (a.ReflectTargets()) {
			std::printf(" reflect=%s target=%s\n", Name(a.GetReflectTarget()).c_str(), Name(a.GetTarget()).c_str());
			if (animation) {
				const int frames = a.PlayAnimation(animation, false, -1, invert);
				std::printf(" frames=%d\n", frames);
			}
		}
		Game_Battle::UpdateAnimation();

		while (a.IsCurrentTargetValid() && steps < 60) {
			++steps;
			const bool result = a.Execute();
			PrintEffect(a, result);
			PrintRng("execute");
			if (!Has2k3Rules() && pick.Chance(30)) {
				a.ApplyAll();
			} else {
				a.ApplyCustomEffect();
				const int sw = a.ApplySwitchEffect();
				std::printf(" switched=%d\n", sw);
				Apply(a);
			}
			if (!a.IsSuccess()) {
				const std::string failure = a.GetFailureMessage();
				std::printf(" failure=%s\n", failure.c_str());
				DescribeSound("failure_se", a.GetFailureSe());
			}
			BriefAll();
			PrintRng("apply");
			if (!a.TargetNext()) break;
		}
		if (steps >= 60 || !a.RepeatNext(false)) break;
	}
	a.ProcessPostActionSwitches();
}

void Act(Game_Battler* b) {
	std::printf("act %s\n", Name(b).c_str());
	auto* actor = AsActor(b);
	if (actor && pick.Chance(25)) {
		const int commands = static_cast<int>(lcf::Data::battlecommands.commands.size());
		const int command = commands > 0 ? lcf::Data::battlecommands.commands[pick.Below(commands)].ID : 1;
		const int times = 1 + pick.Below(3);
		actor->SetBattleCombo(command, times);
		actor->SetLastBattleAction(command);
	}
	// A menu item or skill, as used by the menu of a battle
	if (pick.Chance(8)) {
		auto* target = AnyOf(All());
		const bool item = pick.Chance(60);
		const int count = item ? ItemCount() : SkillCount();
		if (target && count > 0) {
			const int id = 1 + pick.Below(count);
			const bool used = item ? target->UseItem(id, b) : target->UseSkill(id, b);
			std::printf("use %d %d on %s = %d\n", item, id, Name(target).c_str(), used);
			Brief(*target);
			PrintRng("use");
		}
	}

	if (!BothSides()) return;
	auto chosen = Choose(b);
	if (chosen) b->SetBattleAlgorithm(chosen);
	Describe("chosen", b->GetBattleAlgorithm().get());
	if (pick.Chance(12) && StateCount() > 0) {
		const bool death = pick.Chance(10);
		const int state = death ? 1 : 1 + pick.Below(StateCount());
		auto* who = pick.Chance(70) ? b : AnyOf(All());
		const bool added = who->AddState(state, true);
		std::printf("event state %d on %s = %d\n", state, Name(who).c_str(), added);
		Brief(*who);
		Describe("after", b->GetBattleAlgorithm().get());
	}
	Prepare(b);
	Describe("prepared", b->GetBattleAlgorithm().get());
	PrintRng("prepare");
	// The scene keeps its own reference while the action runs
	auto running = b->GetBattleAlgorithm();
	if (!running) return;
	if (running->GetType() == BA::Type::None && b->IsDead()) {
		b->SetBattleAlgorithm(nullptr);
		return;
	}
	const bool front = actor ? Has2k3Rules() : pick.Chance(10);
	if (front) {
		if (running->GetType() == BA::Type::Normal) {
			static_cast<BA::Normal*>(running.get())->SetTreatEnemiesAsIfInFrontRow(true);
		} else if (running->GetType() == BA::Type::Skill) {
			static_cast<BA::Skill*>(running.get())->SetTreatEnemiesAsIfInFrontRow(true);
		}
	}
	if (actor) {
		const int command = actor->GetBattleComboCommand();
		const int times = actor->GetBattleComboTimes();
		if (times > 1 && command >= 0 && command == actor->GetLastBattleAction()) {
			const auto* entry = lcf::ReaderUtil::GetElement(lcf::Data::battlecommands.commands, command);
			if (entry && (entry->type == lcf::rpg::BattleCommand::Type_attack
					|| entry->type == lcf::rpg::BattleCommand::Type_skill
					|| entry->type == lcf::rpg::BattleCommand::Type_subskill)) {
				running->ApplyComboHitsMultiplier(times);
			}
		}
	}
	if (pick.Chance(10)) {
		running->SetSwitchEnable(1 + pick.Below(5));
		running->SetSwitchDisable(1 + pick.Below(5));
	}
	Describe("running", running.get());
	if (BothSides()) Run(*running);
	b->SetBattleAlgorithm(nullptr);
}

void Inventory() {
	const auto data = Main_Data::game_party->GetSaveData();
	std::printf("inventory");
	for (size_t i = 0; i < data.item_ids.size(); ++i) {
		std::printf(" %d:%d/%d", static_cast<int>(data.item_ids[i]), static_cast<int>(data.item_counts[i]),
			static_cast<int>(data.item_usage[i]));
	}
	std::printf("\nswitches");
	const auto& switches = Main_Data::game_switches->GetData();
	for (size_t i = 0; i < switches.size(); ++i) {
		if (switches[i]) std::printf(" %d", static_cast<int>(i + 1));
	}
	std::printf("\n");
}

/** `Scene_Battle_Rpg2k3::InitEnemies` and `InitActors` */
void Place() {
	const auto cond = Game_Battle::GetBattleCondition();
	const auto enemies = Main_Data::game_enemyparty->GetEnemies();
	const auto actors = Main_Data::game_party->GetActors();
	// The tables of positions have eight places
	const bool fits = enemies.size() <= 8 && actors.size() <= 8;
	for (int real = 0, visible = 0; real < static_cast<int>(enemies.size()); ++real) {
		auto& enemy = *enemies[real];
		const int idx = enemy.IsHidden() ? real : visible;
		if (Has2k3Rules() && fits) enemy.SetBattlePosition(Game_Battle::Calculate2k3BattlePosition(enemy));
		switch (cond) {
			case lcf::rpg::System::BattleCondition_none:
				enemy.SetDirectionFlipped(false);
				break;
			case lcf::rpg::System::BattleCondition_pincers:
				enemy.SetDirectionFlipped(!(idx & 1));
				break;
			default:
				enemy.SetDirectionFlipped(true);
				break;
		}
		visible += !enemy.IsHidden();
	}
	for (int idx = 0; idx < static_cast<int>(actors.size()); ++idx) {
		auto& actor = *actors[idx];
		if (Has2k3Rules() && fits) actor.SetBattlePosition(Game_Battle::Calculate2k3BattlePosition(actor));
		actor.SetDirectionFlipped(cond == lcf::rpg::System::BattleCondition_surround && (idx & 1));
	}
}

void MakeParty() {
	auto& party = *Main_Data::game_party;
	party.SetupNewGame();
	if (!setup.party.empty()) {
		std::vector<int> old;
		for (auto* a : party.GetActors()) old.push_back(a->GetId());
		for (int id : old) party.RemoveActor(id);
		for (int id : setup.party) party.AddActor(id);
	}
	std::vector<std::vector<int>> by_type(6);
	for (const auto& item : lcf::Data::items) {
		if (item.type >= 1 && item.type <= 5) by_type[item.type].push_back(item.ID);
	}
	for (auto* actor : party.GetActors()) {
		const int level = setup.level > 0 ? setup.level : 1 + pick.Below(std::min(actor->GetMaxLevel(), 60));
		actor->ChangeLevel(level, nullptr);
		if (pick.Chance(25)) actor->SetTwoWeapons(true);
		for (int slot = 1; slot <= 5; ++slot) {
			if (!pick.Chance(75)) continue;
			const auto& list = by_type[slot == 2 && actor->HasTwoWeapons() ? 1 : slot];
			if (!list.empty()) actor->SetEquipment(slot, list[pick.Below(static_cast<int>(list.size()))]);
		}
		const int learn = pick.Below(8);
		for (int k = 0; k < learn && SkillCount() > 0; ++k) actor->LearnSkill(1 + pick.Below(SkillCount()), nullptr);
		actor->SetBattleRow(pick.Chance(35) ? Game_Actor::RowType::RowType_back : Game_Actor::RowType::RowType_front);
		actor->SetHp(actor->GetMaxHp());
		actor->SetSp(actor->GetMaxSp());
	}
	for (int id = 1; id <= ItemCount(); ++id) {
		party.AddItem(id, 1 + pick.Below(3));
	}
}

/** Damage, states and the like, as if the battle had gone on for a while */
void Disturb() {
	for (auto* b : All()) {
		if (pick.Chance(25) && StateCount() > 1) {
			const int state = 2 + pick.Below(StateCount() - 1);
			const bool added = b->AddState(state, true);
			std::printf("state %d on %s = %d\n", state, Name(b).c_str(), added);
		}
		if (pick.Chance(40)) b->SetHp(1 + pick.Below(b->GetMaxHp()));
		if (pick.Chance(30)) b->SetSp(pick.Below(b->GetMaxSp() + 1));
		if (pick.Chance(15)) {
			const int which = pick.Below(4);
			const int change = pick.Below(101) - 50;
			if (which == 0) b->ChangeAtkModifier(change);
			else if (which == 1) b->ChangeDefModifier(change);
			else if (which == 2) b->ChangeSpiModifier(change);
			else b->ChangeAgiModifier(change);
		}
		if (pick.Chance(10) && AttributeCount() > 0) {
			const int attribute = 1 + pick.Below(AttributeCount());
			const int shift = pick.Chance(50) ? 1 : -1;
			std::printf("shifted %d\n", b->ShiftAttributeRate(attribute, shift));
		}
		if (pick.Chance(15)) b->SetCharged(true);
		if (pick.Chance(10)) b->SetDirectionFlipped(!b->IsDirectionFlipped());
		if (!IsEnemy(*b)) b->SetAtbGauge(pick.Below(Game_Battler::GetMaxAtbGauge()));
	}
}

void Round(int round) {
	std::printf("round %d\n", round);
	PrintRng("round");
	Main_Data::game_party->IncTurns();
	for (auto* b : All()) {
		if (pick.Chance(80)) b->NextBattleTurn();
	}
	for (auto* b : All()) {
		if (b->IsDead() && pick.Chance(35)) {
			const bool removed = b->RemoveState(1, false);
			std::printf("revive %s = %d\n", Name(b).c_str(), removed);
		}
		if (b->IsHidden() && pick.Chance(20)) {
			b->SetHidden(false);
			std::printf("appear %s\n", Name(b).c_str());
		}
	}
	TurnPageSwitches();
	for (int id = 1; id <= ItemCount(); ++id) {
		if (Main_Data::game_party->GetItemCount(id) == 0 && pick.Chance(30)) Main_Data::game_party->AddItem(id, 1);
	}
	if (auto* b = AnyOf(All())) {
		const int r = pick.Below(32), g = pick.Below(32), blue = pick.Below(32);
		// One after the other: C++ does not fix the order in which arguments are computed
		const int power = pick.Below(32);
		const int flash_frames = 1 + pick.Below(20);
		b->Flash(r, g, blue, power, flash_frames);
		const int strength = 1 + pick.Below(9);
		const int speed = 1 + pick.Below(9);
		const int shake_frames = pick.Below(20);
		b->ShakeOnce(strength, speed, shake_frames);
		const int frames = 1 + pick.Below(8);
		for (int f = 0; f < frames; ++f) {
			for (auto* other : All()) other->UpdateBattle();
		}
		const Color color = b->GetFlashColor();
		std::printf("shake %s display=%d,%d color=%d,%d,%d,%d\n", Name(b).c_str(), b->GetDisplayX(), b->GetDisplayY(),
			color.red, color.green, color.blue, color.alpha);
	}
	Game_Battle::UpdateAtbGauges();
	std::printf("gauges");
	for (auto* b : All()) std::printf(" %d", b->GetAtbGauge());
	std::printf("\n");

	for (auto* b : All()) Values(*b);
	for (auto* source : All()) {
		auto* target = AnyOf(All());
		if (target) Calculations(*source, *target);
	}
	PageConditions();
	ItemUsability();
	KeepSides();
	if (BothSides()) {
		EnemyChoices();
		ActorChoices();
	}
	PrintRng("choices");

	auto order = All();
	const int size = static_cast<int>(order.size());
	const int first = pick.Below(size);
	for (int i = 0; i < size; ++i) {
		auto* b = order[(first + i) % size];
		KeepSides();
		if (!BothSides()) break;
		if (b->Exists() || pick.Chance(3)) Act(b);
	}

	std::vector<Game_Battler*> active;
	Main_Data::game_party->GetActiveBattlers(active);
	Main_Data::game_enemyparty->GetActiveBattlers(active);
	for (auto* b : active) {
		const auto healed = b->BattleStateHeal();
		const int damage = b->ApplyConditions();
		std::printf("conditions %s healed=%s damage=%d\n", Name(b).c_str(), Join(healed).c_str(), damage);
		Brief(*b);
	}
	std::vector<int> drops;
	Main_Data::game_enemyparty->GenerateDrops(drops);
	std::printf("exp=%d money=%d drops=%s\n", Main_Data::game_enemyparty->GetExp(), Main_Data::game_enemyparty->GetMoney(),
		Join(drops).c_str());
	std::printf("lose=%d", Game_Battle::CheckLose());
	std::printf(" win=%d", Game_Battle::CheckWin());
	std::printf(" turn=%d visible=%d agility=%d,%d\n", Game_Battle::GetTurn(),
		Main_Data::game_enemyparty->GetVisibleBattlerCount(), Main_Data::game_party->GetAverageAgility(),
		Main_Data::game_enemyparty->GetAverageAgility());
	for (int side = 0; side < 2; ++side) {
		auto* party = PartyOf(side == 1);
		std::vector<Game_Battler*> alive, dead;
		party->GetActiveBattlers(alive);
		party->GetDeadBattlers(dead);
		std::string names = "active=";
		for (auto* b : alive) names += Name(b) + ";";
		names += " dead=";
		for (auto* b : dead) names += Name(b) + ";";
		if (!alive.empty()) names += " next=" + Name(party->GetNextActiveBattler(alive.front()));
		names += " random=" + Name(party->GetRandomActiveBattler());
		names += " random_dead=" + Name(party->GetRandomDeadBattler());
		std::printf("side %d %s\n", side, names.c_str());
	}
	Inventory();
	PrintRng("end");
}

int Battle() {
	const auto* troop = lcf::ReaderUtil::GetElement(lcf::Data::troops, setup.troop);
	if (!troop) {
		std::fprintf(stderr, "headless rules: no troop %d\n", setup.troop);
		return 1;
	}
	pick.state = static_cast<uint64_t>(static_cast<int64_t>(setup.seed)) ^ 0x72756c6573ull;
	// Whatever the start has used of them
	Rand::SeedRandomNumberGenerator(setup.seed);
	Main_Data::game_system->SetAtbMode(static_cast<Game_System::AtbMode>(lcf::Data::battlecommands.easyrpg_default_atb_mode));
	MakeParty();

	const int terrains = static_cast<int>(lcf::Data::terrains.size());
	const int terrain = setup.terrain >= 0 ? setup.terrain : (terrains > 0 ? 1 + pick.Below(terrains) : 1);
	const int formation = setup.formation >= 0 ? setup.formation : pick.Below(3);
	Game_Battle::SetTerrainId(terrain);
	Game_Battle::ChangeBackground("");
	Game_Battle::SetBattleCondition(static_cast<lcf::rpg::System::BattleCondition>(setup.condition));
	Game_Battle::SetBattleFormation(static_cast<lcf::rpg::System::BattleFormation>(formation));
	std::printf("battle troop=%d condition=%d formation=%d terrain=%d\n", setup.troop, setup.condition, formation, terrain);
	Game_Battle::Init(setup.troop);
	report_log = true;
	PrintRng("init");
	Place();
	Disturb();
	BriefAll();
	PrintRng("disturbed");

	// Before the first turn
	PageConditions();

	for (int round = 0; round < setup.rounds; ++round) Round(round);

	Game_Battle::Quit();
	std::printf("quit\n");
	for (auto* a : Main_Data::game_party->GetActors()) Brief(*a);
	PrintRng("quit");
	return 0;
}

int Usage() {
	std::fputs("usage: headless rules --project-path GAME --troop N [--condition C] [--formation F] [--terrain T]\n"
		"  --seed S --rounds R [--party 1,2,3] [--level L] [player options]\n", stderr);
	return 2;
}
} // namespace

int RulesMain(int argc, char** argv) {
	std::vector<std::string> args{"easyrpg-player"};
	bool has_game = false;
	for (int i = 0; i < argc; ++i) {
		const std::string a = argv[i];
		int* number = a == "--troop" ? &setup.troop : a == "--condition" ? &setup.condition
			: a == "--formation" ? &setup.formation : a == "--terrain" ? &setup.terrain
			: a == "--rounds" ? &setup.rounds : a == "--level" ? &setup.level : nullptr;
		if (number || a == "--party" || a == "--seed") {
			if (i + 1 >= argc) return Usage();
			const std::string value = argv[++i];
			if (number) {
				*number = std::atoi(value.c_str());
			} else if (a == "--seed") {
				setup.seed = std::atoi(value.c_str());
				args.push_back(a);
				args.push_back(value);
			} else {
				for (size_t at = 0; at <= value.size();) {
					size_t end = value.find(',', at);
					if (end == std::string::npos) end = value.size();
					setup.party.push_back(std::atoi(value.substr(at, end - at).c_str()));
					at = end + 1;
				}
			}
		} else {
			has_game |= a == "--project-path";
			args.push_back(a);
		}
	}
	if (!has_game) return Usage();

	static char config_dir[] = "/tmp/rpg-headless-XXXXXX";
	if (!mkdtemp(config_dir)) return 1;
	args.insert(args.end(), {"--config-path", config_dir, "--no-audio", "--no-log-color"});

	LibretroUi::environ_cb = Environment;
	LibretroUi::input_poll_cb = InputPoll;
	LibretroUi::SetRetroVideoCallback(Video);
	LibretroUi::SetRetroInputStateCallback(InputState);
	Output::SetLogCallback(LogLine);
	Output::IgnorePause(true);

	Player::Init(args);
	Player::CreateGameObjects();
	const int code = Battle();
	std::fflush(stdout);
	for (const char* name : {"/config.ini", "/EasyRPG-Player.log"}) {
		unlink((std::string(config_dir) + name).c_str());
	}
	rmdir(config_dir);
	// Skip static destructors: nothing of the engine is shut down.
	std::_Exit(code);
}
