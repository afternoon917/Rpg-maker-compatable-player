//! What is on the screen: `src/graphics.cpp` and the drawables of the original, one file each.
//!
//! Things take over the state of the game at the same moments as in the original, usually once
//! in each frame of their scene. `rust/ARCHITECTURE.md` has the rules and how to add one.

pub mod cache;
pub mod list;

mod autotile;
pub mod plane;
pub mod sprite;
pub mod sprite_airship_shadow;
pub mod sprite_character;
pub mod spriteset_map;
mod tile_image;
pub mod tilemap;

pub mod frame;
pub mod screen;
pub mod sprite_timer;

pub mod background;
pub mod battle_animation;
pub mod sprite_actor;
pub mod sprite_enemy;
pub mod sprite_picture;
pub mod sprite_weapon;
pub mod spriteset_battle;
pub mod transition;
pub mod weather;

pub mod logo;
pub mod message_overlay;
pub mod quit_window;
pub mod title;
pub mod window;
pub mod window_base;
pub mod window_command;
pub mod window_command_horizontal;
pub mod window_gold;
pub mod window_help;
pub mod window_menustatus;

pub mod window_about;
pub mod window_actorinfo;
pub mod window_actorsp;
pub mod window_actorstatus;
pub mod window_actortarget;
pub mod window_battlemessage;
pub mod window_battlestatus;
pub mod window_equip;
pub mod window_equipitem;
pub mod window_equipstatus;
pub mod window_face;
pub mod window_input_settings;
pub mod window_item;
pub mod window_keyboard;
pub mod window_name;
pub mod window_paramstatus;
pub mod window_savefile;
pub mod window_settings;
pub mod window_shop;
pub mod window_shopbuy;
pub mod window_shopnumber;
pub mod window_shopparty;
pub mod window_shopsell;
pub mod window_shopstatus;
pub mod window_skill;
pub mod window_skillstatus;
pub mod window_targetstatus;
pub mod window_teleport;

#[cfg(test)]
mod battle_tests;
pub mod window_debug_picture;
pub mod window_interpreter;
pub mod window_stringview;
pub mod window_varlist;

use std::collections::BTreeMap;

use self::battle_animation::BattleAnimationMap;
use self::list::{Id, List, Z, priority};
use self::message_overlay::MessageOverlay;
use self::sprite::Sprite;
use self::sprite_picture::SpritePicture;
use self::spriteset_battle::SpritesetBattle;
use self::spriteset_map::SpritesetMap;
use self::transition::TransitionImages;
use self::weather::Weather;
use self::window::Window;
use self::window_help::WindowHelp;
use super::battle;
use super::dynrpg;
use super::game::Game;
use super::scene::SceneKind;
use crate::gfx::bitmap::Bitmap;

/// All things that are drawn except the windows of scenes, which live there.
#[derive(Default)]
pub struct View {
    /// The picture that the player sees (the surface of the display). It stays from frame to
    /// frame, because a transition draws on the last one.
    screen: Option<Bitmap>,
    /// The things of the scene `scenes.shown`. The lists of other scenes are in their
    /// `SceneEntry`.
    pub list: List,

    /// From the start of a map scene to its end
    pub map: Option<SpritesetMap>,
    /// From the start of a battle to the end of its scene
    pub battle: Option<SpritesetBattle>,
    pub weather: Option<Weather>,
    pub battle_animation: Option<BattleAnimationMap>,
    /// By ID. A picture that was erased keeps its sprite.
    pub pictures: BTreeMap<i32, SpritePicture>,

    pub logo: Option<Sprite>,
    /// Pictures and arrows of the scene that is shown if it has a `SceneState`; those of other
    /// scenes are in their `SceneEntry`.
    pub sprites: Vec<SceneSprite>,

    pub transition: TransitionImages,
    pub quit_window: Option<WindowHelp>,
    pub overlay: MessageOverlay,
}

/// A picture of a scene
pub struct SceneSprite {
    pub z: Z,
    pub sprite: Sprite,
}

/// Scenes with things in `View`. The battle is before the map, whose window it gives back.
const SCENES: [SceneKind; 3] = [SceneKind::Logo, SceneKind::Battle, SceneKind::Map];

/// The scene has ended and is not shown any more: its destructor.
fn drop_scene(game: &mut Game, kind: SceneKind) {
    match kind {
        SceneKind::Logo => game.view.logo = None,
        SceneKind::Battle => {
            game.message.leave_battle();
            battle::quit(game);
        }
        SceneKind::Map => {
            game.view.map = None;
            game.message.leave_map();
        }
        _ => {}
    }
}

/// `ResetGameObjects`: the things of game objects are gone with them.
pub fn reset_game_objects(game: &mut Game) {
    let view = &mut game.view;
    view.weather = None;
    view.battle_animation = None;
    view.pictures.clear();
    view.quit_window = None;
    view.list.remove_all(|id| matches!(id, Id::DynRpg { .. }));
}

/// Before the first scene
pub fn start(game: &mut Game) {
    resize_screen(game);
    game.view.list.add(Id::Transition);
}

/// The display gets the size of the game (`ChangeDisplaySurfaceResolution`). A new one is black.
/// False if that is not possible.
pub fn resize_screen(game: &mut Game) -> bool {
    /// `fb_max_width` and `fb_max_height`
    const MAX: (i32, i32) = (1920, 1080);
    let (width, height) = (game.env.screen_width, game.env.screen_height);
    if (game.view.screen()).is_some_and(|old| (old.width(), old.height()) == (width, height)) {
        // The last frame stays, and it is visible while the title fades in
        return true;
    }
    if width > MAX.0 || height > MAX.1 {
        return false;
    }
    let screen = Bitmap::new(width, height, false);
    let is_valid = screen.is_some();
    game.view.screen = screen.or(game.view.screen.take());
    is_valid
}

impl View {
    /// The finished picture of the last frame. `None` before the start.
    pub fn screen(&self) -> Option<&Bitmap> {
        self.screen.as_ref()
    }

    /// For what the program itself draws on it after [`draw`]
    pub fn screen_mut(&mut self) -> Option<&mut Bitmap> {
        self.screen.as_mut()
    }

    /// The `z` of something and whether it is visible, `None` if it does not exist (any more).
    fn place(&self, game: &Game, id: Id) -> Option<(Z, bool)> {
        let map = self.map.as_ref();
        Some(match id {
            Id::Panorama => map.map(|_| (priority::BACKGROUND, true))?,
            Id::Tiles { layer, above } => map.map(|_| (tilemap::z(layer, above), true))?,
            Id::Character(index) => {
                let character = map?.characters.get(index)?;
                (character.z, character.sprite.visible)
            }
            Id::AirshipShadow(index) => {
                let shadow = map?.airship_shadows.get(index)?;
                (shadow.z, shadow.sprite.visible)
            }
            Id::Timer(_) => map.map(|_| (priority::TIMER, true))?,
            Id::Screen => map.map(|_| (priority::SCREEN, true))?,
            Id::Frame => (map?.frame.as_ref()).map(|_| (priority::FRAME, true))?,

            Id::BattleBackground
            | Id::BattleTimer(_)
            | Id::BattleScreen
            | Id::Battler(_)
            | Id::PoseAnimation(_)
            | Id::Weapon(_)
            | Id::RangedWeapon(_)
            | Id::TargetAnimation(_)
            | Id::FloatText(_) => self.battle.as_ref()?.place(id)?,

            Id::Weather => (self.weather.as_ref()).map(|_| (priority::WEATHER, true))?,
            Id::BattleAnimation => {
                let animation = self.battle_animation.as_ref()?;
                (priority::BATTLE_ANIMATION, animation.cells.sprite.visible)
            }
            Id::Picture(id) => {
                let picture = self.pictures.get(&id)?;
                (picture.z, picture.sprite.visible)
            }
            Id::DynRpg { plugin, id } => dynrpg::place(game, plugin, id)?,

            Id::Logo => (self.logo.as_ref()).map(|logo| (0, logo.visible))?,
            Id::Sprite(index) => {
                let SceneSprite { z, sprite } = self.sprites.get(index)?;
                (*z, sprite.visible)
            }

            Id::Transition => (priority::TRANSITION, game.transition.started),
            Id::MessageOverlay => (priority::OVERLAY, true),

            Id::MessageWindow
            | Id::NumberInputWindow
            | Id::GoldWindow
            | Id::Window(_)
            | Id::QuitWindow => {
                let window = self.window(game, id)?;
                (window.z, window.visible)
            }
        })
    }

    /// `None` if there is none, or if `id` is something else
    fn window<'a>(&'a self, game: &'a Game, id: Id) -> Option<&'a Window> {
        let message = game.message.window.as_ref();
        Some(match id {
            Id::MessageWindow => &message?.window,
            Id::NumberInputWindow => &message?.number_input.window,
            Id::GoldWindow => &message?.gold.window,
            Id::Window(index) => game.scenes.window(index)?,
            Id::QuitWindow => &self.quit_window.as_ref()?.window,
            _ => return None,
        })
    }

    fn draw(&mut self, game: &Game, id: Id, dst: &mut Bitmap) {
        match id {
            Id::Panorama
            | Id::Tiles { .. }
            | Id::Character(_)
            | Id::AirshipShadow(_)
            | Id::Timer(_)
            | Id::Screen
            | Id::Frame => {
                if let Some(map) = &mut self.map {
                    map.draw(game, id, dst);
                }
            }
            Id::BattleBackground
            | Id::BattleTimer(_)
            | Id::BattleScreen
            | Id::Battler(_)
            | Id::PoseAnimation(_)
            | Id::Weapon(_)
            | Id::RangedWeapon(_)
            | Id::TargetAnimation(_)
            | Id::FloatText(_) => {
                if let Some(battle) = &mut self.battle {
                    battle.draw(game, id, dst);
                }
            }
            Id::Weather => {
                if let Some(weather) = &mut self.weather {
                    weather.draw(game, dst);
                }
            }
            Id::BattleAnimation => {
                if let Some(animation) = &mut self.battle_animation {
                    // Sic: not in the picture of the map that fades out for another scene
                    let is_on_map = game.scenes.current() == SceneKind::Map;
                    let map = self.map.as_ref().filter(|_| is_on_map);
                    let map_offset = map.map(SpritesetMap::render_offset);
                    animation.draw(game, map_offset.unwrap_or_default(), dst);
                }
            }
            Id::Picture(id) => {
                if let Some(picture) = self.pictures.get_mut(&id) {
                    picture.draw(game, dst);
                }
            }
            Id::DynRpg { plugin, id } => dynrpg::draw(game, &self.pictures, plugin, id, dst),
            Id::Logo => {
                if let Some(logo) = &mut self.logo {
                    logo.draw(game, dst);
                }
            }
            Id::Sprite(index) => {
                if let Some(picture) = self.sprites.get_mut(index) {
                    picture.sprite.draw(game, dst);
                }
            }
            Id::Transition => self.transition.draw(game, dst),
            Id::MessageOverlay => self.overlay.draw(game, dst),

            Id::MessageWindow
            | Id::NumberInputWindow
            | Id::GoldWindow
            | Id::Window(_)
            | Id::QuitWindow => {
                if let Some(window) = self.window(game, id) {
                    window.draw(dst);
                }
            }
        }
    }

    /// `LocalDraw`: everything from `min` to `max`, with the background of the scene if `min`
    /// is 0.
    fn draw_range(&mut self, game: &Game, dst: &mut Bitmap, min: Z, max: Z) {
        let mut list = std::mem::take(&mut self.list);
        list.sort(|id| self.place(game, id).map(|(z, _)| z));
        if min == 0 && !list.is_empty() {
            self.draw_background(game, dst, &list);
        }
        let wanted = { list.iter() }.skip_while(|(z, _)| *z < min);
        for (_, id) in wanted.take_while(|(z, _)| *z <= max) {
            if self.place(game, id).is_some_and(|(_, visible)| visible) {
                self.draw(game, id, dst);
            }
        }
        self.list = list;
    }

    /// `DrawBackground` of the scene
    fn draw_background(&mut self, game: &Game, dst: &mut Bitmap, list: &List) {
        match game.scenes.shown {
            SceneKind::Logo | SceneKind::Battle => dst.clear(),
            SceneKind::Map => {
                if let Some(map) = &mut self.map
                    && map.requires_clear(game, list)
                {
                    dst.clear();
                }
            }
            _ => {
                dst.fill(game.system.background_color);
                dynrpg::on_system_background_drawn(game, dst);
            }
        }
    }
}

/// `Graphics::Draw`: the picture of a frame. While a transition runs, only it and what is above
/// it is drawn. It has drawn all the rest into its own pictures.
pub fn draw(game: &mut Game) {
    let mut view = std::mem::take(&mut game.view);
    if let Some(mut screen) = view.screen.take() {
        let transition = &game.transition;
        let min = if transition.is_active() {
            priority::TRANSITION
        } else if transition.is_erased_not_active() {
            screen.clear();
            priority::TRANSITION + 1
        } else {
            weather::prepare(&mut view, game);
            0
        };
        view.draw_range(game, &mut screen, min, priority::MAX);
        view.screen = Some(screen);
    }
    game.view = view;
}

/// The picture without the transition and what is above it, for a transition. `None` if there
/// is no image of the size of the screen.
pub fn draw_scene(game: &mut Game) -> Option<Bitmap> {
    let mut dst = Bitmap::new(game.env.screen_width, game.env.screen_height, false)?;
    let mut view = std::mem::take(&mut game.view);
    weather::prepare(&mut view, game);
    view.draw_range(game, &mut dst, 0, priority::TRANSITION - 1);
    game.view = view;
    Some(dst)
}
