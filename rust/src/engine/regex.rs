//! Regular expressions of string variables: `std::wregex` and `std::regex_replace` of the original
//! with their flags, as in libstdc++ (`regex_scanner.tcc`, `regex_compiler.tcc`,
//! `regex_executor.tcc`).
//!
//! No crate has the same rules. In this grammar a group of an earlier round of a repetition
//! keeps its text, `a**` is allowed, `\cA` is the letter `A`, classes only know ASCII and the
//! crate `regress` runs out of memory for some repetitions of nothing (`((a*)*)*b`).
//!
//! Positions are numbers of characters.

use std::cell::Cell;
use std::ops::Range;

/// Limit of this port for parentheses in parentheses.
const MAX_DEPTH: u32 = 100;
/// Limit of this port for `**`, `*{2}` and so on in the whole expression: these are inside of each
/// other, too.
const MAX_REPEATED: u32 = 100;

/// `_GLIBCXX_REGEX_STATE_LIMIT`: the original refuses expressions with more states.
const MAX_STATES: u64 = 100_000;

/// Limits of this port: the steps of all searches with one expression, and the memory for one. The
/// original takes as long as it needs, or its stack is full much earlier.
const MAX_STEPS: u32 = 100_000_000;
const MAX_STACK: usize = 1 << 21;

const MAX_CHAR: u32 = 0x10_ffff;

/// A state and where it goes on. Those with two ways try `other` first, or last if `is_lazy`.
#[derive(Clone, Copy, Debug)]
enum State {
    /// One of the characters in a set
    Match(usize),
    LineBegin,
    LineEnd,
    WordBound {
        negative: bool,
    },
    /// `other` begins the inner expression.
    LookAhead {
        other: usize,
        negative: bool,
    },
    BackReference(usize),
    GroupBegin(usize),
    GroupEnd(usize),
    Alternative {
        other: usize,
    },
    /// `other` is one round more.
    Repeat {
        other: usize,
        is_lazy: bool,
    },
    Accept,
}

/// `std::wregex`
#[derive(Debug)]
pub struct Regex {
    /// Each with the next one
    states: Vec<(State, usize)>,
    sets: Vec<Set>,
    start: usize,
    groups: usize,
    /// How many are left
    steps: Cell<u32>,
}

/// A group: where it begins and ends, and whether its end was reached (`sub_match`)
#[derive(Clone, Copy, Debug, Default)]
struct Group {
    first: u32,
    second: u32,
    matched: bool,
}

impl Group {
    fn range(&self) -> Range<usize> {
        self.first as usize..self.second as usize
    }
}

/// One of the limits is reached.
#[derive(Debug, PartialEq)]
pub struct TooLarge;

/// `match_results`, the whole match first
type Found = Vec<Group>;

impl Regex {
    /// `None` where the original throws an exception
    pub fn new(expression: &str) -> Option<Self> {
        let chars: Vec<u32> = expression.chars().map(u32::from).collect();
        let mut parser = Parser {
            chars: &chars,
            at: 0,
            mode: Mode::Normal,
            token: Token::End,
            groups: Vec::new(),
            sets: Vec::new(),
            states: 0,
            depth: 0,
            repeated: 0,
        };
        parser.advance()?;
        let (tree, _) = parser.disjunction()?;
        if parser.token != Token::End {
            return None;
        }
        let mut regex = Self {
            states: vec![(State::Accept, 0)],
            sets: parser.sets,
            start: 0,
            steps: Cell::new(MAX_STEPS),
            groups: parser.groups.len() + 1,
        };
        regex.start = regex.compile(&tree, 0);
        Some(regex)
    }

    fn add(&mut self, state: State, next: usize) -> usize {
        self.states.push((state, next));
        self.states.len() - 1
    }

    /// The states for `node`, which go on at `next`. Returns the first one.
    fn compile(&mut self, node: &Node, mut next: usize) -> usize {
        match node {
            Node::Single(state) => self.add(*state, next),
            Node::LookAhead { inner, negative } => {
                let other = self.compile(inner, 0);
                let negative = *negative;
                self.add(State::LookAhead { other, negative }, next)
            }
            Node::Sequence(nodes) => {
                for node in nodes.iter().rev() {
                    next = self.compile(node, next);
                }
                next
            }
            Node::Alternatives(nodes) => {
                let mut ways = nodes.iter().rev().map(|node| self.compile(node, next));
                let ways: Vec<_> = ways.by_ref().collect();
                let add = |last, &other| self.add(State::Alternative { other }, last);
                ways[1..].iter().fold(ways[0], add)
            }
            Node::Group(number, inner) => {
                let end = self.add(State::GroupEnd(*number), next);
                let inner = self.compile(inner, end);
                self.add(State::GroupBegin(*number), inner)
            }
            Node::Repeat {
                inner,
                least,
                more,
                is_lazy,
            } => {
                let is_lazy = *is_lazy;
                let mut start = next;
                if let Some(more) = more {
                    for _ in 0..*more {
                        let other = self.compile(inner, start);
                        start = self.add(State::Repeat { other, is_lazy }, next);
                    }
                } else {
                    start = self.add(State::Accept, next);
                    // `+` returns to its only copy.
                    let round = self.compile(inner, start);
                    let other = round;
                    self.states[start].0 = State::Repeat { other, is_lazy };
                    if *least == 1 {
                        return round;
                    }
                }
                for _ in 0..*least {
                    start = self.compile(inner, start);
                }
                start
            }
        }
    }

    /// `regex_search`: where the first match is
    pub fn search(&self, text: &[char]) -> Result<Option<Range<usize>>, TooLarge> {
        let found = Search::new(self, text)?.search(0, Flags::default())?;
        Ok(found.map(|found| found[0].range()))
    }

    /// `regex_replace` with the format of ECMAScript. The result has at most `limit` characters.
    pub fn replace(
        &self,
        text: &[char],
        format: &[char],
        only_first: bool,
        limit: usize,
    ) -> Result<String, TooLarge> {
        let mut result = String::new();
        let mut length = 0;
        let mut add = |part: &[char]| {
            length += part.len();
            result.extend(part);
            if length > limit {
                Err(TooLarge)
            } else {
                Ok(())
            }
        };
        let mut search = Search::new(self, text)?;
        let mut flags = Flags::default();
        // Behind the last match
        let mut end = 0;
        let mut found = search.search(0, flags)?;
        while let Some(this) = found {
            let range = this[0].range();
            add(&text[end..range.start])?;
            write_format(&mut add, text, format, &this, end)?;
            end = range.end;
            if only_first {
                break;
            }
            let mut start = end;
            // `regex_iterator::operator++`
            if range.is_empty() {
                if end == text.len() {
                    break;
                }
                let longer = Flags {
                    not_empty_and_here: true,
                    ..flags
                };
                found = search.search(end, longer)?;
                if found.is_some() {
                    continue;
                }
                start += 1;
            }
            flags.has_previous = true;
            found = search.search(start, flags)?;
        }
        add(&text[end..])?;
        Ok(result)
    }
}

/// `match_results::format`; `last_end` is where the match before this one ends.
fn write_format(
    add: &mut impl FnMut(&[char]) -> Result<(), TooLarge>,
    text: &[char],
    mut format: &[char],
    found: &[Group],
    last_end: usize,
) -> Result<(), TooLarge> {
    let whole = found[0].range();
    while let Some(at) = format.iter().position(|&c| c == '$') {
        add(&format[..at])?;
        let rest = &format[at + 1..];
        let digit = |at: usize| rest.get(at).and_then(|c| c.to_digit(10));
        let mut length = 1;
        match rest.first() {
            Some('&') => add(&text[whole.clone()])?,
            Some('`') => add(&text[last_end..whole.start])?,
            Some('\'') => add(&text[whole.end..])?,
            Some('0'..='9') => {
                let mut number = digit(0).unwrap_or(0);
                if let Some(second) = digit(1) {
                    number = number * 10 + second;
                    length = 2;
                }
                if let Some(group) = found.get(number as usize).filter(|group| group.matched) {
                    add(&text[group.range()])?;
                }
            }
            next => {
                add(&['$'])?;
                length = usize::from(next == Some(&'$'));
            }
        }
        format = &rest[length..];
    }
    add(format)
}

/// `match_flag_type`
#[derive(Clone, Copy, Default)]
struct Flags {
    /// `match_prev_avail`: there is a character before the start.
    has_previous: bool,
    /// `match_not_null | match_continuous`
    not_empty_and_here: bool,
}

/// What is left to do when a way leads to nothing. The numbers are those of states or groups, and
/// positions.
#[derive(Clone, Copy)]
enum Undo {
    /// Another way: a state at a position
    Try(u32, u32),
    /// One more round, which a lazy repetition tries last
    Round(u32, u32),
    GroupBegin(u32, u32),
    Group(u32, Group),
    Rounds(u32, Rounds),
}

/// Rounds of a repetition: where the last one began, and how many began there
#[derive(Clone, Copy, Default)]
struct Rounds {
    at: u32,
    count: u32,
}

/// `_Executor` with depth first search
struct Search<'a> {
    regex: &'a Regex,
    text: &'a [char],
    rounds: Vec<Rounds>,
    /// Groups from ways that lead to nothing are still set.
    has_leftovers: bool,
}

impl<'a> Search<'a> {
    fn new(regex: &'a Regex, text: &'a [char]) -> Result<Self, TooLarge> {
        u32::try_from(text.len()).map_err(|_| TooLarge)?;
        Ok(Self {
            regex,
            text,
            rounds: vec![Rounds::default(); regex.states.len()],
            has_leftovers: false,
        })
    }

    /// `_M_search`
    fn search(&mut self, start: usize, mut flags: Flags) -> Result<Option<Found>, TooLarge> {
        let mut groups = vec![Group::default(); self.regex.groups];
        for begin in start..=self.text.len() {
            if let Some(end) = self.run(self.regex.start, begin, flags, &mut groups)? {
                groups[0] = Group {
                    first: begin as u32,
                    second: end as u32,
                    matched: true,
                };
                return Ok(Some(groups));
            }
            if flags.not_empty_and_here {
                break;
            }
            flags.has_previous = true;
            if std::mem::take(&mut self.has_leftovers) {
                groups.fill(Group::default());
            }
        }
        Ok(None)
    }

    /// `_M_search_from_first`: where a match ends that starts with `state` at `begin`.
    fn run(
        &mut self,
        mut state: usize,
        begin: usize,
        flags: Flags,
        groups: &mut Found,
    ) -> Result<Option<usize>, TooLarge> {
        let (text, regex) = (self.text, self.regex);
        let mut undo: Vec<Undo> = Vec::new();
        let mut at = begin;
        let is_word = |at: usize| {
            let character = text.get(at);
            character.is_some_and(|&c| c == '_' || c.is_ascii_alphanumeric())
        };
        loop {
            self.count_steps(1)?;
            if undo.len() > MAX_STACK {
                return Err(TooLarge);
            }
            let (kind, next) = regex.states[state];
            let (number, place) = (state as u32, at as u32);
            let goes_on = match kind {
                State::Match(set) => {
                    let matches = text.get(at).is_some_and(|&c| contains(&regex.sets[set], c));
                    at += 1;
                    matches
                }
                State::LineBegin => at == begin && !flags.has_previous,
                State::LineEnd => at == text.len(),
                State::WordBound { negative } => {
                    let has_left = at != begin || flags.has_previous;
                    let left = has_left && at.checked_sub(1).is_some_and(is_word);
                    (left != is_word(at)) != negative
                }
                State::LookAhead { other, negative } => {
                    self.count_steps(groups.len())?;
                    let mut inner = groups.clone();
                    // As in the original this is a new start. Unless the flags say that there is
                    // something before it, `^` matches here.
                    let is_found = self.run(other, at, flags, &mut inner)?.is_some();
                    if is_found {
                        // The original forgets to take this back when it tries another way, and
                        // does it for `(?!` too.
                        for (group, inner) in groups.iter_mut().zip(inner) {
                            if inner.matched {
                                *group = inner;
                                self.has_leftovers = true;
                            }
                        }
                    }
                    is_found != negative
                }
                State::BackReference(index) => {
                    let group = groups[index];
                    let same = text.get(group.range()).unwrap_or_default();
                    // Comparing so many characters takes about as long as a step
                    self.count_steps(same.len() / 64)?;
                    let matches = group.matched && text[at..].starts_with(same);
                    at += same.len();
                    matches
                }
                State::GroupBegin(index) => {
                    undo.push(Undo::GroupBegin(index as u32, groups[index].first));
                    groups[index].first = place;
                    true
                }
                State::GroupEnd(index) => {
                    undo.push(Undo::Group(index as u32, groups[index]));
                    groups[index].second = place;
                    groups[index].matched = true;
                    true
                }
                State::Alternative { other } => {
                    undo.push(Undo::Try(next as u32, place));
                    state = other;
                    continue;
                }
                State::Repeat { is_lazy: true, .. } => {
                    undo.push(Undo::Round(number, place));
                    true
                }
                State::Repeat { other, .. } => {
                    undo.push(Undo::Try(next as u32, place));
                    if self.begin_round(number, place, &mut undo) {
                        state = other;
                        continue;
                    }
                    undo.pop();
                    true
                }
                State::Accept if flags.not_empty_and_here && at == begin => false,
                State::Accept => {
                    for undo in undo.iter().rev() {
                        if let Undo::Rounds(state, before) = *undo {
                            self.rounds[state as usize] = before;
                        }
                    }
                    return Ok(Some(at));
                }
            };
            if goes_on {
                state = next;
                continue;
            }
            // Back to the last place with another way
            loop {
                let Some(last) = undo.pop() else {
                    return Ok(None);
                };
                let (other, place) = match last {
                    Undo::Try(other, place) => (other as usize, place),
                    Undo::Round(number, place) => match regex.states[number as usize].0 {
                        State::Repeat { other, .. }
                            if self.begin_round(number, place, &mut undo) =>
                        {
                            (other, place)
                        }
                        _ => continue,
                    },
                    Undo::GroupBegin(index, first) => {
                        groups[index as usize].first = first;
                        continue;
                    }
                    Undo::Group(index, group) => {
                        groups[index as usize] = group;
                        continue;
                    }
                    Undo::Rounds(state, before) => {
                        self.rounds[state as usize] = before;
                        continue;
                    }
                };
                (state, at) = (other, place as usize);
                break;
            }
        }
    }

    fn count_steps(&self, count: usize) -> Result<(), TooLarge> {
        let left = self.regex.steps.get().checked_sub(count as u32);
        self.regex.steps.set(left.ok_or(TooLarge)?);
        Ok(())
    }

    /// `_M_rep_once_more`: false if two rounds began here already.
    fn begin_round(&mut self, state: u32, at: u32, undo: &mut Vec<Undo>) -> bool {
        let rounds = &mut self.rounds[state as usize];
        let before = *rounds;
        if before.count == 0 || before.at != at {
            *rounds = Rounds { at, count: 1 };
        } else if before.count < 2 {
            rounds.count += 1;
        } else {
            return false;
        }
        undo.push(Undo::Rounds(state, before));
        true
    }
}

fn contains(set: &Set, character: char) -> bool {
    let code = u32::from(character);
    let index = set.partition_point(|&(_, last)| last < code);
    set.get(index).is_some_and(|&(first, _)| first <= code)
}

/// Ranges of characters, sorted and not next to each other
type Set = Vec<(u32, u32)>;

/// `lookup_classname`: none for a class that does not exist
fn class(name: &str) -> Option<&'static [(u32, u32)]> {
    Some(match name.to_ascii_lowercase().as_str() {
        "d" | "digit" => &[(0x30, 0x39)],
        "w" => &[(0x30, 0x39), (0x41, 0x5a), (0x5f, 0x5f), (0x61, 0x7a)],
        "s" | "space" => &[(9, 13), (0x20, 0x20)],
        "alnum" => &[(0x30, 0x39), (0x41, 0x5a), (0x61, 0x7a)],
        "alpha" => &[(0x41, 0x5a), (0x61, 0x7a)],
        "blank" => &[(9, 9), (0x20, 0x20)],
        "cntrl" => &[(0, 31), (127, 127)],
        "graph" => &[(0x21, 0x7e)],
        "lower" => &[(0x61, 0x7a)],
        "print" => &[(0x20, 0x7e)],
        "punct" => &[(0x21, 0x2f), (0x3a, 0x40), (0x5b, 0x60), (0x7b, 0x7e)],
        "upper" => &[(0x41, 0x5a)],
        "xdigit" => &[(0x30, 0x39), (0x41, 0x46), (0x61, 0x66)],
        _ => return None,
    })
}

/// The class of `\d`, or all other characters for `\D`
fn class_of(letter: char) -> Option<Set> {
    let set = class(letter.encode_utf8(&mut [0; 4]))?;
    Some(if letter.is_ascii_uppercase() {
        complement(set)
    } else {
        set.to_vec()
    })
}

/// `lookup_collatename`: the character with this name in POSIX
fn collate_name(name: &str) -> Option<u32> {
    #[rustfmt::skip]
    const NAMES: [&str; 128] = [
        "NUL", "SOH", "STX", "ETX", "EOT", "ENQ", "ACK", "alert", "backspace", "tab", "newline",
        "vertical-tab", "form-feed", "carriage-return", "SO", "SI", "DLE", "DC1", "DC2", "DC3",
        "DC4", "NAK", "SYN", "ETB", "CAN", "EM", "SUB", "ESC", "IS4", "IS3", "IS2", "IS1",
        "space", "exclamation-mark", "quotation-mark", "number-sign", "dollar-sign",
        "percent-sign", "ampersand", "apostrophe", "left-parenthesis", "right-parenthesis",
        "asterisk", "plus-sign", "comma", "hyphen", "period", "slash", "zero", "one", "two",
        "three", "four", "five", "six", "seven", "eight", "nine", "colon", "semicolon",
        "less-than-sign", "equals-sign", "greater-than-sign", "question-mark", "commercial-at",
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
        "S", "T", "U", "V", "W", "X", "Y", "Z", "left-square-bracket", "backslash",
        "right-square-bracket", "circumflex", "underscore", "grave-accent", "a", "b", "c", "d",
        "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v",
        "w", "x", "y", "z", "left-curly-bracket", "vertical-line", "right-curly-bracket", "tilde",
        "DEL",
    ];
    let position = NAMES.iter().position(|known| *known == name)?;
    Some(position as u32)
}

/// Puts sorted ranges together that touch each other.
fn joined(set: &[(u32, u32)]) -> Set {
    let mut result = Set::new();
    for &(first, last) in set {
        match result.last_mut() {
            Some((_, end)) if first <= *end + 1 => *end = last.max(*end),
            _ => result.push((first, last)),
        }
    }
    result
}

/// All characters that are not in the sorted ranges
fn complement(set: &[(u32, u32)]) -> Set {
    let mut next = 0;
    let mut result = Set::new();
    for (first, last) in joined(set) {
        if next < first {
            result.push((next, first - 1));
        }
        next = last + 1;
    }
    if next <= MAX_CHAR {
        result.push((next, MAX_CHAR));
    }
    result
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Normal,
    Bracket,
    Brace,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    End,
    Char(u32),
    Any,
    LineBegin,
    LineEnd,
    /// `\b`, or `\B`
    WordBound {
        negative: bool,
    },
    /// The letter of `\d`, `\D`, `\s`, `\S`, `\w` or `\W`
    Class(char),
    BackReference(Option<u32>),
    Or,
    Star,
    Plus,
    Question,
    Open,
    OpenWithoutGroup,
    /// `(?=`, or `(?!`
    LookAhead {
        negative: bool,
    },
    Close,
    BraceOpen,
    Count(Option<u32>),
    Comma,
    BraceClose,
    BracketOpen {
        negative: bool,
    },
    Dash,
    BracketClose,
    /// `[.x.]`
    CollateName(String),
    /// `[=x=]`
    Equivalents(String),
    /// `[:x:]`
    ClassName(String),
}

#[derive(Debug)]
enum Node {
    Single(State),
    LookAhead {
        inner: Box<Node>,
        negative: bool,
    },
    Sequence(Vec<Node>),
    Alternatives(Vec<Node>),
    Group(usize, Box<Node>),
    Repeat {
        inner: Box<Node>,
        least: u32,
        /// How many rounds can follow, `None` for any number
        more: Option<u32>,
        is_lazy: bool,
    },
}

/// A part of the expression, and how many states a copy of it needs (`_M_clone`)
type Part = (Node, u64);

/// `_Scanner` and `_Compiler`. `None` stands for all exceptions.
struct Parser<'a> {
    chars: &'a [u32],
    at: usize,
    mode: Mode,
    token: Token,
    /// For each group whether its end was read
    groups: Vec<bool>,
    sets: Vec<Set>,
    states: u64,
    depth: u32,
    /// See [`MAX_REPEATED`]
    repeated: u32,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u32> {
        self.chars.get(self.at).copied()
    }

    fn next_if(&mut self, character: char) -> bool {
        let is_next = self.peek() == Some(character.into());
        self.at += usize::from(is_next);
        is_next
    }

    /// `_M_advance`: reads the next token.
    fn advance(&mut self) -> Option<()> {
        let Some(code) = self.peek() else {
            // Only the other modes need an end.
            self.token = Token::End;
            return Some(());
        };
        self.at += 1;
        let character = char::from_u32(code).unwrap_or_default();
        self.token = match self.mode {
            Mode::Normal => self.scan_normal(code, character)?,
            Mode::Bracket => self.scan_in_bracket(code, character)?,
            Mode::Brace => self.scan_in_brace(character)?,
        };
        Some(())
    }

    fn scan_normal(&mut self, code: u32, character: char) -> Option<Token> {
        Some(match character {
            '\\' => return self.escape(),
            '(' if self.next_if('?') => match char::from_u32(self.peek()?)? {
                ':' => {
                    self.at += 1;
                    Token::OpenWithoutGroup
                }
                sign @ ('=' | '!') => {
                    self.at += 1;
                    let negative = sign == '!';
                    Token::LookAhead { negative }
                }
                _ => return None,
            },
            '(' => Token::Open,
            ')' => Token::Close,
            '[' => {
                self.mode = Mode::Bracket;
                let negative = self.next_if('^');
                Token::BracketOpen { negative }
            }
            '{' => {
                self.mode = Mode::Brace;
                Token::BraceOpen
            }
            '^' => Token::LineBegin,
            '$' => Token::LineEnd,
            '.' => Token::Any,
            '*' => Token::Star,
            '+' => Token::Plus,
            '?' => Token::Question,
            '|' => Token::Or,
            _ => Token::Char(code),
        })
    }

    fn scan_in_bracket(&mut self, code: u32, character: char) -> Option<Token> {
        Some(match character {
            '-' => Token::Dash,
            '[' => match char::from_u32(self.peek()?).unwrap_or_default() {
                sign @ ('.' | ':' | '=') => {
                    self.at += 1;
                    let name = self.name_until(sign)?;
                    match sign {
                        '.' => Token::CollateName(name),
                        ':' => Token::ClassName(name),
                        _ => Token::Equivalents(name),
                    }
                }
                _ => Token::Char(code),
            },
            ']' => {
                self.mode = Mode::Normal;
                Token::BracketClose
            }
            '\\' => return self.escape(),
            _ => Token::Char(code),
        })
    }

    /// `_M_eat_class`: up to `sign` and `]`
    fn name_until(&mut self, sign: char) -> Option<String> {
        let rest = &self.chars[self.at..];
        let length = rest.iter().position(|&c| c == u32::from(sign))?;
        self.at += length + 1;
        let name = rest[..length].iter();
        let name = name.map(|&c| char::from_u32(c).unwrap_or_default());
        self.next_if(']').then(|| name.collect())
    }

    fn scan_in_brace(&mut self, character: char) -> Option<Token> {
        Some(match character {
            '0'..='9' => Token::Count(self.number(character)),
            ',' => Token::Comma,
            '}' => {
                self.mode = Mode::Normal;
                Token::BraceClose
            }
            _ => return None,
        })
    }

    /// `_M_cur_int_value` of all digits from `first`. `None` if it is too large.
    fn number(&mut self, first: char) -> Option<u32> {
        let mut number = first.to_digit(10);
        while let Some(digit) = self.peek().and_then(char::from_u32) {
            let Some(digit) = digit.to_digit(10) else {
                break;
            };
            self.at += 1;
            number = number.and_then(|number| number.checked_mul(10)?.checked_add(digit));
        }
        number.filter(|&number| i32::try_from(number).is_ok())
    }

    /// `_M_eat_escape_ecma`
    fn escape(&mut self) -> Option<Token> {
        let code = self.peek()?;
        self.at += 1;
        Some(match char::from_u32(code).unwrap_or_default() {
            '0' => Token::Char(0),
            'b' if self.mode == Mode::Bracket => Token::Char(8),
            'f' => Token::Char(12),
            'n' => Token::Char(10),
            'r' => Token::Char(13),
            't' => Token::Char(9),
            'v' => Token::Char(11),
            sign @ ('b' | 'B') => {
                let negative = sign == 'B';
                Token::WordBound { negative }
            }
            letter @ ('d' | 'D' | 's' | 'S' | 'w' | 'W') => Token::Class(letter),
            // The character itself, not the control character
            'c' => {
                let code = self.peek()?;
                self.at += 1;
                Token::Char(code)
            }
            letter @ ('x' | 'u') => {
                let mut code = 0;
                for _ in 0..if letter == 'x' { 2 } else { 4 } {
                    code = code << 4 | char::from_u32(self.peek()?)?.to_digit(16)?;
                    self.at += 1;
                }
                Token::Char(code)
            }
            digit @ '1'..='9' => Token::BackReference(self.number(digit)),
            _ => Token::Char(code),
        })
    }

    /// `_M_match_token`
    fn take(&mut self, token: &Token) -> Option<bool> {
        let is_next = self.token == *token;
        if is_next {
            self.advance()?;
        }
        Some(is_next)
    }

    /// `_M_insert_state`
    fn add_states(&mut self, count: u64) -> Option<u64> {
        self.states = self.states.saturating_add(count);
        (self.states <= MAX_STATES).then_some(count)
    }

    fn disjunction(&mut self) -> Option<Part> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let mut parts = vec![self.alternative()?];
        while self.take(&Token::Or)? {
            parts.push(self.alternative()?);
            self.add_states(2)?;
        }
        self.depth -= 1;
        let count = parts.len() as u64 - 1;
        let states = parts.iter().map(|(_, states)| states).sum::<u64>() + 2 * count;
        let mut nodes = parts.into_iter().map(|(node, _)| node);
        let node = if count == 0 {
            nodes.next()?
        } else {
            Node::Alternatives(nodes.collect())
        };
        Some((node, states))
    }

    fn alternative(&mut self) -> Option<Part> {
        let mut nodes = Vec::new();
        let mut states = self.add_states(1)?;
        while let Some((node, more)) = self.term()? {
            nodes.push(node);
            states += more;
        }
        Some((Node::Sequence(nodes), states))
    }

    fn part(&mut self, node: Node, states: u64) -> Option<Part> {
        Some((node, self.add_states(states)?))
    }

    /// `None` inside for a token that begins no term
    fn term(&mut self) -> Option<Option<Part>> {
        // Nothing can repeat these.
        let assertion = match self.token {
            Token::LineBegin => State::LineBegin,
            Token::LineEnd => State::LineEnd,
            Token::WordBound { negative } => State::WordBound { negative },
            Token::LookAhead { negative } => {
                self.advance()?;
                let (inner, states) = self.disjunction()?;
                self.take(&Token::Close)?.then_some(())?;
                let inner = Box::new(inner);
                let node = Node::LookAhead { inner, negative };
                return Some(Some((node, states + self.add_states(2)?)));
            }
            _ => return self.atom_with_quantifiers(),
        };
        self.advance()?;
        Some(Some(self.part(Node::Single(assertion), 1)?))
    }

    fn atom_with_quantifiers(&mut self) -> Option<Option<Part>> {
        let Some(mut atom) = self.atom()? else {
            return Some(None);
        };
        // Several ones after each other are allowed.
        let mut is_repeated = false;
        while let Some((least, more)) = self.quantifier()? {
            self.repeated += u32::from(std::mem::replace(&mut is_repeated, true));
            if self.repeated > MAX_REPEATED {
                return None;
            }
            let (inner, states) = atom;
            let copies = u64::from(least) + more.map_or(1, u64::from);
            let states = match (least, more) {
                // `*` and `+` need no copy.
                (0 | 1, None) => states + self.add_states(1)?,
                _ => self.add_states(copies * states + more.map_or(1, u64::from) + 2)?,
            };
            let node = Node::Repeat {
                inner: Box::new(inner),
                least,
                more,
                is_lazy: self.take(&Token::Question)?,
            };
            atom = (node, states);
        }
        Some(Some(atom))
    }

    fn atom(&mut self) -> Option<Option<Part>> {
        let token = std::mem::replace(&mut self.token, Token::End);
        let set = match token {
            Token::Any => complement(&[(10, 10), (13, 13), (0x2028, 0x2029)]),
            Token::Char(code) => vec![(code, code)],
            Token::Class(letter) => class_of(letter)?,
            Token::BracketOpen { negative } => {
                self.advance()?;
                let mut set = self.bracket()?;
                set.sort_unstable();
                if negative {
                    complement(&set)
                } else {
                    joined(&set)
                }
            }
            Token::BackReference(number) => {
                let number = number? as usize;
                // The group has to be there and closed.
                self.groups.get(number - 1)?.then_some(())?;
                self.advance()?;
                let state = State::BackReference(number);
                return Some(Some(self.part(Node::Single(state), 1)?));
            }
            Token::Open => {
                self.advance()?;
                self.groups.push(false);
                let number = self.groups.len();
                let (inner, states) = self.disjunction()?;
                self.take(&Token::Close)?.then_some(())?;
                self.groups[number - 1] = true;
                let node = Node::Group(number, Box::new(inner));
                return Some(Some((node, states + self.add_states(2)?)));
            }
            Token::OpenWithoutGroup => {
                self.advance()?;
                let (inner, states) = self.disjunction()?;
                self.take(&Token::Close)?.then_some(())?;
                return Some(Some((inner, states + self.add_states(1)?)));
            }
            other => {
                self.token = other;
                return Some(None);
            }
        };
        self.advance()?;
        self.sets.push(set);
        let state = State::Match(self.sets.len() - 1);
        Some(Some(self.part(Node::Single(state), 1)?))
    }

    /// `_M_quantifier`: the least number of rounds, and how many can follow (`None` for any
    /// number). `None` inside if there is no quantifier.
    fn quantifier(&mut self) -> Option<Option<(u32, Option<u32>)>> {
        let rounds = match self.token {
            Token::Star => (0, None),
            Token::Plus => (1, None),
            Token::Question => (0, Some(1)),
            Token::BraceOpen => {
                self.advance()?;
                let least = self.count()?;
                let mut more = Some(0);
                if self.take(&Token::Comma)? {
                    more = match self.token {
                        Token::Count(_) => Some(self.count()?.checked_sub(least)?),
                        _ => None,
                    };
                }
                (self.token == Token::BraceClose).then_some((least, more))?
            }
            _ => return Some(None),
        };
        self.advance()?;
        Some(Some(rounds))
    }

    fn count(&mut self) -> Option<u32> {
        let Token::Count(number) = self.token else {
            return None;
        };
        self.advance()?;
        number
    }

    /// `_M_insert_bracket_matcher` and `_M_expression_term`
    fn bracket(&mut self) -> Option<Set> {
        enum Last {
            Nothing,
            Char(u32),
            Class,
        }
        const DASH: u32 = '-' as u32;

        let mut set = Set::new();
        // The last character may begin a range.
        let mut last = Last::Nothing;
        if let Token::Char(code) = self.token {
            self.advance()?;
            last = Last::Char(code);
        } else if self.take(&Token::Dash)? {
            last = Last::Char(DASH);
        }
        loop {
            // Mode of the scanner: the next token is read with the brackets still open.
            let token = std::mem::replace(&mut self.token, Token::End);
            let mut push = |last: &mut Last, next: Last| {
                if let Last::Char(code) = std::mem::replace(last, next) {
                    set.push((code, code));
                }
            };
            match token {
                Token::BracketClose => {
                    push(&mut last, Last::Nothing);
                    return Some(set);
                }
                Token::CollateName(name) => {
                    let code = collate_name(&name)?;
                    push(&mut last, Last::Char(code));
                    set.push((code, code));
                }
                Token::Equivalents(name) => {
                    push(&mut last, Last::Class);
                    let character = char::from_u32(collate_name(&name)?)?;
                    for same in [
                        character.to_ascii_lowercase(),
                        character.to_ascii_uppercase(),
                    ] {
                        set.push((same.into(), same.into()));
                    }
                }
                Token::ClassName(name) => {
                    push(&mut last, Last::Class);
                    set.extend(class(&name)?);
                }
                Token::Class(letter) => {
                    push(&mut last, Last::Class);
                    set.extend(class_of(letter)?);
                }
                Token::Char(code) => push(&mut last, Last::Char(code)),
                Token::Dash => {
                    self.advance()?;
                    match (&self.token, &last) {
                        // Nothing behind the dash: the end is handled in the next round.
                        (Token::BracketClose, _) => push(&mut last, Last::Char(DASH)),
                        (_, Last::Class) => return None,
                        (_, Last::Nothing) => push(&mut last, Last::Char(DASH)),
                        (end, Last::Char(first)) => {
                            let end = match end {
                                Token::Char(code) => *code,
                                Token::Dash => DASH,
                                _ => return None,
                            };
                            (*first <= end).then(|| set.push((*first, end)))?;
                            last = Last::Nothing;
                            self.advance()?;
                        }
                    }
                    continue;
                }
                _ => return None,
            }
            self.advance()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    fn search(expression: &str, text: &str) -> Option<Range<usize>> {
        let regex = Regex::new(expression).unwrap();
        regex.search(&chars(text)).unwrap()
    }

    fn replace(expression: &str, text: &str, format: &str) -> String {
        let regex = Regex::new(expression).unwrap();
        let (text, format) = (chars(text), chars(format));
        regex.replace(&text, &format, false, 1000).unwrap()
    }

    /// All expected values are those of `std::wregex`.
    #[test]
    fn matches_are_found() {
        for (expression, text, range) in [
            ("b+", "abbc", Some(1..3)),
            ("b+?", "abbc", Some(1..2)),
            ("c$|^b", "abbc", Some(3..4)),
            ("", "a", Some(0..0)),
            ("x", "abc", None),
            ("(a|ab)(c|bcd)", "abcd", Some(0..4)),
            (r"(\w)\1", "abccd", Some(2..4)),
            (r"a(?=b)", "acab", Some(2..3)),
            (r"a(?!c)", "acab", Some(2..3)),
            (r"\bx", "ax x", Some(3..4)),
            ("[^a-c]", "abcd", Some(3..4)),
            ("[[:digit:]]{2,3}", "a1b2345", Some(3..6)),
            // Only ASCII letters are in a class.
            (r"\W", "a\u{e9}", Some(1..2)),
            ("\u{ac00}.", "a\u{ac00}\u{1f600}", Some(1..3)),
            // Escapes and quantifiers that other programs refuse or read in another way
            (r"\ca", "ca", Some(1..2)),
            ("a**", "aa", Some(0..2)),
            ("(a*)*b", "aab", Some(0..3)),
            // Groups keep their text from an earlier round.
            (r"(?:(a)|b)*\1", "aba", Some(0..3)),
            // One without a text never matches.
            (r"(?:(a)|b)\1", "b", None),
        ] {
            assert_eq!(search(expression, text), range, "{expression} in {text}");
        }
    }

    #[test]
    fn the_format_of_a_replacement() {
        assert_eq!(replace("b", "abcb", "[$&]"), "a[b]c[b]");
        // The text before a match begins behind the last one.
        assert_eq!(replace("b", "abcb", "($`|$')"), "a(a|cb)c(c|)");
        assert_eq!(replace("(a)(b)?", "aab", "$2$1$3$$$x$"), "a$$x$ba$$x$");
        assert_eq!(replace("(a)", "a", "$01$10$001"), "aa1");
        assert_eq!(replace("", "ab", "-"), "-a-b-");
        assert_eq!(replace("b*", "abc", "-"), "-a--c-");
        assert_eq!(replace("^a", "aaa", "-"), "-aa");
        let regex = Regex::new("a").unwrap();
        let first = regex.replace(&chars("banana"), &chars("$&$&"), true, 1000);
        assert_eq!(first.unwrap(), "baanana");
        let long = regex.replace(&chars("aaaa"), &chars("xxxx"), false, 15);
        assert_eq!(long, Err(TooLarge));
    }

    #[test]
    fn invalid_expressions() {
        for expression in [
            "(",
            ")",
            "[",
            "[^",
            "a)",
            "*",
            "(*)",
            "a{2,1}",
            "a{",
            "a{x}",
            "[b-a]",
            "[[:foo:]]",
            "[[.foo.]]",
            r"\",
            r"\x1",
            r"\u12",
            r"(\2)",
            r"\1(a)",
            "(?<a>b)",
            "(?=a)*",
            "^*",
        ] {
            assert!(Regex::new(expression).is_none(), "{expression}");
        }
    }

    /// Expressions that take forever or fill the memory end with an error.
    #[test]
    fn limits() {
        let text = vec!['a'; 100];
        for expression in ["(a+)+b", "((a*)*)*b"] {
            let regex = Regex::new(expression).unwrap();
            assert_eq!(regex.search(&text), Err(TooLarge), "{expression}");
        }
        for expression in ["(".repeat(100_000), "((a{99}){99}){99}".into()] {
            assert!(Regex::new(&expression).is_none());
        }
        assert!(Regex::new(&("a".to_owned() + &"*".repeat(100_000))).is_none());
        let repeated = |count| "(".repeat(90) + "a" + &("*".repeat(count) + ")").repeat(90);
        assert!(Regex::new(&repeated(2)).is_some() && Regex::new(&repeated(3)).is_none());
        // Each step compares many characters
        let regex = Regex::new(r"^(a*)(?:\1|\1|\1|\1)b").unwrap();
        assert_eq!(regex.search(&vec!['a'; 1_000_000]), Err(TooLarge));
    }
}
