//! Options of the command line: `src/cmdline_parser.cpp` and `Player::ParseCommandLine`.

use crate::engine::program::{BattleTest, StartOptions};

#[derive(Clone, Debug, Default)]
pub struct CommandLine {
    pub start: StartOptions,
    pub project_path: Option<String>,
    /// Folder of the saved games, else that of the game
    pub save_path: Option<String>,
    /// Folder of the translations, else `Language` in that of the game
    pub language_path: Option<String>,
    /// Empty without `--encoding`
    pub encoding: String,
    pub replay_input: Option<String>,
    pub record_input: Option<String>,
    /// `--seed`, `None` for one from the clock
    pub seed: Option<i32>,
    pub rtp_path: Option<String>,
    pub no_rtp: bool,
    pub test_play: bool,
    /// Everything, for [`super::config`], which has its own options
    pub args: Vec<String>,
}

/// Goes through the arguments from left to right (`CmdlineParser`).
pub struct Parser<'a> {
    args: &'a [String],
    index: usize,
}

/// An option with the values behind it (`CmdlineArg`)
pub struct Argument<'a> {
    name: &'a str,
    pub values: &'a [String],
}

impl<'a> Parser<'a> {
    pub fn new(args: &'a [String]) -> Self {
        Self { args, index: 0 }
    }

    pub fn is_done(&self) -> bool {
        self.index >= self.args.len()
    }

    /// The next option if it is one of `names`, in any case. What follows are its values, up
    /// to the next `-`.
    pub fn next(&mut self, names: &[&str], max_values: usize) -> Option<Argument<'a>> {
        let name = self.args.get(self.index)?;
        if !names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            return None;
        }
        let rest = &self.args[self.index + 1..];
        let count = rest.iter().take(max_values);
        let count = count.take_while(|value| !value.starts_with('-')).count();
        self.index += 1 + count;
        Some(Argument {
            name,
            values: &rest[..count],
        })
    }

    pub fn skip(&mut self) {
        self.index += 1;
    }

    /// Gives values back, so that they are read as options.
    fn rewind_by(&mut self, count: usize) {
        self.index -= count;
    }
}

impl Argument<'_> {
    /// False for `--no-...`
    pub fn is_on(&self) -> bool {
        !self.name.starts_with("--no-")
    }

    /// The number at the start of a value (`strtol`)
    pub fn number(&self, index: usize) -> Option<i32> {
        let value = self.values.get(index)?;
        let value = value.trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r']);
        let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
        let digits = digits.bytes().take_while(u8::is_ascii_digit);
        let sign = if value.starts_with('-') { -1 } else { 1 };
        let number = digits.fold(None, |number: Option<i64>, digit| {
            let number = number.unwrap_or(0).saturating_mul(10);
            Some(number.saturating_add(sign * i64::from(digit - b'0')))
        });
        // What is too large for `int` loses its upper bits
        number.map(|number| number as i32)
    }

    fn text(&self) -> Option<String> {
        self.values.first().cloned()
    }
}

/// Unknown options are skipped, as in the original.
pub fn parse(args: &[String]) -> CommandLine {
    let mut line = CommandLine {
        args: args.to_vec(),
        ..Default::default()
    };
    let mut parser = Parser::new(args);
    // RPG_RT gets `BattleTest ShowTitle Window` before the number of the troop
    if let Some(arg) = parser.next(&["battletest"], 6) {
        let number = |index| arg.number(index).unwrap_or_default();
        line.start.battle_test = Some(match arg.values.len() {
            6.. => BattleTest {
                troop_id: number(2),
                formation: number(3),
                condition: number(4),
                terrain_id: number(5),
            },
            _ => BattleTest {
                troop_id: number(2),
                ..Default::default()
            },
        });
    }
    let battle_test_is_first = line.start.battle_test.is_some();

    let mut parser = Parser::new(args);
    while !parser.is_done() {
        if parser.next(&["testplay", "--test-play"], 0).is_some() {
            line.test_play = true;
        } else if parser.next(&["hidetitle", "--hide-title"], 0).is_some() {
            line.start.hide_title = true;
        } else if !battle_test_is_first
            && let Some(arg) = parser.next(&["battletest", "--battle-test"], 4)
        {
            let (test, unused) = battle_test(&arg);
            line.start.battle_test = Some(test);
            parser.rewind_by(unused);
        } else if let Some(arg) = parser.next(&["--project-path"], 1) {
            line.project_path = arg.text().or(line.project_path);
        } else if let Some(arg) = parser.next(&["--language-path"], 1) {
            line.language_path = arg.text().or(line.language_path);
        } else if let Some(arg) = parser.next(&["--save-path"], 1) {
            line.save_path = arg.text().or(line.save_path);
        } else if let Some(arg) = parser.next(&["--load-game-id"], 1) {
            line.start.load_game_id = arg.number(0).unwrap_or(line.start.load_game_id);
        } else if let Some(arg) = parser.next(&["--seed"], 1) {
            line.seed = arg.number(0).filter(|&seed| seed > 0).or(line.seed);
        } else if let Some(arg) = parser.next(&["--start-map-id"], 1) {
            line.start.start_map_id = arg.number(0).or(line.start.start_map_id);
        } else if let Some(arg) = parser.next(&["--start-position"], 2) {
            line.start.start_x = arg.number(0).or(line.start.start_x);
            line.start.start_y = arg.number(1).or(line.start.start_y);
        } else if let Some(arg) = parser.next(&["--start-party"], 4) {
            let members = (0..4).filter_map(|index| arg.number(index));
            line.start.start_party.extend(members);
        } else if let Some(arg) = parser.next(&["--record-input"], 1) {
            line.record_input = arg.text().or(line.record_input);
        } else if let Some(arg) = parser.next(&["--replay-input"], 1) {
            line.replay_input = arg.text().or(line.replay_input);
        } else if let Some(arg) = parser.next(&["--encoding"], 1) {
            line.encoding = arg.text().unwrap_or(line.encoding);
        } else if parser.next(&["--no-rtp", "--disable-rtp"], 0).is_some() {
            line.no_rtp = true;
        } else if let Some(arg) = parser.next(&["--rtp-path"], 1) {
            line.rtp_path = arg.text().or(line.rtp_path);
        } else if let Some(arg) = parser.next(&["--language"], 1) {
            if let Some(language) = arg.text() {
                let is_default = language.is_empty() || language == "default";
                line.start.language = (!is_default).then_some(language);
            }
        } else {
            parser.skip();
        }
    }
    line
}

/// `--battle-test TROOP [FORMATION CONDITION TERRAIN]`, and how many of the values are none.
fn battle_test(arg: &Argument) -> (BattleTest, usize) {
    let number = |index| arg.number(index).unwrap_or_default();
    let mut test = BattleTest {
        troop_id: number(0),
        ..Default::default()
    };
    match arg.values.len() {
        4 if arg.number(1).is_none() => (test, 3),
        4 => {
            test.formation = number(1);
            test.condition = number(2);
            test.terrain_id = number(3);
            (test, 0)
        }
        count @ 2.. => (test, count - 1),
        _ => (test, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> CommandLine {
        let args: Vec<_> = line.split(' ').map(str::to_owned).collect();
        super::parse(&args)
    }

    #[test]
    fn options_of_the_start() {
        let line = parse(
            "x --Start-Position 5 6y --start-party 1 a 3 4 5 --start-map-id 12 --seed 0 --seed 7 \
             --language none --encoding 932 --project-path a/b --test-play --load-game-id",
        );
        let start = &line.start;
        assert_eq!((start.start_x, start.start_y), (Some(5), Some(6)));
        assert_eq!(start.start_party, [1, 3, 4]);
        assert_eq!(start.start_map_id, Some(12));
        assert_eq!(line.seed, Some(7));
        assert_eq!(start.language.as_deref(), Some("none"));
        assert_eq!(line.encoding, "932");
        assert_eq!(line.project_path.as_deref(), Some("a/b"));
        assert!(line.test_play && !start.hide_title);
        assert_eq!(start.load_game_id, 0);
        assert_eq!(
            parse("--language a --language default").start.language,
            None
        );
    }

    #[test]
    fn values_that_belong_to_nothing_are_options() {
        let line = parse("--battle-test 5 hidetitle testplay");
        assert_eq!(line.start.battle_test.unwrap().troop_id, 5);
        assert!(line.start.hide_title && line.test_play);
        let line = parse("--battle-test 5 a hidetitle testplay");
        assert_eq!(line.start.battle_test.unwrap().formation, 0);
        assert!(line.start.hide_title && line.test_play);

        let line = parse("BattleTest ShowTitle Window 3 2 1 4");
        let test = BattleTest {
            troop_id: 3,
            formation: 2,
            condition: 1,
            terrain_id: 4,
        };
        assert_eq!(line.start.battle_test, Some(test));
    }

    #[test]
    fn numbers_like_strtol() {
        let number = |text: &str| {
            let args = [String::from("--seed"), text.into()];
            let arg = Parser::new(&args).next(&["--seed"], 1)?;
            arg.number(0)
        };
        assert_eq!(number(" \t+12x"), Some(12));
        assert_eq!(number(" -3"), Some(-3));
        assert_eq!(number("4294967297"), Some(1));
        assert_eq!(number("x"), None);
        assert_eq!(number(""), None);
        assert_eq!(number("-3"), None, "an option, not a value");
    }
}
