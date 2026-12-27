//! The playtime in the main menu and in variables: `src/dynrpg_gameclock.cpp`, "Main Menu Game
//! Playtime Clock" by PepsiOtaku.
//!
//! It counts real time, so a game that runs faster does not change it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use super::{Variables, WriteHook, set_variable, strip_image_extension};
use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::scene::SceneKind;
use crate::engine::text_draw::{self, Align};
use crate::engine::variables::Op;
use crate::engine::view::cache;
use crate::engine::view::list::{Id, Z, priority};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;
use crate::text::{Ini, read_utf8};

/// Size of the area that a menu has
const MENU: (i32, i32) = (320, 240);
/// The clock is drawn anew after this many frames.
const DRAW_EVERY: u8 = 11;

/// IDs of variables in `DynRPG.ini`, 0 for one that is not used
struct VariableIds {
    session_start: i32,
    session_current: i32,
    session_secs: i32,
    total_secs: i32,
    total_hh: i32,
    total_mm: i32,
    total_ss: i32,
    restart_trigger: i32,
    foreground: i32,
    background: i32,
}

/// Its state is behind an `Rc`, because the hook of the variables needs it too, and in cells,
/// because drawing changes it.
#[derive(Clone)]
pub struct GameClock(Rc<Clock>);

struct Clock {
    config: Ini,
    ids: VariableIds,
    /// Playtime of all earlier sessions
    earlier_secs: Cell<u32>,
    /// Frames since the clock was drawn, 0 if it has to be drawn now
    frame_timer: Cell<u8>,
    /// `SceneEntry::number` of the menu that was on top last
    menu: Cell<Option<u32>>,
    images: RefCell<Images>,
    /// Frames since the start if the time is fixed, see [`Clock::seconds`]
    frames: Cell<Option<i32>>,
    /// `Map::written_by_plugin`
    written: Rc<Cell<i32>>,
}

/// An image of `DynRPG.ini`: not looked for yet, or `None` if there is none
type Image = Option<Option<Rc<Bitmap>>>;

#[derive(Default)]
struct Images {
    foreground: Image,
    background: Image,
    clock: Option<Bitmap>,
}

impl GameClock {
    /// The name of the library and of its section in `DynRPG.ini`
    pub const DLL_NAME: &str = "game_clock";

    pub fn new(game: &mut Game, plugin: usize) -> Self {
        let config = super::settings(game);
        let id = |key| config.get_integer(Self::DLL_NAME, key).unwrap_or(0) as i32;
        let ids = VariableIds {
            session_start: id("SessionStart"),
            session_current: id("SessionCurrent"),
            session_secs: id("SessionSecs"),
            total_secs: id("PlaytimeSecs"),
            total_hh: id("PlaytimeHH"),
            total_mm: id("PlaytimeMM"),
            total_ss: id("PlaytimeSS"),
            restart_trigger: id("RestartTrigger"),
            foreground: id("ForegroundVar"),
            background: id("BackgroundVar"),
        };
        let clock = Self(Rc::new(Clock {
            config,
            ids,
            earlier_secs: Cell::new(0),
            frame_timer: Cell::new(0),
            menu: Cell::new(None),
            images: RefCell::default(),
            frames: Cell::new(fixed_time(game)),
            written: game.map.written_by_plugin.clone(),
        }));
        // Not if only an event has turned the patch on: the original asks earlier
        if game.env.config.patch_dynrpg {
            game.variables.set_write_hook(Some(clock.hook()));
        }
        let id = Id::GLOBAL;
        game.view.list.add(Id::DynRpg { plugin, id });
        clock
    }

    fn hook(&self) -> WriteHook {
        let clock = self.clone();
        Rc::new(move |variables, id, value| {
            // What the clock writes itself is not told to it
            let hook = variables.set_write_hook(None);
            clock.on_set_variable(variables, id, value);
            variables.set_write_hook(hook);
            true
        })
    }

    /// `OnSetVariable`
    pub fn on_set_variable(&self, variables: &mut Variables, id: i32, value: i32) {
        let clock = &self.0;
        let ids = &clock.ids;
        if id == ids.restart_trigger {
            // Counts on from the new value
            if ids.session_start > 0 {
                variables.op(ids.session_start, Op::Set, clock.seconds() as i32);
                clock.written.set(ids.session_start);
            }
            clock.earlier_secs.set(value as u32);
        }
        if id == ids.foreground {
            clock.reset_foreground();
        }
        if id == ids.background {
            clock.reset_background();
        }
    }

    /// Only necessary while the time is fixed.
    pub fn next_frame(&self, game: &Game) {
        self.0.frames.set(fixed_time(game));
    }

    pub fn on_new_game(&self, game: &mut Game) {
        self.0.start_session(game);
        self.0.earlier_secs.set(0);
    }

    pub fn on_load_game(&self, game: &mut Game) {
        let clock = &self.0;
        clock.start_session(game);
        let earlier_secs = variable(game, clock.ids.total_secs) as u32;
        clock.earlier_secs.set(earlier_secs);
        // The loaded game can want other images
        clock.reset_foreground();
        clock.reset_background();
    }

    pub fn on_frame(&self, game: &mut Game) {
        let clock = &self.0;
        let ids = &clock.ids;
        let now = clock.seconds();
        set(game, ids.session_current, now);
        let session_secs = now.wrapping_sub(variable(game, ids.session_start) as u32);
        set(game, ids.session_secs, session_secs);

        let total_secs = clock.earlier_secs.get().wrapping_add(session_secs);
        set(game, ids.total_secs, total_secs);
        set(game, ids.total_hh, (total_secs / 3600) as u16);
        set(game, ids.total_mm, (total_secs % 3600 / 60) as u8);
        set(game, ids.total_ss, (total_secs % 60) as u8);

        if game.scenes.current() != SceneKind::Menu {
            clock.frame_timer.set(0);
            return;
        }
        match clock.frame_timer.get() {
            timer @ 1..DRAW_EVERY => clock.frame_timer.set(timer + 1),
            _ => clock.draw_clock(game),
        }
    }

    pub fn place(&self, _id: u32) -> Option<(Z, bool)> {
        Some((priority::TIMER, true))
    }

    /// Draws the clock over the menu. During a transition the menu is not the scene on top, but
    /// its list is drawn, so the clock fades together with it.
    pub fn draw(&self, game: &Game, _id: u32, screen: &mut Bitmap) {
        let clock = &self.0;
        let scenes = &game.scenes;
        if let Some(entry) = scenes.stack.last()
            && entry.kind == SceneKind::Menu
        {
            clock.menu.set(Some(entry.number));
        }
        if clock.menu.get() != Some(scenes.shown_number) {
            return;
        }
        if clock.frame_timer.get() == 0 {
            // The transition is drawn before the first `on_frame`
            clock.draw_clock(game);
        }
        let images = clock.images.borrow();
        let foreground = images.foreground.iter().flatten().map(Rc::as_ref);
        let (x, y) = game.env.menu_offset;
        for image in foreground.chain(&images.clock) {
            screen.blit(x, y, image, &image.rect(), Opacity::OPAQUE);
        }
    }

    pub fn on_system_background_drawn(&self, game: &Game, screen: &mut Bitmap) {
        let clock = &self.0;
        let load = || clock.load_image(game, "BackgroundImage", clock.ids.background, false);
        let mut images = clock.images.borrow_mut();
        if let Some(image) = images.background.get_or_insert_with(load) {
            // Larger images are cut
            let mut part = Rect::new(0, 0, MENU.0, MENU.1);
            part.adjust(&image.rect());
            let (x, y) = game.env.menu_offset;
            screen.blit(x, y, image, &part, Opacity::OPAQUE);
        }
    }
}

impl Clock {
    /// Not a time of the day: only how much of it goes by matters. The original takes the time
    /// since the phone was started, which a program does not learn here; this is the time since
    /// it was asked for first. In a comparison with the original it is the time of the frames.
    fn seconds(&self) -> u32 {
        const FRAME_TIME: u64 = 16_666;
        static START: OnceLock<Instant> = OnceLock::new();
        let seconds = match self.frames.get() {
            Some(frames) => u64::from(frames as u32) * FRAME_TIME / 1_000_000,
            None => START.get_or_init(Instant::now).elapsed().as_secs(),
        };
        seconds as u32
    }

    fn start_session(&self, game: &mut Game) {
        set(game, self.ids.session_start, self.seconds());
    }

    fn reset_foreground(&self) {
        let mut images = self.images.borrow_mut();
        images.foreground = None;
        images.clock = None;
    }

    fn reset_background(&self) {
        self.images.borrow_mut().background = None;
    }

    /// `LoadIniImage` and `ImageKey`: when the variable is 2 it is that of `ForegroundImage2`.
    fn load_image(
        &self,
        game: &Game,
        key: &str,
        variable_id: i32,
        transparent: bool,
    ) -> Option<Rc<Bitmap>> {
        let path = match variable(game, variable_id) {
            number @ 1.. => self.text(&format!("{key}{number}")),
            _ => self.text(key),
        };
        let name = strip_image_extension(&path);
        (!name.is_empty()).then(|| cache::dynrpg_asset(game, name, transparent))
    }

    /// `GetConfig`
    fn text(&self, key: &str) -> String {
        let value = self.config.get_string(GameClock::DLL_NAME, key);
        read_utf8(value.unwrap_or_default())
    }

    /// `DrawClock`
    fn draw_clock(&self, game: &Game) {
        self.frame_timer.set(1);
        let mut images = self.images.borrow_mut();
        let Images {
            foreground, clock, ..
        } = &mut *images;
        foreground.get_or_insert_with(|| {
            self.load_image(game, "ForegroundImage", self.ids.foreground, true)
        });
        if clock.is_none() {
            *clock = Bitmap::new(88, 208, true);
        }
        let Some(clock) = clock else {
            return;
        };
        clock.clear();

        let hours = variable(game, self.ids.total_hh).to_string();
        // To the right, with 6 pixels for a digit
        let offset = (44 - 6 * hours.len() as i32).max(14);
        let time = format!(
            "{hours} {:02} {:02}",
            variable(game, self.ids.total_mm),
            variable(game, self.ids.total_ss)
        );
        let font = Font::current(&game.env, &game.system.data);
        let system = cache::system_or_black(game, false);
        let mut draw = |x, y, color, text: &str| {
            text_draw::draw(clock, (x, y), &font, (&system, color), text, Align::Left);
        };
        draw(offset, 184, 0, &time);
        draw(8, 168, 1, &self.text("TimeTextDisplay"));
        // In another color than the digits
        draw(26, 184, 1, "   :  :  ");
    }
}

fn fixed_time(game: &Game) -> Option<i32> {
    game.start.fixed_time.map(|_| game.time)
}

/// `GetVar`: 0 for one that is not in `DynRPG.ini`
fn variable(game: &Game, id: i32) -> i32 {
    match id {
        1.. => game.variables.get(id),
        _ => 0,
    }
}

/// `SetVar`
fn set(game: &mut Game, id: i32, value: impl Into<u32>) {
    if id > 0 {
        set_variable(game, id, value.into() as i32);
    }
}
