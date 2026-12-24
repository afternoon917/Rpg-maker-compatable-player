//! What the lists of saved games have in common, for [`SceneSave`](super::scene_save) and
//! [`SceneLoad`](super::scene_load): `src/scene_file.cpp`.

use std::rc::Rc;

use super::game::Game;
use super::input::Button;
use super::output;
use super::scene;
use super::scene_menu::MENU_WIDTH;
use super::system::{self, Sfx};
use super::view::SceneSprite;
use super::view::cache;
use super::view::list::{Id, priority};
use super::view::sprite::Sprite;
use super::view::window::{ARROW_FRAMES, Window};
use super::view::window_help::WindowHelp;
use super::view::window_savefile::{HEIGHT, SaveFileContent, TOP, WindowSaveFile};
use crate::files::savegame_name;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::rect::Rect;
use crate::lcf::Save;

/// Files that fit on the screen
const VISIBLE: usize = 3;
const MOVE_FRAMES: i32 = 7;
const ARROW_HEIGHT: i32 = 8;

pub struct SceneFile {
    help: WindowHelp,
    pub files: Vec<WindowSaveFile>,
    /// The one under the cursor
    index: usize,
    /// The first one on the screen
    top_index: usize,
    /// The arrows are visible in the first half of `ARROW_FRAMES * 2`.
    arrow_frame: i32,
}

impl SceneFile {
    /// `Start`. `message` is the text of the help window.
    pub fn start(game: &mut Game, message: &str) -> Self {
        let x = game.env.menu_offset.0;
        let mut help = WindowHelp::new(game, x, 0, MENU_WIDTH, 32);
        help.set_text(game, message);
        help.window.z = priority::WINDOW + 1;

        let mut files = Vec::new();
        // The newest file, the first one of several
        let mut latest = (0.0, 0);
        for index in 0..game.env.max_save_files() {
            let mut file = WindowSaveFile::new(game, x, priority::WINDOW, MENU_WIDTH, index);
            file.content = read_title(game, index + 1);
            if let SaveFileContent::Party(title) = &file.content {
                file.is_enabled = true;
                if title.timestamp > latest.0 {
                    latest = (title.timestamp, files.len());
                }
            }
            files.push(file);
        }
        show_arrows(game);

        let mut this = Self {
            help,
            files,
            index: latest.1,
            top_index: latest.1.saturating_sub(VISIBLE - 1),
            arrow_frame: 0,
        };
        this.refresh_windows(game);
        for file in &mut this.files {
            file.update(game);
        }
        this
    }

    pub fn window(&self, index: usize) -> Option<&Window> {
        match index.checked_sub(1) {
            None => Some(&self.help.window),
            Some(index) => self.files.get(index).map(|file| &file.window),
        }
    }

    /// `vUpdate`. `act` gets the number of the file that the player has chosen.
    pub fn update(&mut self, game: &mut Game, act: impl FnOnce(&mut Game, i32)) {
        self.update_arrows(game);
        if !self.files.iter().any(|file| file.window.is_moving()) {
            if game.input.is_triggered(Button::Cancel) {
                system::se_play_system(game, Sfx::Cancel);
                scene::pop(game);
            } else if game.input.is_triggered(Button::Decision) {
                if self.files[self.index].is_enabled {
                    system::se_play_system(game, Sfx::Decision);
                    act(game, self.index as i32 + 1);
                } else {
                    system::se_play_system(game, Sfx::Buzzer);
                }
            }
            self.move_cursor(game);
        }
        for file in &mut self.files {
            file.update(game);
        }
    }

    fn move_cursor(&mut self, game: &mut Game) {
        let (old_index, last) = (self.index, self.files.len() - 1);
        let repeated = |game: &Game, button| game.input.is_repeated(button);
        let triggered = |game: &Game, button| game.input.is_triggered(button);

        // From one end to the other only when the button was released before
        let is_new = triggered(game, Button::Down) || triggered(game, Button::ScrollDown);
        if is_new || (repeated(game, Button::Down) && self.index < last) {
            system::se_play_system(game, Sfx::Cursor);
            self.index = (self.index + 1) % self.files.len();
        }
        let is_new = triggered(game, Button::Up) || triggered(game, Button::ScrollUp);
        if is_new || (repeated(game, Button::Up) && self.index > 0) {
            system::se_play_system(game, Sfx::Cursor);
            self.index = (self.index + last) % self.files.len();
        }
        if repeated(game, Button::PageDown) && self.index < last {
            system::se_play_system(game, Sfx::Cursor);
            self.index = (self.index + VISIBLE).min(last);
        }
        if repeated(game, Button::PageUp) && self.index > 0 {
            system::se_play_system(game, Sfx::Cursor);
            self.index = self.index.saturating_sub(VISIBLE);
        }
        if self.index == old_index {
            return;
        }

        let old_top_index = self.top_index;
        let first = (self.index + 1).saturating_sub(VISIBLE);
        self.top_index = old_top_index.clamp(first, self.index);
        let distance = (old_top_index as i32 - self.top_index as i32) * HEIGHT;
        if distance != 0 {
            for file in &mut self.files {
                let (x, y) = (file.window.x, file.window.y);
                let window = &mut file.window;
                window.start_movement((x, y), (x, y + distance), MOVE_FRAMES);
            }
        }
        self.refresh_windows(game);
    }

    /// The places are those after a movement. The windows take the first step to them in the
    /// next `update`.
    fn refresh_windows(&mut self, game: &Game) {
        for (index, file) in self.files.iter_mut().enumerate() {
            file.window.y = TOP + (index as i32 - self.top_index as i32) * HEIGHT;
            file.window.active = index == self.index;
            file.refresh(game);
        }
    }

    fn update_arrows(&mut self, game: &mut Game) {
        let show_up = self.top_index > 0;
        let show_down = self.top_index + VISIBLE < self.files.len();
        if show_up || show_down {
            self.arrow_frame = (self.arrow_frame + 1) % (ARROW_FRAMES * 2);
        }
        let is_bright = self.arrow_frame < ARROW_FRAMES;
        for (arrow, show) in game.view.sprites.iter_mut().zip([show_up, show_down]) {
            arrow.sprite.visible = show && is_bright;
        }
    }
}

/// Reads the file with this number, or as much as the list shows of it.
fn read_title(game: &Game, number: i32) -> SaveFileContent {
    let Some(name) = game.files.save.find(&savegame_name(number)) else {
        return SaveFileContent::Nothing;
    };
    let file = game.files.save.open(&name);
    let Ok(bytes) = file.and_then(|file| file.into_bytes()) else {
        output::debug(format_args!("Save {name} read error"));
        return SaveFileContent::Corrupted;
    };
    match Save::read(&bytes, game.env.encoding) {
        Ok(save) => SaveFileContent::Party(Box::new(save.title)),
        Err(_) => {
            output::debug(format_args!("Save {name} corrupted"));
            SaveFileContent::Corrupted
        }
    }
}

/// `MakeArrowSprite` for both: above and below the list, not visible yet
fn show_arrows(game: &mut Game) {
    let system = cache::system_or_black(game, false);
    let bottom = game.env.screen_height - ARROW_HEIGHT;
    game.view.sprites = [(8, 32), (16, bottom)]
        .map(|(image_y, y)| {
            let rect = Rect::new(40, image_y, 16, ARROW_HEIGHT);
            let mut sprite = Sprite::default();
            sprite.set_bitmap(Bitmap::from_part(&system, &rect, true).map(Rc::new));
            sprite.x = MENU_WIDTH / 2 - 8 + game.env.menu_offset.0;
            sprite.y = y;
            sprite.visible = false;
            let z = priority::WINDOW + 2;
            SceneSprite { z, sprite }
        })
        .into();
    game.view.list.add(Id::Sprite(0));
    game.view.list.add(Id::Sprite(1));
}
