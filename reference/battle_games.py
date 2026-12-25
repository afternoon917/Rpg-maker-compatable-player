#!/usr/bin/env python3
"""Random games full of battles, to compare the battles of an engine with the original one.

Every numbered game is made from its number only: a database with random actors, classes,
items, skills, states, attributes, enemies, troops with battle events, battle commands,
animations, terrains and pictures, one small map whose events start battles and where random
encounters happen, and one walk of 1200 to 2400 frames. Every third walk is a battle test
(--battle-test), the others play on the map.

  battle_games.py run     --engine HEADLESS --out DIR [--count 200] [--first 0] [--more]
                          [--kind 2000|2003|2003e] [--jobs 4] [--games GAMES] [--sound]
                          [--only TEXT] [--part 1/3] [-- driver options]
  battle_games.py make    --games GAMES [--count 200] [--first 0] [--more] [--kind K] [--jobs 4]
  battle_games.py compare DIR_A DIR_B

--more makes other games, with names that begin with m. Each has some of these: long names, Japanese,
Russian, Korean or Chinese texts, a party of one, states that come often and stay, high numbers,
battlers off the screen, a larger screen, files that do not exist, long animations with many cells,
many items and skills, commands of the map in battle events, and menus, settings and saved games
between the battles. Their buttons are whole choices (a skill, an item, a target), so battles use
more than the attack. The games without --more stay as they are.

`run` makes the games that are not there or were made by another state of the generator
(default folder: DIR.games, two runs can share them with --games) and plays them with
--layers state,pixels --state-every 1. --count counts the games of the asked kind, starting at
the number --first. Without --kind all kinds are
played. The list of walks is nothing but the numbers: nothing is stored.

The walks that end at the frame limit (exit code 3) begin again after a game over; that is no
fault of the engine.

lcf2xml (part of liblcf) is taken from --lcf2xml or the environment variable LCF2XML.

Left out, because the original then crashes, reads memory that is not there or depends on chance:
- battles without a background (terrain or event command with an empty name): the original
  updates a background that does not exist
- an actor whose weapons differ in moving to the target or not (CBA of 2003): when the second of
  two weapons moves and the first does not, the original later uses an action that is gone
- states that are immune to states with a higher number: the original writes beyond the list of
  states of a monster
- a battle of 2003 that starts with a dead party (a death handler or a defeat branch without
  healing) or with an empty party, for the same reason as the next one
- battle events of 2003 that kill actors: a monster that then aims at the whole party crashes
- actors who leave the party in a battle of 2003: a later action on them has no sprite
- ranged weapons that hit everybody and aim at a single enemy (autobattle has no single target)
- max HP or SP of 0 (conditions divide by them), missing animations or terrains that a battle
  needs, an empty party in a test battle
"""
import argparse
import concurrent.futures
import os
import shutil
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

import draw_maps as draw
import random_maps as base
import scenarios
import sound_cases
from random_maps import Random, Text, struct_xml

# By the number of the game
KINDS = ["2003e", "2003", "2000", "2003e", "2003", "2003e", "2000", "2003e"]
ENCODING = "1252"
DEATH_EVENT = 2  # the common event of the death handler revives the party
ACTORS, CLASSES, SKILLS, ITEMS, ENEMIES, TROOPS = 6, 4, 40, 52, 16, 8
STATES, ATTRIBUTES, TERRAINS, ANIMATIONS, BATTLER_ANIMATIONS, COMMON = 14, 8, 6, 10, 5, 6
SWITCHES, VARIABLES = 30, 60  # events use the switches 2-20 and variables 1-20
RESULTS = 41  # variables from here on say which way the events have gone
WIDTH, HEIGHT = 20, 15
START = (10, 7)
# Item types (lcf)
NORMAL, WEAPON, SHIELD, ARMOR, HELMET, ACCESSORY, MEDICINE, BOOK, SEED, SPECIAL, SWITCH = range(11)
ITEM_TYPES = [WEAPON] * 12 + [SHIELD] * 3 + [ARMOR] * 2 + [HELMET] * 2 + [ACCESSORY] * 2 + [MEDICINE] * 9 + [BOOK] + [SEED] + \
    [SPECIAL] * 9 + [SWITCH] * 3 + [NORMAL] * 8
ITEM_TYPES = ITEM_TYPES[:ITEMS]
FIRST = {kind: ITEM_TYPES.index(kind) + 1 for kind in set(ITEM_TYPES)}
# Battle command types of 2k3
ATTACK, SKILL, SUBSKILL, DEFENSE, ITEM, ESCAPE, SPECIAL_COMMAND = range(7)
COMMANDS = [("Attack", ATTACK), ("Skill", SKILL), ("Magic", SUBSKILL), ("Defend", DEFENSE), ("Item", ITEM), ("Flee", ESCAPE),
            ("Sing", SPECIAL_COMMAND), ("Ninja", SUBSKILL), ("Summon", SUBSKILL), ("Pray", SPECIAL_COMMAND), ("Strike", ATTACK)]
SUBSETS = sum(1 for _, kind in COMMANDS if kind == SUBSKILL)
# Sizes of the pictures
CHARSET_SIZE, BATTLECHARSET_SIZE, BATTLEWEAPON_SIZE = (288, 256), (144, 384), (192, 512)


class Game:
    """What all parts of one game share. It has what random_maps.Script asks of a game."""

    # Only the games of --more have something else here, see vary()
    encoding = ENCODING
    long_names = 0  # percent
    sticky = high = lossy = far = menus = titled = quiet = tough = plain_options = False
    animated = ACTORS  # so many actors have data for moving with weapons and skills
    order = None  # the ids of the commands that every actor has
    screen = (320, 240)

    def __init__(self, number, more=False):
        self.number = number
        self.more = more
        self.folder = f"{'m' if more else 'g'}{number:05}-{KINDS[number % len(KINDS)]}"
        self.kind = KINDS[number % len(KINDS)]
        self.is_2k3 = self.kind != "2000"
        rng = self.rng = self.random("battle")
        self.english = self.kind == "2003e" or (self.kind == "2000" and rng.percent(30))
        self.counters = 0
        self.battle_test = number % 3 == 0
        # No battles start by themselves: the walk meets monsters on its way
        self.wanders = not self.battle_test and rng.percent(25)
        # How hard the enemies are in percent of the usual
        self.power = rng.weighted([(3, 40), (4, 100), (2, 180), (1, 400)])
        # A game with EasyRPG's own settings
        self.extended = rng.percent(35)
        # The 2000 battle system with the data of 2003
        self.old_system = self.is_2k3 and self.extended and rng.percent(15)
        self.placement = rng.below(2)
        self.layout = rng.below(3)  # traditional, alternative, gauge
        self.small_window = rng.percent(25)
        size = rng.weighted([(2, 1), (4, 2), (3, 3), (3, 4)])
        order = list(range(1, ACTORS + 1))
        shuffle(rng, order)
        self.party = order[:size]
        # The actors that walk or jump to their target when they attack with a weapon
        self.walking = {actor for actor in range(1, ACTORS + 1) if rng.percent(50)}
        self.rows = self.combos = False
        self.sizes = []  # number of monsters of every troop
        for _ in range(TROOPS):
            self.sizes.append(rng.weighted([(5, 1), (5, 2), (4, 3), (2, 4), (1, 5), (1, 8)]))
        if more:
            self.vary()

    def vary(self):
        """What a game of --more has besides"""
        rng = self.rng
        self.encoding = rng.weighted([(6, ENCODING), (4, "932"), (1, "1251"), (1, "949"), (1, "936"), (1, "950")])
        if self.kind == "2000" and self.encoding != ENCODING:
            self.english = False
        self.long_names = rng.pick([0, 0, 50])
        self.sticky, self.high, self.lossy, self.far = rng.percent(35), rng.percent(25), rng.percent(15), rng.percent(25)
        # Few battle events, enemies that live long, and nothing but "Battle" to begin with: more choices
        self.quiet, self.tough, self.plain_options = rng.percent(60), rng.percent(50), rng.percent(40)
        self.animated = rng.weighted([(5, ACTORS), (1, rng.between(0, ACTORS - 1))])
        self.walking = {actor for actor in self.walking if actor <= self.animated}
        self.extended = rng.percent(50)
        self.old_system = self.is_2k3 and self.extended and rng.percent(35)
        self.screen = rng.weighted([(7, (320, 240)), (1, rng.pick([(416, 240), (480, 272), (560, 240)]))])
        if rng.percent(30):
            self.party = self.party[:1]
        if not self.battle_test:
            self.menus, self.titled = rng.percent(60), rng.percent(20)
        if rng.percent(80):
            others = list(range(2, len(COMMANDS) + 1))
            shuffle(rng, others)
            self.order = [1, rng.pick([2, 3, 8]), 5, 4]
            self.order += [command for command in others if command not in self.order][:rng.below(3)]
            if rng.percent(40):
                shuffle(rng, self.order)
        # Two or three who change the row all the time; who is in front dies easily
        self.rows = self.is_2k3 and len(self.party) > 1 and rng.percent(20)
        self.combos = rng.percent(50)

    def random(self, what):
        """The numbers for one part of the game"""
        return Random(what, "more", self.number) if self.more else Random(what, self.number)

    def file(self, name):
        """The name of a file, in some games of --more one that does not exist"""
        return "missing" if self.lossy and self.rng.percent(15) else name

    def extend(self, percent):
        """An EasyRPG setting that only some games have"""
        return self.extended and self.rng.percent(percent)

    def words(self, low=1, high=3):
        return " ".join(self.rng.pick(draw.WORDS[self.encoding]) for _ in range(self.rng.between(low, high)))

    def name(self, long=4):
        rng = self.rng
        return Text(self.words(3, 6) if rng.percent(max(long, self.long_names)) else self.words(1, 1 + rng.below(2)))

    def switch(self):
        return self.rng.between(2, 20)

    def variable(self):
        return self.rng.between(1, 20)

    def known(self, number, count):
        """The number, in some games of --more one that the database has not"""
        return count + self.rng.between(1, 3) if self.lossy and self.rng.percent(5) else number

    def skill(self):
        return self.known(self.rng.between(1, SKILLS), SKILLS)

    def state(self, death=8):
        return 1 if self.rng.percent(death) else self.rng.between(2, STATES)

    def animation(self):
        return self.rng.between(1, ANIMATIONS)

    def actor(self, members=None):
        """An actor id for a command or condition, sometimes one that the database has not"""
        rng = self.rng
        if rng.percent(1) and rng.percent(50) or self.lossy and rng.percent(5):
            return ACTORS + 3
        return rng.pick(members) if members else rng.between(1, ACTORS)

    def item(self, *kinds):
        return self.rng.pick([i + 1 for i, kind in enumerate(ITEM_TYPES) if not kinds or kind in kinds])


def shuffle(rng, items):
    for i in range(len(items) - 1, 0, -1):
        j = rng.below(i + 1)
        items[i], items[j] = items[j], items[i]


def rows(game, function, count):
    return "".join(function(game, i) for i in range(1, count + 1))


def sound_of(game, chance=75):
    rng = game.rng
    name = f"snd{rng.below(3)}" if rng.percent(chance) else "(OFF)"
    return struct_xml("Sound", {"name": Text(name), "volume": rng.between(30, 100), "tempo": rng.pick([50, 100, 100, 150]),
                                "balance": rng.between(0, 100)})


def music_of(game):
    name = "mus0" if game.rng.percent(30) else "(OFF)"
    if game.more:
        rng = game.rng
        return struct_xml("Music", {"name": Text(game.file(rng.pick(["mus0", "mus1", "(OFF)", ""]))), "fadein": rng.pick([0, 0, 1000]),
                                    "volume": rng.between(20, 100), "tempo": rng.between(50, 150), "balance": rng.between(0, 100)})
    return struct_xml("Music", {"name": Text(name), "fadein": 0, "volume": 80, "tempo": 100, "balance": 50})


def flags(rng, count, percent):
    return [rng.percent(percent) for _ in range(count)]


def state_flags(game, percent, death=0):
    return [game.rng.percent(death)] + flags(game.rng, game.rng.between(0, STATES - 1), percent)


def rates(game):
    """Ranks A to E of the states and attributes"""
    return [game.rng.weighted([(1, 0), (2, 1), (4, 2), (2, 3), (1, 4)]) for _ in range(game.rng.between(0, STATES))]


# ---------------------------------------------------------------- actors


def parameters(game, levels, strength=100):
    rng = game.rng
    fields = {}
    for name, low, high, growth in (("maxhp", 80, 500, 20), ("maxsp", 20, 200, 6), ("attack", 30, 180, 6), ("defense", 20, 110, 4),
                                    ("spirit", 15, 120, 4), ("agility", 10, 120, 3)):
        first = max(1, rng.between(low, high) * strength // 100)
        step = rng.below(growth + 1)
        limit = 9999 if name.startswith("max") else 999
        fields[name] = [min(limit, first + step * i) for i in range(levels)]
    return struct_xml("Parameters", fields)


def learnings(game, level=0):
    rng = game.rng
    return "".join(struct_xml("Learning", {"level": level or rng.weighted([(5, 1), (3, rng.between(2, 12)), (1, rng.between(13, 50))]),
                                           "skill_id": game.skill()}, i + 1) for i in range(rng.weighted([(1, 0), (4, 12), (4, 24)])))


def battle_commands(game):
    """Seven places: ids of commands, 0 is the row command of RPG Maker, -1 none"""
    rng = game.rng
    if game.order:
        return (game.order + [0] + [-1] * 6)[:7]
    others = list(range(2, len(COMMANDS) + 1))
    shuffle(rng, others)
    chosen = [rng.weighted([(6, 1), (1, len(COMMANDS))]), *others[:rng.weighted([(1, 1), (2, 2), (3, 3), (4, 4), (2, 5)])]]
    if rng.percent(10):
        shuffle(rng, chosen)
    return (chosen + [0] + [-1] * 6)[:7]


def equipment(game, two_weapon):
    rng = game.rng
    fields = {}
    for key, kind, chance in (("weapon_id", WEAPON, 75), ("shield_id", SHIELD, 40), ("armor_id", ARMOR, 50), ("helmet_id", HELMET, 40),
                              ("accessory_id", ACCESSORY, 35)):
        if kind == SHIELD and two_weapon:
            kind, chance = WEAPON, 60
        fields[key] = game.known(game.item(kind), len(ITEM_TYPES)) if rng.percent(chance) else 0
    if game.lossy and rng.percent(20):
        fields["armor_id"] = game.item()  # was an armor once
    return struct_xml("Equipment", fields)


def actor_xml(game, number):
    rng = game.rng
    highest = rng.weighted([(6, 99 if game.is_2k3 else 50), (1, rng.between(3, 15))])
    level = min(highest, rng.weighted([(6, rng.between(1, 5)), (3, rng.between(6, 25)), (1, highest)]))
    two_weapon = rng.percent(30)
    fields = {
        "name": game.name(), "title": game.name(), "character_name": Text("chara0"), "character_index": rng.below(8),
        "transparent": rng.percent(5), "initial_level": level, "final_level": highest, "critical_hit": rng.percent(50),
        "critical_hit_chance": rng.pick([2, 5, 30]), "face_name": Text(rng.weighted([(9, "face0"), (1, "")])), "face_index": rng.below(16),
        "two_weapon": two_weapon, "lock_equipment": rng.percent(12), "auto_battle": rng.percent(15), "super_guard": rng.percent(20),
        "parameters": parameters(game, 99 if game.is_2k3 else 50), "exp_base": rng.between(1, 40), "exp_inflation": rng.between(1, 30),
        "exp_correction": rng.between(0, 20), "initial_equipment": equipment(game, two_weapon), "skills": learnings(game),
        "rename_skill": rng.percent(20), "skill_name": game.name(), "state_ranks": rates(game),
        "attribute_ranks": [rng.below(5) for _ in range(rng.between(0, ATTRIBUTES))],
    }
    if game.is_2k3:
        fields.update(unarmed_animation=game.animation(), class_id=rng.weighted([(3, 0), (2, rng.between(1, CLASSES))]),
                      battle_x=rng.between(170, 300), battle_y=rng.between(40, 200), battler_animation=rng.between(1, BATTLER_ANIMATIONS),
                      battle_commands=battle_commands(game))
    else:
        fields.update(unarmed_animation=game.animation())
    if game.extended:
        fields.update(
            easyrpg_actorai=rng.weighted([(6, -1), (1, 0), (1, 1), (1, 2)]), easyrpg_prevent_critical=rng.percent(10),
            easyrpg_raise_evasion=rng.percent(10), easyrpg_immune_to_attribute_downshifts=rng.percent(10),
            easyrpg_ignore_evasion=rng.percent(10), easyrpg_unarmed_hit=rng.weighted([(5, -1), (1, rng.between(20, 100))]),
            easyrpg_unarmed_state_set=state_flags(game, 15), easyrpg_unarmed_state_chance=rng.between(0, 100),
            easyrpg_unarmed_attribute_set=flags(rng, ATTRIBUTES, 10), easyrpg_dual_attack=rng.percent(15),
            easyrpg_attack_all=rng.percent(10))
    if game.more:
        more_actor(game, fields)
    return struct_xml("Actor", fields, number)


def class_xml(game, number):
    rng = game.rng
    fields = {
        "name": game.name(), "two_weapon": rng.percent(30), "lock_equipment": rng.percent(10), "auto_battle": rng.percent(10),
        "super_guard": rng.percent(20), "parameters": parameters(game, 99), "exp_base": rng.between(1, 40),
        "exp_inflation": rng.between(1, 30), "exp_correction": rng.between(0, 20),
        "battler_animation": rng.between(1, BATTLER_ANIMATIONS), "skills": learnings(game), "state_ranks": rates(game),
        "attribute_ranks": [rng.below(5) for _ in range(rng.between(0, ATTRIBUTES))], "battle_commands": battle_commands(game)}
    if game.lossy and rng.percent(30):
        fields["battler_animation"] = 0
    if game.plain_options:
        fields["auto_battle"] = False
    return struct_xml("Class", fields, number)


# ---------------------------------------------------------------- skills and items


def movement_data(game, weapon):
    """For every actor how the battler moves and looks with a weapon or a skill"""
    rng = game.rng
    result = []
    for actor in range(1, game.animated + 1):
        ranged = weapon and rng.percent(30)
        # Two weapons of an actor move in the same cases, or the original loses its action
        movement = rng.between(1, 3) if (actor in game.walking if weapon else rng.percent(60)) else 0
        result.append(struct_xml("BattlerAnimationItemSkill", {
            "type": rng.below(2), "weapon_animation_id": rng.weighted([(1, -1), (5, game.known(rng.below(3), 3))]),
            "movement": movement, "after_image": rng.below(2), "attacks": rng.below(3),
            "ranged": ranged, "ranged_animation_id": rng.below(3), "ranged_speed": rng.below(3),
            "battle_animation_id": game.animation(), "pose": rng.weighted([(2, -1 if not weapon else 1), (8, rng.below(12))]),
        }, actor))
    return "".join(result)


def skill_xml(game, number):
    rng = game.rng
    kind = rng.weighted([(7, 0), (1, 3), (1, 2), (1, 1), (6, 4 + rng.below(SUBSETS))])
    # The first skills are what everybody needs: harm and heal, one and all
    scope = {1: 0, 2: 3, 3: 1, 4: 4, 5: 2}.get(number, rng.weighted([(5, 0), (3, 1), (2, 2), (4, 3), (3, 4)]))
    if number <= 5:
        kind = 0
    harm = scope < 2
    fields = {
        "name": game.name(), "description": Text(game.words(0, 6)), "using_message1": Text(rng.weighted([(5, " casts!"), (1, "")])),
        "using_message2": Text(rng.weighted([(3, ""), (1, "Wow.")])), "failure_message": rng.below(4), "type": kind,
        "sp_cost": rng.weighted([(3, 0), (6, rng.between(1, 25)), (1, rng.between(26, 400))]),
        "scope": scope, "switch_id": game.switch(), "animation_id": game.animation(), "sound_effect": sound_of(game),
        "occasion_field": rng.percent(50), "occasion_battle": rng.percent(80), "reverse_state_effect": rng.percent(15),
        "physical_rate": rng.weighted([(3, 0), (3, rng.between(1, 10))]), "magical_rate": rng.between(0, 10),
        "variance": rng.below(11), "power": rng.weighted([(1, 0), (6, rng.between(1, 120)), (1, rng.between(121, 999))]),
        "hit": rng.weighted([(5, 100), (4, rng.between(30, 99)), (1, 0)]),
        "affect_hp": rng.percent(70), "affect_sp": rng.percent(25), "affect_attack": rng.percent(16), "affect_defense": rng.percent(16),
        "affect_spirit": rng.percent(16), "affect_agility": rng.percent(16), "absorb_damage": rng.percent(22),
        "ignore_defense": rng.percent(15), "state_effects": state_flags(game, 15 if harm else 40, death=8 if harm else 30) if rng.percent(50) else [],
        "attribute_effects": flags(rng, ATTRIBUTES, 25) if rng.percent(40) else [], "affect_attr_defence": rng.percent(30),
    }
    if game.is_2k3:
        fields.update(sp_type=int(rng.percent(15)), sp_percent=rng.between(0, 100),
                      battler_animation=rng.weighted([(2, -1), (1, rng.between(1, 3))]),
                      battler_animation_data=movement_data(game, False))
    if game.extended:
        fields.update(
            easyrpg_battle2k3_message=Text(rng.weighted([(4, "default_message"), (1, "%S uses %O!"), (1, "")])),
            easyrpg_ignore_reflect=rng.percent(20), easyrpg_state_hit=rng.weighted([(4, -1), (1, rng.between(0, 100))]),
            easyrpg_attribute_hit=rng.weighted([(4, -1), (1, rng.between(0, 100))]), easyrpg_ignore_restrict_skill=rng.percent(20),
            easyrpg_ignore_restrict_magic=rng.percent(20), easyrpg_enable_stat_absorbing=rng.percent(70),
            easyrpg_affected_by_evade_all_physical_attacks=rng.percent(30), easyrpg_critical_hit_chance=rng.weighted([(4, 0), (1, 50)]),
            easyrpg_affected_by_row_modifiers=rng.percent(30), easyrpg_hp_type=int(rng.percent(20)),
            easyrpg_hp_percent=rng.weighted([(3, 0), (1, rng.between(1, 30))]), easyrpg_hp_cost=rng.weighted([(5, 0), (1, rng.between(1, 30))]))
    if game.more:
        more_skill(game, fields, number)
    return struct_xml("Skill", fields, number)


def item_xml(game, number):
    rng = game.rng
    kind = ITEM_TYPES[number - 1]
    fields = {"name": game.name(), "description": Text(game.words(0, 6)), "type": kind, "price": rng.between(1, 500),
              "uses": rng.weighted([(5, 1), (2, 0), (2, rng.between(2, 4))]), "using_message": rng.below(2)}
    if WEAPON <= kind <= ACCESSORY:
        for name in ("atk_points1", "def_points1", "spi_points1", "agi_points1"):
            fields[name] = rng.weighted([(5, rng.between(1, 40)), (1, -rng.between(1, 30)), (3, 0), (1, rng.pick([500, -999]))])
        fields.update(two_handed=kind == WEAPON and rng.percent(20), cursed=rng.percent(10), sp_cost=rng.weighted([(4, 0), (1, rng.between(1, 9))]),
                      half_sp_cost=rng.percent(20), state_set=[False] + flags(rng, STATES - 1, 12), attribute_set=flags(rng, ATTRIBUTES, 18),
                      state_chance=rng.between(0, 100), reverse_state_effect=rng.percent(20), prevent_critical=rng.percent(15),
                      raise_evasion=rng.percent(15), ignore_evasion=rng.percent(15))
        if rng.percent(30):
            fields.update(use_skill=True, skill_id=game.skill())
    if kind == WEAPON:
        attack_all = rng.percent(20)
        fields.update(hit=rng.between(40, 100), critical_hit=rng.weighted([(5, 0), (3, rng.between(1, 100))]), animation_id=game.animation(),
                      preemptive=rng.percent(20), dual_attack=rng.percent(20), attack_all=attack_all)
        if game.is_2k3:
            fields.update(animation_data=movement_data(game, True), ranged_trajectory=rng.below(2),
                          ranged_target=rng.pick([1, 2, 3] if attack_all else [0, 1, 2, 3]))
    elif kind == MEDICINE:
        fields.update(entire_party=rng.percent(30), ko_only=rng.percent(15), occasion_field1=rng.percent(20),
                      recover_hp_rate=rng.weighted([(4, 0), (3, rng.between(1, 100))]), recover_hp=rng.weighted([(2, 0), (5, rng.between(1, 500))]),
                      recover_sp_rate=rng.weighted([(5, 0), (2, rng.between(1, 100))]), recover_sp=rng.weighted([(4, 0), (3, rng.between(1, 200))]),
                      state_set=state_flags(game, 30, death=30))
    elif kind == BOOK:
        fields.update(skill_id=game.skill())
    elif kind == SEED:
        fields.update(max_hp_points=10, atk_points2=2)
    elif kind == SPECIAL:
        fields.update(skill_id=rng.weighted([(12, game.skill()), (1, rng.between(1, 5))]))
    elif kind == SWITCH:
        fields.update(switch_id=game.switch(), occasion_field2=rng.percent(40), occasion_battle=rng.percent(85))
    if rng.percent(20):
        fields["actor_set"] = flags(rng, rng.between(1, ACTORS), 75)
    if game.is_2k3 and rng.percent(20):
        fields["class_set"] = flags(rng, CLASSES + 1, 75)
    if game.more:
        more_item(game, fields)
    return struct_xml("Item", fields, number)


# ---------------------------------------------------------------- states, attributes, enemies


def state_xml(game, number):
    rng = game.rng
    messages = {f"message_{key}": Text(rng.weighted([(4, f" {key}!"), (1, "")]))
                for key in ("actor", "enemy", "already", "affected", "recovery")}
    ranks = dict(zip(("a_rate", "b_rate", "c_rate", "d_rate", "e_rate"),
                     [rng.weighted([(5, d), (2, rng.between(0, 100))]) for d in (100, 80, 60, 30, 0)]))
    if number == 1:
        return struct_xml("State", {"name": game.name(0), "type": 1, "color": 5, "priority": 100, "restriction": 1,
                                    "battler_animation_id": rng.pick([4, 4, 4, 6]), **ranks, **messages}, 1)
    restriction = rng.weighted([(6, 0), (2, 1), (1, 2), (1, 3)])
    fields = {
        "name": game.name(), "type": int(rng.percent(40)), "color": rng.below(20), "priority": rng.between(0, 99),
        "restriction": restriction, **ranks, "hold_turn": rng.below(4),
        "auto_release_prob": rng.between(10, 90) if restriction else rng.between(0, 80), "release_by_damage": rng.weighted([(3, 0), (2, rng.between(1, 100))]),
        "affect_type": rng.below(3), "affect_attack": rng.percent(25), "affect_defense": rng.percent(25), "affect_spirit": rng.percent(25),
        "affect_agility": rng.percent(25), "reduce_hit_ratio": rng.weighted([(4, 100), (2, rng.between(0, 99))]),
        "avoid_attacks": rng.percent(8), "reflect_magic": rng.percent(15), "cursed": rng.percent(10),
        "battler_animation_id": rng.pick([6, 6, 5, 7, 0, 3, 11, 100]), "restrict_skill": rng.percent(20),
        "restrict_skill_level": rng.below(8), "restrict_magic": rng.percent(20), "restrict_magic_level": rng.below(8),
        "hp_change_type": rng.below(3), "sp_change_type": rng.below(3), **messages,
    }
    if fields["battler_animation_id"] == 100:
        del fields["battler_animation_id"]
    if rng.percent(45):
        fields.update(hp_change_max=rng.weighted([(2, 0), (1, rng.between(1, 30))]), hp_change_val=rng.weighted([(1, 0), (2, rng.between(1, 60))]),
                      sp_change_max=rng.weighted([(2, 0), (1, rng.between(1, 30))]), sp_change_val=rng.weighted([(1, 0), (2, rng.between(1, 30))]),
                      hp_change_map_steps=rng.below(5), hp_change_map_val=rng.below(9))
    if game.extend(30):
        # Only states before this one: the original writes beyond the states of a monster otherwise
        fields["easyrpg_immune_states"] = [False] + flags(rng, max(0, number - 2), 25)
    if game.sticky:
        # Only states of about the same priority stay together
        fields.update(priority=rng.between(50, 59), hold_turn=rng.between(2, 20), a_rate=100, b_rate=100, c_rate=100, d_rate=80,
                      restriction=rng.weighted([(12, 0), (1, 2), (1, 3)]), auto_release_prob=rng.pick([0, 0, 20]), release_by_damage=0,
                      reflect_magic=rng.percent(25))
        fields.pop("easyrpg_immune_states", None)
    return struct_xml("State", fields, number)


def attribute_xml(game, number):
    rng = game.rng
    values = [rng.weighted([(5, d), (2, rng.between(-300, 500)), (1, 0), (1, -100)]) for d in (200, 150, 100, 50, 0)]
    return struct_xml("Attribute", {"name": game.name(), "type": int(number > ATTRIBUTES // 2),
                                    **dict(zip(("a_rate", "b_rate", "c_rate", "d_rate", "e_rate"), values))}, number)


def action_xml(game, number, first):
    rng = game.rng
    if first:
        kind, basic, condition, rating = 0, 0, 0, rng.between(45, 55)
    else:
        kind = rng.weighted([(5, 0), (8, 1), (1, 2)])
        basic = rng.weighted([(2, 0), (3, 1), (2, 2), (1, 3), (3, 4), (1, 5), (1, 6), (1, 7)])
        condition = rng.weighted([(8, 0), (1, 1), (2, 2), (1, 3), (2, 4), (1, 5), (1, 6), (1, 7)])
        rating = rng.weighted([(6, rng.between(44, 56)), (1, rng.between(1, 100))])
    params = {
        0: (0, 0), 1: (0, 0), 2: (rng.below(4), rng.below(3)), 3: sorted([rng.between(1, 4), rng.between(1, 8)]),
        4: sorted([rng.between(0, 60), rng.between(40, 100)]), 5: sorted([rng.between(0, 60), rng.between(40, 100)]),
        6: sorted([rng.between(1, 10), rng.between(5, 99)]), 7: sorted([rng.between(0, 60), rng.between(40, 100)]),
    }[condition]
    return struct_xml("EnemyAction", {
        "kind": kind, "basic": basic, "skill_id": game.skill(), "enemy_id": rng.between(1, ENEMIES), "condition_type": condition,
        "condition_param1": params[0], "condition_param2": params[1], "switch_id": game.switch(), "switch_on": rng.percent(10),
        "switch_on_id": game.switch(), "switch_off": rng.percent(10), "switch_off_id": game.switch(), "rating": rating}, number)


def enemy_xml(game, number):
    rng = game.rng
    power = game.power

    def scaled(low, high, limit=999):
        return max(1, min(limit, rng.between(low, high) * power // 100))

    fields = {
        "name": game.name(), "battler_name": Text(rng.weighted([(14, f"mon{rng.below(5)}"), (1, "")])),
        "battler_hue": rng.weighted([(5, 0), (1, rng.between(1, 359))]), "max_hp": scaled(1, 600, 9999), "max_sp": rng.between(1, 300),
        "attack": scaled(20, 130), "defense": scaled(5, 80), "spirit": scaled(5, 100), "agility": rng.weighted([(5, rng.between(5, 100)), (1, rng.between(101, 999))]),
        "transparent": rng.percent(10), "exp": rng.weighted([(1, 0), (6, rng.between(1, 300)), (1, rng.between(1000, 99999))]),
        "gold": rng.weighted([(1, 0), (4, rng.between(1, 500))]), "drop_id": rng.weighted([(2, 0), (3, game.item())]),
        "drop_prob": rng.between(0, 100), "critical_hit": rng.percent(30), "critical_hit_chance": rng.pick([1, 3, 30]),
        "miss": rng.percent(25), "levitate": rng.percent(30), "state_ranks": rates(game),
        "attribute_ranks": [rng.below(5) for _ in range(rng.between(0, ATTRIBUTES))],
        "actions": "".join(action_xml(game, i, i == 1) for i in range(1, rng.between(1, 7) + 1)),
    }
    if game.extended:
        fields.update(
            easyrpg_enemyai=rng.weighted([(5, -1), (1, 0), (1, 1)]), easyrpg_prevent_critical=rng.percent(10),
            easyrpg_raise_evasion=rng.percent(10), easyrpg_immune_to_attribute_downshifts=rng.percent(10),
            easyrpg_ignore_evasion=rng.percent(10), easyrpg_hit=rng.weighted([(4, -1), (1, rng.between(20, 100))]),
            easyrpg_state_set=state_flags(game, 15), easyrpg_state_chance=rng.between(0, 100),
            easyrpg_attribute_set=flags(rng, ATTRIBUTES, 12), easyrpg_super_guard=rng.percent(20), easyrpg_attack_all=rng.percent(10))
    if game.more:
        more_enemy(game, fields)
    return struct_xml("Enemy", fields, number)


# ---------------------------------------------------------------- what the games of --more have besides


def more_states(game):
    """States of a skill or an item: many in games where they stay"""
    return [game.rng.percent(5)] + flags(game.rng, STATES - 1, 50 if game.sticky else 20)


def more_actor(game, fields):
    rng = game.rng
    if game.high:
        fields.update(final_level=99 if game.is_2k3 else 50, initial_level=rng.between(30, 99 if game.is_2k3 else 50),
                      parameters=parameters(game, 99 if game.is_2k3 else 50, rng.between(100, 700)))
    if game.far and game.is_2k3:
        fields.update(battle_x=rng.between(-10, 330), battle_y=rng.between(-10, 250))
    if game.lossy and game.is_2k3 and rng.percent(10):
        fields["battler_animation"] = rng.pick([0, BATTLER_ANIMATIONS + 2])
    fields["skills"] = learnings(game, 1) + fields["skills"]
    if game.plain_options or rng.percent(80):
        fields["auto_battle"] = False
    fields.update(face_name=Text(game.file(fields["face_name"])), unarmed_animation=game.known(fields["unarmed_animation"], ANIMATIONS))


def more_skill(game, fields, number):
    rng = game.rng
    fields.update(occasion_battle=rng.percent(95), occasion_field=rng.percent(70),
                  sp_cost=rng.weighted([(3, 0), (3, rng.between(1, 9)), (1, rng.between(10, 60))]))
    fields["animation_id"] = game.known(fields["animation_id"], ANIMATIONS)
    if number > 5 and rng.percent(12):
        fields["type"] = rng.pick([1, 2, 3, 3, 3])
    if rng.percent(60 if game.sticky else 30):
        fields["state_effects"] = more_states(game)
    if rng.percent(20):
        fields.update(affect_attr_defence=True, attribute_effects=flags(rng, ATTRIBUTES, 50))
    if rng.percent(20):
        for name in ("affect_sp", "affect_attack", "affect_defense", "affect_spirit", "affect_agility"):
            fields[name] = rng.percent(60)
        fields["absorb_damage"] = rng.percent(60)
    if game.high and rng.percent(30):
        fields.update(power=rng.between(1000, 9999), variance=10)
    if game.extended and rng.percent(8):
        fields["hit"] = -1  # that of the weapon
    shorten(game, fields, "state_effects", "attribute_effects")


def shorten(game, fields, *names):
    """The database had fewer states and attributes when this was last changed"""
    rng = game.rng
    for name in names:
        if name in fields and rng.percent(25):
            fields[name] = fields[name][:rng.below(len(fields[name]) + 1)]


def more_item(game, fields):
    rng = game.rng
    kind = fields["type"]
    if WEAPON <= kind <= ACCESSORY:
        fields.update(use_skill=rng.percent(60), skill_id=game.skill(), state_set=[False] + flags(rng, STATES - 1, 30 if game.sticky else 10))
    elif kind == SPECIAL and game.lossy and rng.percent(20):
        fields["skill_id"] = SKILLS + 1
    elif kind == MEDICINE:
        fields["state_set"] = more_states(game)
        fields["state_set"][0] = rng.percent(30)
        if rng.percent(25):
            # Nothing but SP or states
            fields.update(recover_hp=0, recover_hp_rate=0, recover_sp=rng.pick([0, 30]), recover_sp_rate=rng.pick([0, 20]))
        if game.is_2k3 and rng.percent(15):
            fields["animation_data"] = movement_data(game, False)  # was a weapon once
    if game.extended:
        fields["easyrpg_using_message"] = Text(rng.weighted([(3, "default_message"), (2, "%S uses %O!"), (1, "")]))
    if kind == WEAPON and game.is_2k3 and game.plain_options and rng.percent(30):
        fields.update(attack_all=True, ranged_target=0)  # only a computer that chooses for an actor crashes the original
    if rng.percent(60):
        fields.pop("actor_set", None)
    shorten(game, fields, "state_set", "attribute_set")


def more_enemy(game, fields):
    rng = game.rng
    fields["battler_name"] = Text(game.file(fields["battler_name"]))
    if game.high:
        fields.update(max_hp=rng.between(1000, 9999), attack=rng.between(100, 999), exp=rng.between(10000, 999999), gold=rng.between(1000, 999999))
    if game.tough:
        fields.update(max_hp=rng.between(500, 5000), attack=rng.between(5, 60), spirit=rng.between(5, 40))
    if rng.percent(40):
        fields["actions"] += "".join(struct_xml("EnemyAction", {
            "kind": rng.pick([1, 1, 2]), "basic": 0, "skill_id": game.skill(), "enemy_id": game.known(rng.between(1, ENEMIES), ENEMIES),
            "condition_type": 0,
            "switch_on": rng.percent(30), "switch_on_id": game.switch(), "rating": 50}, i) for i in range(8, 8 + rng.between(1, 3)))


# ---------------------------------------------------------------- the script of an event


class Script(base.Script):
    """Commands for the events of a battle and of the map"""

    def block(self, body):
        self.indent += 1
        body()
        self.add(10)
        self.indent -= 1

    def message(self, chance=100):
        rng, game = self.rng, self.game
        if not rng.percent(chance):
            return
        if rng.percent(25):
            self.add(10120, int(rng.percent(30)), rng.below(3), rng.below(2), rng.below(2))
        if rng.percent(25):
            self.add(10130, rng.below(16), rng.below(2), rng.below(2), string=rng.weighted([(3, "face0"), (1, "")]))
        text = game.words()
        if rng.percent(30):
            text += rng.pick([f" \\v[{game.variable()}]", f" \\n[{rng.between(1, ACTORS)}]", " \\$", " \\.", " \\!"])
        if game.more:
            for _ in range(rng.below(5)):
                text += rng.pick(TEXT_CODES) + game.words(1, 2)
        self.add(10110, string=text)
        for _ in range(rng.below(3) if game.more else 0):
            self.add(20110, string=game.words(3, 8) if rng.percent(30) else game.words())
        if rng.percent(30):
            self.add(20110, string=game.words())

    def choice(self):
        rng = self.rng
        names = [self.game.words(1, 1).replace("/", "") or "x" for _ in range(rng.between(2, 4))]
        self.add(10140, rng.below(len(names) + 1), string="/".join(names))
        for i, name in enumerate(names):
            self.add(20140, i, string=name)
            self.block(lambda: self.some(0, 1))
        self.add(20141)

    def number(self):
        self.add(10150, self.rng.between(1, 4), self.game.variable())

    def switches(self):
        self.add(10210, 0, *[self.game.switch()] * 2, self.rng.below(3))

    def variables(self):
        rng, game = self.rng, self.game
        kind = rng.weighted([(2, "const"), (1, "var"), (1, "random"), (2, "actor"), (6 if self.in_battle else 0, "enemy"), (2, "other"), (1, "item")])
        operand = {"const": lambda: (0, rng.between(-5, 500), 0), "var": lambda: (1, game.variable(), 0),
                   "random": lambda: (3, rng.between(0, 5), rng.between(5, 100)), "actor": lambda: (5, rng.between(1, ACTORS), rng.below(15)),
                   "enemy": lambda: (8, self.monster(), rng.below(8)), "other": lambda: (7, rng.below(10), 0),
                   "item": lambda: (4, game.item(), rng.below(2))}[kind]()
        target = game.variable()
        self.add(10220, 0, target, target, rng.weighted([(5, 0), (2, 1), (1, 2)]), *operand)

    def actors(self):
        """Who a command is about: the party or one actor"""
        return (0, 0) if self.rng.percent(30) else (1, self.rng.between(1, ACTORS))

    def timer(self):
        rng = self.rng
        extra = [rng.below(2)] if self.game.is_2k3 else []
        self.add(10230, 0, 0, rng.between(1, 200), 0, 0, *extra)
        self.add(10230, rng.weighted([(5, 1), (1, 2)]), 0, 0, rng.below(2), int(rng.percent(90)), *extra)

    def gold(self):
        self.add(10310, self.rng.below(2), 0, self.rng.between(1, 500))

    def items(self):
        rng = self.rng
        self.add(10320, rng.weighted([(3, 0), (1, 1)]), 0, self.game.item(MEDICINE, SPECIAL, SWITCH, WEAPON), 0, rng.between(1, 9))

    def party_change(self):
        rng = self.rng
        remove = rng.weighted([(3, 0), (2, 1)])
        if self.game.is_2k3 and not self.on_map:
            remove = 0  # an actor who leaves a battle of 2003 and is still a target crashes it
        actor = rng.between(1, ACTORS)
        if remove and actor == self.game.party[0]:
            remove = 0  # somebody stays, a battle without a party crashes
        self.add(10330, remove, 0, actor)

    def exp_level(self):
        rng = self.rng
        if rng.percent(50):
            self.add(10410, *self.actors(), rng.weighted([(4, 0), (1, 1)]), 0, rng.between(1, 3000), int(rng.percent(60)))
        else:
            self.add(10420, *self.actors(), rng.weighted([(4, 0), (1, 1)]), 0, rng.between(1, 9), int(rng.percent(60)))

    def params(self):
        rng = self.rng
        self.add(10430, *self.actors(), rng.below(2), rng.below(6), 0, rng.between(1, 60))

    def skills(self):
        self.add(10440, *self.actors(), int(self.rng.percent(30)), 0, self.game.skill())

    def equip(self):
        rng = self.rng
        if rng.percent(75):
            self.add(10450, *self.actors(), 0, 0, self.game.item(WEAPON, SHIELD, ARMOR, HELMET, ACCESSORY))
        else:
            self.add(10450, *self.actors(), 1, rng.below(6))

    def hp(self):
        rng = self.rng
        lethal = int(rng.percent(35) and self.may_kill())
        self.add(10460, *self.actors(), int(rng.percent(70)), 0, rng.weighted([(5, rng.between(1, 200)), (1, 9999)]), lethal)

    def sp(self):
        rng = self.rng
        self.add(10470, *self.actors(), rng.below(2), 0, rng.between(1, 100))

    def state(self):
        remove = int(self.rng.percent(40))
        state = self.game.state(12)
        if state == 1 and not self.may_kill():
            remove = 1
        self.add(10480, *self.actors(), remove, state)

    def may_kill(self):
        """In a battle of 2003 a monster can pick its targets before the defeat is seen, and
        with no actor left to aim at the original crashes"""
        return self.on_map or not self.game.is_2k3

    def heal(self):
        self.add(10490, *self.actors())

    def attack(self):
        rng = self.rng
        self.add(10500, *self.actors(), rng.between(0, 200), rng.between(0, 100), rng.between(0, 100), rng.below(10),
                 int(rng.percent(50)), self.game.variable())

    def look(self):
        rng = self.rng
        actor = rng.between(1, ACTORS)
        kind = rng.below(4)
        if kind == 0:
            self.add(10610, actor, string=self.game.words(1, 1))
        elif kind == 1:
            self.add(10620, actor, string=self.game.words(1, 1))
        elif kind == 2:
            self.add(10630, actor, rng.below(8), rng.below(2), string="chara0")
        else:
            self.add(10640, actor, rng.below(16), string="face0")

    def system(self):
        rng = self.rng
        if rng.percent(40):
            self.add(10670, rng.below(12), 80, 100, 50, string=f"snd{rng.below(3)}")
        elif rng.percent(50):
            self.add(10680, rng.below(2), rng.below(2), string="sys1")
        else:
            self.add(10660, rng.below(7), 0, 80, 100, 50, string="mus0")

    def picture(self):
        rng, game = self.rng, self.game
        number = rng.between(1, 4)
        kind = rng.weighted([(5, "show"), (2, "move"), (1, "erase")])
        tone = [rng.weighted([(4, 100), (2, rng.between(0, 200))]) for _ in range(4)]
        if kind == "erase":
            self.add(11130, number)
            return
        values = [number, 0, rng.between(0, 320), rng.between(0, 240), 0, rng.between(50, 150), rng.below(80)]
        if kind == "move":
            self.add(11120, *values, rng.below(2), *tone, 0, 0, rng.between(0, 5), rng.below(2), *([0] if game.is_2k3 else []))
            return
        values += [rng.below(2), *tone, rng.below(3), rng.between(0, 5)]
        if game.is_2k3:
            values.append(0)
        if game.kind == "2003e":
            # no sheet; map layer, battle layer, flags: erase on battle end and more
            values += [0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, rng.below(8), rng.below(11), rng.pick([32, 64, 96, 97, 113])]
        self.add(11110, *values, string=f"pic{rng.below(2)}")

    def screen(self):
        rng, game = self.rng, self.game
        kind = rng.below(4)
        if kind == 0:
            self.add(11040, *(rng.between(0, 31) for _ in range(4)), rng.below(8), rng.below(2), *([rng.below(3)] if game.is_2k3 else []))
        elif kind == 1:
            self.add(11050, rng.between(1, 9), rng.between(1, 9), rng.below(8), rng.below(2), *([rng.below(3)] if game.is_2k3 else []))
        elif kind == 2:
            self.add(11030, *(rng.between(0, 200) for _ in range(4)), rng.below(8), rng.below(2))
        else:
            self.add(11070, rng.below(3), rng.below(3))

    def wait(self):
        self.add(11410, self.rng.between(0, 6))

    def audio(self):
        rng = self.rng
        if rng.percent(60):
            self.add(11550, rng.between(40, 100), 100, 50, string=f"snd{rng.below(3)}")
        else:
            self.add(11510, 0, 80, 100, 50, string=rng.pick(["mus0", "(OFF)"]))

    def key_input(self):
        rng = self.rng
        self.add(11610, self.game.variable(), 0, 0, 1, 1, *[1] * (5 if self.game.is_2k3 else 0))

    def loop(self):
        counter = self.counter()
        self.add(12210)
        self.indent += 1
        self.add(10220, 0, counter, counter, 1, 0, 1, 0)
        self.some(0, 1, plain=True)
        self.add(12010, 1, counter, 0, self.rng.between(1, 4), 1, 0)
        self.block(lambda: self.add(12220))
        self.add(22011)
        self.add(10)
        self.indent -= 1
        self.add(22210)

    def jump(self):
        self.labels += 1
        label = self.labels
        self.add(12120, label)
        self.add(10, )
        self.add(12110, label)

    def common_event(self):
        rng = self.rng
        number = rng.weighted([(20, rng.between(1, COMMON)), (1, COMMON + 3)])
        if self.game.more and self.common:
            number = rng.between(self.common + 1, COMMON + 1)  # events that call each other never end
        if rng.percent(60):
            self.add(12330, 0, number, 0)
        else:
            self.add(1005, number)

    def branch(self):
        """Conditional branch of the map, which battle events have as well"""
        rng, game = self.rng, self.game
        kind = rng.weighted([(1, "switch"), (2, "variable"), (1, "gold"), (1, "item"), (5, "actor")])
        values, text = {
            "switch": lambda: ([0, game.switch(), rng.below(2), 0, 0], ""),
            "variable": lambda: ([1, game.variable(), 0, rng.between(0, 100), rng.below(6)], ""),
            "gold": lambda: ([3, rng.between(0, 500), rng.below(2), 0, 0], ""),
            "item": lambda: ([4, game.item(), rng.below(2), 0, 0], ""),
            "actor": lambda: ([5, rng.between(1, ACTORS), rng.pick([0, 2, 3, 4, 5, 6]), rng.between(1, 12), rng.below(2)], ""),
        }[kind]()
        other = rng.percent(50)
        self.add(12010, *values, int(other), string=text)
        self.block(lambda: self.some(0, 2))
        if other:
            self.add(22010)
            self.block(lambda: self.some(0, 2))
        self.add(22011)

    # ---------------- only in the games of --more. In battles as well, most of the time from a common event

    def curtain(self):
        """Hides the screen and shows it again"""
        self.add(11010, self.rng.between(-1, 20))
        self.some(0, 1, plain=True)
        self.add(11020, self.rng.between(-1, 20))

    def music(self):
        self.add(self.rng.pick([11530, 11540]))
        if self.rng.percent(30):
            self.add(11520, self.rng.below(3) * 500)

    def settings(self):
        """What a game sets once for the whole system"""
        rng = self.rng
        kind = rng.below(6)
        if kind == 0:
            self.add(10690, rng.below(6), rng.between(-1, 20))
        elif kind == 1:
            self.add(rng.pick([11820, 11840]), rng.below(2))
        elif kind == 2:
            self.add(10680, rng.below(2), rng.below(2), string=self.game.file(rng.pick(["sys0", "sys1"])))
        elif kind == 3:
            self.add(10670, rng.below(12), rng.between(0, 100), rng.between(50, 150), rng.between(0, 100), string=rng.pick(["snd1", "(OFF)", ""]))
        elif kind == 4:
            self.add(10660, rng.below(7), rng.below(3) * 500, rng.between(0, 100), rng.between(50, 150), rng.between(0, 100),
                     string=rng.pick(["mus0", "mus1", "(OFF)", ""]))
        else:
            self.add(11510, rng.below(3) * 500, rng.between(0, 100), rng.between(50, 150), rng.between(0, 100), string=self.game.file("mus1"))

    def arithmetic(self):
        """The other operations with variables, and several at once"""
        rng, game = self.rng, self.game
        first = rng.between(1, 15)
        self.add(10220, rng.pick([0, 1]), first, first + rng.below(5), rng.below(6), *rng.pick([
            (0, rng.between(-9, 9), 0), (2, game.variable(), 0), (7, rng.below(10), 0), (5, rng.between(1, ACTORS), rng.below(15)),
            (8, self.monster(), rng.below(8)) if self.in_battle else (1, game.variable(), 0)]))

    def second_timer(self):
        """The battle ends when it is over"""
        rng = self.rng
        if self.game.is_2k3:
            self.add(10230, 0, 0, rng.between(2, 40), 0, 0, 1)
            self.add(10230, rng.weighted([(5, 1), (1, 2)]), 0, 0, rng.below(2), 1, 1)
        else:
            self.timer()

    def question(self):
        """Branches that ask for something that a battle does not have or that changes slowly"""
        rng = self.rng
        kinds = [(2, rng.between(0, 60), rng.below(2), 0, 0), (9, 0, 0, 0, 0), (8, 0, 0, 0, 0), (7, rng.below(3), 0, 0, 0)]
        if self.game.is_2k3:
            kinds.append((10, rng.between(0, 60), rng.below(2), 0, 0))
        if not self.game.battle_test:
            kinds.append((6, 10001, rng.below(4), 0, 0))
        self.add(12010, *rng.pick(kinds), 1)
        self.block(lambda: self.some(0, 1, plain=True))
        self.add(22010)
        self.block(lambda: self.some(0, 1, plain=True))
        self.add(22011)

    def wait_for_key(self):
        rng = self.rng
        self.add(11610, self.game.variable(), 1, 1, 1, 1, *[1] * (5 if self.game.is_2k3 else 0))

    def on_the_map(self):
        """Changes the map. In a battle nobody sees it, but it is there after the battle"""
        rng, game = self.rng, self.game
        if game.battle_test:
            return
        kind = rng.below(11)
        if kind == 0:
            self.add(11330, 10001, rng.between(1, 8), 0, 1, *(rng.pick([0, 1, 2, 3, 12, 13, 14, 15]) for _ in range(rng.between(1, 4))))
        elif kind == 1:
            self.add(11310, rng.below(2))
            self.add(11410, rng.below(4))
            self.add(11310, 1)
        elif kind == 2:
            self.add(11720, 1, 1, 1, rng.between(-4, 4), 1, rng.between(-4, 4), string=game.file("back1"))
        elif kind == 3:
            self.add(11740, rng.between(1, 9))
        elif kind == 4:
            self.add(11750, 0, rng.below(6), rng.below(144))
        elif kind == 5:
            variable = rng.between(1, 17)
            self.add(10820, variable, variable + 1, variable + 2)
        elif kind == 6:
            self.add(rng.pick([10910, 10920]), 0, rng.below(WIDTH), rng.below(HEIGHT), game.variable())
        elif kind == 7:
            self.add(10860, 1, 0, 1, rng.below(HEIGHT))
        elif kind in (8, 9):
            self.targets()
        else:
            self.add(10650, rng.below(3), rng.below(8), string=game.file("chara0"))

    def targets(self):
        """Where the skills for leaving a dungeon and for teleporting go to"""
        rng = self.rng
        self.add(*rng.pick([(11830, 1, 9, 7, 0, 1), (11810, rng.below(4) // 3, 1, rng.below(WIDTH), rng.below(HEIGHT), rng.below(2), 5)]))

    def not_here(self):
        """What only the map can do. Battles leave it out, also for an event that the map uses as well"""
        rng = self.rng
        if self.on_map:
            return
        self.add(*rng.pick([(10810, 1, rng.below(WIDTH), rng.below(HEIGHT)), (10730, 0, 10, 0), (10740, 1, 0, 1),
                            (11210, self.game.animation(), 10001, 1, 0), (11320, 10001, 31, 31, 31, 31, 5, 1), (11340,), (11350,), (11060, 0, 0, 0, 0, 0), (11910,), (11950,)]))

    def player_settings(self):
        """Opens the settings of the engine, a command of 2003 English. One of their texts has the time in it,
        so a walk to there differs each time"""
        if self.game.kind == "2003e" and self.in_battle and not self.game.battle_test:
            self.add(5005)

    # ---------------- only in battles

    def monster(self):
        """A monster of the troop, sometimes one that is not there"""
        rng = self.rng
        if self.game.lossy and rng.percent(5):
            return self.troop_size + rng.below(3)
        return rng.weighted([(80, rng.below(self.troop_size)), (1, rng.pick([8, 20, -1]))])

    def monster_hp(self):
        rng = self.rng
        mode = rng.below(3)
        amount = {0: rng.between(1, 300), 1: self.game.variable(), 2: rng.between(1, 120)}[mode]
        self.add(13110, self.monster(), int(rng.percent(75)), mode, amount, int(rng.percent(50)))

    def monster_sp(self):
        rng = self.rng
        mode = rng.below(2)
        self.add(13120, self.monster(), rng.below(2), mode, rng.between(1, 100) if mode == 0 else self.game.variable())

    def monster_state(self):
        self.add(13130, self.monster(), int(self.rng.percent(35)), self.game.state(10))

    def monster_show(self):
        self.add(13150, self.monster())

    def background(self):
        self.add(13210, string=self.rng.weighted([(4, "back1"), (2, "back2")]))

    def battle_animation(self):
        rng, game = self.rng, self.game
        allies = rng.percent(35)
        if allies:
            target = rng.weighted([(3, -1), (5, rng.between(1, ACTORS))])
        else:
            target = rng.weighted([(3, -1), (5, rng.below(self.troop_size)), (1, 9)])
        self.add(13260, game.known(game.animation(), ANIMATIONS), target, rng.below(2), *([int(allies)] if game.is_2k3 else []))

    def terminate(self):
        self.add(13410)

    def battle_branch(self):
        rng, game = self.rng, self.game
        kind = rng.weighted([(1, 0), (2, 1), (3, 2), (3, 3), (3, 4), (3, 5)])
        values = {
            0: lambda: [game.switch(), rng.below(2), 0, 0],
            1: lambda: [game.variable(), rng.below(2), rng.between(0, 20), rng.below(6)],
            2: lambda: [game.actor(), 0, 0, 0],
            3: lambda: [self.monster(), 0, 0, 0],
            4: lambda: [self.monster(), 0, 0, 0],
            5: lambda: [game.actor(), rng.between(1, len(COMMANDS)), 0, 0],
        }[kind]()
        other = rng.percent(50)
        self.add(13310, kind, *values)
        self.block(lambda: self.some(0, 2))
        if other:
            self.add(23310)
            self.block(lambda: self.some(0, 2))
        self.add(23311)

    def force_flee(self):
        rng = self.rng
        self.add(1006, rng.below(3), self.monster(), rng.below(2))

    def combo(self):
        rng = self.rng
        command = rng.weighted([(3, 1), (4, rng.between(1, len(COMMANDS))), (1, 0)])
        if self.game.combos:
            command = rng.pick([1, 1, 2, 3, 8, 9, 11])  # attacks and skills
        self.add(1007, self.game.actor(self.game.party), command, rng.between(1, 4))

    def change_class(self):
        rng = self.rng
        self.add(1008, *self.actors(), self.game.known(rng.between(0, CLASSES), CLASSES), rng.below(2), rng.below(3), rng.below(3), rng.below(2))

    def change_commands(self):
        rng = self.rng
        self.add(1009, *self.actors(), rng.between(0, len(COMMANDS)), rng.below(2))

    def some(self, low, high, plain=False):
        for _ in range(self.rng.between(low, high)):
            table = list(MAP_COMMANDS)
            if self.in_battle:
                table += BATTLE_COMMANDS
            if self.game.is_2k3:
                table += COMMANDS_2K3 + (BATTLE_COMMANDS_2K3 if self.in_battle else [])
            elif self.in_battle and self.rng.percent(5):
                table += BATTLE_COMMANDS_2K3  # nothing happens in RPG Maker 2000
            if self.game.more:
                table += MORE_COMMANDS
            if plain or self.indent >= 4:
                table = [row for row in table if row[1] not in NESTING]
            self.rng.weighted(table)(self)

    in_battle = False
    on_map = False  # an event of the map
    common = 0  # number of a common event
    troop_size = 1


MAP_COMMANDS = [
    (5, Script.message), (1, Script.choice), (1, Script.number), (3, Script.switches), (5, Script.variables), (2, Script.items),
    (1, Script.gold), (1, Script.party_change), (1, Script.exp_level), (1, Script.params), (1, Script.skills), (2, Script.equip),
    (3, Script.hp), (2, Script.sp), (3, Script.state), (1, Script.heal), (1, Script.attack), (1, Script.look), (1, Script.system),
    (2, Script.picture), (3, Script.screen), (2, Script.wait), (1, Script.audio), (3, Script.branch), (1, Script.common_event),
]
BATTLE_COMMANDS = [
    (6, Script.monster_hp), (3, Script.monster_sp), (6, Script.monster_state), (3, Script.monster_show), (2, Script.background),
    (5, Script.battle_animation), (6, Script.battle_branch), (1, Script.loop), (1, Script.jump), (1, Script.key_input), (1, Script.timer),
]
COMMANDS_2K3 = [(1, Script.change_class), (1, Script.change_commands)]
BATTLE_COMMANDS_2K3 = [(2, Script.force_flee), (4, Script.combo)]
MORE_COMMANDS = [
    (1, Script.curtain), (1, Script.music), (2, Script.settings), (2, Script.arithmetic), (1, Script.second_timer), (2, Script.question),
    (1, Script.wait_for_key), (3, Script.on_the_map), (1, Script.not_here), (1, Script.player_settings), (3, Script.common_event),
]
NESTING = {Script.choice, Script.branch, Script.battle_branch, Script.loop, Script.question, Script.curtain}
TEXT_CODES = [" ", " \\c[3]", " \\c[17]", " \\s[8]", " \\s[1]", "\\_", "\\>", "\\<", "\\^", "\\|", "$A", "$z", "\\\\"]


# ---------------------------------------------------------------- troops


def troop_page(game, number, size):
    rng = game.rng
    names = ("switch_a", "switch_b", "variable", "turn", "fatigue", "enemy_hp", "actor_hp", "turn_enemy", "turn_actor", "command_actor")
    condition = dict.fromkeys(names, False)
    chosen = rng.weighted([(4, "turn"), (2, "switch_a"), (1, "switch_b"), (2, "variable"), (1, "fatigue"), (2, "enemy_hp"), (2, "actor_hp"),
                           (2, "turn_enemy"), (3, "turn_actor"), (3, "command_actor"), (1, None)])
    if chosen:
        condition[chosen] = True
    if rng.percent(20):
        condition[rng.pick(names)] = True
    if not game.is_2k3 and rng.percent(70):
        condition.update(turn_enemy=False, turn_actor=False, command_actor=False, fatigue=False, turn=chosen is not None)
    hero = game.actor(game.party if rng.percent(80) else None)
    fields = {
        "flags": struct_xml("TroopPageCondition_Flags", condition), "switch_a_id": game.switch(), "switch_b_id": game.switch(),
        "variable_id": game.variable(), "variable_value": rng.weighted([(3, 0), (2, rng.between(1, 30))]),
        "turn_a": rng.below(3), "turn_b": rng.below(3), "fatigue_min": rng.between(0, 40), "fatigue_max": rng.between(40, 100),
        "enemy_id": rng.weighted([(80, rng.below(size)), (1, 12)]), "enemy_hp_min": rng.between(0, 40), "enemy_hp_max": rng.between(40, 100),
        "actor_id": hero, "actor_hp_min": rng.between(0, 40), "actor_hp_max": rng.between(60, 100),
        "turn_enemy_id": rng.weighted([(80, rng.below(size)), (1, 12)]), "turn_enemy_a": rng.below(3), "turn_enemy_b": rng.below(3),
        "turn_actor_id": hero, "turn_actor_a": rng.below(3), "turn_actor_b": rng.below(3), "command_actor_id": hero,
        "command_id": rng.weighted([(3, 1), (2, rng.between(1, len(COMMANDS)))]),
    }
    script = Script(game)
    script.in_battle = True
    script.troop_size = size
    if game.more and game.is_2k3 and number == 1 and rng.percent(15) and len(game.party) > 1:
        # Before the first turn nobody can be a target yet
        condition.update(dict.fromkeys(names, False), turn=True)
        fields.update(flags=struct_xml("TroopPageCondition_Flags", condition), turn_a=0, turn_b=0)
        script.add(10330, 1, 0, rng.pick(game.party[1:]))
    if game.combos and rng.percent(50):
        script.combo()
    script.some(1, 6)
    if rng.percent(4):
        if game.more and game.is_2k3 and len(game.party) > 1 and rng.percent(50):
            script.add(10330, 1, 0, rng.pick(game.party[1:]))
        script.terminate()
    elif game.is_2k3 and rng.percent(3):
        script.add(1006, 0, 0, 0)
    elif rng.percent(1):
        script.add(12420)
    elif rng.percent(5):
        script.add(12310)
    elif game.more and rng.percent(2):
        script.add(12510)  # return to the title, which only events of the map and common events have
    elif game.more and game.kind == "2003e" and rng.percent(1):
        script.add(5002)  # end the program
    return struct_xml("TroopPage", {"condition": struct_xml("TroopPageCondition", fields), "event_commands": script.xml()}, number)


def troop_xml(game, number):
    rng = game.rng
    size = game.sizes[number - 1]
    hidden = [rng.percent(12) for _ in range(size)]
    hidden[0] = False
    members = "".join(struct_xml("TroopMember", {
        "enemy_id": rng.between(1, ENEMIES), "x": rng.between(20, 200), "y": rng.between(20, 200), "invisible": hidden[i]}
        if not game.far else {"enemy_id": rng.between(1, ENEMIES), "x": rng.between(-30, 350), "y": rng.between(-30, 270)}, i + 1)
        for i in range(size))
    pages = rng.weighted([(2, 0), (3, rng.between(1, 3)), (3, rng.between(4, 8))])
    if game.quiet:
        pages = max(0, pages - 3)
    fields = {
        "name": game.name(), "members": members, "auto_alignment": rng.percent(40),
        "terrain_set": flags(rng, rng.between(0, TERRAINS), 85), "appear_randomly": rng.percent(10),
        "pages": "".join(troop_page(game, i, size) for i in range(1, pages + 1)),
    }
    return struct_xml("Troop", fields, number)


# ---------------------------------------------------------------- the rest of the database


def terrain_xml(game, number):
    rng = game.rng
    fields = {
        "name": game.name(), "damage": rng.weighted([(6, 0), (1, rng.between(1, 20))]), "encounter_rate": rng.pick([100, 100, 200]),
        "background_name": Text(rng.weighted([(5, "back1"), (3, "back2")])), "airship_pass": True,
    }
    if game.is_2k3:
        fields.update(background_type=int(rng.percent(45)), background_a_name=Text("frame1"),
                      background_a_scrollh=rng.percent(60), background_a_scrollv=rng.percent(40),
                      background_a_scrollh_speed=rng.between(-6, 6), background_a_scrollv_speed=rng.between(-6, 6),
                      background_b=rng.percent(60), background_b_name=Text("frame2"), background_b_scrollh=rng.percent(60),
                      background_b_scrollv=rng.percent(40), background_b_scrollh_speed=rng.between(-6, 6),
                      background_b_scrollv_speed=rng.between(-6, 6),
                      special_flags=struct_xml("Terrain_Flags", {k: rng.percent(60) for k in (
                          "back_party", "back_enemies", "lateral_party", "lateral_enemies")}),
                      special_back_party=rng.between(10, 60), special_back_enemies=rng.between(10, 60),
                      special_lateral_party=rng.between(10, 60), special_lateral_enemies=rng.between(10, 60),
                      grid_location=rng.below(3), grid_top_y=rng.between(90, 150), grid_elongation=rng.between(100, 700),
                      grid_inclination=rng.between(8000, 30000))
    for name in ("background_name", "background_a_name", "background_b_name"):
        if name in fields:
            fields[name] = Text(game.file(fields[name]))
    return struct_xml("Terrain", fields, number)


def animation_xml(game, number):
    rng = game.rng
    large = game.is_2k3 and number % 4 == 0
    if game.more and rng.percent(70):
        return more_animation_xml(game, number, large)
    frames = rng.between(1, 12)
    timings = "".join(struct_xml("AnimationTiming", {
        "frame": rng.between(1, frames), "se": sound_of(game), "flash_scope": rng.below(3), "flash_red": rng.below(32),
        "flash_green": rng.below(32), "flash_blue": rng.below(32), "flash_power": rng.below(32),
        "screen_shake": rng.below(3) if game.is_2k3 else 0}, i + 1) for i in range(rng.between(0, 5)))

    def cell(k):
        return struct_xml("AnimationCellData", {
            "valid": int(not rng.percent(5)), "cell_id": rng.between(0, 9), "x": rng.between(-40, 40), "y": rng.between(-40, 40),
            "zoom": rng.weighted([(5, 100), (2, rng.between(50, 200))]), "tone_red": rng.weighted([(5, 100), (1, rng.between(0, 200))]),
            "tone_green": 100, "tone_blue": 100, "tone_gray": rng.weighted([(5, 100), (1, rng.between(0, 200))]),
            "transparency": rng.weighted([(5, 0), (2, rng.below(101))])}, k + 1)

    cells = "".join(struct_xml("AnimationFrame", {"cells": "".join(cell(k) for k in range(rng.below(3) + 1))}, i + 1) for i in range(frames))
    return struct_xml("Animation", {"name": Text("a"), "animation_name": Text("large" if large else f"effect{rng.below(2)}"), "large": large,
                                    "timings": timings, "scope": rng.weighted([(4, 0), (1, 1)]), "position": rng.below(3),
                                    "frames": cells}, number)


def more_animation_xml(game, number, large):
    """Longer, with many cells, a flash or a shock in many frames, and gaps"""
    rng = game.rng
    frames = rng.weighted([(12, rng.between(2, 8)), (4, rng.between(9, 20)), (1, rng.between(21, 60)), (1, 1)])
    many = rng.pick([2, 6, 25])
    timings = "".join(struct_xml("AnimationTiming", {
        "frame": frame, "se": sound_of(game), "flash_scope": rng.below(3), "flash_red": rng.pick([0, 31]), "flash_green": rng.pick([0, 31]),
        "flash_blue": rng.below(32), "flash_power": rng.pick([0, 20, 31]), "screen_shake": rng.below(3) if game.is_2k3 else 0}, i + 1)
        for i, frame in enumerate(sorted(rng.between(1, frames) for _ in range(rng.pick([0, 3, 12, 30])))))

    def cell(k):
        return struct_xml("AnimationCellData", {
            "valid": int(not rng.percent(15)), "cell_id": rng.between(0, 24), "x": rng.between(-170, 170), "y": rng.between(-130, 130),
            "zoom": rng.pick([100, 100, 20, 300]), "tone_red": rng.between(0, 200), "tone_green": rng.between(0, 200),
            "tone_blue": rng.between(0, 200), "tone_gray": rng.between(0, 200), "transparency": rng.pick([0, 0, 30, 100])}, k + 1)

    cells = "".join(struct_xml("AnimationFrame", {"cells": "".join(cell(k) for k in range(rng.below(many + 1)))}, i + 1) for i in range(frames))
    name = "" if rng.percent(4) else "large" if large else f"effect{rng.below(2)}"
    return struct_xml("Animation", {"name": Text("a"), "animation_name": Text(game.file(name)), "large": large, "timings": timings,
                                    "scope": rng.below(2), "position": rng.below(3), "frames": cells}, number)


def battler_animation_xml(game, number):
    rng = game.rng
    poses = []
    # A pose that is missing makes the engine warn
    for pose in range(1, 13):
        if rng.percent(1) and rng.percent(30):
            continue
        poses.append(struct_xml("BattlerAnimationPose", {
            "name": Text("p"), "battler_name": Text(game.file(rng.weighted([(20, f"battler{rng.below(2)}"), (1, "")]))),
            "battler_index": rng.below(8), "animation_type": int(rng.percent(20)), "battle_animation_id": game.animation()}, pose))
    weapons = "".join(struct_xml("BattlerAnimationWeapon", {
        "name": Text("w"), "weapon_name": Text(game.file(rng.weighted([(10, "weapon1"), (1, "")]))), "weapon_index": rng.below(8)}, i)
        for i in range(1, 4))
    return struct_xml("BattlerAnimation", {"name": game.name(), "speed": rng.pick([8, 14, 20]), "poses": "".join(poses),
                                           "weapons": weapons}, number)


def common_event_xml(game, number):
    rng = game.rng
    script = Script(game)
    if number == 1:
        script.add(11960, int(game.menus))  # no menu
        return struct_xml("CommonEvent", {"name": Text("no menu"), "trigger": 4, "event_commands": script.xml()}, 1)
    script.add(10220, 0, RESULTS + 8 + number, RESULTS + 8 + number, 1, 0, 1, 0)
    if number == DEATH_EVENT:
        script.add(10490, 0, 0)
    script.in_battle = False
    script.common = number
    script.some(0, 3)
    return struct_xml("CommonEvent", {"name": game.name(), "trigger": 5, "event_commands": script.xml()}, number)


# The usual words of RPG Maker 2000
JAPANESE = {
    "encounter": "が出現した！", "special_combat": "先制攻撃のチャンス！", "escape_success": "逃走に成功した！", "escape_failure": "逃走に失敗した！",
    "victory": "戦闘に勝利した！", "defeat": "全滅した…", "exp_received": "の経験値を獲得！", "gold_recieved_a": "お金を", "gold_recieved_b": "手に入れた！",
    "item_recieved": "を手に入れた！", "attacking": "の攻撃！", "enemy_critical": "痛恨の一撃！！", "actor_critical": "会心の一撃！！",
    "defending": "は身を守っている", "observing": "は様子を見ている", "focus": "は力をためている", "autodestruction": "は自爆した",
    "enemy_escape": "は逃げてしまった", "enemy_transform": "は変身した", "enemy_damaged": "のダメージを与えた！", "enemy_undamaged": "にダメージを与えられない！",
    "actor_damaged": "のダメージを受けた！", "actor_undamaged": "はダメージを受けていない！", "skill_failure_a": "には効かなかった！",
    "skill_failure_b": "には全く効いていない！", "skill_failure_c": "は平気な顔をしている！", "dodge": "は攻撃をかわした！", "use_item": "を使った！",
    "hp_recovery": "回復した！", "parameter_increase": "上がった！", "parameter_decrease": "下がった！", "enemy_hp_absorbed": "奪った！",
    "actor_hp_absorbed": "奪われた！", "resistance_increase": "の耐性が上がった！", "resistance_decrease": "の耐性が下がった！",
    "level_up": "に上がった！", "skill_learned": "を覚えた！", "health_points": "ＨＰ", "spirit_points": "ＭＰ", "attack": "攻撃力",
    "defense": "防御力", "spirit": "精神力", "agility": "敏捷性", "battle_fight": "戦う", "battle_auto": "オート", "battle_escape": "逃げる",
}


def terms_xml(game):
    rng = game.rng
    english = {
        "encounter": " appears!", "special_combat": "First strike!", "escape_success": "Got away.", "escape_failure": "Cannot escape!",
        "victory": "Victory!", "defeat": "Defeated...", "exp_received": " experience", "gold_recieved_a": "Found ",
        "gold_recieved_b": " inside", "item_recieved": " found", "attacking": " attacks!", "enemy_critical": "Terrible blow!",
        "actor_critical": "Great blow!", "defending": " defends.", "observing": " watches.", "focus": " gathers strength.",
        "autodestruction": " explodes!", "enemy_escape": " flees.", "enemy_transform": " changes.", "enemy_damaged": " damage dealt",
        "enemy_undamaged": " unharmed", "actor_damaged": " damage taken", "actor_undamaged": " unharmed", "skill_failure_a": " is unmoved",
        "skill_failure_b": " is fine", "skill_failure_c": " stays awake", "dodge": " dodges!", "use_item": " used",
        "hp_recovery": " recovered", "parameter_increase": " rose", "parameter_decrease": " fell", "enemy_hp_absorbed": " drained",
        "actor_hp_absorbed": " lost", "resistance_increase": " resists more", "resistance_decrease": " resists less",
        "level_up": " is level ", "skill_learned": " learned", "battle_start": "Fight!", "miss": "Miss", "gold": "G",
        "battle_fight": "Battle", "battle_auto": "Auto", "battle_escape": "Escape", "command_attack": "Attack",
        "command_defend": "Defend", "command_item": "Item", "command_skill": "Skill", "row": "Row", "health_points": "HP",
        "spirit_points": "MP", "normal_status": "Fine", "exp_short": "EX", "lvl_short": "L", "hp_short": "H", "sp_short": "M",
        "sp_cost": "Cost", "attack": "Atk", "defense": "Def", "spirit": "Int", "agility": "Agi", "yes": "Yes", "no": "No",
    }
    if game.encoding == "932":
        english.update(JAPANESE)
    elif game.encoding != ENCODING:
        english = {key: game.words(1, 1) for key in english}
    fields = {key: (game.words(1, 2) if rng.percent(8) else "" if rng.percent(8) else word) for key, word in english.items()}
    for key in ("lvl_short", "hp_short", "sp_short", "exp_short", "gold"):
        fields[key] = fields[key][:2]
    if game.kind == "2000" and game.english:
        fields.update(level_up="%S reached %V%U.", skill_learned="%S learned %O.", attacking="%S attacks!", use_item="%S uses %O.",
                      dodge="%O dodges!", actor_damaged="%S takes %V %U!", enemy_damaged="%S takes %V %U!",
                      actor_hp_absorbed="%S loses %V %U!", enemy_hp_absorbed="%S gets %V %U from %O!",
                      hp_recovery="%S gets %V %U!", parameter_increase="%S: %U +%V", parameter_decrease="%S: %U -%V")
    if game.extend(60):
        fields.update(easyrpg_battle2k3_special_combat_back="Ambush!", easyrpg_battle2k3_double_attack="%S twice",
                      easyrpg_battle2k3_defend="%S defends", easyrpg_battle2k3_observe="%S looks", easyrpg_battle2k3_charge="%S charges",
                      easyrpg_battle2k3_selfdestruct="%S bursts", easyrpg_battle2k3_escape="%S runs", easyrpg_battle2k3_skill="%S: %O",
                      easyrpg_battle2k3_item="%S: %O")
    return struct_xml("Terms", {k: Text(v) for k, v in fields.items()})


def test_battlers(game):
    rng = game.rng
    result = []
    for i, actor in enumerate(game.party, 1):
        result.append(struct_xml("TestBattler", {
            "actor_id": actor, "level": rng.between(1, 30), "weapon_id": game.item(WEAPON) if rng.percent(80) else 0,
            "shield_id": game.item(SHIELD, WEAPON) if rng.percent(40) else 0, "armor_id": game.item(ARMOR) if rng.percent(50) else 0,
            "helmet_id": game.item(HELMET) if rng.percent(40) else 0,
            "accessory_id": game.item(ACCESSORY) if rng.percent(40) else 0}, i))
    return "".join(result)


def system_xml(game):
    rng = game.rng
    fields = {
        "ldb_id": 2003 if game.is_2k3 else 2000, "boat_name": Text("chara0"), "ship_name": Text("chara0"), "airship_name": Text("chara0"),
        "system_name": Text("sys0"), "system2_name": Text("sys2b"), "title_name": Text("back1"), "gameover_name": Text("back2"),
        "party": game.party, "transition_out": rng.below(20), "transition_in": rng.below(20),
        "battle_start_fadeout": rng.below(20), "battle_start_fadein": rng.below(20), "battle_end_fadeout": rng.below(20),
        "battle_end_fadein": rng.below(20), "message_stretch": rng.below(2), "font_id": rng.below(2),
        "battletest_background": Text(rng.pick(["back1", "back2"])), "battletest_data": test_battlers(game),
    }
    for name in ("battle_music", "battle_end_music", "gameover_music"):
        fields[name] = music_of(game)
    for name in ("cursor_se", "decision_se", "cancel_se", "buzzer_se", "battle_se", "escape_se", "enemy_attack_se", "enemy_damaged_se",
                 "actor_damaged_se", "dodge_se", "enemy_death_se", "item_se"):
        fields[name] = sound_of(game, 80)
    if game.is_2k3:
        if game.more:
            fields["system2_name"] = Text(rng.weighted([(8, "sys2b"), (1, ""), (1, game.file("sys2b"))]))
        fields.update(show_title=True, menu_commands=[1, 2, 3, 4, 5, 6] if game.menus else [1, 2, 3],
                      show_frame=rng.percent(5), frame_name=Text("frame2"), invert_animations=rng.percent(30), equipment_setting=rng.below(2))
    if game.plain_options:
        fields["easyrpg_battle_options"] = [0]
    if game.extended:
        if rng.percent(60) and not game.plain_options:
            fields["easyrpg_battle_options"] = rng.weighted([
                (4, [0, 1, 2]), (2, [0, 1, 2, 3, 4]), (1, [1]), (1, [0]), (1, [0, 2]), (1, [2, 1, 0]), (1, [0, 4]), (1, [3]), (1, [4, 0])])
        fields.update(
            easyrpg_default_actorai=rng.weighted([(3, -1), (1, 0), (1, 1), (1, 2)]), easyrpg_default_enemyai=rng.weighted([(3, -1), (1, 0), (1, 1)]),
            easyrpg_use_rpg2k_battle_system=game.old_system, easyrpg_battle_use_rpg2ke_strings=game.old_system and rng.percent(50),
            easyrpg_use_rpg2k_battle_commands=game.old_system and rng.percent(50),
            easyrpg_alternative_exp=rng.weighted([(4, 0), (1, 1), (1, 2)]))
        if rng.percent(30):
            fields.update(easyrpg_max_damage=rng.pick([50, 999, 99999]), easyrpg_max_actor_hp=rng.pick([300, 99999]),
                          easyrpg_max_enemy_hp=rng.pick([200, 99999]), easyrpg_max_actor_sp=rng.pick([50, 9999]),
                          easyrpg_max_enemy_sp=rng.pick([50, 9999]), easyrpg_max_stat_battle_value=rng.pick([100, 9999]),
                          easyrpg_max_stat_base_value=rng.pick([100, 999]), easyrpg_max_level=rng.pick([10, 99]),
                          easyrpg_max_exp=rng.pick([5000, 9999999]), easyrpg_max_item_count=rng.pick([3, 99]))
    return struct_xml("System", fields)


def battlecommands_xml(game):
    rng = game.rng
    commands = "".join(struct_xml("BattleCommand", {"name": Text(name), "type": kind}, i) for i, (name, kind) in enumerate(COMMANDS, 1))
    fields = {
        "placement": game.placement, "row": rng.below(2), "battle_type": game.layout, "commands": commands,
        "death_handler": rng.percent(50), "death_event": DEATH_EVENT, "window_size": int(game.small_window),
        "transparency": rng.below(2), "death_teleport": rng.percent(50), "death_teleport_id": 1, "death_teleport_x": rng.below(WIDTH),
        "death_teleport_y": rng.below(HEIGHT), "death_teleport_face": rng.below(5),
    }
    if game.extended:
        fields.update(easyrpg_default_atb_mode=rng.weighted([(2, -1), (1, 0), (1, 1)]),
                      easyrpg_enable_battle_row_command=rng.percent(75), easyrpg_sequential_order=rng.percent(20),
                      easyrpg_disable_row_feature=rng.percent(10),
                      easyrpg_fixed_actor_facing_direction=rng.weighted([(5, 0), (1, 1), (1, 3)]),
                      easyrpg_fixed_enemy_facing_direction=rng.weighted([(5, 0), (1, 1), (1, 3)]))
    return struct_xml("BattleCommands", fields)


def chipset_xml(game):
    # The first six tiles of the lower block have the terrains
    terrains = [1] * 162
    terrains[18:18 + TERRAINS] = range(1, TERRAINS + 1)
    return struct_xml("Chipset", {"name": Text("c"), "chipset_name": Text("chip0"), "terrain_data": terrains,
                                  "passable_data_lower": [15] * 162, "passable_data_upper": [31] * 144}, 1)


def database_xml(game):
    fields = {
        "actors": rows(game, actor_xml, ACTORS), "skills": rows(game, skill_xml, SKILLS), "items": rows(game, item_xml, ITEMS),
        "enemies": rows(game, enemy_xml, ENEMIES), "troops": rows(game, troop_xml, TROOPS), "terrains": rows(game, terrain_xml, TERRAINS),
        "attributes": rows(game, attribute_xml, ATTRIBUTES), "states": rows(game, state_xml, STATES),
        "animations": rows(game, animation_xml, ANIMATIONS), "chipsets": chipset_xml(game), "terms": terms_xml(game),
        "system": system_xml(game),
        "switches": "".join(struct_xml("Switch", {"name": Text("")}, i) for i in range(1, SWITCHES + 1)),
    }
    fields["commonevents"] = rows(game, common_event_xml, COMMON)
    fields["version"] = 1 if game.kind == "2000" and game.english else 0
    if game.is_2k3:
        fields["battlecommands"] = battlecommands_xml(game)
        fields["classes"] = rows(game, class_xml, CLASSES)
        fields["battleranimations"] = rows(game, battler_animation_xml, BATTLER_ANIMATIONS)
    fields["variables"] = "".join(struct_xml("Variable", {"name": Text("")}, i) for i in range(1, VARIABLES + game.counters + 1))
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LDB>\n' + struct_xml("Database", fields) + "</LDB>\n"


# ---------------------------------------------------------------- the map


def encounter(script, game, result):
    """A battle that an event starts, with what follows it"""
    rng = script.rng
    troop = rng.between(1, TROOPS)
    background = rng.weighted([(4, 0), (2, 1), (2, 2)])
    escape = rng.weighted([(2, 0), (2, 1), (4, 2)])
    defeat = rng.weighted([(2, 0), (5, 1)])
    troop = game.known(troop, TROOPS)
    values = [0, troop, background, escape, defeat, int(rng.percent(20))]
    if rng.percent(8):
        variable = game.variable()
        script.add(10220, 0, variable, variable, 0, 0, troop, 0)
        values[:2] = [1, variable]
    if game.is_2k3:
        condition = rng.weighted([(4, 0), (1, 1), (1, 2), (1, 3), (1, 4)])
    else:
        condition = 0
    # RPG Maker 2000 has only six, but the original reads the terrain behind them
    values += [condition, rng.below(3), game.known(rng.between(1, TERRAINS), TERRAINS), 0]
    script.add(10710, *values, string=rng.pick(["back1", "back2"]))

    def mark(which):
        variable = result + which
        script.add(10220, 0, variable, variable, 1, 0, 1, 0)
        script.some(0, 2, plain=True)

    if escape == 2 or defeat == 1:
        script.add(20710)
        script.block(lambda: mark(0))
        if escape == 2:
            script.add(20711)
            script.block(lambda: mark(1))
        if defeat == 1:
            script.add(20712)

            def lost():
                mark(2)
                script.add(10490, 0, 0)  # a monster may be met on the way

            script.block(lost)
        script.add(20713)
    # What the battle has left behind
    script.add(10220, 0, result + 3, result + 3, 1, 7, rng.pick([4, 5, 6, 7]), 0)


def battle_script(game, count, result):
    rng = game.rng
    script = Script(game)
    script.on_map = True
    for i in range(count):
        if rng.percent(60):
            script.some(1, 4, plain=True)
        if game.more and rng.percent(25):
            script.add(10480, 1, rng.pick(game.party), 0, game.state(0))
        # A battle that starts with a dead party crashes the original in 2003
        script.add(10490, 0, 0)
        if rng.percent(6):
            script.add(10460, 0, 0, 1, 0, 9999, 0)  # all with 1 HP, to lose
        if i and rng.percent(70):
            script.add(10320, 0, 0, game.item(MEDICINE, SPECIAL, SWITCH), 0, rng.between(1, 9))
        encounter(script, game, result)
        if game.menus and rng.percent(70):
            pause(script)
    return script


def pause(script):
    """Between two battles: the menu, a saved game, or a while to walk or to press the button for the menu"""
    rng = script.rng
    kind = rng.weighted([(4, "menu"), (3, "save"), (3, "wait"), (1, "load")])
    if kind == "menu":
        script.add(11950)
    elif kind == "save" or kind == "load":
        script.add(11910)
        if kind == "load" and script.game.kind == "2003e":
            script.add(5001)
    script.add(11410, rng.between(1, 10))


def stock(game):
    """Before the first battle: items, levels and the mode of the battle"""
    rng = game.rng
    script = Script(game)
    # Equipment among them: in 2003 some of it can be used in battle
    for kind, count in ((MEDICINE, 5), (SPECIAL, 5), (SWITCH, 2), (WEAPON, 3), (SHIELD, 1), (ARMOR, 1), (HELMET, 1), (ACCESSORY, 1),
                        (NORMAL, 1)):
        for _ in range(count):
            script.add(10320, 0, 0, game.item(kind), 0, rng.between(1, 20))
    if game.more:
        for number, kind in enumerate(ITEM_TYPES, 1):
            if rng.percent(90 if kind in (MEDICINE, SPECIAL, SWITCH) else 10 if kind == NORMAL else 25):
                script.add(10320, 0, 0, number, 0, rng.weighted([(4, rng.between(1, 9)), (1, 99)]))
        for actor in game.party:
            for _ in range(rng.below(12)):
                script.add(10440, 1, actor, 0, 0, game.skill())
        for _ in range(2 if game.menus else 0):
            script.targets()
    script.add(10310, 0, 0, rng.between(0, 5000))
    if rng.percent(50):
        script.add(10420, 0, 0, 0, 0, rng.between(1, 12), 0)
    if game.is_2k3 and rng.percent(45):
        script.add(5003)  # active instead of waiting battles
    if rng.percent(20):
        script.add(11930, 0)
    return script


def page_xml(number, script, trigger=0, switch=0, layer=1, character="chara0"):
    flags_ = dict.fromkeys(("switch_a", "switch_b", "variable", "item", "actor", "timer", "timer2"), False)
    flags_["switch_a"] = bool(switch)
    condition = struct_xml("EventPageCondition", {"flags": struct_xml("EventPageCondition_Flags", flags_), "switch_a_id": switch or 1})
    return struct_xml("EventPage", {"condition": condition, "character_name": Text(character), "character_index": 1, "trigger": trigger,
                                    "layer": layer, "move_type": 0, "event_commands": script}, number)


# Two beside the start, so that the walk can leave on the two other sides
EVENT_PLACES = [(10, 6), (9, 7), (13, 7), (10, 10), (4, 3), (15, 3), (4, 11), (15, 11)]


def map_xml(game):
    rng = game.rng
    lower = [5000 + rng.below(TERRAINS) for _ in range(WIDTH * HEIGHT)]
    events = []
    # Starts by itself and ends after its battles
    done = 1
    script = stock(game)
    if game.wanders:
        if rng.percent(50):
            script.add(10460, 0, 0, 1, 0, 9999, 0)  # all with 1 HP, to lose
    else:
        script.out += battle_script(game, rng.between(1, 5), RESULTS).out
    script.add(10210, 0, done, done, 0)
    empty = Script(game)
    events.append(struct_xml("Event", {"name": Text("auto"), "x": 1, "y": 1, "pages": page_xml(1, script.xml(), trigger=3, layer=0, character="")
                                       + page_xml(2, empty.xml(), switch=done, layer=0, character="")}, 1))
    for number, (x, y) in enumerate(EVENT_PLACES, 2):
        if number > 3 and rng.percent(50) or number <= 3 and game.wanders:
            continue
        event = battle_script(game, rng.weighted([(3, 1), (1, 2)]), RESULTS + 4)
        events.append(struct_xml("Event", {"name": Text("battle"), "x": x, "y": y, "pages": page_xml(1, event.xml())}, number))
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMU>\n' + struct_xml("Map", {
        "chipset_id": 1, "width": WIDTH, "height": HEIGHT, "lower_layer": lower, "upper_layer": [10000] * (WIDTH * HEIGHT),
        "events": "".join(events)}) + "</LMU>\n"


def tree_xml(game):
    rng = game.rng
    encounters = "".join(struct_xml("Encounter", {"troop_id": rng.between(1, TROOPS)}, i + 1) for i in range(rng.between(1, 4)))
    root = struct_xml("MapInfo", {"name": Text("Game"), "type": 0}).replace("<MapInfo>", '<MapInfo id="0000">')
    info = struct_xml("MapInfo", {
        "name": Text("m"), "parent_map": 0, "indentation": 1, "type": 1, "background_type": rng.weighted([(2, 1), (1, 2), (1, 0)]),
        "background_name": Text("back2"), "encounter_steps": rng.between(1, 3) if game.wanders else rng.weighted([(3, rng.between(1, 4)), (2, rng.between(5, 15)), (1, 0)]),
        "encounters": encounters, "save": 1}, 1)
    start = {"party_map_id": 1, "party_x": START[0], "party_y": START[1]}
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMT>\n' + struct_xml("TreeMap", {
        "maps": root + info, "tree_order": [0, 1], "active_node": 1, "start": struct_xml("Start", start)}) + "</LMT>\n"


# ---------------------------------------------------------------- pictures and sounds


def pictures(game):
    """{folder/name: (ending, bytes)}"""
    rng = game.random("battle pictures")
    # What the engine takes without a warning; the second one is sometimes of another size
    backdrop = (320, 240 if game.is_2k3 else 160)
    wanted = [("Title/back1", "title", 320, 240), ("GameOver/back2", "title", 320, 240), ("CharSet/chara0", "charset", *CHARSET_SIZE), ("ChipSet/chip0", "chipset", 480, 256), ("System/sys0", "system", 160, 80),
              ("System/sys1", "system", 160, 80), ("Backdrop/back1", "panorama", *backdrop),
              ("Backdrop/back2", "panorama", *(rng.pick([(64, 64), (480, 272)]) if rng.percent(10) else backdrop)),
              ("FaceSet/face0", "faceset", 192, 192), ("Picture/pic0", "picture", 96, 80), ("Picture/pic1", "picture", 33, 57),
              ("Battle/effect0", "battle", 480, 192), ("Battle/effect1", "battle", 480, 96)]
    wanted += [(f"Monster/mon{i}", "picture", w, h) for i, (w, h) in enumerate(
        [(rng.between(16, 64), rng.between(16, 64)), (rng.between(48, 96), rng.between(48, 128)), (32, 32),
         rng.pick([(160, 120), (64, 96)]), rng.pick([(320, 240), (80, 80), (1, 1)])])]
    if game.is_2k3:
        wanted += [("System2/sys2b", "system2", 80, 96), ("Frame/frame1", "frame", 320, 240), ("Frame/frame2", "frame", 320, 240),
                   ("Battle2/large", "battle", 640, 640), ("BattleCharSet/battler0", "charset", *BATTLECHARSET_SIZE),
                   ("BattleCharSet/battler1", "charset", *BATTLECHARSET_SIZE), ("BattleWeapon/weapon1", "charset", *BATTLEWEAPON_SIZE)]
    if game.more:
        # Of other sizes than the editor takes
        sizes = {"Monster/mon1": [(320, 240), (200, 40), (8, 200)], "Backdrop/back2": [(320, 240), (320, 160), (640, 480)],
                 "Battle/effect0": [(480, 480), (480, 96)], "Frame/frame2": [(320, 240), (160, 120), (640, 240)],
                 "Battle2/large": [(640, 640), (640, 128)]}
        wanted = [(path, what, *(rng.pick(sizes[path]) if path in sizes and rng.percent(50) else (w, h))) for path, what, w, h in wanted]
    result = {}
    for path, what, width, height in wanted:
        form = rng.weighted([(12, "png8"), (2, "xyz"), (2, "bmp8")])
        result[path] = draw.image(what, width, height, rng.below(3), form)
    return result


def wav(pitch, frames):
    rate = 22050
    data = bytes(128 + (64 if (i * pitch // rate) % 2 else -64) for i in range(frames))
    return sound_cases.riff(sound_cases.fmt_chunk(1, 1, rate, 1, 8), sound_cases.chunk(b"data", data))


SOUNDS = {"Sound/snd0": wav(880, 1500), "Sound/snd1": wav(220, 4000), "Sound/snd2": wav(1500, 800), "Music/mus0": wav(440, 11000)}
MORE_SOUNDS = {"Music/mus1": wav(330, 30000)}


# ---------------------------------------------------------------- walks


def keys(game, last):
    """{frame: buttons}. Mostly the decision button, so that battles go on to their end."""
    rng = game.random("battle keys")
    presses = {} if game.battle_test else {5: ["DECISION"]}  # ends the logo, the frame counter restarts with the game
    frame = 12
    decision = rng.weighted([(2, 50), (3, 65), (2, 80)])
    walking = 0  # frames of the walk on the map that are left
    while frame < last - 2:
        hold = 1
        if walking > 0:
            button, hold = rng.pick(scenarios.DIRECTIONS), rng.between(8, 40)
            if rng.percent(30):
                button, hold = "DECISION", 1
            walking -= hold
        elif rng.percent(decision):
            button = "DECISION"
        else:
            button = rng.weighted([(7, "DOWN"), (4, "UP"), (4, "RIGHT"), (3, "LEFT"), (4, "CANCEL"), (1, "SHIFT")])
        if rng.percent(3):
            hold = rng.between(10, 60)
        for i in range(hold):
            if frame + i < last:
                presses.setdefault(frame + i, []).append(button)
        frame += hold + rng.weighted([(2, 1), (5, rng.between(2, 6)), (3, rng.between(7, 20))])
        if not game.battle_test and walking <= 0 and rng.percent(15 if game.wanders else 2):
            walking = rng.between(50, 250)
    return presses


MOVES = ["DOWN"] * 5 + ["UP"] * 2 + ["RIGHT"] * 2 + ["LEFT", "PAGE_DOWN", "PAGE_UP", "SCROLL_DOWN", "SCROLL_UP"]


def choices(game, rng):
    """Buttons that make a whole choice: commands with what they need, or a way through the menu. A number
    is so many frames without one."""
    kinds = [COMMANDS[number - 1][1] for number in game.order or [1, 2, 4, 5]] if game.is_2k3 else [ATTACK, SKILL, DEFENSE, ITEM]

    def some_moves(highest):
        return [rng.pick(MOVES) for _ in range(rng.below(highest + 1))]

    def fight():
        command = rng.weighted([(2, "any"), (5, SKILL), (6, ITEM), (2, DEFENSE), (2, ATTACK), (15 if game.rows else 2, "last")])
        places = [i for i, kind in enumerate(kinds) if kind == command or (command, kind) == (SKILL, SUBSKILL)]
        moves = ["UP"] if command == "last" else ["DOWN"] * (rng.pick(places) if places else rng.below(7))
        # The first items are weapons that nobody can use
        pages = ["PAGE_DOWN"] * rng.below(9) if command == ITEM else []
        return [*moves, "DECISION", *pages, *some_moves(3), "DECISION", *some_moves(2), "DECISION"]

    def turn():
        """One for everybody, from the first window on"""
        buttons = ["CANCEL"] * rng.below(3) + ["DECISION"]
        for _ in game.party:
            buttons += [rng.between(1, 60) if game.is_2k3 else 8, *fight()]
        return buttons

    place = rng.below(6)
    menu = ["CANCEL", *["DOWN"] * place, "DECISION", *["PAGE_DOWN"] * (0 if place else rng.below(9)), *some_moves(3), "DECISION",
            *some_moves(3), "DECISION", "DECISION"]
    return rng.weighted([
        (8, turn()), (6, fight()), (4, ["DECISION"] * rng.between(1, 4)), (1, ["CANCEL"] * rng.between(1, 4)), (1, some_moves(3)),
        (4 if game.menus else 0, menu + ["CANCEL"] * rng.between(1, 4)), (1, ["CANCEL", "DOWN", "DOWN", "DECISION"]), (1, ["SHIFT"]),
        # Without a look around, for the same reason
        (0 if game.battle_test else rng.percent(30), ["SETTINGS_MENU", *[60, "CANCEL"] * 3])])


def more_keys(game, last):
    """{frame: buttons} for the games of --more"""
    rng = game.random("battle keys")
    presses = {} if game.battle_test else {5: ["DECISION"]}
    frame = 12
    pace = rng.pick([(2, 5), (4, 9), (9, 14)])  # some windows move before they take a button
    while frame < last - 2:
        if not game.battle_test and rng.percent(30 if game.wanders else 6):
            for _ in range(rng.between(1, 4)):
                button, hold = rng.pick(scenarios.DIRECTIONS), rng.between(8, 40)
                presses.update({frame + i: [button] for i in range(hold)})
                frame += hold
        for button in choices(game, rng):
            if isinstance(button, int):
                frame += button
            else:
                presses[frame] = [button]
                frame += rng.between(*pace)
        if rng.percent(4):
            presses.update({frame + i: ["DECISION"] for i in range(rng.between(10, 80))})
        frame += rng.weighted([(4, rng.between(3, 12)), (4, rng.between(12, 40)), (1, rng.between(40, 150))])
    if game.titled and rng.percent(20):
        presses[last - rng.between(100, 400)] = ["RESET"]
    return {frame: buttons for frame, buttons in presses.items() if frame < last}


def case_of(number, more=False):
    """The walk on game `number`, as scenarios.run_all takes it"""
    game = Game(number, more)
    folder = game.folder
    rng = game.random("battle walk")
    last = rng.weighted([(1, 1200), (1, 1500), (2, 1800), (3, 2400)])
    if more:
        last = rng.pick([2400, 3000, 3600])
    if game.battle_test:
        troop = rng.between(1, TROOPS)
        # formation, condition, terrain
        args = ["--battle-test", str(troop), str(rng.below(3)), str(rng.weighted([(4, 0), (1, 1), (1, 2), (1, 3), (1, 4)])),
                str(rng.between(1, TERRAINS))]
    else:
        args = [] if game.titled else ["--new-game"]
    log = scenarios.input_log((more_keys if more else keys)(game, last), last, False)
    if game.titled:
        # The frame counter starts again with the game, so these presses come before all others
        log = log.replace("F 5,DECISION\n", "F 5,DECISION\nF 130,DECISION\n", 1)
    return {"name": f"{folder}-{'test' if game.battle_test else 'map'}", "game": folder, "folder": folder, "encoding": game.encoding,
            "seed": str(1 + rng.below(1000)),
            # After a game over the walk starts again, which is of no use for long
            "args": [*args, "--no-patch", "--language", "none", "--max-frames", str(last + 800)], "timeout": 120, "log": log}


def numbers_of(options):
    """The numbers of the games that the options ask for"""
    result = []
    number = options.first
    while len(result) < options.count:
        if options.kind in (None, KINDS[number % len(KINDS)]):
            result.append(number)
        number += 1
    return result


# ---------------------------------------------------------------- program


def generator():
    """What the games are made with, so that older ones are made again"""
    sources = (__file__, base.__file__, draw.__file__, scenarios.__file__, sound_cases.__file__)
    return f"{zlib.crc32(b''.join(Path(source).read_bytes() for source in sources)):08x}"


def make_game(number, more, out, lcf2xml):
    game = Game(number, more)
    folder = game.folder
    root = Path(out) / folder
    stamp = root / "generator.txt"  # written last
    if stamp.exists() and stamp.read_text() == generator():
        return
    shutil.rmtree(root, ignore_errors=True)
    root.mkdir(parents=True)
    files = {"Map0001.emu": map_xml(game), "RPG_RT.emt": tree_xml(game)}
    files["RPG_RT.edb"] = database_xml(game)
    with tempfile.TemporaryDirectory() as temporary:
        paths = []
        for name, text in files.items():
            path = Path(temporary) / name
            path.write_text(text, encoding="utf-8")
            paths.append(str(path))
        done = subprocess.run([lcf2xml, "--2k3" if game.is_2k3 else "--2k", "--encoding", game.encoding, *paths],
                              cwd=root, capture_output=True, text=True)
        if done.returncode or len(list(root.iterdir())) != len(files):
            raise SystemExit(f"{folder}: {done.stdout}{done.stderr}")
    if game.kind == "2003e":
        (root / "ultimate_rt_eb.dll").write_bytes(b"")  # how the engine knows this version
    for path, (ending, data) in pictures(game).items():
        target = root / f"{path}.{ending}"
        target.parent.mkdir(exist_ok=True)
        target.write_bytes(data)
    for path, data in {**SOUNDS, **(MORE_SOUNDS if more else {})}.items():
        target = root / f"{path}.wav"
        target.parent.mkdir(exist_ok=True)
        target.write_bytes(data)
    size = b"" if game.screen == (320, 240) else b"WinW=%d\r\nWinH=%d\r\n" % game.screen
    (root / "RPG_RT.ini").write_bytes(b"[RPG_RT]\r\nGameTitle=Battles\r\nMapEditMode=2\r\nMapEditZoom=0\r\nFullPackageFlag=1\r\n" + size)
    stamp.write_text(generator())


def make(options, numbers):
    lcf2xml = options.lcf2xml or os.environ.get("LCF2XML")
    if not lcf2xml or not Path(lcf2xml).exists():
        raise SystemExit("where is lcf2xml? --lcf2xml PROGRAM tells it")
    Path(options.games).mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ProcessPoolExecutor(options.jobs) as pool:
        count = len(numbers)
        list(pool.map(make_game, numbers, [options.more] * count, [options.games] * count, [os.path.abspath(lcf2xml)] * count, chunksize=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("run", "make"):
        sub = commands.add_parser(name)
        sub.add_argument("--count", type=int, default=200)
        sub.add_argument("--first", type=int, default=0, help="number of the first game")
        sub.add_argument("--kind", choices=sorted(set(KINDS)))
        sub.add_argument("--more", action="store_true", help="other games with what the usual ones do not have")
        sub.add_argument("--lcf2xml")
        sub.add_argument("--games", required=name == "make", help="folder of the games")
        if name == "run":
            sub.add_argument("--engine", required=True)
            sub.add_argument("--out", required=True)
            sub.add_argument("--sound", action="store_true", help="compare the sound as well")
            scenarios.run_options(sub)
        else:
            sub.add_argument("--jobs", type=int, default=4)
    sub = commands.add_parser("compare")
    sub.add_argument("a")
    sub.add_argument("b")
    sub.add_argument("--show", type=int, default=20)
    sub.add_argument("--common", action="store_true")
    options = parser.parse_args()
    if options.command == "compare":
        return scenarios.compare(options)
    numbers = numbers_of(options)
    if options.command == "make":
        make(options, numbers)
        return 0
    options.games = options.games or str(Path(options.out).resolve()) + ".games"
    cases = [case_of(number, options.more) for number in numbers]
    number, parts = options.part
    wanted = {case["name"] for case in [c for c in cases if options.only in c["name"]][number::parts]}
    make(options, [n for n, case in zip(numbers, cases) if case["name"] in wanted])
    layers = "state,pixels,sound" if options.sound else "state,pixels"
    options.extra = ["--layers", layers, "--state-every", "1", *(["--audio"] if options.sound else []), *options.extra]
    Path(options.out).mkdir(parents=True, exist_ok=True)
    return scenarios.run_all(cases, options)


if __name__ == "__main__":
    sys.exit(main())
