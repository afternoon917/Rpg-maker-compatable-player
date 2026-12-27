//! The variables of a game: `src/game_variables.cpp`.
//!
//! The original has one function for every pair of operation and kind of
//! operand. Here the operation is a parameter ([`Op`]).

use std::cell::Cell;
use std::fmt;
use std::rc::Rc;

use super::output;
use super::rand::Rand;

/// Called with the id and the new value before a variable is written: `false`
/// keeps the old value. Not called by operations that copy or reorder variables
/// (sort, shuffle, swap, reverse, dereference).
pub type WriteHook = Rc<dyn Fn(&mut Variables, i32, i32) -> bool>;

/// How the old value and the operand become the new value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Set,
    Add,
    Sub,
    Mult,
    Div,
    Mod,
    BitOr,
    BitAnd,
    BitXor,
    ShiftLeft,
    ShiftRight,
}

/// Runs `$body` with `$f` as the function of the operation, so that a loop in
/// `$body` is compiled for each operation on its own.
macro_rules! with_op {
    ($op:expr, $f:ident => $body:expr) => {
        match $op {
            Op::Set => {
                let $f = |_: i32, n: i32| n;
                $body
            }
            Op::Add => {
                let $f = i32::saturating_add;
                $body
            }
            Op::Sub => {
                let $f = i32::saturating_sub;
                $body
            }
            Op::Mult => {
                let $f = i32::saturating_mul;
                $body
            }
            // i32::MIN / -1 stops the original on x86, here it wraps like on ARM
            Op::Div => {
                let $f = |o: i32, n: i32| if n == 0 { o } else { o.wrapping_div(n) };
                $body
            }
            Op::Mod => {
                let $f = |o: i32, n: i32| if n == 0 { 0 } else { o.wrapping_rem(n) };
                $body
            }
            Op::BitOr => {
                let $f = |o: i32, n: i32| o | n;
                $body
            }
            Op::BitAnd => {
                let $f = |o: i32, n: i32| o & n;
                $body
            }
            Op::BitXor => {
                let $f = |o: i32, n: i32| o ^ n;
                $body
            }
            // Only the lowest five bits of the operand count, as the processors do it
            Op::ShiftLeft => {
                let $f = |o: i32, n: i32| o.wrapping_shl(n as u32);
                $body
            }
            Op::ShiftRight => {
                let $f = |o: i32, n: i32| (o as u32).wrapping_shr(n as u32) as i32;
                $body
            }
        }
    };
}

impl Op {
    #[inline]
    fn apply(self, old: i32, operand: i32) -> i32 {
        with_op!(self, f => f(old, operand))
    }

    /// The operation in messages.
    fn symbol(self) -> &'static str {
        match self {
            Op::Set => "=",
            Op::Add => "+=",
            Op::Sub => "-=",
            Op::Mult => "*=",
            Op::Div => "/=",
            Op::Mod => "%=",
            Op::BitOr => "|=",
            Op::BitAnd => "&=",
            Op::BitXor => "^=",
            Op::ShiftLeft => "<<=",
            Op::ShiftRight => ">>=",
        }
    }
}

/// All variables. Ids start at 1. Variables above the highest used one are 0,
/// writing to them makes the storage grow. Written values are moved into the
/// limits of the game.
#[derive(Clone)]
pub struct Variables {
    values: Vec<i32>,
    min: i32,
    max: i32,
    lower_limit: usize,
    /// Number of messages about invalid ids that will still be written
    warnings: Cell<i32>,
    hook: Option<WriteHook>,
}

impl Variables {
    pub const MAX_WARNINGS: i32 = 10;
    pub const MIN_2K: i32 = -999_999;
    pub const MAX_2K: i32 = 999_999;
    pub const MIN_2K3: i32 = -9_999_999;
    pub const MAX_2K3: i32 = 9_999_999;

    /// Variables above this id cannot be written, and operations that reorder
    /// variables do nothing for longer ranges. The original has no limit and
    /// asks for as much memory as the id says. Variables can only have a value
    /// above it with the Maniac patch or with limits that the game sets itself.
    pub const MAX_ID: i32 = 1 << 24;

    /// `None` when `min` is not below `max`: the original stops with an error.
    pub fn new(min: i32, max: i32) -> Option<Self> {
        (min < max).then(|| Self {
            values: Vec::new(),
            min,
            max,
            lower_limit: 0,
            warnings: Cell::new(Self::MAX_WARNINGS),
            hook: None,
        })
    }

    /// Replaces all variables. The limits are applied when a value is written later.
    pub fn set_data(&mut self, values: Vec<i32>) {
        self.values = values;
    }

    pub fn data(&self) -> &[i32] {
        &self.values
    }

    /// Ids up to `limit` count as valid even when they are not stored yet.
    /// This is the number of variables in the database.
    pub fn set_lower_limit(&mut self, limit: usize) {
        self.lower_limit = limit;
    }

    /// Returns the previous hook.
    pub fn set_write_hook(&mut self, hook: Option<WriteHook>) -> Option<WriteHook> {
        std::mem::replace(&mut self.hook, hook)
    }

    pub fn set_warnings(&mut self, count: i32) {
        self.warnings.set(count);
    }

    /// Number of digits of the largest value, without the sign.
    pub fn max_digits(&self) -> u32 {
        self.max
            .unsigned_abs()
            .max(self.min.unsigned_abs())
            .ilog10()
            + 1
    }

    pub fn size_with_limit(&self) -> usize {
        self.lower_limit.max(self.values.len())
    }

    pub fn is_valid(&self, id: i32) -> bool {
        id > 0 && id as usize <= self.size_with_limit()
    }

    /// The value of a variable, 0 when the id is not stored.
    #[inline]
    pub fn get(&self, id: i32) -> i32 {
        match self.values.get(index(id)) {
            Some(&value) => value,
            None => self.get_missing(id),
        }
    }

    #[cold]
    fn get_missing(&self, id: i32) -> i32 {
        self.check(id, id, || format!("Invalid read var[{id}]!"));
        0
    }

    /// The value of the variable whose id is in the variable `id`.
    #[inline]
    pub fn get_indirect(&self, id: i32) -> i32 {
        self.get(self.get(id))
    }

    /// `length` variables starting at `id`, which are created when needed.
    /// Empty for ids below 1, where the original reads outside of its memory.
    ///
    /// As in the original the storage grows by one variable more than needed.
    pub fn range_mut(&mut self, id: i32, length: i32) -> &mut [i32] {
        let last = id.wrapping_add(length);
        self.prepare(id, last, || format!("Invalid write var[{id},{last}]!"));
        let (Ok(start), Ok(length)) = (usize::try_from(id as i64 - 1), usize::try_from(length))
        else {
            return &mut [];
        };
        self.values
            .get_mut(start..start + length)
            .unwrap_or_default()
    }

    /// Changes one variable and returns the new value, 0 for ids below 1.
    #[inline]
    pub fn op(&mut self, id: i32, op: Op, operand: i32) -> i32 {
        let (min, max) = (self.min, self.max);
        if self.hook.is_none()
            && let Some(value) = self.values.get_mut(index(id))
        {
            *value = clamp(op.apply(*value, operand), min, max);
            return *value;
        }
        self.op_slow(id, op, operand)
    }

    #[cold]
    fn op_slow(&mut self, id: i32, op: Op, operand: i32) -> i32 {
        self.prepare(id, id, || {
            format!("Invalid write var[{id}] {} {operand}!", op.symbol())
        });
        let Some(&old) = self.values.get(index(id)) else {
            return 0;
        };
        self.write(index(id), op.apply(old, operand));
        self.values.get(index(id)).copied().unwrap_or(0)
    }

    /// Changes all variables from `first` to `last`, both included.
    pub fn op_range(&mut self, first: i32, last: i32, op: Op, operand: i32) {
        self.prepare(first, last, || {
            let symbol = op.symbol();
            format!("Invalid write var[{first},{last}] {symbol} {operand}!")
        });
        self.write_range_constant(first, last, op, operand);
    }

    /// Like [`Variables::op_range`] with the variable `id` as operand. All
    /// variables after `id` see its new value when it is part of the range.
    pub fn op_range_variable(&mut self, first: i32, last: i32, op: Op, id: i32) {
        self.prepare(first, last, || match op {
            Op::Set => format!("Invalid write var[{first},{last}] = Var({id})!"),
            // Sic, the original names the wrong operation
            Op::Mod => format!("Invalid write var[{first},{last}] /= var[{id}]!"),
            _ => {
                let symbol = op.symbol();
                format!("Invalid write var[{first},{last}] {symbol} var[{id}]!")
            }
        });
        let mut first = first;
        if (first..=last).contains(&id) {
            self.write_range_constant(first, id, op, self.get(id));
            first = id.saturating_add(1);
        }
        self.write_range_constant(first, last, op, self.get(id));
    }

    /// Like [`Variables::op_range`] with the variable whose id is in the
    /// variable `id` as operand, which is looked up again for every element.
    pub fn op_range_indirect(&mut self, first: i32, last: i32, op: Op, id: i32) {
        self.prepare(first, last, || {
            let symbol = op.symbol();
            format!("Invalid write var[{first},{last}] {symbol} var[var[{id}]]!")
        });
        self.write_range(first, last, op, |variables| variables.get_indirect(id));
    }

    /// Like [`Variables::op_range`] with a new random number for every element.
    pub fn op_range_random(
        &mut self,
        first: i32,
        last: i32,
        op: Op,
        (min, max): (i32, i32),
        rand: &mut Rand,
    ) {
        self.prepare(first, last, || {
            let symbol = op.symbol();
            format!("Invalid write var[{first},{last}] {symbol} rand({min},{max})!")
        });
        self.write_range(first, last, op, |_| rand.number(min, max));
    }

    /// Sets the variables from `first` to `last` to `value`, `value + 1` and so on.
    pub fn enumerate_range(&mut self, first: i32, last: i32, value: i32) {
        self.prepare(first, last, || {
            format!("Invalid write enumerate(var[{first},{last}])!")
        });
        let mut next = value;
        self.write_range(first, last, Op::Set, |_| {
            let value = next;
            next = next.wrapping_add(1);
            value
        });
    }

    pub fn sort_range(&mut self, first: i32, last: i32, ascending: bool) {
        self.prepare(first, last, || {
            format!("Invalid write sort(var[{first},{last}])!")
        });
        let range = self.stored(first, last);
        let values = &mut self.values[range];
        values.sort_unstable();
        if !ascending {
            values.reverse();
        }
    }

    /// Exchanges every variable of the range with a random one of the range.
    ///
    /// For `first` below 1 the original also exchanges with memory outside of
    /// the variables. Such an exchange is left out here.
    pub fn shuffle_range(&mut self, first: i32, last: i32, rand: &mut Rand) {
        self.prepare(first, last, || {
            format!("Invalid write shuffle(var[{first},{last}])!")
        });
        for i in self.stored(first, last) {
            let other = index(rand.number(first, last));
            if other < self.values.len() {
                self.values.swap(i, other);
            }
        }
    }

    pub fn reverse_range(&mut self, first: i32, last: i32) {
        self.prepare(first, last, || {
            format!("Invalid write reverse(var[{first},{last}])!")
        });
        for i in 0..steps(first, last) / 2 {
            self.swap(first + i, last - i);
        }
    }

    /// Changes the variables from `first` to `last` with the ones that start at
    /// `other` as operands. [`Op::Set`] copies like `memmove`, all others work
    /// from the first to the last, also when both ranges overlap.
    pub fn op_array(&mut self, first: i32, last: i32, op: Op, other: i32) {
        self.prepare_array(first, last, other, |last_other| {
            let symbol = op.symbol();
            format!("Invalid write var[{first},{last}] {symbol} var[{other},{last_other}]!")
        });
        let offset = other.wrapping_sub(first);
        let ids = self.stored(first, last);
        if op == Op::Set && first >= other {
            // Sic, this direction ignores the hook
            let hook = self.hook.take();
            for i in ids.rev() {
                self.write(i, self.get((i as i32 + 1).wrapping_add(offset)));
            }
            self.hook = hook;
        } else {
            for i in ids {
                let operand = self.get((i as i32 + 1).wrapping_add(offset));
                let old = self.values.get(i).copied().unwrap_or(0);
                self.write(i, op.apply(old, operand));
            }
        }
    }

    /// Exchanges the variables from `first` to `last` with the ones that start at `other`.
    pub fn swap_array(&mut self, first: i32, last: i32, other: i32) {
        self.prepare_array(first, last, other, |last_other| {
            format!("Invalid write var[{first},{last}] <-> var[{other},{last_other}]!")
        });
        for i in 0..steps(first, last) {
            self.swap(first + i, other.wrapping_add(i));
        }
    }

    /// Sets the variables from `first` to `last` to the values of the variables
    /// whose ids are in the variables that start at `other`.
    pub fn deref_array(&mut self, first: i32, last: i32, other: i32) {
        self.prepare_array(first, last, other, |last_other| {
            format!("Invalid write var[{first},{last}] = deref(var[{other},{last_other}])!")
        });
        let offset = other.wrapping_sub(first);
        for i in self.stored(first, last) {
            let value = self.get_indirect((i as i32 + 1).wrapping_add(offset));
            self.values[i] = clamp(value, self.min, self.max);
        }
    }

    /// Sorts the variables from `first` to `last` and moves the ones that start
    /// at `other` in the same way.
    pub fn sort_sync_range(&mut self, first: i32, last: i32, other: i32, ascending: bool) {
        self.prepare_array(first, last, other, |last_other| {
            format!("Invalid write sort_sync(var[{first},{last}], var[{other},{last_other}])!")
        });
        let steps = steps(first, last);
        if steps <= 1 {
            return;
        }
        // Only the order of the warnings depends on what is read first. C++ leaves
        // that open: this is the order of GCC, Clang does the opposite.
        let mut pairs: Vec<_> = (0..steps)
            .map(|i| {
                let other = self.get(other.wrapping_add(i));
                (self.get(first + i), other)
            })
            .collect();
        if ascending {
            pairs.sort_by_key(|pair| pair.0);
        } else {
            pairs.sort_by_key(|pair| std::cmp::Reverse(pair.0));
        }
        for (i, pair) in (0..steps).zip(pairs) {
            self.put(first + i, pair.0);
            self.put(other.wrapping_add(i), pair.1);
        }
    }

    /// Shuffles the variables from `first` to `last` and moves the ones that
    /// start at `other` in the same way.
    pub fn shuffle_sync_range(&mut self, first: i32, last: i32, other: i32, rand: &mut Rand) {
        self.prepare_array(first, last, other, |last_other| {
            format!("Invalid write shuffle_sync(var[{first},{last}], var[{other},{last_other}])!")
        });
        let steps = steps(first, last);
        if steps <= 1 {
            return;
        }
        let offset = other.wrapping_sub(first);
        for i in 0..steps {
            let a = first + i;
            let b = rand.number(first, last);
            let (sync_a, sync_b) = (a.wrapping_add(offset), b.wrapping_add(offset));
            // All reads come first, both ranges can overlap
            let old = [a, b, sync_a, sync_b].map(|id| self.get(id));
            self.put(a, old[1]);
            self.put(b, old[0]);
            self.put(sync_a, old[3]);
            self.put(sync_b, old[2]);
        }
    }

    /// Writes a message when the range is not valid and the limit of messages is not reached.
    fn check(&self, first: i32, last: i32, message: impl FnOnce() -> String) {
        if self.should_warn(first, last) {
            self.warn(message());
        }
    }

    fn should_warn(&self, first: i32, last: i32) -> bool {
        (first <= 0 || last as i64 > self.size_with_limit() as i64) && self.warnings.get() > 0
    }

    fn warn(&self, message: impl fmt::Display) {
        output::debug(format_args!("{message}"));
        self.warnings.set(self.warnings.get() - 1);
    }

    /// Checks the range and creates the variables up to `last`.
    fn prepare(&mut self, first: i32, last: i32, message: impl FnOnce() -> String) {
        self.check(first, last, message);
        self.grow(last);
    }

    /// The same for an operation with a second range of the same length at `other`.
    fn prepare_array(
        &mut self,
        first: i32,
        last: i32,
        other: i32,
        message: impl FnOnce(i32) -> String,
    ) {
        let last_other = other.wrapping_add(last).wrapping_sub(first);
        if self.should_warn(first, last) || self.should_warn(other, last_other) {
            self.warn(message(last_other));
        }
        self.grow(last);
        self.grow(last_other);
    }

    fn grow(&mut self, last: i32) {
        if last <= Self::MAX_ID && last as i64 > self.values.len() as i64 {
            self.values.resize(last as usize, 0);
        }
    }

    /// Indexes of the variables from `first` to `last` that are stored.
    fn stored(&self, first: i32, last: i32) -> std::ops::Range<usize> {
        let end = self.values.len().min(last.max(0) as usize);
        (first.max(1) as usize - 1).min(end)..end
    }

    /// Writes one stored variable with the limits and the hook.
    #[inline]
    fn write(&mut self, index: usize, value: i32) {
        let value = clamp(value, self.min, self.max);
        if self.hook.is_some() && !self.ask_hook(index, value) {
            return;
        }
        if let Some(old) = self.values.get_mut(index) {
            *old = value;
        }
    }

    /// Most games have no hook, so this is not a part of [`write`](Self::write), which is made fast.
    #[cold]
    fn ask_hook(&mut self, index: usize, value: i32) -> bool {
        match self.hook.clone() {
            Some(hook) => hook(self, index as i32 + 1, value),
            None => true,
        }
    }

    /// Writes one variable without limits and hook when it is stored.
    fn put(&mut self, id: i32, value: i32) {
        if let Some(old) = self.values.get_mut(index(id)) {
            *old = value;
        }
    }

    fn swap(&mut self, a: i32, b: i32) {
        let (value_a, value_b) = (self.get(a), self.get(b));
        self.put(a, value_b);
        self.put(b, value_a);
    }

    fn write_range_constant(&mut self, first: i32, last: i32, op: Op, operand: i32) {
        if self.hook.is_some() {
            return self.write_range(first, last, op, |_| operand);
        }
        let (min, max) = (self.min, self.max);
        let range = self.stored(first, last);
        let values = &mut self.values[range];
        with_op!(op, f => for value in values {
            *value = clamp(f(*value, operand), min, max);
        });
    }

    #[inline]
    fn write_range(
        &mut self,
        first: i32,
        last: i32,
        op: Op,
        mut operand: impl FnMut(&Self) -> i32,
    ) {
        for i in self.stored(first, last) {
            let operand = operand(self);
            let old = self.values.get(i).copied().unwrap_or(0);
            self.write(i, op.apply(old, operand));
        }
    }
}

/// Position of an id in the storage. Ids below 1 become larger than every possible size.
#[inline]
fn index(id: i32) -> usize {
    (id as u32).wrapping_sub(1) as usize
}

/// `i32::clamp` would check `min <= max` every time.
#[inline]
fn clamp(value: i32, min: i32, max: i32) -> i32 {
    value.max(min).min(max)
}

/// Number of ids from `first` to `last`, 0 when there are too many of them.
fn steps(first: i32, last: i32) -> i32 {
    let steps = last as i64 - first as i64 + 1;
    if (0..=Variables::MAX_ID as i64).contains(&steps) {
        steps as i32
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Sums of them are not just below MAX_ID, which would create millions of variables
    const EXTREME: [i32; 12] = [
        i32::MIN,
        i32::MIN + 1,
        -Variables::MAX_ID - 1000,
        -1,
        0,
        1,
        2,
        3,
        Variables::MAX_ID + 1000,
        1 << 30,
        i32::MAX - 1,
        i32::MAX,
    ];
    const OPS: [Op; 11] = [
        Op::Set,
        Op::Add,
        Op::Sub,
        Op::Mult,
        Op::Div,
        Op::Mod,
        Op::BitOr,
        Op::BitAnd,
        Op::BitXor,
        Op::ShiftLeft,
        Op::ShiftRight,
    ];

    fn unlimited(values: &[i32]) -> Variables {
        let mut variables = Variables::new(i32::MIN, i32::MAX).unwrap();
        variables.set_data(values.to_vec());
        variables.set_warnings(0);
        variables
    }

    #[test]
    fn results_are_moved_into_the_limits() {
        let mut v = Variables::new(Variables::MIN_2K, Variables::MAX_2K).unwrap();
        assert_eq!(v.op(1, Op::Set, 1_000_000), 999_999);
        assert_eq!(v.op(1, Op::Mult, -i32::MAX), -999_999);
        assert_eq!(v.op(1, Op::Div, 0), -999_999);
        assert_eq!(v.op(1, Op::Mod, 0), 0);
        assert_eq!(v.max_digits(), 6);
        assert!(Variables::new(3, 3).is_none());
    }

    #[test]
    fn overflow_is_safe() {
        for op in OPS {
            for old in EXTREME {
                for operand in EXTREME {
                    unlimited(&[old]).op(1, op, operand);
                }
            }
        }
        // These two stop the original
        assert_eq!(unlimited(&[i32::MIN]).op(1, Op::Div, -1), i32::MIN);
        assert_eq!(unlimited(&[i32::MIN]).op(1, Op::Mod, -1), 0);
    }

    #[test]
    fn range_sees_the_new_value_of_its_operand() {
        let mut v = unlimited(&[1, 2, 3]);
        v.op_range_variable(1, 3, Op::Add, 2);
        assert_eq!(v.data(), [3, 4, 7]);
    }

    /// Includes the ids that the comparison with the original has to leave out.
    #[test]
    fn ids_out_of_range_are_safe() {
        let mut rand = Rand::default();
        for first in EXTREME {
            for last in EXTREME {
                // Nothing may be created for ids that are too large
                let size = |v: &Variables| assert!(v.data().len() <= 6);
                let v = &mut unlimited(&[5, 6, 7]);
                assert!(v.range_mut(first, last).len() <= 3);
                v.op(first, Op::Add, last);
                v.get_indirect(first);
                v.sort_range(first, last, false);
                v.shuffle_range(first, last, &mut rand);
                v.reverse_range(first, last);
                v.enumerate_range(first, last, i32::MAX);
                v.op_range(first, last, Op::Add, 1);
                v.op_range_random(first, last, Op::Set, (first, last), &mut rand);
                size(v);
                for other in EXTREME {
                    v.op_range_variable(first, last, Op::Sub, other);
                    v.op_range_indirect(first, last, Op::Sub, other);
                    if steps(first, last) <= 4 {
                        v.op_array(first, last, Op::Set, other);
                        v.op_array(first, last, Op::Add, other);
                        v.swap_array(first, last, other);
                        v.deref_array(first, last, other);
                        v.sort_sync_range(first, last, other, true);
                        v.shuffle_sync_range(first, last, other, &mut rand);
                    }
                }
            }
        }
    }

    #[test]
    fn hook_can_refuse_and_change_variables() {
        let mut v = unlimited(&[]);
        v.set_write_hook(Some(Rc::new(|v, id, value| {
            let hook = v.set_write_hook(None);
            v.op(id + 10, Op::Set, value);
            v.set_write_hook(hook);
            value != 2
        })));
        v.enumerate_range(1, 3, 1);
        assert_eq!(v.data(), [1, 0, 3, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3]);
    }
}
