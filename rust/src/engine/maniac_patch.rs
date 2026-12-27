//! What the commands of the Maniac patch share: `src/maniac_patch.cpp` without the global save
//! ([`super::global_save`]).

use super::game::{Game, InterpreterId};
use super::input::Input;
use super::interpreter::control_variables;
use super::keys::Key;
use super::output;
use super::variables::Op;

/// The operations of an expression
mod op {
    pub const NULL: u8 = 0;
    pub const U8: u8 = 1;
    pub const U16: u8 = 2;
    pub const S32: u8 = 3;
    pub const UX8: u8 = 4;
    pub const UX16: u8 = 5;
    pub const SX32: u8 = 6;
    pub const VAR: u8 = 8;
    pub const SWITCH: u8 = 9;
    pub const VAR_INDIRECT: u8 = 13;
    pub const SWITCH_INDIRECT: u8 = 14;
    pub const ARRAY: u8 = 19;
    pub const NEGATE: u8 = 24;
    pub const NOT: u8 = 25;
    pub const FLIP: u8 = 26;
    pub const ASSIGN: u8 = 34;
    /// The first and the last that change a value with an operation. They are in the order of
    /// those that only calculate.
    pub const ADD_INPLACE: u8 = 35;
    pub const SHIFT_RIGHT_INPLACE: u8 = 44;
    pub const ADD: u8 = 48;
    pub const SUB: u8 = 49;
    pub const MUL: u8 = 50;
    pub const DIV: u8 = 51;
    pub const MOD: u8 = 52;
    pub const BIT_OR: u8 = 53;
    pub const BIT_AND: u8 = 54;
    pub const BIT_XOR: u8 = 55;
    pub const SHIFT_LEFT: u8 = 56;
    pub const SHIFT_RIGHT: u8 = 57;
    pub const EQUAL: u8 = 58;
    pub const GREATER_EQUAL: u8 = 59;
    pub const LESS_EQUAL: u8 = 60;
    pub const GREATER: u8 = 61;
    pub const LESS: u8 = 62;
    pub const NOT_EQUAL: u8 = 63;
    pub const OR: u8 = 64;
    pub const AND: u8 = 65;
    pub const RANGE: u8 = 66;
    pub const SUBSCRIPT: u8 = 67;
    pub const TERNARY: u8 = 72;
    pub const FUNCTION: u8 = 78;
}

/// How deep the operations of an expression can be inside each other. The original has no limit
/// and crashes when its stack is full.
const MAX_DEPTH: usize = 500;

/// How many values the ranges and lists of an expression can make together. The original has no
/// limit and asks for as much memory as the numbers say.
const MAX_VALUES: usize = 1 << 22;

/// The result of an operation. Most are one number; lists, ranges and what is read or written
/// with them can have any length, also none.
enum Values {
    One(i32),
    Many(Vec<i32>),
}

impl Values {
    fn as_slice(&self) -> &[i32] {
        match self {
            Values::One(value) => std::slice::from_ref(value),
            Values::Many(values) => values,
        }
    }

    fn first(&self) -> i32 {
        self.get(0)
    }

    /// 0 where there is none
    fn get(&self, index: usize) -> i32 {
        self.as_slice().get(index).copied().unwrap_or(0)
    }

    fn map(self, mut change: impl FnMut(i32) -> i32) -> Self {
        match self {
            Values::One(value) => Values::One(change(value)),
            Values::Many(mut values) => {
                for value in &mut values {
                    *value = change(*value);
                }
                Values::Many(values)
            }
        }
    }
}

/// What an assignment changes (`ProcessAssignmentRet`): the variables or switches with these
/// IDs, or nothing with [`op::NULL`].
struct Target {
    op: u8,
    ids: Values,
}

impl Target {
    /// `fetch` for one ID
    fn read(&self, game: &Game, id: i32) -> i32 {
        read(game, self.op, id).unwrap_or_else(|| {
            output::warning(format_args!(
                "Maniac: Expression assignment {} is not a lvalue",
                self.op
            ));
            0
        })
    }

    /// `assign` for one ID: returns what an operation around it sees, the value without the
    /// limits of variables and switches.
    fn write(&self, game: &mut Game, id: i32, value: i32) -> i32 {
        let is_variable = match self.op {
            op::VAR | op::VAR_INDIRECT => true,
            op::SWITCH | op::SWITCH_INDIRECT => false,
            _ => return 0,
        };
        let id = match self.op {
            op::VAR | op::SWITCH => id,
            // The number of a switch goes through two variables here, and through one when it is
            // read. That of a variable goes through two in both.
            _ => game.variables.get_indirect(id),
        };
        if is_variable {
            game.map.set_need_refresh_for_var_change(id);
            game.variables.op(id, Op::Set, value);
        } else {
            game.map.set_need_refresh_for_switch_change(id);
            game.switches.set(id, value > 0);
        }
        value
    }

    fn assign(self, game: &mut Game, values: &Values) -> Values {
        let ids = self.ids.as_slice().iter().enumerate();
        let mut written = ids.map(|(index, id)| self.write(game, *id, values.get(index)));
        match self.ids {
            Values::One(_) => Values::One(written.next().unwrap_or(0)),
            Values::Many(_) => Values::Many(written.collect()),
        }
    }

    /// `assign_op`: all values are read before the first one is written.
    fn change(self, game: &mut Game, operation: u8, values: &Values) -> Values {
        let ids = self.ids.as_slice().iter().enumerate();
        let mut changed = ids.map(|(index, id)| {
            calculate(operation, self.read(game, *id), values.get(index)).unwrap_or(0)
        });
        let changed = match self.ids {
            Values::One(_) => Values::One(changed.next().unwrap_or(0)),
            Values::Many(_) => Values::Many(changed.collect()),
        };
        self.assign(game, &changed)
    }
}

/// The variable or switch that an operation names with an ID
fn read(game: &Game, operation: u8, id: i32) -> Option<i32> {
    Some(match operation {
        op::VAR => game.variables.get(id),
        op::SWITCH => game.switches.get(id).into(),
        op::VAR_INDIRECT => game.variables.get_indirect(id),
        op::SWITCH_INDIRECT => game.switches.get(game.variables.get(id)).into(),
        _ => return None,
    })
}

/// The operations with two numbers. `None` for all others.
fn calculate(operation: u8, a: i32, b: i32) -> Option<i32> {
    Some(match operation {
        op::ADD => a.saturating_add(b),
        op::SUB => a.saturating_sub(b),
        op::MUL => a.saturating_mul(b),
        // i32::MIN / -1 stops the original on x86, here it wraps like on ARM
        op::DIV if b == 0 => a,
        op::DIV => a.wrapping_div(b),
        op::MOD if b == 0 => 0,
        op::MOD => a.wrapping_rem(b),
        op::BIT_OR => a | b,
        op::BIT_AND => a & b,
        op::BIT_XOR => a ^ b,
        // Only the lowest five bits of the second one count, as the processors do it
        op::SHIFT_LEFT => a.wrapping_shl(b as u32),
        op::SHIFT_RIGHT => (a as u32).wrapping_shr(b as u32) as i32,
        op::EQUAL => i32::from(a == b),
        op::GREATER_EQUAL => i32::from(a >= b),
        op::LESS_EQUAL => i32::from(a <= b),
        op::GREATER => i32::from(a > b),
        op::LESS => i32::from(a < b),
        op::NOT_EQUAL => i32::from(a != b),
        _ => return None,
    })
}

/// An expression while it runs. Its operations come before what they work with. What is not
/// needed, such as one side of a ternary, is read with `execute` false: then nothing is changed
/// and no random number is drawn, but values are read, with their warnings.
struct Expression<'a> {
    game: &'a mut Game,
    id: InterpreterId,
    /// Four codes in each number, the lowest byte first
    codes: &'a [i32],
    /// Of the next code
    position: usize,
    depth: usize,
    /// How many values can still be made
    room: usize,
}

impl<'a> Expression<'a> {
    fn new(game: &'a mut Game, id: InterpreterId, codes: &'a [i32]) -> Self {
        Self {
            game,
            id,
            codes,
            position: 0,
            depth: 0,
            room: MAX_VALUES,
        }
    }

    fn peek(&self) -> Option<u8> {
        let codes = self.codes.get(self.position / 4)?;
        Some(codes.to_le_bytes()[self.position % 4])
    }

    fn next_code(&mut self) -> Option<u8> {
        let code = self.peek()?;
        self.position += 1;
        Some(code)
    }

    /// The original reads on behind the end where this is 0.
    fn next_or_0(&mut self) -> i32 {
        self.next_code().map_or(0, i32::from)
    }

    /// A number of this many bytes, 0 if there are not enough of them
    fn number(&mut self, size: usize) -> i32 {
        let mut bytes = [0; 4];
        for byte in &mut bytes[..size] {
            let Some(next) = self.next_code() else {
                return 0;
            };
            *byte = next;
        }
        i32::from_le_bytes(bytes)
    }

    /// `Process`
    fn values(&mut self, execute: bool) -> Values {
        let Some(operation) = self.next_code() else {
            return Values::One(0);
        };
        if self.depth == MAX_DEPTH {
            self.position = self.codes.len() * 4;
            return Values::One(0);
        }
        self.depth += 1;
        let values = self.operation(operation, execute);
        self.depth -= 1;
        values
    }

    /// `eval1`
    fn value(&mut self, execute: bool) -> i32 {
        self.values(execute).first()
    }

    fn operation(&mut self, operation: u8, execute: bool) -> Values {
        let value = match operation {
            op::NULL => 0,
            op::U8 | op::UX8 => self.number(1),
            op::U16 | op::UX16 => self.number(2),
            op::S32 | op::SX32 => self.number(4),
            op::VAR | op::SWITCH | op::VAR_INDIRECT | op::SWITCH_INDIRECT => {
                let ids = self.values(execute);
                return ids.map(|id| read(self.game, operation, id).unwrap_or(0));
            }
            op::ARRAY => return self.list(execute),
            op::NEGATE => self.value(execute).wrapping_neg(),
            op::NOT => i32::from(self.value(execute) == 0),
            op::FLIP => !self.value(execute),
            op::ASSIGN => {
                let target = self.target(execute);
                let values = self.values(execute);
                if execute {
                    return target.assign(self.game, &values);
                }
                return values;
            }
            op::ADD_INPLACE..=op::SHIFT_RIGHT_INPLACE => {
                let target = self.target(execute);
                let values = self.values(execute);
                if execute {
                    let operation = operation - op::ADD_INPLACE + op::ADD;
                    return target.change(self.game, operation, &values);
                }
                0
            }
            op::ADD..=op::NOT_EQUAL => {
                let (a, b) = (self.value(execute), self.value(execute));
                calculate(operation, a, b).unwrap_or(0)
            }
            op::OR => {
                let first = self.value(execute) != 0;
                let second = self.value(execute && !first) != 0;
                i32::from(first || second)
            }
            op::AND => {
                let first = self.value(execute) != 0;
                let second = self.value(execute && first) != 0;
                i32::from(first && second)
            }
            op::RANGE => {
                let (first, last) = (self.value(execute), self.value(execute));
                return Values::Many(self.range(first, last));
            }
            op::SUBSCRIPT => {
                let values = self.values(execute);
                let index = self.value(execute);
                usize::try_from(index).map_or(0, |index| values.get(index))
            }
            op::TERNARY => {
                let condition = self.value(execute) != 0;
                let first = self.values(execute && condition);
                let second = self.values(execute && !condition);
                return if condition { first } else { second };
            }
            op::FUNCTION => self.function(execute),
            _ => {
                output::warning(format_args!(
                    "Maniac: Expression contains unsupported operation {operation}"
                ));
                0
            }
        };
        Values::One(value)
    }

    /// `ProcessAssignment`
    fn target(&mut self, execute: bool) -> Target {
        let op = match self.peek() {
            Some(op @ (op::VAR | op::SWITCH | op::VAR_INDIRECT | op::SWITCH_INDIRECT)) => {
                self.position += 1;
                op
            }
            _ => op::NULL,
        };
        Target {
            op,
            ids: self.values(execute),
        }
    }

    fn list(&mut self, execute: bool) -> Values {
        let mut count = self.next_or_0();
        if count & 0x80 != 0 {
            count = self.number(4);
        }
        let mut list = Vec::new();
        for _ in 0..count {
            if self.room == 0 {
                break;
            }
            let values = self.values(execute);
            let values = values.as_slice();
            // One more, so that a list of empty lists ends too
            self.room = self.room.saturating_sub(values.len() + 1);
            list.extend_from_slice(values);
        }
        Values::Many(list)
    }

    /// Counts down if the last one is smaller.
    fn range(&mut self, first: i32, last: i32) -> Vec<i32> {
        let count = (first.abs_diff(last) as usize)
            .saturating_add(1)
            .min(self.room);
        self.room -= count;
        if first <= last {
            (first..=last).take(count).collect()
        } else {
            (last..=first).rev().take(count).collect()
        }
    }

    fn function(&mut self, execute: bool) -> i32 {
        use control_variables as of;

        let (function, count) = (self.next_or_0(), self.next_or_0());
        if count & 0x80 != 0 {
            output::warning(format_args!(
                "Maniac: Expression func long args unsupported"
            ));
            return 0;
        }
        let wanted = match function {
            6 | 14 => 1,
            0..=5 | 7 | 8 | 12 | 13 | 20..=22 => 2,
            9..=11 | 15..=18 => 3,
            19 => 4,
            _ => {
                output::warning(format_args!("Maniac: Expression Unknown Func {function}"));
                for _ in 0..count {
                    self.value(execute);
                }
                return 0;
            }
        };
        if count != wanted {
            // The arguments stay where they are and count as the next values
            return 0;
        }
        let mut arguments = [0; 4];
        for argument in &mut arguments[..wanted as usize] {
            *argument = self.value(execute);
        }
        let [a, b, c, d] = arguments;
        let game = &mut *self.game;
        match function {
            0 | 19..=22 if !execute => 0,
            0 => of::random(game, b, a),
            1 => of::item(game, b, a),
            2 => of::event(game, self.id, b, a),
            3 => of::actor(game, b, a),
            4 => of::party(game, b, a),
            5 => of::enemy(game, b, a),
            6 => of::other(game, a),
            7 => of::pow(a, b),
            8 => of::sqrt(a, b),
            9 => of::sin(a, b, c),
            10 => of::cos(a, b, c),
            11 => of::atan2(a, b, c),
            12 => a.min(b),
            13 => a.max(b),
            14 => a.wrapping_abs(),
            15 => of::clamp(a, b, c),
            16 => of::muldiv(a, b, c),
            17 => of::divmul(a, b, c),
            18 => of::between(a, b, c),
            19 => of::lerp(a, b, c, d),
            20 => of::array_sum(game, a, b),
            21 => of::array_min(game, a, b),
            _ => of::array_max(game, a, b),
        }
    }
}

/// `ParseExpression`: runs the operations of an expression. They can change variables and draw
/// random numbers.
pub fn parse_expression(game: &mut Game, id: InterpreterId, codes: &[i32]) -> i32 {
    Expression::new(game, id, codes).value(true)
}

/// `ParseExpressions`: the values of expressions that follow each other. One without a value,
/// such as an empty list, is left out.
pub fn parse_expressions(game: &mut Game, id: InterpreterId, codes: &[i32]) -> Vec<i32> {
    let mut expression = Expression::new(game, id, codes);
    let mut results = Vec::new();
    if codes.is_empty() {
        return results;
    }
    loop {
        // Each one has its own limit
        expression.room = MAX_VALUES;
        results.extend(expression.values(true).as_slice().first());
        if matches!(expression.peek(), None | Some(op::NULL)) {
            return results;
        }
    }
}

/// `GetKeyRange`: the keys that the patch puts into variables, in its order. The last five are
/// buttons of a mouse, which are never pressed here.
pub fn key_range(input: &Input) -> [bool; 50] {
    use Key::*;
    #[rustfmt::skip]
    const KEYS: [Key; 45] = [
        A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
        N0, N1, N2, N3, N4, N5, N6, N7, N8, N9,
        LEFT, UP, RIGHT, DOWN, RETURN, SHIFT, CTRL, ALT, SPACE,
    ];
    let is_pressed = |key| input.raw_pressed.contains(key);
    std::array::from_fn(|index| {
        KEYS.get(index).is_some_and(|key| {
            is_pressed(*key)
                || match key {
                    SHIFT => is_pressed(LSHIFT) || is_pressed(RSHIFT),
                    CTRL => is_pressed(LCTRL) || is_pressed(RCTRL),
                    ALT => is_pressed(LALT) || is_pressed(RALT),
                    _ => false,
                }
        })
    })
}

/// `CheckString`: 0 equal, 1 different, 2 the left one contains the right one, 3 it does not.
/// Of upper case letters only those of ASCII can count as lower case ones.
pub fn check_string(left: &str, right: &str, operator: i32, ignore_case: bool) -> bool {
    if ignore_case {
        let (left, right) = (left.to_ascii_lowercase(), right.to_ascii_lowercase());
        return check_string(&left, &right, operator, false);
    }
    match operator {
        0 => left == right,
        1 => left != right,
        2 => left.contains(right),
        3 => !left.contains(right),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing;
    use super::*;

    const ID: InterpreterId = InterpreterId::Foreground;

    fn game() -> Game {
        let mut game = testing::game(vec![]);
        game.env.config.patch_maniac = 1;
        for id in 1..=9 {
            game.variables.op(id, Op::Set, id * 10);
        }
        game
    }

    fn packed(codes: &[u8]) -> Vec<i32> {
        let parts = codes.chunks(4).map(|part| {
            let mut bytes = [0; 4];
            bytes[..part.len()].copy_from_slice(part);
            i32::from_le_bytes(bytes)
        });
        parts.collect()
    }

    fn value(game: &mut Game, codes: &[u8]) -> i32 {
        parse_expression(game, ID, &packed(codes))
    }

    #[test]
    fn numbers_and_operations() {
        let game = &mut game();
        for (codes, expected) in [
            (&[][..], 0),
            (&[1, 200], 200),
            (&[2, 1, 2], 513),
            (&[3, 254, 255, 255, 255], -2),
            // Ends inside a number
            (&[3, 1, 1, 1], 0),
            (&[8, 1, 3], 30),
            (&[24, 8, 1, 3], -30),
            (&[25, 0], 1),
            (&[26, 1, 5], -6),
            (&[48, 1, 3, 1, 4], 7),
            (&[51, 1, 7, 0], 7),
            (&[52, 1, 7, 0], 0),
            (&[56, 1, 1, 1, 33], 2),
            (&[57, 24, 1, 1, 1, 28], 15),
            (&[60, 1, 3, 1, 3], 1),
            (&[67, 66, 1, 9, 1, 5, 1, 1], 8),
            (&[67, 19, 2, 1, 9, 1, 5, 1, 2], 0),
            (&[72, 0, 1, 5, 1, 6], 6),
            // Pow, Clamp, Sin of 30 degrees * 1000, SumArray
            (&[78, 7, 2, 1, 3, 1, 4], 81),
            (&[78, 15, 3, 1, 3, 1, 4, 1, 9], 4),
            (&[78, 9, 3, 1, 30, 0, 2, 0xE8, 3], 499),
            (&[78, 20, 2, 1, 2, 1, 3], 90),
            // Another number of arguments
            (&[78, 7, 1, 1, 3], 0),
            (&[99], 0),
        ] {
            assert_eq!(value(game, codes), expected, "{codes:?}");
        }
    }

    #[test]
    fn assignments() {
        let game = &mut game();
        // v[1..=3] = {5, 6}: the third one becomes 0
        value(game, &[34, 8, 66, 1, 1, 1, 3, 19, 2, 1, 5, 1, 6]);
        assert_eq!([1, 2, 3].map(|id| game.variables.get(id)), [5, 6, 0]);
        // 0 && (v[4] += 1), 1 || (v[4] += 1), 1 && (v[5] += 1)
        assert_eq!(value(game, &[65, 0, 35, 8, 1, 4, 1, 1]), 0);
        assert_eq!(value(game, &[64, 1, 1, 35, 8, 1, 4, 1, 1]), 1);
        assert_eq!(value(game, &[65, 1, 1, 35, 8, 1, 5, 1, 1]), 1);
        assert_eq!([4, 5].map(|id| game.variables.get(id)), [40, 51]);
        // The result does not know the limits of the variable
        let large = value(game, &[37, 8, 1, 6, 3, 0, 0, 0, 64]);
        assert_eq!(large, i32::MAX);
        assert_eq!(value(game, &[34, 9, 1, 2, 1, 7]), 7);
        assert!(game.switches.get(2));
        // A number is no place
        assert_eq!(value(game, &[35, 1, 2, 1, 7]), 0);
    }

    #[test]
    fn some_expressions_after_each_other() {
        let game = &mut game();
        let codes = [1, 7, 19, 0, 8, 1, 2, 48, 1, 1, 1, 1, 0, 1, 9];
        // The empty list has no value, and 0 is the end
        assert_eq!(parse_expressions(game, ID, &packed(&codes)), [7, 20, 2]);
        assert_eq!(parse_expressions(game, ID, &[]), []);
        assert_eq!(parse_expressions(game, ID, &[0]), [0]);
    }

    /// None of these ends the program or takes all of its memory.
    #[test]
    fn damaged_expressions() {
        let game = &mut game();
        assert_eq!(value(game, &vec![24; 100_000]), 0);
        assert_eq!(value(game, &vec![66; 100_000]), 0);
        let everything = [66, 3, 0, 0, 0, 128, 3, 255, 255, 255, 127];
        assert_eq!(value(game, &everything), i32::MIN);
        let list = [[19, 0xFF, 255, 255, 255, 127].as_slice(), &everything].concat();
        assert_eq!(value(game, &list), i32::MIN);
        assert_eq!(value(game, &[19, 0x80, 255, 255, 255, 127, 19, 0]), 0);
        assert_eq!(value(game, &[78]), 0);
        assert_eq!(value(game, &[78, 20, 2, 0, 3, 255, 255, 255, 127]), 450);
    }

    #[test]
    fn texts() {
        for (left, right, operator, ignore_case, expected) in [
            ("Hero", "Hero", 0, false, true),
            ("Hero", "hero", 0, false, false),
            ("Hero", "hERO", 0, true, true),
            ("Ärger", "ärger", 0, true, false),
            ("Hero", "her", 1, false, true),
            ("Hero", "er", 2, false, true),
            ("Hero", "ER", 3, true, false),
            ("Hero", "", 2, false, true),
            ("Hero", "Hero", 4, false, false),
        ] {
            let result = check_string(left, right, operator, ignore_case);
            assert_eq!(result, expected, "{left} {right} {operator}");
        }
    }

    #[test]
    fn keys() {
        let mut game = game();
        for key in [Key::A, Key::N9, Key::RETURN, Key::RSHIFT, Key::SPACE] {
            game.input.raw_pressed.set(key, true);
        }
        let pressed = key_range(&game.input);
        let pressed = (0..50).filter(|index| pressed[*index]);
        assert_eq!(pressed.collect::<Vec<_>>(), [0, 35, 40, 41, 44]);
    }
}
