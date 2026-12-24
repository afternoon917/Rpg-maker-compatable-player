//! Warnings on the screen: `src/message_overlay.cpp`. Nothing else tells a player that a file
//! is missing.

use std::collections::VecDeque;

use super::list::Id;
use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::output::{self, Level, Message};
use crate::engine::text_draw;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;
use crate::gfx::opacity::Opacity;
use crate::text::Encoding;

const LINE_HEIGHT: i32 = 12;
const MAX_LINES: usize = 10;
/// Frames until the first line goes
const LINE_TIME: i32 = 150;

#[derive(Default)]
pub struct MessageOverlay {
    /// `None` until the first update, which also puts the overlay on the list.
    images: Option<Images>,
    /// Messages of `setup`. The original reads the game in the second frame, and only then
    /// they come.
    of_setup: Vec<Message>,
    lines: VecDeque<Line>,
    /// The last message before it was wrapped
    last_message: String,
    /// The lines are not those of the image.
    dirty: bool,
    /// Frames since the last line has gone or a message was repeated
    counter: i32,
    /// `SetShowAll`: also the lines that are gone. A key of the player switches it.
    show_all: bool,
}

struct Images {
    /// All lines
    text: Bitmap,
    /// The background of a line
    black: Bitmap,
}

struct Line {
    text: String,
    color: Color,
    hidden: bool,
    repeat_count: i32,
}

/// Before the first frame, with the messages from before the game was read
pub fn start(game: &mut Game, messages: Vec<Message>) {
    let mut overlay = MessageOverlay {
        of_setup: output::take_messages(),
        ..Default::default()
    };
    for message in messages {
        overlay.add_message(game, &message);
    }
    game.view.overlay = overlay;
}

/// `Font::Default`, also for the time when the original does not know the game yet
pub fn font(game: &Game) -> Font {
    match game.objects_ready {
        true => Font::current(&game.env, &game.system.data),
        false => Font::new(Encoding::for_name("1252").expect("it is known"), false),
    }
}

/// The first scene has read the game now.
pub fn add_messages_of_setup(game: &mut Game) {
    let mut overlay = std::mem::take(&mut game.view.overlay);
    overlay.take_messages(game);
    for message in std::mem::take(&mut overlay.of_setup) {
        overlay.add_message(game, &message);
    }
    game.view.overlay = overlay;
}

/// `Update`, in each frame between the scene and the drawing
pub fn update(game: &mut Game) {
    if game.view.overlay.images.is_none() {
        on_resolution_change(game);
    }
    let mut overlay = std::mem::take(&mut game.view.overlay);
    overlay.take_messages(game);
    if overlay.is_visible() {
        overlay.counter += 1;
        if overlay.counter > LINE_TIME {
            overlay.counter = 0;
            if let Some(line) = overlay.lines.iter_mut().find(|line| !line.hidden) {
                line.hidden = true;
            }
            overlay.dirty = true;
        }
    }
    game.view.overlay = overlay;
}

/// `OnResolutionChange`. The new images are empty until something changes, as in the original.
pub fn on_resolution_change(game: &mut Game) {
    let overlay = &mut game.view.overlay;
    let is_new = overlay.images.is_none();
    let width = game.env.screen_width;
    let black = Bitmap::with_color(width, LINE_HEIGHT, Color::new(0, 0, 0, 255));
    let text = Bitmap::new(width, LINE_HEIGHT * MAX_LINES as i32, true);
    if let (Some(black), Some(text)) = (black, text) {
        overlay.images = Some(Images { text, black });
        if is_new {
            game.view.list.add(Id::MessageOverlay);
        }
    }
}

/// `Output::ToggleLog`: shows the last messages again, or not any more.
pub fn toggle_all(game: &mut Game) {
    let overlay = &mut game.view.overlay;
    overlay.show_all = !overlay.show_all;
    overlay.dirty = true;
}

impl MessageOverlay {
    /// `IsAnyMessageVisible`
    fn is_visible(&self) -> bool {
        self.lines.iter().any(|line| !line.hidden)
    }

    /// Messages since the last call. The original adds each at once; here that is done
    /// whenever the difference could be seen.
    fn take_messages(&mut self, game: &Game) {
        for message in output::take_messages() {
            self.add_message(game, &message);
        }
    }

    /// `AddMessage`, for each time the message came
    fn add_message(&mut self, game: &Game, message: &Message) {
        let text = &message.text;
        if text.is_empty() {
            return;
        }
        self.dirty = true;
        let mut repeated = message.count;
        if *text != self.last_message || self.lines.is_empty() {
            repeated -= 1;
            text.clone_into(&mut self.last_message);
            self.add_lines(game, message.level, text);
        }
        if repeated > 0
            && let Some(line) = self.lines.back_mut()
        {
            line.repeat_count = line.repeat_count.saturating_add(repeated);
            line.hidden = false;
            self.counter = 0;
        }
    }

    fn add_lines(&mut self, game: &Game, level: Level, text: &str) {
        let color = match level {
            Level::Warning => Color::new(255, 255, 0, 255),
            _ => Color::new(255, 255, 255, 255),
        };
        let font = font(game);
        let width = game.env.screen_width - 6;
        text_draw::word_wrap(&font, text, width, |line| {
            self.lines.push_back(Line {
                text: line.to_owned(),
                color,
                hidden: false,
                repeat_count: 0,
            });
        });
        while self.lines.len() > MAX_LINES {
            self.lines.pop_front();
        }
    }

    /// The original first draws the old image and then makes the new one, so that a change is
    /// visible one frame later.
    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        self.take_messages(game);
        if !self.is_visible() && !self.show_all {
            return;
        }
        let Some(Images { text, black }) = &mut self.images else {
            return;
        };
        dst.blit(0, 0, text, &text.rect(), Opacity::OPAQUE);
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        text.clear();
        let font = font(game);
        let lines = self.lines.iter();
        let lines = lines.filter(|line| !line.hidden || self.show_all);
        for (at, line) in (0..).zip(lines) {
            let y = at * LINE_HEIGHT;
            text.blit(0, y, black, &black.rect(), Opacity::new(128));
            match line.repeat_count {
                0 => text_draw::draw_color(text, 2, y, &font, line.color, &line.text),
                count => {
                    let line_text = format!("{} [{}x]", line.text, count.wrapping_add(1));
                    text_draw::draw_color(text, 2, y, &font, line.color, &line_text)
                }
            };
        }
    }
}
