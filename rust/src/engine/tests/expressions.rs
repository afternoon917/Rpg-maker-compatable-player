//! Values, loops and called commands of the Maniac patch.

use super::interpreter::{Numbers, branch, parallel, prepare, set_variables};
use super::*;
use crate::engine::game::Game;
use crate::lcf::{EventPageCondition, EventPageConditionFlags};
use EventCommand as C;

const MANIAC: &[&str] = &["--patch-maniac"];

/// Four codes in each parameter
fn packed(codes: &[u8]) -> Vec<i32> {
    let parts = codes.chunks(4).map(|part| {
        let mut bytes = [0; 4];
        bytes[..part.len()].copy_from_slice(part);
        i32::from_le_bytes(bytes)
    });
    parts.collect()
}

/// A number with the smallest code for it
fn constant(value: i32) -> Vec<u8> {
    match value {
        0..=0xFF => vec![1, value as u8],
        0x100..=0xFFFF => vec![2, value as u8, (value >> 8) as u8],
        _ => [&[3][..], &value.to_le_bytes()].concat(),
    }
}

/// Changes a variable: `operand` and what it needs come after the target.
fn control(target: i32, operation: i32, operand: &[i32]) -> EventCommand {
    let parameters = [&[0, target, target, operation][..], operand].concat();
    command(C::CONTROL_VARS, &parameters)
}

/// `variable = expression`
fn evaluate(target: i32, codes: &[u8]) -> EventCommand {
    let codes = packed(codes);
    let operand = [&[21, codes.len() as i32][..], &codes].concat();
    control(target, 0, &operand)
}

/// IDs to read. Lists of them are between single ones.
fn ids(n: &mut Numbers) -> Vec<u8> {
    match n.below(9) {
        0 => constant(n.one_of(&[0, -1, 77, 5000])),
        1 => [vec![8], constant(n.between(1, 20))].concat(),
        _ => list(n, 1, 60),
    }
}

fn list(n: &mut Numbers, first: i32, last: i32) -> Vec<u8> {
    let id = |n: &mut Numbers| constant(n.between(first, last));
    match n.below(10) {
        0..=6 => id(n),
        7 => [vec![66], id(n), id(n)].concat(),
        8 => {
            let count = n.below(5);
            let values = (0..count).flat_map(|_| id(n)).collect();
            [vec![19, count as u8], values].concat()
        }
        // Another kind of list
        _ => [vec![19, 0x80, 2, 0, 0, 0], id(n), id(n)].concat(),
    }
}

fn place(n: &mut Numbers) -> Vec<u8> {
    let kind = n.one_of(&[8, 8, 8, 9, 13, 14]) as u8;
    [vec![kind], ids(n)].concat()
}

/// What an expression changes: only variables and switches from 21 to 60. Variables 1 to 9 have
/// the numbers of 10 to 20, and these have the numbers of those. So it never comes to an ID for
/// which the original wants more memory than there is.
fn target(n: &mut Numbers) -> Vec<u8> {
    match n.below(12) {
        0 => [vec![48], ids_or_small(n), ids_or_small(n)].concat(),
        1..=2 => [vec![13], list(n, 1, 9)].concat(),
        3 => [vec![14], list(n, 1, 9)].concat(),
        4..=5 => [vec![9], list(n, 21, 60)].concat(),
        _ => [vec![8], list(n, 21, 60)].concat(),
    }
}

fn expression(n: &mut Numbers, depth: u32) -> Vec<u8> {
    let mut codes = Vec::new();
    if depth == 0 || n.below(6) == 0 {
        return match n.below(10) {
            0..=2 => place(n),
            3 => vec![4, n.below(256) as u8],
            4 => vec![5, n.below(256) as u8, n.below(256) as u8],
            5 => vec![0],
            6 => constant(n.one_of(&[i32::MAX, -i32::MAX, -1, -2, 65536, 1 << 30])),
            _ => constant(n.one_of(&[0, 1, 2, 3, 5, 10, 31, 32, 33, 100, 255, 256, 1000])),
        };
    }
    let inner = |n: &mut Numbers| expression(n, depth - 1);
    match n.below(20) {
        0..=1 => codes = place(n),
        2 => {
            codes.push(n.one_of(&[24, 25, 26]) as u8);
            codes.extend(inner(n));
        }
        3..=6 => {
            codes.push(n.between(34, 44) as u8);
            codes.extend(target(n));
            codes.extend(inner(n));
        }
        7..=11 => {
            codes.push(n.between(48, 65) as u8);
            codes.extend(inner(n));
            codes.extend(inner(n));
        }
        12 => {
            let count = n.below(4);
            codes.extend([19, count as u8]);
            (0..count).for_each(|_| codes.extend(inner(n)));
        }
        13 => {
            codes.push(67);
            codes.extend([vec![66], ids_or_small(n), ids_or_small(n)].concat());
            codes.extend(constant(n.between(-1, 6)));
        }
        14..=15 => {
            codes.push(72);
            (0..3).for_each(|_| codes.extend(inner(n)));
        }
        _ => {
            let function = n.below(24) as u8;
            let count = [
                2, 2, 2, 2, 2, 2, 1, 2, 2, 3, 3, 3, 2, 2, 1, 3, 3, 3, 3, 4, 2, 2, 2, 1,
            ];
            let mut count = count[usize::from(function)];
            if n.below(30) == 0 {
                count = n.below(6) as u8;
            }
            codes.extend([78, function, count]);
            // IDs and what of them, lengths
            let small = match function {
                1..=6 => n.below(8) != 0,
                20..=22 => true,
                _ => false,
            };
            for _ in 0..count {
                codes.extend(match small {
                    true => constant(n.one_of(&[0, 1, 1, 2, 3, 4, 5, 8, 10, 11, 16, 17, 10005])),
                    false => inner(n),
                });
            }
        }
    }
    codes
}

fn ids_or_small(n: &mut Numbers) -> Vec<u8> {
    constant(n.between(0, 9))
}

/// Numbers for variables 1 to 60, see [`target`]
fn numbers(n: &mut Numbers) -> Vec<EventCommand> {
    let mut commands = prepare(n);
    commands.push(command(C::CONTROL_SWITCHES, &[1, 1, 60, 1]));
    let values: Vec<i32> = (1..=20)
        .map(|id| match id {
            1..=9 => n.between(10, 20),
            _ => n.between(21, 60),
        })
        .collect();
    commands.extend(set_variables(1, &values));
    commands.extend(changing_numbers(n, 21, 40));
    commands
}

fn changing_numbers(n: &mut Numbers, first: i32, count: i32) -> Vec<EventCommand> {
    let large = [i32::MAX, -i32::MAX, 100_000, -5, 0, 12345];
    let numbers = (0..count).map(|index| match index % 3 {
        0 => n.one_of(&large),
        _ => n.between(-20, 60),
    });
    set_variables(first, &numbers.collect::<Vec<_>>())
}

fn play(name: &str, ldb_id: i32, options: &[&str], frames: i32, events: Vec<Event>) -> Game {
    let mut database = state::party_database(ldb_id);
    database.commonevents = vec![
        common_event(1, CommonEvent::TRIGGER_CALL, 0, vec![count(990), wait(0)]),
        common_event(2, CommonEvent::TRIGGER_CALL, 0, vec![count(991)]),
    ];
    let options = [&["--engine", "rpg2k3e"][..], options].concat();
    let options = if ldb_id == 2003 {
        &options
    } else {
        &options[2..]
    };
    compare_with_original(&Case {
        frames,
        options,
        ..Case::new(name, &database, vec![map_with(events)])
    })
}

/// Leaves half of an expression. The original reads what is behind it in the memory if this ends
/// before the first byte of a number or in the head of a function.
fn break_off(codes: &mut Vec<u8>) {
    codes.truncate(codes.len() / 8 * 4);
    while let [.., before, last] = codes[..]
        && (matches!(last, 1..=6 | 19 | 78) || before == 78)
    {
        codes.truncate(codes.len() - 4);
    }
}

/// Expressions with all operations and functions, that change variables and switches on the way
#[test]
fn expressions() {
    for seed in 1..=6 {
        let mut n = Numbers(seed);
        let mut commands = numbers(&mut n);
        for number in 0..250 {
            let mut codes = expression(&mut n, 4);
            if number % 40 == 39 {
                break_off(&mut codes);
            }
            commands.push(evaluate(100 + number, &codes));
            if number % 10 == 9 {
                commands.push(wait(0));
                let first = n.between(21, 50);
                commands.extend(changing_numbers(&mut n, first, 9));
            }
        }
        let name = format!("expressions-{seed}");
        play(&name, 2003, MANIAC, 60, vec![parallel(1, commands)]);
    }
}
/// The other values that the patch adds, with all kinds of numbers for them, and the targets
#[test]
fn operands() {
    let mut n = Numbers(21);
    let mut commands = numbers(&mut n);
    let mut next = 100;
    let mut add = |commands: &mut Vec<EventCommand>, operand: &[i32]| {
        commands.push(control(next, 0, operand));
        next += 1;
        if next % 50 == 0 {
            commands.push(wait(0));
        }
    };
    // A number, a variable, one behind another one, a switch and one behind a variable; wrong
    // numbers have no value
    let mode = |n: &mut Numbers| n.one_of(&[0, 0, 0, 1, 1, 2, 3, 4, 5]);
    let modes = |n: &mut Numbers| (0..4).fold(0, |modes, at| modes | mode(n) << (at * 4));
    let any = |n: &mut Numbers| match n.below(3) {
        0 => n.one_of(&[0, -1, 2, 90, 180, 1000, -500, 65536, i32::MAX, -i32::MAX]),
        _ => n.between(1, 60),
    };
    for id in -1..=5 {
        for what in 0..=18 {
            add(&mut commands, &[9, id, what, 0]);
            add(&mut commands, &[5, id, what, 0]);
        }
        add(&mut commands, &[9, id + 1, 1, 1]);
        add(&mut commands, &[9, id, 1]);
        add(&mut commands, &[10, id, 0]);
        add(&mut commands, &[10, id, 1]);
    }
    for what in -1..=16 {
        add(&mut commands, &[7, what, 0]);
    }
    for _ in 0..40 {
        let (n, kind) = (&mut n, |n: &mut Numbers| modes(n));
        let (a, b, c, d) = (any(n), any(n), any(n), any(n));
        add(
            &mut commands,
            &[11, n.between(-3, 20), n.between(-2, 12), 0],
        );
        add(&mut commands, &[11, a, b, kind(n)]);
        add(
            &mut commands,
            &[12, a, n.one_of(&[1, 10, 1000, b]), kind(n)],
        );
        for trigonometric in [13, 14] {
            let factor = n.one_of(&[1, 1000, 16_777_217, b]);
            let divisor = n.one_of(&[0, 1, 10, 7, c]);
            add(&mut commands, &[trigonometric, a, factor, kind(n), divisor]);
        }
        add(&mut commands, &[15, a, b, n.one_of(&[1, 100, d]), kind(n)]);
        for simple in [16, 17] {
            add(&mut commands, &[simple, a, b, kind(n)]);
        }
        add(&mut commands, &[18, a, kind(n)]);
        add(&mut commands, &[19, n.between(0, 11), b, c, kind(n)]);
        add(
            &mut commands,
            &[19, 9, n.between(-3, 9), n.between(0, 40), 0],
        );
        let compared = n.between(0, 6);
        let kinds = kind(n);
        add(&mut commands, &[20, compared, a, b, c, d, kinds]);
        add(&mut commands, &[22, kind(n), a, b, c, d]);
        add(&mut commands, &[22, 0, a, b, n.between(0, 9), 9]);
        for array in 23..=25 {
            let (first, length) = (n.between(1, 60), n.between(-2, 30));
            add(&mut commands, &[array, 0, first, length]);
            add(
                &mut commands,
                &[array, 0x11, n.between(1, 9), n.between(1, 9)],
            );
        }
    }
    for array in 23..=25 {
        add(&mut commands, &[array, 0, 50, 40_000]);
        add(&mut commands, &[array, 0, -5, 20]);
    }
    for kind in [26, 27, 100, -1] {
        add(&mut commands, &[kind, 1, 1, 0]);
    }
    commands.push(wait(0));

    // Ranges behind variables, and an expression as the target: it is after the value
    for _ in 0..60 {
        let (a, b) = (n.between(1, 20), n.between(1, 20));
        let operation = n.between(0, 11);
        let operand = n.between(0, 3);
        let (value, other) = (n.between(1, 9), n.between(-9, 9));
        let parameters = [3, a, b, operation, operand, value, other];
        commands.push(command(C::CONTROL_VARS, &parameters));
        let mut codes = expression(&mut n, 2);
        codes.splice(..0, [65]);
        codes.extend([1, 1]);
        // 700 or 701
        codes = [vec![48], constant(700), codes].concat();
        let codes = packed(&codes);
        let size = codes.len() as i32;
        let parameters = [&[4, 7, 0, operation, 0, value, 0, size][..], &codes].concat();
        commands.push(command(C::CONTROL_VARS, &parameters));
        commands.push(command(
            C::CONTROL_VARS,
            &[n.between(5, 7), a, b, 0, 0, 3, 0],
        ));
        commands.push(command(C::CONTROL_SWITCHES, &[n.between(0, 5), a, b, 2]));
    }
    commands.push(wait(20));
    for ldb_id in [2000, 2003] {
        let name = format!("operands-{ldb_id}");
        let events = vec![parallel(1, commands.clone())];
        let game = play(&name, ldb_id, MANIAC, 80, events);
        let is_date = |id: &i32| game.variables.get(*id) == 200_101;
        assert_eq!((100..700).filter(is_date).count(), 1);
    }
}

/// Conditions with an expression, with texts, and those about the program
#[test]
fn conditions() {
    let mut n = Numbers(31);
    let mut commands = numbers(&mut n);
    let mut next = 100;
    let mut add = |commands: &mut Vec<EventCommand>, text: &str, parameters: &[i32]| {
        commands.extend(branch(next, text, parameters));
        next += 2;
    };
    for _ in 0..60 {
        let codes = packed(&expression(&mut n, 3));
        let parameters = [&[16, 0, 0, 0, 0, codes.len() as i32][..], &codes].concat();
        add(&mut commands, "", &parameters);
    }
    add(&mut commands, "", &[16, 0, 0, 0, 0, 0]);
    add(&mut commands, "", &[16]);
    for what in -1..=5 {
        add(&mut commands, "", &[12, what, 0, 0, 0, 0]);
    }
    for text in ["", "Some"] {
        for operator in 0..=3 {
            for kinds in [0, 1, 0x10, 0x11, 0x20, 0x21, 0xF, 0xF0] {
                let (a, b) = (n.between(0, 9), n.between(0, 9));
                add(&mut commands, text, &[15, kinds, a, b, operator, 0]);
                add(&mut commands, text, &[15, kinds, a, b, operator | 0x100, 0]);
            }
        }
    }
    for character in [1, 2, 0, 99, 10001, 10005, 10006] {
        for silent in [0, 1, 2] {
            add(&mut commands, "", &[6, character, 2, 0, silent, 0]);
        }
    }
    commands.push(wait(1));
    for ldb_id in [2000, 2003] {
        let events = vec![parallel(1, commands.clone()), parallel(2, vec![wait(9)])];
        for (kind, options) in [("maniac", MANIAC), ("none", &[])] {
            let name = format!("conditions-{ldb_id}-{kind}");
            play(&name, ldb_id, options, 80, events.clone());
        }
    }
}

/// The condition that is met in one frame after a saved game was loaded
#[test]
fn loaded_games() {
    let mut commands = branch(100, "", &[12, 0, 0, 0, 0, 0]).to_vec();
    commands.push(wait(0));
    let database = state::party_database(2003);
    let case = Case {
        options: MANIAC,
        ..Case::new(
            "loaded",
            &database,
            vec![map_with(vec![parallel(1, commands)])],
        )
    };
    // The event asks in every second frame, so it comes too late after one of them
    let games = save_and_go_on(&case, &[70, 71]);
    let counts = games.iter().map(|game| game.variables.get(100));
    assert_eq!(counts.collect::<Vec<_>>(), [1, 0]);
}

/// All operations with arrays, also ones that overlap and some that do not exist
#[test]
fn arrays() {
    for seed in 1..=2 {
        let mut n = Numbers(40 + seed);
        let mut commands = numbers(&mut n);
        for number in 0..200 {
            let operation = n.between(-1, 24);
            // Variables 1 to 20 stay as they are
            let modes = n.one_of(&[0, 0, 0, 0x111, 0x222, 0x100, 0x010, 0x005]);
            let first = match modes & 0xF {
                0 => n.between(21, 60),
                1 => n.between(10, 20),
                _ => n.between(1, 9),
            };
            let length = match (modes >> 4) & 0xF {
                0 => n.between(-1, 15),
                1 => n.between(10, 20),
                _ => n.between(1, 9),
            };
            let other = match (modes >> 8) & 0xF {
                0 => n.between(30, 90),
                1 => n.between(10, 20),
                _ => n.between(1, 9),
            };
            let parameters = [operation, modes, first, length, other];
            commands.push(command(C::MANIAC_CONTROL_VAR_ARRAY, &parameters));
            if number % 5 == 4 {
                commands.push(wait(0));
                let first = n.between(21, 50);
                commands.extend(changing_numbers(&mut n, first, 9));
            }
        }
        commands.push(command(C::MANIAC_CONTROL_VAR_ARRAY, &[0, 0, 0, 5, 30]));
        for ldb_id in [2000, 2003] {
            let name = format!("arrays-{seed}-{ldb_id}");
            let events = vec![parallel(1, commands.clone())];
            play(&name, ldb_id, MANIAC, 100, events);
        }
    }
}

/// Makes events of loops, branches, jumps and other commands.
struct Flow<'a> {
    n: &'a mut Numbers,
    commands: Vec<EventCommand>,
    /// How many of ten commands are done by `Call command`
    called: u32,
    /// Sets the variables that called commands read
    setup: Vec<EventCommand>,
    next_variable: i32,
}

impl<'a> Flow<'a> {
    fn new(n: &'a mut Numbers, called: u32) -> Self {
        Self {
            n,
            commands: Vec::new(),
            called,
            setup: Vec::new(),
            next_variable: 2000,
        }
    }

    /// Puts numbers into variables for the whole game and returns the first one.
    fn variables(&mut self, values: &[i32]) -> i32 {
        let first = self.next_variable;
        self.next_variable += values.len() as i32;
        self.setup.extend(set_variables(first, values));
        first
    }

    fn push(&mut self, indent: i32, mut command: EventCommand) {
        command.indent = indent;
        if self.n.below(10) < self.called {
            command = self.call(&command);
        }
        self.commands.push(command);
    }

    fn command(&mut self, indent: i32, code: i32, parameters: &[i32]) {
        self.push(indent, command(code, parameters));
    }

    /// The `Call command` for another command, with one of the ways to write it
    fn call(&mut self, command: &EventCommand) -> EventCommand {
        // After it has skipped commands, the original looks for the variable of a loop in the
        // last one of these, also if that has less parameters
        let mut values = command.parameters.clone();
        values.resize(values.len().max(5), 0);
        let values = &values;
        let length = values.len() as i32;
        let (mut modes, mut code) = (0, command.code);
        if self.n.below(4) == 0 {
            (modes, code) = (1, self.variables(&[code]));
        }
        let mut called_length = length;
        if self.n.below(4) == 0 {
            (modes, called_length) = (modes | 0x100, self.variables(&[length]));
        }
        let mut parameters = match self.n.below(4) {
            0 => vec![modes, code, self.variables(values), called_length, 0],
            1 => {
                let first = self.variables(values);
                let first = self.variables(&[first]);
                vec![modes | 0x10, code, first, called_length, 0]
            }
            2 => {
                let mut kinds = vec![0; values.len().div_ceil(4)];
                let mut own = Vec::new();
                for (index, value) in values.iter().enumerate() {
                    if self.n.below(4) == 0 {
                        kinds[index / 4] |= 1 << (index % 4 * 4);
                        own.push(self.variables(&[*value]));
                    } else {
                        own.push(*value);
                    }
                }
                // The kinds are after the values, some more can follow
                modes = modes & 0xF | 0x30;
                [&[modes, code, 5 + length, length, 0][..], &own, &kinds].concat()
            }
            _ => {
                modes |= 0x40;
                let codes: Vec<u8> = values.iter().flat_map(|value| constant(*value)).collect();
                [&[modes & 0xFF, code, 0, 0, 0][..], &packed(&codes)].concat()
            }
        };
        if modes & 0xF0 < 0x20 && self.n.below(3) == 0 {
            // It can be left out. The original looks for it when the values are in the command
            while parameters.len() > 4 && parameters.last() == Some(&0) {
                parameters.pop();
            }
        }
        text_command(
            C::MANIAC_CALL_COMMAND,
            command.indent,
            &command.string,
            &parameters,
        )
    }

    /// Adds 1 to a variable
    fn count(&mut self, indent: i32) {
        let id = self.n.between(100, 130);
        self.push(indent, count(id));
    }

    fn block(&mut self, indent: i32, is_in_loop: bool) {
        for _ in 0..self.n.between(1, 5) {
            self.statement(indent, is_in_loop);
        }
    }

    fn statement(&mut self, indent: i32, is_in_loop: bool) {
        let kind = match indent {
            0..4 => self.n.below(16),
            _ => 8 + self.n.below(8),
        };
        match kind {
            0..=3 => {
                let kind = self.n.one_of(&[0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, -1]);
                let modes = self.n.one_of(&[0, 0, 1, 0x10, 0x11]);
                let compared = self.n.between(0, 5);
                let argument = |n: &mut Numbers, mode| match mode {
                    0 => n.between(-1, 6),
                    // With counters, so that a loop can end
                    _ => n.between(100, 130),
                };
                let first = argument(self.n, modes & 0xF);
                let last = argument(self.n, modes >> 4);
                let variable = self.n.one_of(&[0, 131, 132, 133]);
                let mut parameters = vec![kind, modes | compared << 8, first, last, variable];
                if kind == 0 && self.n.below(2) == 0 {
                    parameters.clear();
                }
                self.command(indent, C::LOOP, &parameters);
                self.block(indent + 1, true);
                // Not all of them end by themselves
                let id = self.n.between(100, 130);
                let limit = self.n.between(10, 300);
                self.command(indent + 1, C::CONTROL_VARS, &[0, id, id, 1, 0, 1, 0]);
                let is_enough = [1, id, 0, limit, 1, 0];
                self.command(indent + 1, C::CONDITIONAL_BRANCH, &is_enough);
                self.command(indent + 2, C::CONTROL_VARS, &[0, id, id, 0, 0, 0, 0]);
                self.command(indent + 2, C::BREAK_LOOP, &[]);
                self.command(indent + 1, C::END_BRANCH, &[]);
                self.command(indent, C::END_LOOP, &parameters);
            }
            4..=7 => {
                let (id, limit) = (self.n.between(100, 130), self.n.between(0, 8));
                let compared = self.n.between(0, 5);
                match self.n.below(3) {
                    0 => {
                        let codes = [vec![58, 52, 8], constant(id), vec![1, 3, 1, 1]].concat();
                        let codes = packed(&codes);
                        let start = [16, 0, 0, 0, 0, codes.len() as i32];
                        let parameters = [&start[..], &codes].concat();
                        self.command(indent, C::CONDITIONAL_BRANCH, &parameters);
                    }
                    _ => {
                        let parameters = [1, id, 0, limit, compared, 0];
                        self.command(indent, C::CONDITIONAL_BRANCH, &parameters);
                    }
                }
                self.block(indent + 1, is_in_loop);
                if self.n.below(2) == 0 {
                    self.command(indent, C::ELSE_BRANCH, &[]);
                    self.block(indent + 1, is_in_loop);
                }
                self.command(indent, C::END_BRANCH, &[]);
            }
            8..=10 => self.count(indent),
            11 => {
                let label = self.n.between(1, 6);
                self.command(indent, C::LABEL, &[label]);
            }
            12 if self.n.below(4) == 0 => {
                let label = self.n.between(1, 6);
                self.command(indent, C::JUMP_TO_LABEL, &[label]);
            }
            13 => {
                let id = self.n.between(1, 2);
                self.command(indent, C::CALL_EVENT, &[0, id]);
            }
            14 if is_in_loop && self.n.below(3) == 0 => self.command(indent, C::BREAK_LOOP, &[]),
            15 => {
                let tenths = self.n.between(0, 1);
                self.push(indent, wait(tenths));
            }
            _ => {
                let id = self.n.between(100, 130);
                self.command(indent, C::CONTROL_VARS, &[0, id, id, 2, 3, 0, 9]);
            }
        }
    }
}

/// Two events of this kind for a game, one of them with an end
fn flow_events(seed: u32, called: u32) -> Vec<Event> {
    let mut n = Numbers(seed);
    let mut events = Vec::new();
    for id in 1..=2 {
        let mut flow = Flow::new(&mut n, called);
        flow.next_variable += id * 5000;
        for _ in 0..6 {
            flow.statement(0, false);
        }
        flow.push(0, wait(0));
        if id == 2 && flow.n.below(3) == 0 {
            flow.push(0, command(C::ERASE_EVENT, &[]));
        }
        let commands = [flow.setup, flow.commands].concat();
        events.push(parallel(id, commands));
    }
    events
}

/// Loops of the patch inside each other, with branches, jumps and events that are called
#[test]
fn loops() {
    for seed in 1..=12 {
        let name = format!("loops-{seed}");
        play(&name, 2003, MANIAC, 120, flow_events(100 + seed, 0));
    }
    // Without the patch they are endless
    for seed in 1..=4 {
        let name = format!("loops-{seed}-none");
        play(&name, 2003, &[], 60, flow_events(100 + seed, 0));
    }
}

/// The same with commands that other commands stand for
#[test]
fn called_commands() {
    for seed in 1..=16 {
        let name = format!("called-{seed}");
        let called = [2, 5, 10][seed as usize % 3];
        play(&name, 2003, MANIAC, 120, flow_events(200 + seed, called));
    }
    play("called-none", 2003, &[], 60, flow_events(201, 5));
}

/// A `Call command` with parameters that nobody knows runs itself again.
#[test]
fn called_commands_without_end() {
    for (name, mode) in [("two", 0x20), ("last", 0xF0)] {
        let call = command(C::MANIAC_CALL_COMMAND, &[mode, C::CONTROL_VARS, 0, 0, 0]);
        let commands = vec![wait(1), call, count(100), wait(5)];
        let name = format!("called-{name}");
        play(&name, 2003, MANIAC, 60, vec![parallel(1, commands)]);
    }
}

/// The branch for an actor that does not exist, when it comes from `Call command` and skips over
/// other commands of this kind
#[test]
fn called_branches_of_missing_actors() {
    let call = |indent, code: i32, values: &[i32]| {
        let codes: Vec<u8> = values.iter().flat_map(|value| constant(*value)).collect();
        let parameters = [&[0x40, code, 0, 0, 0][..], &packed(&codes)].concat();
        text_command(C::MANIAC_CALL_COMMAND, indent, "", &parameters)
    };
    let mut commands = vec![];
    for (variable, actor) in [(1, 1), (3, 99), (5, 0)] {
        commands.extend([
            call(0, C::CONDITIONAL_BRANCH, &[5, actor, 2, 1, 0, 0]),
            call(1, C::CONTROL_VARS, &[0, variable, variable, 1, 0, 1, 0]),
            command(C::ELSE_BRANCH, &[]),
            count_in(1, variable + 1),
            command(C::END_BRANCH, &[]),
        ]);
    }
    commands.push(wait(5));
    let events = vec![parallel(1, commands)];
    let game = play("missing-actors", 2003, MANIAC, 20, events);
    let is_met = [1, 2, 3, 4, 5, 6].map(|id| game.variables.get(id) > 0);
    assert_eq!(is_met, [true, false, false, true, false, true]);
}

/// Texts and choices that `Call command` makes, also when the texts belong to another command
#[test]
fn called_messages() {
    for seed in 1..=6 {
        let mut n = Numbers(300 + seed);
        let mut flow = Flow::new(&mut n, [3, 6, 10][seed as usize % 3]);
        for number in 0..12 {
            let has_text = flow.n.below(4) != 0;
            if has_text {
                let text = format!("Text {number}");
                flow.push(0, text_command(C::SHOW_MESSAGE, 0, &text, &[]));
                for line in 0..flow.n.below(4) {
                    let text = format!("Line {line}");
                    flow.push(0, text_command(C::SHOW_MESSAGE_2, 0, &text, &[]));
                }
            }
            let options = flow.n.between(1, 4);
            let cancel = flow.n.between(0, 5);
            if !has_text || flow.n.below(4) != 0 {
                flow.push(0, text_command(C::SHOW_CHOICE, 0, "Choices", &[cancel]));
                for option in 0..options {
                    let text = format!("Option {option}");
                    flow.push(0, text_command(C::SHOW_CHOICE_OPTION, 0, &text, &[option]));
                    flow.count(1);
                }
                if cancel == 5 {
                    flow.push(0, text_command(C::SHOW_CHOICE_OPTION, 0, "", &[4]));
                    flow.count(1);
                }
                flow.command(0, C::SHOW_CHOICE_END, &[]);
            } else {
                let digits = flow.n.between(1, 3);
                flow.command(0, C::INPUT_NUMBER, &[digits, 140]);
            }
            flow.count(0);
        }
        let commands = [flow.setup, flow.commands].concat();
        let mut database = state::party_database(2003);
        database.system.ldb_id = 2003;
        compare_with_original(&Case {
            frames: 500,
            keys: taps,
            options: MANIAC,
            ..Case::new(
                &format!("called-messages-{seed}"),
                &database,
                vec![map_with(vec![event(
                    1,
                    5,
                    5,
                    EventPage::TRIGGER_AUTO_START,
                    commands,
                )])],
            )
        });
    }
}

/// An event that turns patches on and off for itself
#[test]
fn interpreter_flags() {
    let flag = |name: &str, parameters: &[i32]| {
        text_command(C::EASYRPG_SET_INTERPRETER_FLAG, 0, name, parameters)
    };
    let expression = |target| evaluate(target, &[48, 1, 3, 1, 4]);
    let mut commands = vec![
        set_variable(1, 1),
        set_variable(2, 0),
        expression(10),
        flag("Maniac", &[0, 1]),
        expression(11),
        wait(1),
        expression(12),
        command(C::CALL_EVENT, &[0, 3]),
        // The first one stays, too
        flag("maniac", &[1, 2]),
        expression(13),
        flag("", &[0, 0, 3]),
        flag("", &[0, 0]),
        flag("nothing", &[0, 1]),
        flag("", &[0, 1, 9]),
        flag("", &[0, 1, 0]),
        expression(14),
    ];
    for name in [
        "destiny",
        "common-this",
        "pic-unlock",
        "key-patch",
        "rpg2k3-cmds",
        "RPG2K3-commands",
        "rpg2k-battle",
    ] {
        commands.extend([flag(name, &[1, 1]), expression(15), flag(name, &[0, 0])]);
        commands.extend([wait(0), expression(16)]);
    }
    commands.push(wait(3));
    let other = vec![
        flag("maniac", &[0, 0]),
        evaluate(20, &[1, 7]),
        flag("nothing", &[0, 1]),
        evaluate(21, &[1, 7]),
        wait(2),
    ];
    let called = vec![expression(17), wait(1), expression(18)];
    let events = vec![
        parallel(1, commands),
        parallel(2, other),
        event(3, 4, 4, EventPage::TRIGGER_ACTION, called),
    ];
    const SETS: [(&str, &[&str]); 4] = [
        ("none", &[]),
        ("easyrpg", &["--patch-easyrpg"]),
        ("both", &["--patch-easyrpg", "--patch-maniac"]),
        ("maniac", &["--patch-maniac"]),
    ];
    for ldb_id in [2000, 2003] {
        for (name, options) in SETS {
            let name = format!("flags-{ldb_id}-{name}");
            play(&name, ldb_id, options, 80, events.clone());
        }
    }
}

/// The flags of an event also count when the pages are chosen after it. The page of event 2 needs
/// the second timer, which only the commands of 2003 know: without them the timer does not matter.
#[test]
fn flags_and_pages() {
    let flag = text_command(C::EASYRPG_SET_INTERPRETER_FLAG, 0, "rpg2k3-cmds", &[0, 0]);
    let commands = vec![
        command(C::TIMER_OPERATION, &[0, 0, 100, 0, 0, 1]),
        wait(2),
        flag,
        // This changes variable 5 at the start of each frame
        command(C::KEY_INPUT_PROC, &[5, 1, 0, 1, 0]),
        wait(2),
    ];
    let mut other = event(2, 4, 4, EventPage::TRIGGER_ACTION, vec![]);
    other.pages.push(EventPage {
        id: 2,
        trigger: EventPage::TRIGGER_PARALLEL,
        event_commands: vec![count(6), wait(0)],
        condition: EventPageCondition {
            flags: EventPageConditionFlags {
                variable: true,
                timer2: true,
                ..Default::default()
            },
            variable_id: 5,
            compare_operator: 1,
            timer2_sec: 10,
            ..Default::default()
        },
        ..other.pages[0].clone()
    });
    let events = vec![parallel(1, commands), other];
    let game = play("flags-pages", 2003, &["--patch-easyrpg"], 60, events);
    assert!(game.variables.get(6) > 0);
}
