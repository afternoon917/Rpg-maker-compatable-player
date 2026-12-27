//! The scenes between maps and battles: menus, shops, the title and others. Each has its state
//! with its windows in one struct, which is made when the scene starts and dropped with its
//! `SceneEntry`. `rust/ARCHITECTURE.md` tells how to add one.

use super::game::Game;
use super::scene::{self, SceneKind, SceneRequest};
use super::scene_actortarget::SceneActorTarget;
use super::scene_battle_2k::SceneBattle2k;
use super::scene_battle_2k3::SceneBattle2k3;
use super::scene_debug::SceneDebug;
use super::scene_end::SceneEnd;
use super::scene_equip::SceneEquip;
use super::scene_gameover::SceneGameover;
use super::scene_item::SceneItem;
use super::scene_language::SceneLanguage;
use super::scene_load::SceneLoad;
use super::scene_menu::SceneMenu;
use super::scene_name::SceneName;
use super::scene_order::SceneOrder;
use super::scene_save::SceneSave;
use super::scene_settings::SceneSettings;
use super::scene_shop::SceneShop;
use super::scene_skill::SceneSkill;
use super::scene_status::SceneStatus;
use super::scene_teleport::SceneTeleport;
use super::scene_title::SceneTitle;
use super::view::window::Window;

/// What `scene` calls. While one of these runs, the scene is not in `game.scenes`.
pub trait Scene {
    /// `vUpdate`, once in each frame
    fn update(&mut self, game: &mut Game);

    /// The windows in the order in which the original makes them, without a gap. After `start`
    /// all of them are on the list of what is drawn. For one that comes later the scene calls
    /// `game.view.list.add(Id::Window(index))`; one that is gone leaves the list by itself.
    fn window(&self, index: usize) -> Option<&Window>;

    /// The scene above it has ended. `previous` was shown before.
    fn continue_(&mut self, _game: &mut Game, _previous: SceneKind) {}

    /// `next` is shown now: it was pushed, or this scene has ended.
    fn suspend(&mut self, _game: &mut Game, _next: SceneKind) {}

    fn transition_in(&mut self, game: &mut Game, _previous: SceneKind) {
        scene::default_transition_in(game);
    }

    fn transition_out(&mut self, game: &mut Game, _next: SceneKind) {
        scene::default_transition_out(game);
    }
}

/// Makes [`SceneState`] and hands every call on to the scene.
macro_rules! scene_state {
    ($($kind:ident($scene:ty),)*) => {
        #[expect(clippy::large_enum_variant, reason = "there are never more than a few")]
        pub enum SceneState {
            $($kind($scene),)*
        }

        impl Scene for SceneState {
            fn update(&mut self, game: &mut Game) {
                match self { $(Self::$kind(scene) => scene.update(game),)* }
            }

            fn window(&self, index: usize) -> Option<&Window> {
                match self { $(Self::$kind(scene) => scene.window(index),)* }
            }

            fn continue_(&mut self, game: &mut Game, previous: SceneKind) {
                match self { $(Self::$kind(scene) => scene.continue_(game, previous),)* }
            }

            fn suspend(&mut self, game: &mut Game, next: SceneKind) {
                match self { $(Self::$kind(scene) => scene.suspend(game, next),)* }
            }

            fn transition_in(&mut self, game: &mut Game, previous: SceneKind) {
                match self { $(Self::$kind(scene) => scene.transition_in(game, previous),)* }
            }

            fn transition_out(&mut self, game: &mut Game, next: SceneKind) {
                match self { $(Self::$kind(scene) => scene.transition_out(game, next),)* }
            }
        }
    };
}

scene_state! {
    Battle2k(SceneBattle2k),
    Battle2k3(SceneBattle2k3),
    Title(SceneTitle),
    Language(SceneLanguage),
    Menu(SceneMenu),
    Item(SceneItem),
    Skill(SceneSkill),
    ActorTarget(SceneActorTarget),
    Teleport(SceneTeleport),
    Equip(SceneEquip),
    Status(SceneStatus),
    Order(SceneOrder),
    Save(SceneSave),
    Load(SceneLoad),
    End(SceneEnd),
    Shop(SceneShop),
    Name(SceneName),
    Gameover(SceneGameover),
    Settings(SceneSettings),
    Debug(SceneDebug),
}

impl SceneState {
    /// `Start` with what the scene is told. `None` for scenes that keep their state elsewhere,
    /// and for a battle that has ended already.
    pub fn start(game: &mut Game, told: SceneRequest) -> Option<Self> {
        Some(match told {
            SceneRequest::Battle(args) if game.battle.is_scene_of_2000 => {
                Self::Battle2k(SceneBattle2k::start(game, args)?)
            }
            SceneRequest::Battle(args) => Self::Battle2k3(SceneBattle2k3::start(game, args)?),
            SceneRequest::Title => Self::Title(SceneTitle::start(game)),
            SceneRequest::Language => Self::Language(SceneLanguage::start(game)),
            SceneRequest::Menu => Self::Menu(SceneMenu::start(game)),
            SceneRequest::Item => Self::Item(SceneItem::start(game)),
            SceneRequest::Skill(choice) => Self::Skill(SceneSkill::start(game, choice)),
            SceneRequest::ActorTarget(what) => {
                Self::ActorTarget(SceneActorTarget::start(game, what))
            }
            SceneRequest::Teleport(what) => Self::Teleport(SceneTeleport::start(game, what)),
            SceneRequest::Equip {
                choice,
                equip_index,
            } => Self::Equip(SceneEquip::start(game, choice, equip_index)),
            SceneRequest::Status(choice) => Self::Status(SceneStatus::start(game, choice)),
            SceneRequest::Order => Self::Order(SceneOrder::start(game)),
            SceneRequest::Save => Self::Save(SceneSave::start(game)),
            SceneRequest::Load => Self::Load(SceneLoad::start(game)),
            SceneRequest::End(target) => Self::End(SceneEnd::start(game, target)),
            SceneRequest::Shop(offer) => Self::Shop(SceneShop::start(game, offer)),
            SceneRequest::Name {
                actor_id,
                charset,
                use_default_name,
            } => Self::Name(SceneName::start(game, actor_id, charset, use_default_name)),
            SceneRequest::Gameover => Self::Gameover(SceneGameover::start(game)),
            SceneRequest::Settings => Self::Settings(SceneSettings::start(game)),
            SceneRequest::Debug => Self::Debug(SceneDebug::start(game)),
            SceneRequest::Null | SceneRequest::Logo | SceneRequest::Map { .. } => return None,
        })
    }
}
