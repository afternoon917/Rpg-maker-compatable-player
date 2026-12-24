//! About the program, in the settings: `src/window_about.cpp`.

use super::logo;
use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::player_settings::Ui;
use crate::engine::text_draw::Align;

pub struct WindowAbout {
    pub window: Window,
}

impl WindowAbout {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self { window };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let version = format!("v{}", logo::version_string());
        let mut lines = [
            "EasyRPG Player is a RPG Maker 2000/2003",
            "interpreter.",
            "Licensed under the GPLv3.",
            "",
            &version,
            "",
            "Website: easyrpg.org",
            "Contact us: easyrpg.org/contact",
            "",
            "Bugs: github.com/EasyRPG/Player/issues",
            "Contribute: easyrpg.org/contribute",
        ];
        if game.player_settings.ui == Ui::Android {
            // The original has "Contact us" and "Bugs" here, but this app is not theirs
            lines[7] = "";
            lines[8] = "This app is an unofficial port in Rust.";
            lines[9] = "Please do not send its bugs to EasyRPG.";
        }
        for (index, line) in (0..).zip(lines) {
            let at = (0, 2 + 14 * index);
            (self.window).draw_text(game, at, system_color::DEFAULT, line, Align::Left);
        }
    }
}
