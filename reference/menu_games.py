#!/usr/bin/env python3
"""Small random games for comparing menus, shops, name input and saved games with the original one.

The games of random_maps.py and draw_maps.py switch the menu off. These have a database for the
menu scenes (actors, classes, items, skills, states, terms of their own, western, Japanese, Korean,
Chinese and Russian text) and events that open shops, inns, the name input, the menu, saving and
loading, change the party, and go on after a loaded game. No walk gets into a battle.

  menu_games.py make    --lcf2xml PROGRAM --engine HEADLESS --out GAMES [--games 172] [--first 0] [--jobs N]
  menu_games.py run     --games GAMES --engine HEADLESS --out DIR [--only TEXT] [--part 1/3] [--jobs N]
                        -- --layers state,pixels --state-every 1
  menu_games.py resume  --games GAMES --saves DIR --engine HEADLESS --out DIR2 [--only TEXT] [--part 1/3]
                        [--jobs N] [--saved-by HEADLESS2] -- --layers state,pixels --state-every 1
  menu_games.py longer  --games GAMES_OF_random_maps.py --engine HEADLESS --out DIR [--jobs N]
                        -- --layers state,pixels --state-every 1
  scenarios.py compare  DIR_A DIR_B

`longer` plays the walks of random_maps.py or draw_maps.py that end where a menu or a game over opens
(scenario_ends.json) without this end, under names that end in -on.

`make` needs the original (built from reference/host): walker.py plays every walk once to
choose the buttons. GAMES/cases.json holds them. Saved games are part of what is compared.

`resume` continues the saved games that a run has left in its folder DIR: every saved file is
loaded with --load-game-id from a copy of the folder, and a few buttons follow. To check that each
program reads what the other one wrote: `run` with the port into P, `resume --saves P` once with
the original and once with the port, and compare the two folders. The other way round the same
with a run of the original.
"""

import argparse
import concurrent.futures
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import draw_maps as draw
import random_maps as base
import scenarios
import walker
from random_maps import Random, Text, struct_xml

KINDS = ["2k3e", "2k3", "2k", "2k3e", "2k", "2k3"]
ENCODINGS = ["1252", "932", "949", "936", "1252", "950", "1251"]
RUSSIAN = 160  # games from this number on
# Games from here on: attributes that turn healing into harm, and accessories that are used like items
ABSORBING = 168
SCREENS = {5: (416, 240), 11: (480, 272)}  # by the number of the game, modulo 16
ACTORS, CLASSES, SKILLS, ITEMS, STATES, ATTRIBUTES, ANIMATIONS = 8, 4, 24, 44, 10, 6, 4
SWITCHES, VARIABLES = 30, 30  # events use the switches 2-27 and variables 1-24, the rest has a purpose
MAPS, WIDTH, HEIGHT = 7, 20, 15
START = (10, 11)
ALL_DIRECTIONS_OPEN = 15
WALKS = 2  # per game
WALK_FRAMES = 2000  # a walk ends with the episode that goes over this
MAX_FRAMES = 30000
# Item types (lcf)
NORMAL, WEAPON, SHIELD, ARMOR, HELMET, ACCESSORY, MEDICINE, BOOK, SEED, SPECIAL, SWITCH = range(11)
# The first items have these types, the others any
FIXED_ITEMS = [WEAPON] * 3 + [SHIELD] * 2 + [ARMOR] * 2 + [HELMET] * 2 + [ACCESSORY] * 2 + [MEDICINE] * 7 + [BOOK] * 3 + \
    [SEED] * 2 + [SPECIAL] * 7 + [SWITCH] * 3 + [NORMAL]
# Skill types: 0 normal, 1 teleport, 2 escape, 3 switch, 4 and more are menus of their own in battles
FIXED_SKILLS = [0] * 8 + [1, 2, 3, 3, 4, 5]
ABSORBING_ITEMS = {FIXED_ITEMS.index(ACCESSORY) + 1: 3, FIXED_ITEMS.index(ACCESSORY) + 2: 1}  # item: skill (one actor, all)
# Special item: its skill, for teleport, escape, a switch and one for the whole party
FIELD_SKILLS = {FIXED_ITEMS.index(SPECIAL) + 1 + i: skill for i, skill in
                enumerate([*(FIXED_SKILLS.index(kind) + 1 for kind in (1, 2, 3)), 1])}
# The first skills: for the whole party, the user, one of the party
FIXED_SCOPES = {1: 4, 2: 2, 3: 3}

# Fields of the terms that the menu scenes draw, with the English word
TERMS = {
    "gold": "G", "command_item": "Item", "command_skill": "Skill", "menu_equipment": "Equip", "menu_save": "Save", "menu_quit": "Quit",
    "status": "Status", "row": "Row", "order": "Order", "wait_on": "Wait", "wait_off": "Active", "new_game": "New Game", "load_game": "Continue",
    "exit_game": "Exit", "level": "Level", "health_points": "HP", "spirit_points": "MP", "normal_status": "Normal", "exp_short": "EXP",
    "lvl_short": "Lv", "hp_short": "HP", "sp_short": "MP", "sp_cost": "MP cost", "attack": "Attack", "defense": "Defense", "spirit": "Mind",
    "agility": "Speed", "weapon": "Weapon", "shield": "Shield", "armor": "Armor", "helmet": "Helmet", "accessory": "Other",
    "save_game_message": "Save where?", "load_game_message": "Load which?", "file": "File", "exit_game_message": "Really stop?",
    "yes": "Yes", "no": "No", "possessed_items": "Owned", "equipped_items": "Equipped",
    **{f"shop_{name}{i}": f"{name} {i}" for i in (1, 2, 3) for name in
       ("greeting", "regreeting", "buy", "sell", "leave", "buy_select", "buy_number", "purchased", "sell_select", "sell_number", "sold")},
    **{f"inn_{inn}_{name}": f"{name} {inn}" for inn in "ab" for name in
       ("greeting_1", "greeting_2", "greeting_3", "accept", "cancel")},
}


class Game:
    """What all parts of one game share. It has what random_maps.Script asks of a game."""

    def __init__(self, number):
        self.number = number
        rng = self.rng = Random("menus", number)
        self.kind = KINDS[number % len(KINDS)]
        self.is_2k3 = self.kind.startswith("2k3")
        # The last games are Russian: the turns below leave out the last encoding of the list
        self.absorbing = number >= ABSORBING
        self.encoding = "1251" if RUSSIAN <= number < ABSORBING else ENCODINGS[(number + number // len(KINDS)) % len(ENCODINGS)]
        self.screen = SCREENS.get(number % 16, (320, 240))
        self.counters = 0
        self.max_level = 99 if self.is_2k3 else 50
        self.big = rng.percent(20)  # four digit numbers
        self.class_equipment = self.is_2k3 and rng.percent(35)
        self.item_types = FIXED_ITEMS + [rng.below(11) for _ in range(ITEMS - len(FIXED_ITEMS))]
        self.skill_types = FIXED_SKILLS + [rng.weighted([(6, 0), (1, 3), (1, 1), (1, 2), (2, 4)]) for _ in range(SKILLS - len(FIXED_SKILLS))]
        size = rng.weighted([(2, 1), (3, 2), (2, 3), (5, 4), (1, 0)])
        order = list(range(1, ACTORS + 1))
        for i in range(len(order) - 1, 0, -1):
            j = rng.below(i + 1)
            order[i], order[j] = order[j], order[i]
        self.party = order[:size]
        self.without_title = self.kind == "2k3e" and rng.percent(6)  # the game starts again instead of the title screen

    # ------------------------------------------------ words

    def words(self, low=1, high=3):
        return " ".join(self.rng.pick(draw.WORDS[self.encoding]) for _ in range(self.rng.between(low, high)))

    def name(self, long=8):
        """Mostly short, sometimes too long for its place"""
        rng = self.rng
        return Text(self.words(3, 7) if rng.percent(long) else self.words(1, 2) if rng.percent(92) else "")

    def message(self):
        rng = self.rng
        out = [self.words()]
        if rng.percent(30):
            out.append(rng.pick([f" \\n[{rng.between(1, ACTORS)}]", f" \\v[{self.variable()}]", " \\$", f" \\c[{rng.below(20)}]" + self.words(),
                                 " $" + chr(65 + rng.below(26)), " \\n[0]"]))
        return "".join(out)

    def switch(self):
        return self.rng.between(2, 27)

    def variable(self):
        return self.rng.between(1, 24)

    def actor(self):
        rng = self.rng
        return rng.pick(self.party) if self.party and rng.percent(55) else rng.between(1, ACTORS)

    def item(self, *types):
        ids = [i + 1 for i, t in enumerate(self.item_types) if not types or t in types]
        return self.rng.pick(ids)


# ---------------------------------------------------------------- database


def parameters(game, levels):
    rng = game.rng
    fields = {}
    limit = 9999 if game.is_2k3 else 999
    for name, start, step in (("maxhp", 80, 12), ("maxsp", 25, 7), ("attack", 20, 3), ("defense", 15, 3), ("spirit", 12, 3), ("agility", 10, 3)):
        first = start + rng.below(start)
        growth = 1 + rng.below(step)
        if game.big:
            first, growth = first * rng.between(3, 12), growth * rng.between(2, 9)
        fields[name] = [min(limit if name.startswith("max") else 999, first + growth * i) for i in range(levels)]
    return struct_xml("Parameters", fields)


def learnings(game):
    rng = game.rng
    count = rng.weighted([(1, 0), (6, rng.between(1, 8)), (3, rng.between(9, SKILLS))])
    return "".join(struct_xml("Learning", {"level": rng.weighted([(4, 1), (3, rng.between(2, 20)), (1, rng.between(21, 99))]),
                                           "skill_id": rng.between(1, SKILLS)}, i + 1) for i in range(count))


def equipment(game):
    rng = game.rng
    fields = {}
    for key, kind, chance in (("weapon_id", WEAPON, 65), ("shield_id", SHIELD, 40), ("armor_id", ARMOR, 50), ("helmet_id", HELMET, 40),
                              ("accessory_id", ACCESSORY, 35)):
        fields[key] = game.item(kind) if rng.percent(chance) else 0
    return struct_xml("Equipment", fields)


def actor_xml(game, number):
    rng = game.rng
    final = rng.weighted([(4, game.max_level), (2, 50), (1, rng.between(5, 20))])
    level = min(final, rng.weighted([(6, rng.between(1, 12)), (2, rng.between(13, 49)), (1, game.max_level), (1, final - 1)]))
    two_weapon = rng.percent(25)
    fields = {
        "name": game.name(15), "title": game.name(15), "character_name": Text(f"chara{rng.below(3)}"), "character_index": rng.below(8),
        "transparent": rng.percent(5), "initial_level": max(1, level), "final_level": max(1, final),
        "face_name": Text(rng.weighted([(5, "face0"), (4, "face1"), (1, "")])), "face_index": rng.below(16),
        "two_weapon": two_weapon, "lock_equipment": rng.percent(10), "auto_battle": rng.percent(10), "super_guard": rng.percent(10),
        "parameters": parameters(game, game.max_level), "exp_base": rng.between(10, 300), "exp_inflation": rng.between(1, 60),
        "exp_correction": rng.between(0, 40), "initial_equipment": equipment(game), "skills": learnings(game),
    }
    if game.is_2k3:
        fields.update(class_id=rng.weighted([(3, 0), (4, rng.between(1, CLASSES))]), battler_animation=1,
                      battle_commands=[1, rng.between(2, 4), 3, 0, -1, -1, -1])
    if rng.percent(40):
        fields.update(state_ranks=base.ranks(rng, STATES), attribute_ranks=base.ranks(rng, ATTRIBUTES))
    return struct_xml("Actor", fields, number)


def class_xml(game, number):
    rng = game.rng
    return struct_xml("Class", {
        "name": game.name(15), "two_weapon": rng.percent(30), "lock_equipment": rng.percent(12), "parameters": parameters(game, 99),
        "exp_base": rng.between(10, 300), "exp_inflation": rng.between(1, 50), "exp_correction": rng.between(0, 30), "battler_animation": 1,
        "skills": learnings(game), "battle_commands": [1, 2, 3, 0, -1, -1, -1]}, number)


def state_bits(game, percent, death=0):
    rng = game.rng
    return [rng.percent(death)] + base.bits(rng, rng.between(0, STATES - 1), percent)


def item_xml(game, number):
    rng = game.rng
    kind = game.item_types[number - 1]
    fields = {
        "name": game.name(10), "description": Text(game.words(0, 9) if rng.percent(85) else ""), "type": kind,
        "price": rng.weighted([(5, rng.between(1, 200)), (2, rng.between(201, 2000)), (2, 0), (1, 1), (1, rng.pick([9999, 99999, 999999]))]),
        "uses": rng.weighted([(6, 1), (2, 0), (2, rng.between(2, 4))]),
    }
    if WEAPON <= kind <= ACCESSORY:
        for name in ("atk_points1", "def_points1", "spi_points1", "agi_points1"):
            fields[name] = rng.weighted([(4, rng.between(1, 60)), (2, -rng.between(1, 30)), (3, 0), (1, rng.pick([500, 999, -999]))])
        fields.update(two_handed=kind == WEAPON and rng.percent(35), cursed=rng.percent(12), sp_cost=rng.below(5),
                      half_sp_cost=rng.percent(20), no_terrain_damage=rng.percent(20))
        if rng.percent(25):  # can be used like an item
            fields.update(use_skill=True, skill_id=rng.between(1, SKILLS))
        fields.update(state_set=[False] + base.bits(rng, STATES - 1, 6), attribute_set=base.bits(rng, ATTRIBUTES), state_chance=rng.between(0, 100),
                      reverse_state_effect=rng.percent(20))
    elif kind == MEDICINE:
        fields.update(entire_party=rng.percent(30), ko_only=rng.percent(12), occasion_field1=rng.percent(25),
                      recover_hp_rate=rng.weighted([(5, 0), (3, rng.between(1, 100))]), recover_hp=rng.weighted([(3, 0), (5, rng.between(1, 500))]),
                      recover_sp_rate=rng.weighted([(6, 0), (2, rng.between(1, 100))]), recover_sp=rng.weighted([(5, 0), (3, rng.between(1, 200))]),
                      state_set=state_bits(game, 25, death=25))
    elif kind == BOOK:
        fields.update(skill_id=rng.between(1, SKILLS))
    elif kind == SEED:
        for name in ("max_hp_points", "max_sp_points", "atk_points2", "def_points2", "spi_points2", "agi_points2"):
            fields[name] = rng.weighted([(4, rng.between(1, 30)), (1, -rng.between(1, 30)), (3, 0), (1, rng.pick([999, 9999, -999]))])
    elif kind == SPECIAL:
        # The first of them have the skills that are not used on the actors
        fields.update(skill_id=FIELD_SKILLS.get(number, rng.between(1, SKILLS)))
    elif kind == SWITCH:
        fields.update(switch_id=game.switch(), occasion_field2=rng.percent(85), occasion_battle=rng.percent(50))
    if rng.percent(30) and number not in FIELD_SKILLS:
        fields["actor_set"] = base.bits(rng, rng.between(1, ACTORS), 65)
    if game.is_2k3 and rng.percent(30):
        fields["class_set"] = base.bits(rng, CLASSES + 1, 65)
    if game.absorbing and number in ABSORBING_ITEMS:
        fields.update(use_skill=True, skill_id=ABSORBING_ITEMS[number], actor_set=[True] * ACTORS)
        if game.is_2k3:
            fields["class_set"] = [True] * (CLASSES + 1)
    return struct_xml("Item", fields, number)


def skill_xml(game, number):
    rng = game.rng
    kind = game.skill_types[number - 1]
    fields = {
        "name": game.name(10), "description": Text(game.words(0, 9) if rng.percent(85) else ""), "type": kind,
        "sp_cost": rng.weighted([(2, 0), (6, rng.between(1, 40)), (2, rng.between(41, 999))]),
    }
    if game.is_2k3 and rng.percent(35):
        fields.update(sp_type=1, sp_percent=rng.weighted([(5, rng.between(1, 50)), (1, 100), (1, 0)]))
    if kind == 3:
        fields.update(switch_id=game.switch(), occasion_field=rng.percent(85), occasion_battle=rng.percent(50))
    elif kind == 0 or kind >= 4:
        fields.update(
            scope=rng.weighted([(1, 0), (1, 1), (2, 2), (5, 3), (3, 4)]), power=rng.weighted([(1, 0), (6, rng.between(1, 300)), (1, 999)]),
            physical_rate=rng.weighted([(5, 0), (3, rng.between(1, 10))]), magical_rate=rng.weighted([(3, 0), (5, rng.between(1, 10))]),
            variance=rng.below(10), hit=rng.between(0, 100), affect_hp=rng.percent(65), affect_sp=rng.percent(25),
            animation_id=rng.weighted([(8, rng.between(1, ANIMATIONS)), (1, 0)]))
        fields["scope"] = FIXED_SCOPES.get(number, fields["scope"])
        if rng.percent(45):
            fields.update(state_effects=state_bits(game, 20, death=25), reverse_state_effect=rng.percent(15))
        if rng.percent(25):
            fields.update(attribute_effects=base.bits(rng, rng.between(1, ATTRIBUTES), 35), affect_attr_defence=rng.percent(50))
        if game.absorbing and number in ABSORBING_ITEMS.values():
            fields.update(attribute_effects=[True] * ATTRIBUTES, affect_attr_defence=False, affect_hp=True, affect_sp=True, power=40)
    return struct_xml("Skill", fields, number)


def state_xml(game, number):
    rng = game.rng
    if number == 1:
        return struct_xml("State", {"name": game.name(0), "type": 1, "color": 5, "priority": 100, "restriction": 1}, 1)
    fields = {
        "name": game.name(10), "type": rng.weighted([(2, 0), (5, 1)]), "color": rng.below(20), "priority": rng.between(0, 99),
        "restriction": rng.weighted([(8, 0), (1, 1), (1, 2), (1, 3)]), "affect_type": rng.below(3), "affect_attack": rng.percent(30),
        "affect_defense": rng.percent(30), "affect_spirit": rng.percent(30), "affect_agility": rng.percent(30), "cursed": rng.percent(15),
        "restrict_skill": rng.percent(20), "restrict_skill_level": rng.below(8), "restrict_magic": rng.percent(20),
        "restrict_magic_level": rng.below(8),
    }
    if rng.percent(25):
        fields.update(hp_change_type=rng.below(3), sp_change_type=rng.below(3), hp_change_map_steps=rng.below(5),
                      hp_change_map_val=rng.below(12), sp_change_map_steps=rng.below(5), sp_change_map_val=rng.below(6))
    return struct_xml("State", fields, number)


def attribute_xml(game, number):
    rng = game.rng
    rates = [rng.pick([200, 150, 100, 50, 0, -100, -200]) if rng.percent(30) else d for d in (200, 150, 100, 50, 0)]
    if game.absorbing:
        rates = [-rate for rate in rates]
    return struct_xml("Attribute", {"name": game.name(0), "type": int(number > 3), **dict(zip(("a_rate", "b_rate", "c_rate", "d_rate", "e_rate"), rates))},
                      number)


def animation_xml(game, number):
    rng = game.rng
    frames = rng.between(2, 8)
    cells = "".join(struct_xml("AnimationFrame", {"cells": struct_xml("AnimationCellData", {
        "cell_id": rng.below(10), "x": rng.between(-40, 40), "y": rng.between(-40, 40)}, 1)}, i + 1) for i in range(frames))
    return struct_xml("Animation", {"name": Text("a"), "animation_name": Text("effect0"), "scope": 0, "position": 1, "frames": cells}, number)


def terms_xml(game):
    rng = game.rng
    plain = game.encoding == "1252"
    fields = {}
    for key, english in TERMS.items():
        chance = rng.below(100)
        if chance < 4:
            value = ""
        elif chance < 10:
            value = game.words(3, 6)  # too long for its place
        elif plain and chance < 80:
            value = english
        else:
            value = game.words(1, 1) if key.startswith(("lvl", "hp", "sp_s", "exp", "gold")) else game.words(1, 2)
        fields[key] = value
    for key in ("lvl_short", "hp_short", "sp_short", "exp_short", "gold"):  # these have little room
        if rng.percent(85):
            fields[key] = fields[key][:rng.between(1, 2)]
    for inn in "ab":
        if rng.percent(50):
            fields[f"inn_{inn}_greeting_1"] = game.words() + " %V%U " + game.words(1, 1)
    fields["level_up"] = game.words()
    fields["skill_learned"] = game.words()
    return struct_xml("Terms", {k: Text(v) for k, v in fields.items()})


def system_xml(game):
    rng = game.rng
    fields = {
        "ldb_id": 2003 if game.is_2k3 else 2000, "boat_name": Text("chara0"), "ship_name": Text("chara1"), "airship_name": Text("chara2"),
        "boat_index": 0, "ship_index": 1, "airship_index": 2, "system_name": Text("sys0"), "system2_name": Text("sys2b"),
        "title_name": Text(rng.weighted([(8, "title1"), (1, "")])), "gameover_name": Text(rng.weighted([(8, "over1"), (1, ""), (1, "missing")])),
        "party": game.party, "transition_out": rng.below(20), "transition_in": rng.below(20),
        "message_stretch": rng.below(2), "font_id": rng.below(2), "item_se": base.sound(rng),
    }
    if game.is_2k3:
        commands = list(range(1, 9))
        for i in range(len(commands) - 1, 0, -1):
            j = rng.below(i + 1) if rng.percent(40) else i
            commands[i], commands[j] = commands[j], commands[i]
        if rng.percent(30):
            commands = [c for c in commands if rng.percent(75)]
        fields.update(menu_commands=commands, equipment_setting=int(game.class_equipment), show_title=not game.without_title,
                      show_frame=rng.percent(10), frame_name=Text("frame1"), invert_animations=False)
    return struct_xml("System", fields)


# ---------------------------------------------------------------- events


class Script(base.Script):
    def message(self, text=None):
        self.add(10110, string=self.game.message() if text is None else text)
        if self.rng.percent(25):
            self.add(20110, string=self.game.message())

    def face(self):
        rng = self.rng
        self.add(10130, rng.below(16), int(rng.percent(40)), int(rng.percent(30)), string=rng.weighted([(3, "face0"), (3, "face1"), (4, "")]))

    def block(self, body):
        self.indent += 1
        body()
        self.add(10)
        self.indent -= 1

    def choice(self, bodies):
        """bodies: one function per choice"""
        names = [self.game.words(1, 2).replace("/", "") for _ in bodies]
        self.add(10140, self.rng.below(len(names) + 1), string="/".join(names))
        for i, (name, body) in enumerate(zip(names, bodies)):
            self.add(20140, i, string=name)
            self.block(body)
        self.add(20141)

    def branch(self, values, then, other=None, text=""):
        self.add(12010, *values, int(other is not None), string=text)
        self.block(then)
        if other is not None:
            self.add(22010)
            self.block(other)
        self.add(22011)

    def count(self, variable, by=1):
        self.add(10220, 0, variable, variable, 1, 0, by, 0)

    def shop(self):
        rng, game = self.rng, self.game
        if rng.percent(50):
            self.face()
        goods = []
        for _ in range(rng.weighted([(2, 1), (6, rng.between(2, 9)), (2, rng.between(10, 30))])):
            goods.append(rng.weighted([(30, rng.between(1, ITEMS)), (1, rng.pick([0, ITEMS + 3]))]))
        handlers = int(rng.percent(60))
        self.add(10720, rng.weighted([(6, 0), (2, 1), (2, 2)]), rng.below(3), handlers, 0, *goods)
        if handlers:
            self.add(20720)
            self.block(lambda: self.message())
            self.add(20721)
            self.block(lambda: self.message() if rng.percent(70) else self.gold())
            self.add(20722)

    def inn(self):
        rng = self.rng
        if rng.percent(45):
            self.face()
        handlers = int(rng.percent(50))
        self.add(10730, rng.below(2), rng.weighted([(3, 0), (5, rng.between(1, 100)), (2, 999999)]), handlers)
        if handlers:
            self.add(20730)
            self.block(lambda: self.message())
            self.add(20731)
            self.block(lambda: self.message())
            self.add(20732)
        elif rng.percent(50):
            self.message()

    def name_input(self, actor, charset, keep):
        if self.rng.percent(30):
            self.message()
        self.add(10740, actor, charset, keep)
        self.message(f"\\n[{actor}] {self.game.words()}")
        if self.rng.percent(40):
            name = self.rng.pick(["A", "a", "0", ""])
            self.branch([5, actor, 1, 0], lambda: self.message(), lambda: self.message(), text=name)

    def treasure(self, many=False):
        rng, game = self.rng, self.game
        for _ in range(rng.between(12, 30) if many else rng.between(1, 6)):
            amount = rng.weighted([(5, rng.between(1, 3)), (2, rng.between(4, 20)), (1, 99)])
            self.add(10320, 0, 0, rng.between(1, ITEMS), 0, amount)
        if rng.percent(25):
            self.add(10320, 1, 0, game.item(), 0, rng.between(1, 99))
        self.add(10310, rng.weighted([(5, 0), (1, 1)]), 0, rng.weighted([(2, rng.between(0, 100)), (5, rng.between(100, 5000)), (2, 999999)]))

    def gold(self):
        self.add(10310, self.rng.below(2), 0, self.rng.weighted([(5, self.rng.between(1, 300)), (1, 9999999)]))

    def party_change(self):
        rng, game = self.rng, self.game
        for _ in range(rng.between(1, 4)):
            self.add(10330, int(rng.percent(40)), 0, rng.between(1, ACTORS))

    def hurt(self):
        rng, game = self.rng, self.game
        for actor in range(1, ACTORS + 1):
            if rng.percent(60):
                self.add(10460, 1, actor, 1, 0, rng.weighted([(4, rng.between(1, 200)), (2, 9999)]), 0)
            if rng.percent(50):
                self.add(10470, 1, actor, 1, 0, rng.weighted([(4, rng.between(1, 80)), (1, 999)]))
            for _ in range(rng.below(3)):
                self.add(10480, 1, actor, 0, rng.between(2, STATES))
        if rng.percent(55):
            # Somebody dies who is not the first one, so the game goes on
            victims = game.party[1:] or []
            if victims:
                self.add(10480, 1, rng.pick(victims), 0, 1)

    def heal(self):
        self.add(10490, 0, 0)

    def change(self):
        """Equipment, skills, experience, levels and parameters"""
        rng, game = self.rng, self.game
        for _ in range(rng.between(1, 6)):
            actor = game.actor()
            what = rng.below(7)
            if what == 0:
                if rng.percent(75):
                    self.add(10450, 1, actor, 0, 0, game.item(WEAPON, SHIELD, ARMOR, HELMET, ACCESSORY))
                else:
                    self.add(10450, 1, actor, 1, rng.below(6), 0)
            elif what == 1:
                self.add(10440, 1, actor, int(rng.percent(30)), 0, rng.between(1, SKILLS))
            elif what == 2:
                self.add(10420, 1, actor, rng.below(2), 0, rng.weighted([(3, 1), (2, rng.between(2, 20)), (1, 99)]), int(rng.percent(40)))
            elif what == 3:
                self.add(10410, 1, actor, rng.below(2), 0, rng.weighted([(3, rng.between(1, 500)), (1, 999999), (1, 9999999)]), int(rng.percent(30)))
            elif what == 4:
                self.add(10430, 1, actor, rng.below(2), rng.below(6), 0, rng.weighted([(3, rng.between(1, 100)), (1, 9999)]))
            elif what == 5 and game.is_2k3:
                self.add(1008, 1, actor, rng.weighted([(5, rng.between(1, CLASSES)), (2, 0)]), rng.below(2), rng.below(3), rng.below(4),
                         int(rng.percent(30)))
            else:
                self.add(10480, 1, actor, int(rng.percent(40)), rng.between(2, STATES))

    def looks(self):
        """Names, titles, faces, characters, system graphic"""
        rng, game = self.rng, self.game
        for _ in range(rng.between(1, 4)):
            what = rng.below(6)
            actor = game.actor()
            if what == 0:
                self.add(10610, actor, string=game.name(20))
            elif what == 1:
                self.add(10620, actor, string=game.name(20))
            elif what == 2:
                self.add(10640, actor, rng.below(16), string=rng.pick(["face0", "face1", ""]))
            elif what == 3:
                self.add(10630, actor, rng.below(8), rng.below(2), string=f"chara{rng.below(3)}")
            elif what == 4:
                self.add(10680, rng.below(2), rng.below(2), string=rng.pick(["sys0", "sys1", "sys2", ""]))
            else:
                self.face()
                self.message()

    def access(self):
        rng = self.rng
        for code in (11930, 11960, 11820, 11840):
            if rng.percent(45):
                self.add(code, int(rng.percent(65) if code != 11960 else rng.percent(75)))

    def targets(self):
        rng = self.rng
        for _ in range(rng.between(1, 5)):
            map_id = rng.between(1, MAPS)
            self.add(11810, int(rng.percent(20)), map_id, rng.between(2, 17), 13, int(rng.percent(25)), self.game.switch())
        if rng.percent(75):
            self.add(11830, rng.between(1, MAPS), rng.between(2, 17), 13, int(rng.percent(25)), self.game.switch())

    def show_picture(self, number):
        rng, game = self.rng, self.game
        width, height = game.screen
        values = [number, 0, rng.between(20, width - 20), rng.between(20, height - 20), int(rng.percent(20)),
                  rng.weighted([(5, 100), (3, rng.between(20, 200))]), rng.weighted([(5, 0), (3, rng.between(1, 80))]), 1, 100, 100, 100, 100, 0, 0]
        if game.is_2k3:
            values.append(rng.between(0, 100))
        self.add(11110, *values, string=rng.pick(["pic1", "pic2", "pic5", "sheet"]))

    def move_picture(self, number, tenths, wait):
        rng = self.rng
        width, height = self.game.screen
        effect = rng.below(3)
        values = [number, 0, rng.between(0, width), rng.between(0, height), 0, rng.between(30, 200), rng.below(60), 1,
                  rng.between(0, 200), 100, 100, 100, effect, rng.between(0, 10) if effect else 0, tenths, wait]
        if self.game.is_2k3:
            values.append(rng.between(0, 100))
        self.add(11120, *values)

    def timer(self, which=0):
        rng = self.rng
        extra = [which] if self.game.is_2k3 else []
        self.add(10230, 0, 0, rng.pick([9, 61, 599, 3600]), 0, 0, *extra)
        self.add(10230, 1, 0, 0, int(rng.percent(85)), 0, *extra)

    def screen(self):
        rng = self.rng
        what = rng.below(4)
        if what == 0:
            self.add(11030, *(rng.between(40, 160) for _ in range(4)), rng.between(0, 30), 0)
        elif what == 1:
            self.add(11070, rng.below(5), rng.below(3))
        elif what == 2:
            self.add(11050, rng.between(1, 5), rng.between(1, 5), rng.between(5, 50), 0, *([rng.below(3)] if self.game.is_2k3 else []))
        else:
            # Never a lasting flash (1): after loading, the original reads its strength and period from
            # memory that nothing has written
            self.add(11040, *(rng.between(0, 31) for _ in range(4)), rng.between(5, 50), 0, *([rng.pick([0, 0, 2])] if self.game.is_2k3 else []))

    def journey(self):
        """A long event: saved games are made in the middle of it, and after loading it goes on"""
        rng, game = self.rng, self.game
        self.show_picture(1)
        self.move_picture(1, rng.between(10, 60), 0)
        if rng.percent(60):
            self.timer()
        if rng.percent(50):
            self.screen()
        self.face()
        self.message()
        for step in range(rng.between(2, 4)):
            what = rng.below(5)
            if what == 0:
                self.choice([lambda: self.save_menu(), lambda: self.message()])
            else:
                self.save_menu()
            self.add(11410, rng.between(1, 20))
            variable = game.variable()
            self.count(variable, rng.between(1, 9))
            self.message(f"{step} \\v[{variable}] {game.words()}")
            extra = rng.below(8)
            if extra == 0:
                self.add(10150, rng.between(1, 4), game.variable())
            elif extra == 1:
                self.choice([lambda: self.message(), lambda: self.treasure(), lambda: self.hurt()])
            elif extra == 2:
                self.show_picture(2 + step)
                self.move_picture(2 + step, rng.between(5, 40), 1)
            elif extra == 3:
                self.treasure()
            elif extra == 4:
                self.screen()
            elif extra == 5:
                self.add(11330, base.PLAYER, rng.between(3, 8), 0, 1, *base.move_route_numbers(
                    [(rng.below(4) if rng.percent(30) else rng.between(12, 19), "", 0, 0, 0) for _ in range(rng.between(1, 4))]))
                if rng.percent(50):
                    self.add(11340)
            elif extra == 6:
                self.branch([3, rng.between(0, 3000), rng.below(2), 0], lambda: self.message(), lambda: self.message())
        self.add(11130, 1)

    def save_menu(self):
        self.add(11910)


def activity(game, kind):
    """The commands of the event of one kind"""
    rng = game.rng
    script = Script(game)
    if kind == "shop":
        script.shop()
    elif kind == "inn":
        script.inn()
        if rng.percent(50):
            script.hurt()
    elif kind == "name":
        actor = game.actor()
        script.name_input(actor, rng.weighted([(5, 0), (2, 1), (2, 2), (1, 3), (1, rng.between(4, 9))]), int(rng.percent(50)))
    elif kind == "treasure":
        script.treasure(rng.percent(40))
        if rng.percent(40):
            script.message()
    elif kind == "party":
        script.party_change()
    elif kind == "hurt":
        script.hurt()
    elif kind == "heal":
        script.heal()
        script.message()
    elif kind == "change":
        script.change()
    elif kind == "looks":
        script.looks()
    elif kind == "access":
        script.access()
        script.targets()
        if rng.percent(30):
            script.add(10210, 0, 1, 1, 0)  # switch 1: the common event that saves by itself
    elif kind == "savepoint":
        if rng.percent(50):
            script.face()
            script.message()
        script.save_menu()
        if rng.percent(60):
            script.message()
    elif kind == "journey":
        script.journey()
    elif kind == "menu":
        script.add(11950)
        script.message()
    elif kind == "load":
        if rng.percent(40):
            script.message()
        script.add(5001)
        script.message()
    elif kind == "vehicle":
        # The airship waits under the party. A party without any actor can use it too.
        script.add(10220, 0, 28, 28, 0, 6, base.PLAYER, 1)
        script.add(10220, 0, 29, 29, 0, 6, base.PLAYER, 2)
        script.add(10220, 0, 27, 27, 0, 0, 1, 0)
        script.add(10850, 2, 1, 27, 28, 29)
        script.add(10840)
    elif kind == "gameover":
        script.message()
        script.add(12420)
    elif kind == "title":
        script.add(12510)
    elif kind == "teleport":
        script.targets()
        for code in (11820, 11840):
            script.add(code, 1)
        script.add(10310, 0, 0, 100)
    return script


# Kind of an event of map 1, where it stands, how often a walk goes there
EVENTS = [
    ("shop", (3, 5), 8), ("shop", (5, 5), 6), ("shop", (7, 5), 6), ("inn", (9, 5), 4), ("inn", (11, 5), 3), ("name", (13, 5), 4),
    ("name", (15, 5), 3), ("treasure", (3, 8), 6), ("treasure", (5, 8), 4), ("party", (7, 8), 5), ("hurt", (9, 8), 5), ("heal", (11, 8), 2),
    ("change", (13, 8), 7), ("change", (15, 8), 4), ("looks", (17, 8), 3), ("access", (3, 2), 4), ("teleport", (5, 2), 3),
    ("savepoint", (7, 2), 6), ("journey", (9, 2), 8), ("journey", (11, 2), 4), ("menu", (13, 2), 3), ("load", (15, 2), 3),
    ("vehicle", (17, 2), 2), ("gameover", (1, 1), 1), ("title", (18, 1), 1),
]


def page(game, script, trigger=0, charset="chara0", move_type=0, switch=None, layer=1):
    flags = dict.fromkeys(("switch_a", "switch_b", "variable", "item", "actor", "timer", "timer2"), False)
    fields = {"flags": "", "switch_a_id": switch or 1}
    flags["switch_a"] = bool(switch)
    fields["flags"] = struct_xml("EventPageCondition_Flags", flags)
    return struct_xml("EventPage", {
        "condition": struct_xml("EventPageCondition", fields), "character_name": Text(charset), "character_index": game.rng.below(8),
        "character_direction": 2, "character_pattern": 1, "move_type": move_type, "move_frequency": game.rng.between(3, 7), "trigger": trigger,
        "layer": layer, "move_speed": game.rng.between(2, 5), "move_route": struct_xml("MoveRoute", {"move_commands": "", "repeat": True}),
        "event_commands": script.xml() if script else ""}, 1)


def map_events(game, map_id):
    rng = game.rng
    events = []

    def add(event_id, x, y, pages):
        events.append(struct_xml("Event", {"name": game.name(0), "x": x, "y": y, "pages": pages}, event_id))

    if map_id == 1:
        for event_id, (kind, (x, y), _) in enumerate(EVENTS, 1):
            add(event_id, x, y, page(game, activity(game, kind)))
        # Walks around by itself, with random numbers
        add(len(EVENTS) + 1, 1, 13, page(game, None, move_type=1, charset="chara1"))
        script = Script(game, trigger=4)
        script.count(26)
        script.add(11410, rng.between(3, 20))
        add(len(EVENTS) + 2, 0, 0, page(game, script, trigger=4, charset="", layer=0))
        add(len(EVENTS) + 3, 19, 0, page(game, None, trigger=4, charset="", layer=0))  # runs, and has nothing to do
    else:
        for event_id, x in enumerate(range(3, 16, 4), 1):
            kind = rng.pick(["savepoint", "shop", "inn", "treasure", "journey", "change", "name"])
            add(event_id, x, 9, page(game, activity(game, kind)))
    return "".join(events)


def map_xml(game, map_id):
    rng = game.rng
    lower = [5000 + (1 if (x + y * 3 + map_id) % 11 == 0 else 0) for y in range(HEIGHT) for x in range(WIDTH)]
    panorama = rng.percent(25)
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMU>\n' + struct_xml("Map", {
        "chipset_id": 1, "width": WIDTH, "height": HEIGHT, "parallax_flag": panorama, "parallax_name": Text("sky0" if panorama else ""),
        "parallax_loop_x": True, "parallax_auto_loop_x": True, "parallax_sx": rng.between(-4, 4), "lower_layer": lower,
        "upper_layer": [10000] * (WIDTH * HEIGHT), "events": map_events(game, map_id)}) + "</LMU>\n"


def key_input(game):
    """Does not wait for a key: what it asks for is part of a saved game. Variable 24 takes the key."""
    rng = game.rng

    def flags(count):
        return [int(rng.percent(60)) for _ in range(count)]

    values = [24, 0, *flags(3)]  # arrows, decision, cancel
    if game.is_2k3 and rng.percent(60):
        values += [*flags(2), 23, int(rng.percent(50)), *flags(5)]  # numbers, operators, time, timed, shift and the arrows
    elif rng.percent(70):
        values += flags(5)  # shift and the arrows
    return values


def common_events(game):
    rng = game.rng
    result = []

    def add(number, name, trigger, script, switch=None):
        result.append(struct_xml("CommonEvent", {"name": Text(name), "trigger": trigger, "switch_flag": switch is not None,
                                                 "switch_id": switch or 1, "event_commands": script.xml()}, number))

    # Once at the start: what the party has. Switch 29 says that it is done, switch 30 starts the background.
    setup = Script(game, trigger=4)

    def prepare():
        setup.add(10210, 0, 29, 29, 0)
        if rng.percent(35):
            setup.add(10210, 0, 30, 30, 0)
        if rng.percent(92):
            setup.treasure(many=True)
        if rng.percent(70):
            setup.hurt()
        if rng.percent(60):
            setup.change()
        if rng.percent(60):
            setup.targets()
        if rng.percent(25):
            setup.access()
        if rng.percent(10):
            setup.add(10310, 1, 0, 9999999)
        for item in ABSORBING_ITEMS if game.absorbing else ():
            setup.add(10320, 0, 0, item, 0, 9)

    setup.branch([0, 29, 1, 0], prepare)
    setup.add(11410, 100)
    add(1, "setup", 4, setup)
    # Saves by itself when an event asks for it
    autosave = Script(game, trigger=4)
    autosave.add(11410, rng.between(5, 40))
    autosave.add(10210, 0, 1, 1, 1)
    autosave.save_menu()
    autosave.message()
    add(2, "autosave", 4, autosave, switch=1)
    # Goes on all the time, also after a game is loaded
    background = Script(game, trigger=4)
    background.show_picture(10)
    for _ in range(rng.between(1, 4)):
        background.move_picture(10, rng.between(3, 30), 1)
        background.add(11410, rng.between(1, 30))
        background.count(25)
    add(3, "background", 4, background, switch=30)
    keys = Script(game, trigger=4)
    keys.add(11610, *key_input(game))
    keys.add(11410, rng.between(1, 8))
    add(4, "keys", 4, keys, switch=30)
    add(5, "empty", 4, Script(game, trigger=4))
    return "".join(result)


def database_xml(game):
    rng = game.rng

    def rows(function, count):
        return "".join(function(game, i) for i in range(1, count + 1))

    terrain = struct_xml("Terrain", {"name": Text("t"), "boat_pass": False, "ship_pass": False, "airship_pass": True, "airship_land": True}, 1)
    chipset = struct_xml("Chipset", {"name": Text("c"), "chipset_name": Text("chip0"), "terrain_data": [1] * 162,
                                     "passable_data_lower": [ALL_DIRECTIONS_OPEN] * 162, "passable_data_upper": [0x1F] + [15] * 143}, 1)
    fields = {
        "actors": rows(actor_xml, ACTORS), "skills": rows(skill_xml, SKILLS), "items": rows(item_xml, ITEMS), "terrains": terrain,
        "attributes": rows(attribute_xml, ATTRIBUTES), "states": rows(state_xml, STATES), "animations": rows(animation_xml, ANIMATIONS),
        "chipsets": chipset, "terms": terms_xml(game), "system": system_xml(game),
        "switches": "".join(struct_xml("Switch", {"name": Text("")}, i) for i in range(1, SWITCHES + 1)),
        "variables": "".join(struct_xml("Variable", {"name": Text("")}, i) for i in range(1, VARIABLES + 1)),
        "commonevents": common_events(game), "version": 0,
    }
    if game.is_2k3:
        commands = "".join(struct_xml("BattleCommand", {"name": game.name(0), "type": i}, i + 1) for i in range(5))
        fields["battlecommands"] = struct_xml("BattleCommands", {"battle_type": rng.below(3), "transparency": rng.below(2), "commands": commands})
        fields["classes"] = rows(class_xml, CLASSES)
        fields["battleranimations"] = struct_xml("BattlerAnimation", {"name": game.name(0)}, 1)
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LDB>\n' + struct_xml("Database", fields) + "</LDB>\n"


def tree_xml(game):
    rng = game.rng
    rows = [struct_xml("MapInfo", {"name": Text("Game"), "type": 0}, None).replace("<MapInfo>", '<MapInfo id="0000">')]
    for map_id in range(1, MAPS + 1):
        access = {key: rng.weighted([(6, 0), (3, 1), (2, 2)]) if rng.percent(40) else 0 for key in ("teleport", "escape", "save")}
        rows.append(struct_xml("MapInfo", {"name": game.name(20), "parent_map": 0, "indentation": 1, "type": 1, **access}, map_id))
    start = {"party_map_id": 1, "party_x": START[0], "party_y": START[1]}
    for who, x in (("boat", 3), ("ship", 6), ("airship", 16)):
        start.update({f"{who}_map_id": 1 if who == "airship" else 2, f"{who}_x": x, f"{who}_y": 12})
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMT>\n' + struct_xml("TreeMap", {
        "maps": "".join(rows), "tree_order": list(range(MAPS + 1)), "active_node": 1, "start": struct_xml("Start", start)}) + "</LMT>\n"


# ---------------------------------------------------------------- files


def images_of(game):
    rng = Random("menu images", game.number)
    result = {}
    wanted = [("CharSet/chara0", "charset", 288, 256), ("CharSet/chara1", "charset", 288, 256), ("CharSet/chara2", "charset", 288, 256),
              ("ChipSet/chip0", "chipset", 480, 256), ("FaceSet/face0", "faceset", 192, 192), ("FaceSet/face1", "faceset", 192, 192),
              ("System/sys0", "system", 160, 80), ("System/sys1", "system", 160, 80), ("System/sys2", "system", 160, 80),
              ("System2/sys2b", "system2", 80, 96), ("Title/title1", "title", 320, 240), ("GameOver/over1", "title", 320, 240),
              ("Panorama/sky0", "panorama", 320, 240), ("Battle/effect0", "battle", 480, 192),
              *((f"Picture/{name}", "picture", w, h) for name, w, h in draw.PICTURES if name in ("pic1", "pic2", "pic5", "sheet"))]
    if game.is_2k3:
        wanted.append(("Frame/frame1", "frame", 320, 240))
    for path, what, width, height in wanted:
        form = rng.weighted([(8, "png8"), (2, "xyz"), (2, "bmp8")])
        result[path] = draw.image(what, width, height, rng.below(3), form)
    return result


def build(number, out, lcf2xml):
    """Writes the files of one game. Returns it with the XML of its database."""
    game = Game(number)
    folder = f"g{number:04}-{game.kind}"
    root = Path(out) / folder
    root.mkdir(parents=True)
    files = {f"Map{m:04}.emu": map_xml(game, m) for m in range(1, MAPS + 1)}
    files["RPG_RT.emt"] = tree_xml(game)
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
    title = game.words(1, 2).encode("cp" + game.encoding, errors="replace")
    size = b"" if game.screen == (320, 240) else b"WinW=%d\r\nWinH=%d\r\n" % game.screen
    (root / "RPG_RT.ini").write_bytes(b"[RPG_RT]\r\nGameTitle=" + title + b"\r\nMapEditMode=2\r\nMapEditZoom=0\r\nFullPackageFlag=1\r\n" + size)
    if game.kind == "2k3e":
        (root / "ultimate_rt_eb.dll").write_bytes(b"")
    for path, (ending, data) in images_of(game).items():
        target = root / f"{path}.{ending}"
        target.parent.mkdir(exist_ok=True)
        target.write_bytes(data)
    return game, folder, files["RPG_RT.edb"]


# ---------------------------------------------------------------- walks


def passable_on(walk_map):
    """Where the party can stand: everywhere but on the events"""
    taken = {spot for _, spot, _ in EVENTS} if walk_map == 1 else {(x, 9) for x in range(3, 16, 4)}
    return lambda x, y: 0 <= x < WIDTH and 0 <= y < HEIGHT and (x, y) not in taken


def go_to_event(play, kind=None):
    """To an event and through everything that it opens"""
    rng = play.rng
    if not play.back_to_map():
        return
    if play.map == 1:
        choices = [(weight, (kind_, spot)) for kind_, spot, weight in EVENTS if kind in (None, kind_)]
        if kind is None and not play.saved:
            choices = [(w * (6 if k[0] == "savepoint" else 1), k) for w, k in choices]
        event_kind, spot = rng.weighted(choices)
    else:
        event_kind, spot = None, (rng.pick([3, 7, 11, 15]), 9)
    passable = passable_on(play.map)
    if event_kind == "title":
        x, y = spot
        if play.walk_to(passable, {(x, y + 1)}):
            play.press("UP", gap=10)
            play.press_and_jump(40)
    elif play.activate(passable, spot):
        play.follow_up()
    elif play.scene != "Map":
        play.follow_up()


def wander(play):
    """A few steps and buttons on the map"""
    rng = play.rng
    if not play.back_to_map():
        return
    for _ in range(rng.between(1, 6)):
        if play.scene != "Map":
            break
        play.press(rng.pick(scenarios.DIRECTIONS), hold=rng.between(1, 20), gap=rng.between(2, 10))
    if rng.percent(40):
        play.press("DECISION", gap=10)
    play.follow_up()


EPISODES = [
    (12, lambda p: p.use_item(kinds=(MEDICINE,))), (4, lambda p: p.use_item(kinds=(BOOK, SEED))), (5, lambda p: p.use_item(kinds=(SPECIAL,))),
    (2, lambda p: p.use_item(kinds=(SWITCH,))), (3, lambda p: p.use_item()), (10, lambda p: p.use_skill()), (10, lambda p: p.equip()),
    (6, lambda p: p.status()), (4, lambda p: p.order()), (3, lambda p: p.rows()), (1, lambda p: p.wait_entry()), (8, lambda p: p.save()),
    (3, lambda p: p.end_game()), (30, go_to_event), (6, lambda p: (p.open_menu(), p.monkey(p.rng.between(5, 30)))), (3, wander),
]


def play_walk(play, plan, length):
    """plan: what comes first, then episodes as they come until the walk is long enough"""
    rng = play.rng
    play.start_game()
    if play.scene == "Title":
        play.title()
    play.follow_up()
    for step in plan:
        if play.frames < length:
            step(play)
    while play.frames < length:
        rng.weighted(EPISODES)(play)
    if rng.percent(10):
        play.quit_game()


def walk(engine, out, game, folder, database, index):
    """One walk: the arguments and the lines of its input log"""
    rng = Random("menu walk", game.number, index)
    seed = str(1 + (game.number * 3 + index) % 89)
    args = ["--new-game"]
    if index == 0:
        plan = [lambda p: go_to_event(p, "savepoint"), lambda p: go_to_event(p, "journey"), lambda p: p.end_game(),
                lambda p: go_to_event(p, "shop")]
        if rng.percent(35):
            args = []  # from the title screen
    else:
        special = ["access", "teleport", "vehicle", "gameover", "load", "menu", "title"][game.number % 7]
        plan = [lambda p: p.use_item(kinds=(MEDICINE,)), lambda p: p.use_skill(), lambda p: p.equip(), lambda p: p.status(),
                lambda p: p.save(), lambda p: go_to_event(p, special), lambda p: go_to_event(p, "change"),
                lambda p: go_to_event(p, "name")]
    if game.absorbing:
        plan = [lambda p: p.use_item(kinds=(ACCESSORY,))] * 4 + plan
    play = walker.Walker(engine, Path(out) / folder, args, game.encoding, seed, rng, database)
    stuck = None
    try:
        play_walk(play, plan, WALK_FRAMES)
    except walker.Stuck as problem:
        stuck = f"{problem} {play.scene}@{play.gf} {play.complaint()}"
        play.cut(problem)
    finally:
        play.close()
    case = {"name": f"{folder}-{index}", "game": folder, "folder": folder, "encoding": game.encoding, "seed": seed, "args": args,
            "lines": play.log()}
    return case, stuck


def make_game(number, out, lcf2xml, engine):
    game, folder, edb = build(number, out, lcf2xml)
    database = walker.Database(io.StringIO(edb), game.is_2k3)
    cases, problems = [], []
    for index in range(WALKS):
        case, stuck = walk(engine, out, game, folder, database, index)
        cases.append(case)
        if stuck:
            problems.append(f"{case['name']}: {stuck} after {len(case['lines'])} lines")
    return cases, problems


def make(options):
    out = Path(options.out)
    if out.exists() and any(out.iterdir()):
        raise SystemExit(f"{out} is not empty")
    out.mkdir(parents=True, exist_ok=True)
    lcf2xml, engine = os.path.abspath(options.lcf2xml), os.path.abspath(options.engine)
    numbers = range(options.first, options.first + options.games)
    with concurrent.futures.ProcessPoolExecutor(options.jobs) as pool:
        results = list(pool.map(make_game, numbers, *([x] * len(numbers) for x in (str(out.resolve()), lcf2xml, engine))))
    cases = [case for part, _ in results for case in part]
    for _, problems in results:
        for problem in problems:
            print(problem)
    (out / "cases.json").write_text(json.dumps(cases, separators=(",", ":")) + "\n")
    print(f"{options.games} games, {len(cases)} walks, {sum(len(c['lines']) for c in cases)} lines of input")
    return 0


# ---------------------------------------------------------------- runs


def log_of(lines):
    """The input log: the lines in their order, the frame counter may go back"""
    return scenarios.HEADER + "".join(f"F {frame},{','.join(b)}\n" if b else f"F {frame}\n" for frame, b in lines)


def read_cases(folder):
    result = []
    for case in json.loads((Path(folder) / "cases.json").read_text()):
        result.append({**case, "engine_log": os.devnull, "timeout": 300, "log": log_of(case["lines"]),
                       "args": [*case["args"], "--max-frames", str(MAX_FRAMES)]})
    return result


def longer_cases(folder):
    """The walks of random_maps.py and draw_maps.py that stop where a menu scene opens, without this end"""
    ends = {name: end for set_name in ("random", "draw") for name, end in scenarios.known_ends(set_name).items()}
    wanted = {name for name, end in ends.items() if end["before"] in scenarios.MENU_SCENES}
    result = []
    for case in json.loads((Path(folder) / "cases.json").read_text()):
        if case["name"] not in wanted:
            continue
        name = case["name"] + "-on"
        last = scenarios.known_ends("menus").get(name, case)["last"]
        log = scenarios.input_log({int(f): b for f, b in case["presses"].items() if int(f) < last}, last, False)
        before = "".join(f"F {f},{','.join(b)}\n" for f, b in case.get("before", []))
        result.append({**case, "name": name, "engine_log": os.devnull, "timeout": 60,
                       "log": log.replace(scenarios.HEADER, scenarios.HEADER + before, 1)})
    return result


# ---------------------------------------------------------------- continuing saved games


def chunks(data, position=0):
    """(id, start, end) of the chunks of an lcf structure"""
    def number():
        nonlocal position
        value = 0
        while position < len(data):
            byte = data[position]
            position += 1
            value = value << 7 | byte & 0x7F
            if not byte & 0x80:
                break
        return value

    while position < len(data):
        chunk = number()
        if chunk == 0:
            return
        size = number()
        yield chunk, position, position + size
        position += size


def saved_frame(path):
    """The frame counter in a saved game: field 11 of the system part (chunk 101)"""
    data = Path(path).read_bytes()
    start = 1 + data[0]  # the header text
    for chunk, begin, end in chunks(data, start):
        if chunk == 0x65:
            for field, a, b in chunks(data[begin:end]):
                if field == 0x0B:
                    value = 0
                    for byte in data[begin + a:begin + b]:
                        value = value << 7 | byte & 0x7F
                    return value
            return 0
    return 0


def resume_cases(options):
    """For every saved game under --saves a walk that loads it. --games: the games of `make`, or EasyRPG's TestGame."""
    cases = Path(options.games) / "cases.json"
    if cases.exists():
        by_name = {case["name"]: case for case in json.loads(cases.read_text())}
    else:  # the set "menus" of scenarios.py
        by_name = {case["name"]: {**case, "folder": f"TestGame-{case['game']}", "seed": "1"}
                   for case in json.loads(scenarios.MENU_WALKS.read_text())}
    result = []
    for path in sorted(Path(options.saves).glob("*/save/Save*.lsd")):
        name = path.parent.parent.name
        case = by_name.get(name)
        if case is None and not cases.exists() and name.endswith("-on"):  # a longer walk on the map of a test game
            case = {"folder": f"TestGame-{name.split('-')[0]}", "encoding": "1252"}
        if case is None:
            continue
        slot = int(path.stem[4:])
        rng = Random("resume", name, slot)
        frame = saved_frame(path)
        lines = [[5, ["DECISION"]]]
        patches = [] if cases.exists() else scenarios.PLAIN
        for _ in range(rng.between(12, 30)):
            frame += rng.between(8, 30)
            lines.append([frame, [rng.weighted([(8, "DECISION"), (3, "CANCEL"), (3, "DOWN"), (1, "UP"), (2, "RIGHT"), (2, "LEFT")])]])
        lines.append([frame + 60, []])
        result.append({
            "name": f"{name}-save{slot:02}", "game": case["folder"], "folder": case["folder"], "encoding": case["encoding"],
            "seed": str(1 + slot), "engine_log": os.devnull, "timeout": 120, "log": log_of(lines), "saves": str(path.parent),
            "args": ["--load-game-id", str(slot), "--max-frames", "8000", *patches]})
    return result


def resume(options):
    cases = resume_cases(options)
    number, parts = options.part
    chosen = [c for c in cases if options.only in c["name"]][number::parts]
    engine, games, out = (Path(p).resolve() for p in (options.engine, options.games, options.out))

    def one(case):
        # run_one makes the folder anew; the saved games go there before the engine starts
        return run_one_with_saves(engine, games, out, case, options.extra)

    problems = {}
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        for name, code, output in pool.map(one, chosen):
            if code != 0 or output:
                problems[name] = [code, output]
    print(f"{len(chosen)} saved games continued, {len(problems)} with problems")
    for name in sorted(problems):
        print(" ", name, *problems[name])
    return 0


def run_one_with_saves(engine, games, out, case, extra):
    folder = Path(out) / case["name"]
    shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(case["saves"], folder / "save")
    log = folder / "input.log"
    log.write_text(case["log"])
    command = [
        str(engine), "play", "--trace", str(folder / "trace.txt"), "--max-frames", "6000", *extra,
        "--project-path", str(games / case["folder"]), "--save-path", str(folder / "save"), "--encoding", case["encoding"],
        "--seed", case["seed"], *case["args"], "--replay-input", str(log),
    ]
    try:
        done = subprocess.run(command, capture_output=True, timeout=case["timeout"], cwd=folder)
        return case["name"], done.returncode, (done.stdout + done.stderr)[-300:].decode(errors="replace")
    except subprocess.TimeoutExpired:
        return case["name"], "timeout", ""


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    sub = commands.add_parser("make")
    sub.add_argument("--lcf2xml", required=True)
    sub.add_argument("--engine", required=True)
    sub.add_argument("--out", required=True)
    sub.add_argument("--games", type=int, default=172)
    sub.add_argument("--first", type=int, default=0, help="number of the first game")
    sub.add_argument("--jobs", type=int, default=2)
    for name in ("run", "resume", "longer"):
        sub = commands.add_parser(name)
        sub.add_argument("--games", required=True)
        sub.add_argument("--out", required=True)
        sub.add_argument("--engine", required=True)
        if name == "resume":
            sub.add_argument("--saves", required=True, help="the folder of a run with saved games")
        scenarios.run_options(sub)
    options = parser.parse_args()
    if options.command == "make":
        return make(options)
    if options.command == "run":
        return scenarios.run_all(read_cases(options.games), options)
    if options.command == "longer":
        return scenarios.run_all(longer_cases(options.games), options)
    return resume(options)


if __name__ == "__main__":
    sys.exit(main())
