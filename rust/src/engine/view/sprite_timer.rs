//! The two timers: `src/sprite_timer.cpp`.

use super::cache;
use crate::engine::env::FPS;
use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

const DIGIT_WIDTH: i32 = 8;
const HEIGHT: i32 = 16;

pub struct SpriteTimer {
    /// 0 or 1
    which: usize,
    x: i32,
    /// `00:00`, made for each drawing
    bitmap: Option<Bitmap>,
}

impl SpriteTimer {
    pub fn new(game: &Game, which: usize) -> Self {
        const WIDTH: i32 = DIGIT_WIDTH * 5;
        let (menu_x, _) = game.env.menu_offset();
        Self {
            which,
            x: match which {
                0 => menu_x + 4,
                _ => game.env.screen_width - WIDTH - 4 - menu_x,
            },
            bitmap: Bitmap::new(WIDTH, HEIGHT, true),
        }
    }

    /// Asks for the time and the system graphic only now.
    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let party = &game.party;
        // Only games without a system graphic never show a timer
        if !party.is_timer_visible(self.which, game.is_battle_running()) {
            return;
        }
        let (Some(system), Some(bitmap)) = (cache::system(game, false), &mut self.bitmap) else {
            return;
        };
        let seconds = party.timer_seconds(self.which);
        let (minutes, seconds) = (seconds / 60, seconds % 60);
        // The colon is the symbol after the digits. It blinks
        let has_colon = party.timer_frames(self.which) % FPS >= FPS / 2;
        let symbols = [
            Some(minutes / 10),
            Some(minutes % 10),
            has_colon.then_some(10),
            Some(seconds / 10),
            Some(seconds % 10),
        ];
        bitmap.clear();
        for (place, symbol) in (0..).zip(symbols) {
            if let Some(symbol) = symbol {
                let rect = Rect::new(32 + DIGIT_WIDTH * symbol, 32, DIGIT_WIDTH, HEIGHT);
                bitmap.blit(place * DIGIT_WIDTH, 0, &system, &rect, Opacity::OPAQUE);
            }
        }

        let (_, menu_y) = game.env.menu_offset();
        // Where the message window is, even if it is not visible
        let message = game.message.window.as_ref();
        let y = if game.is_battle_running() {
            game.env.screen_height / 3 * 2 - 20
        } else if message.is_some_and(|message| message.window.y < 20) {
            game.env.screen_height - 20 - menu_y
        } else {
            menu_y + 4
        };
        dst.blit(self.x, y, bitmap, &bitmap.rect(), Opacity::OPAQUE);
    }
}
