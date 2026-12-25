//! What happens in a battle of 2000: `src/window_battlemessage.cpp`.

use super::list::priority;
use super::window::Window;
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::terms;
use crate::engine::text_draw::{self, Align};
use crate::text::replace_placeholders;

/// `linesPerPage`
pub const LINES_PER_PAGE: usize = 4;

pub struct WindowBattleMessage {
    pub window: Window,
    /// `GetLines`: one line of the window each
    pub lines: Vec<String>,
    /// The first line that is shown. It stays when lines are taken away, until
    /// [`WindowBattleMessage::scroll_to_end`].
    index: usize,
    needs_refresh: bool,
}

impl WindowBattleMessage {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_contents(width - 20, height - 16);
        window.visible = false;
        // Above the other windows, but below that of the messages
        window.z = priority::WINDOW + 50;
        Self {
            window,
            lines: Vec::new(),
            index: 0,
            needs_refresh: false,
        }
    }

    /// Each line of the text. If the terms are whole sentences they are wrapped, and then a line
    /// without a word is none.
    pub fn push(&mut self, game: &Game, message: &str) {
        // `ForEachLine`: nothing comes after the last line break.
        let lines = message.strip_suffix('\n').unwrap_or(message).split('\n');
        if terms::has_placeholders(&game.env) {
            let font = Font::current(&game.env, &game.system.data);
            for line in lines {
                text_draw::word_wrap(&font, line, self.window.width - 20, |part| {
                    self.lines.push(part.to_owned());
                });
            }
        } else {
            self.lines.extend(lines.map(str::to_owned));
        }
        self.needs_refresh = true;
    }

    pub fn push_with_subject(&mut self, game: &Game, message: &str, subject: &str) {
        let message = if terms::has_placeholders(&game.env) {
            replace_placeholders(message, &[('S', subject)])
        } else {
            format!("{subject}{message}")
        };
        self.push(game, &message);
    }

    pub fn pop(&mut self) {
        self.lines.pop();
        self.needs_refresh = true;
        self.index = self.index.min(self.lines.len());
    }

    pub fn pop_until(&mut self, line_number: usize) {
        self.lines.truncate(line_number);
        self.needs_refresh = true;
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.index = 0;
        self.needs_refresh = true;
    }

    /// The last lines are shown.
    pub fn scroll_to_end(&mut self) {
        let index = self.lines.len().saturating_sub(LINES_PER_PAGE);
        self.needs_refresh |= index != self.index;
        self.index = index;
    }

    fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let lines = self.lines.iter().skip(self.index).take(LINES_PER_PAGE);
        for (y, line) in (2..).step_by(16).zip(lines) {
            let color = system_color::DEFAULT;
            (self.window).draw_text(game, (0, y), color, line, Align::Left);
        }
        self.needs_refresh = false;
    }

    pub fn update(&mut self, game: &Game) {
        self.window.update(game);
        if self.needs_refresh {
            self.refresh(game);
        }
    }

    /// No line has a place any more. Also if the window is scrolled behind the last line: the
    /// original counts without a sign.
    pub fn is_page_filled(&self) -> bool {
        self.lines.len().wrapping_sub(self.index) >= LINES_PER_PAGE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::env::engine_type;
    use crate::engine::testing::{database_of, game_with, map_with};

    /// Does one thing after the other with a window and compares it each time with that of the
    /// original: the first line that is shown, `!` if the page is filled, and all lines.
    fn check(engine: i32, cases: &str) {
        let mut game = game_with(database_of(2000), map_with(vec![]));
        game.env.config.engine = engine;
        for case in cases.trim().split("> ").skip(1) {
            let (script, expected) = case.split_once('\n').unwrap();
            let mut window = WindowBattleMessage::new(&game, 0, 160, 320, 80);
            for (command, expected) in script.split("; ").zip(expected.lines()) {
                let (word, text) = command.split_once(' ').unwrap_or((command, ""));
                let text = text.replace("\\n", "\n");
                match word {
                    "push" => window.push(&game, &text),
                    "Bat:" => window.push_with_subject(&game, &text, "Bat"),
                    "pop" => window.pop(),
                    "until" => window.pop_until(text.parse().unwrap()),
                    "clear" => window.clear(),
                    "scroll" => window.scroll_to_end(),
                    _ => panic!("{command}"),
                }
                let filled = if window.is_page_filled() { "!" } else { "" };
                let lines = window.lines.iter().map(|line| format!("|{line}"));
                let state = format!("{}{filled}{}", window.index, lines.collect::<String>());
                assert_eq!(state, expected, "{command} in {script}");
            }
        }
    }

    #[test]
    fn lines_and_pages() {
        let cases = r"
> push one; push two\nthree; push four\n; push ; push \n\n; scroll; clear
0|one
0|one|two|three
0!|one|two|three|four
0!|one|two|three|four|
0!|one|two|three|four|||
3!|one|two|three|four|||
0
> push a\nb\nc; push d; push e; scroll; pop; pop; scroll; push f\ng; scroll
0|a|b|c
0!|a|b|c|d
0!|a|b|c|d|e
1!|a|b|c|d|e
1|a|b|c|d
1|a|b|c
0|a|b|c
0!|a|b|c|f|g
1!|a|b|c|f|g
> push a\nb\nc\nd\ne\nf; scroll; until 3; pop; pop; pop; push z; scroll
0!|a|b|c|d|e|f
2!|a|b|c|d|e|f
2|a|b|c
2|a|b
1|a
0
0|z
0|z
> push a\nb\nc\nd\ne\nf\ng\nh; scroll; until 2; push i; scroll; until 9
0!|a|b|c|d|e|f|g|h
4!|a|b|c|d|e|f|g|h
4!|a|b
4!|a|b|i
0|a|b|i
0|a|b|i
> until 0; scroll; push a; pop; push a; until 0; scroll
0
0
0|a
0
0|a
0
0
> Bat: attacks!; Bat: ; Bat: %S is\nhere %O
0|Batattacks!
0|Batattacks!|Bat
0!|Batattacks!|Bat|Bat%S is|here %O
> push This line is so long that it does not fit into the window with the messages of a battle
0|This line is so long that it does not fit into the window with the messages of a battle
";
        check(engine_type::RPG2K, cases);
    }

    #[test]
    fn whole_sentences_are_wrapped() {
        let cases = r"
> push This line is so long that it does not fit into the window with the messages of a battle; scroll
0|This line is so long that it does not fit into the|window with the messages of a battle
0|This line is so long that it does not fit into the|window with the messages of a battle
> push ; push a; push \n; push b\n\nc; push d\n
0
0|a
0|a
0|a|b|c
0!|a|b|c|d
> Bat: %S attacks!; Bat: attacks; Bat: %S bites %S, %O and %V; Bat: 100%% of %S\n%S
0|Bat attacks!
0|Bat attacks!|attacks
0|Bat attacks!|attacks|Bat bites Bat, %O and %V
0!|Bat attacks!|attacks|Bat bites Bat, %O and %V|100%% of Bat|Bat
> push Thislineissolongthatitdoesnotfitintothewindowwiththemessagesofabattleanditisoneword
0|Thislineissolongthatitdoesnotfitintothewindowwiththemessagesofabattleanditisoneword
> push This line is so long that it does not fit into the window with the messages of a battle and it goes on for a while, so there are more\nand more; push of them that come; scroll; pop; pop; pop; scroll
0!|This line is so long that it does not fit into the|window with the messages of a battle and it goes|on for a while, so there are more|and more
0!|This line is so long that it does not fit into the|window with the messages of a battle and it goes|on for a while, so there are more|and more|of them that come
1!|This line is so long that it does not fit into the|window with the messages of a battle and it goes|on for a while, so there are more|and more|of them that come
1|This line is so long that it does not fit into the|window with the messages of a battle and it goes|on for a while, so there are more|and more
1|This line is so long that it does not fit into the|window with the messages of a battle and it goes|on for a while, so there are more
1|This line is so long that it does not fit into the|window with the messages of a battle and it goes
0|This line is so long that it does not fit into the|window with the messages of a battle and it goes
";
        check(engine_type::RPG2K | engine_type::ENGLISH, cases);
    }
}
