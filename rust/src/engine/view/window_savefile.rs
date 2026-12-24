//! A saved game in the list of them: `src/window_savefile.cpp`.

use super::list::Z;
use super::window::Window;
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};
use crate::gfx::rect::Rect;
use crate::lcf::SaveTitle;

pub const HEIGHT: i32 = 64;
/// Rows at the top and at the bottom of the screen for the help window and the arrows
pub const TOP: i32 = 40;
const BOTTOM: i32 = 8;

/// The color of the system graphic for the names of values
const NAME: i32 = 1;

pub struct WindowSaveFile {
    pub window: Window,
    /// Number of the file, 0 for the first one
    index: i32,
    pub content: SaveFileContent,
    /// It can be chosen: `HasSave`. A corrupted file can only be replaced.
    pub is_enabled: bool,
}

/// What is known about the file
pub enum SaveFileContent {
    /// There is no file.
    Nothing,
    Corrupted,
    Party(Box<SaveTitle>),
}

impl WindowSaveFile {
    pub fn new(game: &Game, x: i32, z: Z, width: i32, index: i32) -> Self {
        let mut window = Window::new(game, x, TOP + index * HEIGHT, width, HEIGHT);
        window.z = z;
        window.border_x = 4;
        // Loading a game with another system graphic leaves the list as it is
        window.keeps_system_graphic = true;
        window.margins = Some((TOP, BOTTOM));
        window.create_contents(width - 8, HEIGHT - 16);
        Self {
            window,
            index,
            content: SaveFileContent::Nothing,
            is_enabled: false,
        }
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let color = match self.is_enabled {
            true => system_color::DEFAULT,
            false => system_color::DISABLED,
        };
        let is_rpg2k3 = game.env.is_rpg2k3();
        let terms = &game.env.db.terms;
        let font = Font::current(&game.env, &game.system.data);
        let width = |text| text_draw::size(&font, text).width;
        let number_x = 4 + width(&terms.file) + width(" ") / 2;
        let number = format!("{:>2}", self.index + 1);

        let window = &mut self.window;
        let mut draw = |x, y, color, text: &str| {
            window.draw_text(game, (x, y), color, text, Align::Left);
        };
        draw(4, 2, color, &terms.file);
        draw(number_x, 2, color, &number);
        let title = match &self.content {
            SaveFileContent::Nothing => return,
            SaveFileContent::Corrupted => {
                draw(4, 18, system_color::KNOCKOUT, "Savegame corrupted");
                return;
            }
            SaveFileContent::Party(title) => title,
        };
        draw(4, 18, color, &title.hero_name);
        // Long names of values are drawn over each other, as in RPG_RT
        draw(4, 34, NAME, &terms.lvl_short);
        draw(16, 34, color, &format!("{:>2}", title.hero_level));
        draw(46, 34, NAME, &terms.hp_short);
        let digits = if is_rpg2k3 { 4 } else { 3 };
        draw(58, 34, color, &format!("{:>digits$}", title.hero_hp));
        let faces = [
            (&title.face1_name, title.face1_id),
            (&title.face2_name, title.face2_id),
            (&title.face3_name, title.face3_id),
            (&title.face4_name, title.face4_id),
        ];
        for (x, (name, id)) in (92..).step_by(56).zip(faces) {
            window.draw_face(game, name, id, (x, 0), false);
        }
    }

    pub fn update(&mut self, game: &Game) {
        self.window.update(game);
        self.window.cursor_rect = if self.window.active {
            let font = Font::current(&game.env, &game.system.data);
            let width = |text| text_draw::size(&font, text).width;
            let width = width(&game.env.db.terms.file) + width(" ") * 5 / 2 + 8;
            Rect::new(0, 0, width, 16)
        } else {
            Rect::default()
        };
    }
}
