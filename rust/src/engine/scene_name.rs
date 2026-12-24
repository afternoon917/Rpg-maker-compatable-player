//! The name of an actor: `src/scene_name.cpp`.

use super::game::Game;
use super::input::Button;
use super::output;
use super::scene;
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::view::window::Window;
use super::view::window_face::WindowFace;
use super::view::window_keyboard::{DONE, NEXT_PAGE, Page, SPACE, WindowKeyboard};
use super::view::window_name::WindowName;

pub struct SceneName {
    actor_id: i32,
    /// The pages of characters that the encoding of the game has, and the one that is shown
    pages: Vec<Page>,
    page: usize,
    face: WindowFace,
    name: WindowName,
    keyboard: WindowKeyboard,
}

/// The pages of characters for an encoding, and what the key shows that ends the input.
/// Letters and symbols are there always. M6: a translation chooses by its language.
fn pages_of(code_page: Option<u32>) -> (Vec<Page>, &'static str) {
    use Page::*;
    let (first, done): (&[Page], _) = match code_page {
        Some(932) => (&[Hiragana, Katakana], "<決定>"),
        Some(949) => (&[Hangul1, Hangul2], "<결정>"),
        Some(936) => (&[ZhCn1, ZhCn2], "<确定>"),
        Some(950) => (&[ZhTw1, ZhTw2], "<確定>"),
        // Russian: there is no way to tell it from other languages with these letters
        Some(1251) => (&[RuCyrl], "<OK>"),
        _ => (&[], DONE),
    };
    ([first, &[Letter, Symbol]].concat(), done)
}

impl SceneName {
    pub fn start(game: &mut Game, actor_id: i32, charset: i32, use_default_name: bool) -> Self {
        let (x, y) = game.env.menu_offset;
        let (x, y) = (x + 32, y + 8);
        let face = WindowFace::new(game, x, y, 64, 64, actor_id);
        let actor = game.actors.get(actor_id).filter(|_| use_default_name);
        let old_name = actor.map_or("", |actor| actor.name(&game.env)).to_owned();
        let name = WindowName::new(game, x + 64, y + 32, 192, 32, &old_name);

        let (pages, done) = pages_of(game.env.encoding.code_page());
        let keyboard = WindowKeyboard::new(game, x, y + 64, 256, 160, done);
        let last = pages.len() as i32 - 1;
        let page = charset.clamp(0, last);
        if page != charset {
            output::warning(format_args!(
                "EnterHeroName: Invalid keyboard page {charset}, using page {page}"
            ));
        }
        let mut scene = Self {
            actor_id,
            page: page as usize,
            pages,
            face,
            name,
            keyboard,
        };
        scene.show_page(game);
        scene
    }

    /// The keyboard with the current page, whose key for pages names the next one
    fn show_page(&mut self, game: &Game) {
        let next = (self.page + 1) % self.pages.len();
        let (page, next) = (self.pages[self.page], self.pages[next]);
        self.keyboard.set_pages(game, page, next);
    }

    fn choose(&mut self, game: &mut Game) {
        match self.keyboard.selected() {
            DONE => {
                let actor = game.actors.get_mut(self.actor_id);
                if self.name.name.is_empty() {
                    let name = actor.map_or("", |actor| actor.name(&game.env)).to_owned();
                    self.name.set(game, &name);
                } else {
                    if let Some(actor) = actor {
                        actor.set_name(&game.env, &self.name.name);
                    }
                    scene::pop(game);
                }
            }
            NEXT_PAGE => {
                self.page = (self.page + 1) % self.pages.len();
                self.show_page(game);
            }
            SPACE => self.name.append(game, " "),
            text => self.name.append(game, text),
        }
    }
}

impl Scene for SceneName {
    fn update(&mut self, game: &mut Game) {
        self.keyboard.update(game);
        self.name.update(game);
        if game.input.is_triggered(Button::Cancel) {
            if self.name.name.is_empty() {
                system::se_play_system(game, Sfx::Buzzer);
            } else {
                system::se_play_system(game, Sfx::Cancel);
                self.name.erase(game);
            }
        } else if game.input.is_triggered(Button::Decision) {
            system::se_play_system(game, Sfx::Decision);
            self.choose(game);
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [&self.face.window, &self.name.window, &self.keyboard.window];
        windows.get(index).copied()
    }
}
