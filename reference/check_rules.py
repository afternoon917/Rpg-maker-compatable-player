#!/usr/bin/env python3
"""Compares the rules of battles without a scene: `headless rules` of both engines.

Every troop of every game is fought with several seeds, battle conditions and numbers
of rounds. reference/host/rules.cpp says what one case does and prints. The games are
TestGame-2000 and TestGame-2003 below --data, and every --game. --rounds is the number
of cases here, 0 means all troops with every variant.
"""
import concurrent.futures
import os
import resource
import sys

from checklib import Check

# seed, condition, rounds of the battle
VARIANTS = [(1, 0, 3), (2, 1, 3), (3, 2, 3), (4, 3, 3), (5, 4, 3), (6, 0, 8)]
CONTEXT = 6


def options(parser):
    parser.add_argument("--game", action="append", default=[], help="folder of another game, can be repeated")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 4, help="cases that run at the same time")
    parser.add_argument("--variants", type=int, default=len(VARIANTS), help="variants per troop")


def arguments(game, troop, seed, condition, rounds):
    return ["rules", "--project-path", game, "--encoding", "1252", "--troop", troop,
            "--seed", seed, "--condition", condition, "--rounds", rounds]


def has_troop(check, game, troop):
    _, _, err = check.run(check.cpp, arguments(game, troop, 1, 0, 0))
    return b"no troop" not in err


def troop_count(check, game):
    """Troop ids go from 1 to their number."""
    low, high = 0, 1
    while high < 100000 and has_troop(check, game, high):
        low, high = high, high * 2
    while high - low > 1:
        middle = (low + high) // 2
        if has_troop(check, game, middle):
            low = middle
        else:
            high = middle
    return low


def run_case(check, args):
    results = []
    for program in (check.cpp, check.rust):
        try:
            results.append(check.run(program, args, timeout=120))
        except Exception as error:  # a program that hangs or cannot start
            results.append((None, b"", str(error).encode()))
    return results


def show(name, a, b):
    lines_a, lines_b = a[1].splitlines(), b[1].splitlines()
    common = min(len(lines_a), len(lines_b))
    where = next((i for i in range(common) if lines_a[i] != lines_b[i]), common)
    print(f"DIFFERENT {name}: exit {a[0]} / {b[0]}, {len(lines_a)} / {len(lines_b)} lines, "
          f"first at line {where + 1}")
    text = lambda line: line.decode("utf-8", "replace")[:400]
    for line in lines_a[max(0, where - CONTEXT):where]:
        print(f"    {text(line)}")
    for who, lines, result in (("original", lines_a, a), ("port", lines_b, b)):
        print(f"  {who}:")
        for line in lines[where:where + 3] or [b"(end)"]:
            print(f"    {text(line)}")
        if result[2]:
            print(f"    stderr: {text(result[2][-600:])}")


def main():
    check = Check.from_args(__doc__, options)
    # Data of games must not be able to take all memory
    resource.setrlimit(resource.RLIMIT_AS, (8_000_000 * 1024, resource.getrlimit(resource.RLIMIT_AS)[1]))
    games = [os.path.join(check.options.data, name) for name in ("TestGame-2000", "TestGame-2003")]
    games = [game for game in games + check.options.game if os.path.isdir(game)]

    troops = [(game, troop) for game in games for troop in range(1, troop_count(check, game) + 1)]
    cases = []
    for seed, condition, rounds in VARIANTS[:check.options.variants]:
        for game, troop in troops:
            seed_of_run = seed + 100 * (check.options.seed - 1)
            name = f"{os.path.basename(game)} troop {troop} seed {seed_of_run} condition {condition} rounds {rounds}"
            cases.append((name, arguments(game, troop, seed_of_run, condition, rounds)))
    if check.options.rounds > 0:
        cases = cases[:check.options.rounds]

    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, check.options.jobs)) as pool:
        results = pool.map(lambda case: run_case(check, case[1]), cases)
        for (name, _), (a, b) in zip(cases, results):
            check.cases += 1
            # A crash is a failure also if both have it
            if a[:2] == b[:2] and a[0] == 0:
                continue
            check.failed.append(name)
            if len(check.failed) <= 5:
                show(name, a, b)
    return check.report()


if __name__ == "__main__":
    sys.exit(main())
