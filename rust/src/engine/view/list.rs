//! The order in which things are drawn: `src/drawable.h`, `drawable_list.cpp`.

use crate::engine::battler::{BattlerId, Side};
use crate::engine::game::Game;
use crate::engine::scene::{self, SceneKind};

/// `Drawable::Z_t`: the smallest is drawn first. The priority is in the highest byte.
pub type Z = u64;

/// `Priority_...`
pub mod priority {
    use super::Z;
    use crate::lcf::SavePicture;

    pub const BACKGROUND: Z = 10 << 56;
    pub const TILESET_BELOW: Z = 20 << 56;
    pub const EVENTS_BELOW: Z = 30 << 56;
    pub const PLAYER: Z = 40 << 56;
    pub const BATTLER: Z = 40 << 56;
    pub const TILESET_ABOVE: Z = 50 << 56;
    pub const EVENTS_ABOVE: Z = 60 << 56;
    pub const EVENTS_FLYING: Z = 70 << 56;
    pub const WEATHER: Z = 80 << 56;
    pub const SCREEN: Z = 90 << 56;
    pub const PICTURE_NEW: Z = 100 << 56;
    pub const BATTLE_ANIMATION: Z = 110 << 56;
    pub const PICTURE_OLD: Z = 120 << 56;
    pub const WINDOW: Z = 130 << 56;
    pub const TIMER: Z = 140 << 56;
    pub const FRAME: Z = 150 << 56;
    pub const TRANSITION: Z = 160 << 56;
    pub const OVERLAY: Z = 170 << 56;
    pub const MAX: Z = 255 << 56;

    /// `GetPriorityForMapLayer`: where RPG Maker 2003 1.12 puts a picture, 0 for an unknown
    /// layer. The picture is above the things of its layer.
    pub fn for_map_layer(layer: i32) -> Z {
        above(match layer {
            SavePicture::MAP_LAYER_PARALLAX => BACKGROUND,
            SavePicture::MAP_LAYER_TILEMAP_BELOW => TILESET_BELOW,
            SavePicture::MAP_LAYER_EVENTS_BELOW => EVENTS_BELOW,
            SavePicture::MAP_LAYER_EVENTS_SAME_AS_PLAYER => PLAYER,
            SavePicture::MAP_LAYER_TILEMAP_ABOVE => TILESET_ABOVE,
            SavePicture::MAP_LAYER_EVENTS_ABOVE => EVENTS_FLYING,
            SavePicture::MAP_LAYER_WEATHER => PICTURE_NEW,
            SavePicture::MAP_LAYER_ANIMATIONS => BATTLE_ANIMATION,
            SavePicture::MAP_LAYER_WINDOWS => WINDOW,
            SavePicture::MAP_LAYER_TIMERS => TIMER,
            _ => return 0,
        })
    }

    /// `GetPriorityForBattleLayer`
    pub fn for_battle_layer(layer: i32) -> Z {
        above(match layer {
            SavePicture::BATTLE_LAYER_BACKGROUND => BACKGROUND,
            SavePicture::BATTLE_LAYER_BATTLERS_AND_ANIMATIONS => BATTLER,
            SavePicture::BATTLE_LAYER_WEATHER => PICTURE_NEW,
            SavePicture::BATTLE_LAYER_WINDOWS_AND_STATUS => WINDOW,
            SavePicture::BATTLE_LAYER_TIMERS => TIMER,
            _ => return 0,
        })
    }

    fn above(priority: Z) -> Z {
        priority + (1 << 56)
    }
}

/// Everything that can be on a list. What it is made of is in [`View`](super::View), for
/// windows in the state of their scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    // Scene_Map, `view.map`
    Panorama,
    Tiles {
        /// 0 for the lower tiles of the map, 1 for the upper ones
        layer: usize,
        /// The part of the layer that covers the player
        above: bool,
    },
    /// Index in `SpritesetMap::characters`
    Character(usize),
    /// Index in `SpritesetMap::airship_shadows`
    AirshipShadow(usize),
    Timer(usize),
    /// The flash of the whole screen
    Screen,
    Frame,

    // Battles, `view.battle`
    BattleBackground,
    BattleTimer(usize),
    BattleScreen,
    /// The picture of an enemy or actor
    Battler(BattlerId),
    /// The pose of this actor is a battle animation.
    PoseAnimation(i32),
    /// What this actor holds
    Weapon(i32),
    /// Index in `SpritesetBattle::ranged_weapons`
    RangedWeapon(usize),
    /// The animation at targets of this side
    TargetAnimation(Side),
    FloatText(u32),

    // Game objects
    Weather,
    /// On the map
    BattleAnimation,
    /// ID of the picture
    Picture(i32),
    /// What a plugin of the DynRPG patch draws: `dynrpg.plugins` and a number of its own, which is
    /// [`Id::GLOBAL`] if it goes on in all scenes
    DynRpg {
        plugin: usize,
        id: u32,
    },

    // `game.message.window`, on the map and in battles
    MessageWindow,
    NumberInputWindow,
    GoldWindow,

    Logo,

    // All scenes with a `SceneState`
    /// Index in `view.sprites`
    Sprite(usize),
    /// `Scene::window(index)` of the scene that is shown
    Window(usize),

    Transition,
    QuitWindow,
    MessageOverlay,
}

impl Id {
    pub const GLOBAL: u32 = u32::MAX;

    /// Goes on in the next scene, whatever it is.
    pub fn is_global(self) -> bool {
        matches!(
            self,
            Id::Transition
                | Id::QuitWindow
                | Id::MessageOverlay
                | Id::DynRpg { id: Id::GLOBAL, .. }
        )
    }

    /// Goes on in the next scene if that is a map or a battle.
    pub fn is_shared(self) -> bool {
        matches!(self, Id::Weather | Id::Picture(_))
    }
}

/// `UsesSharedDrawables`
fn uses_shared(kind: SceneKind) -> bool {
    matches!(kind, SceneKind::Map | SceneKind::Battle)
}

/// The things that one scene draws. Two with the same `z` stay in the order in which they
/// came to the list.
///
/// The `z` here is that of the last drawing. The thing itself has the valid one, and it is
/// asked before each drawing. What does not exist any more leaves the list then.
#[derive(Debug, Default)]
pub struct List(Vec<(Z, Id)>);

impl List {
    /// Puts something new on the list. If it is there already it was replaced by a new one, so
    /// it goes to the end.
    pub fn add(&mut self, id: Id) {
        self.remove_all(|other| other == id);
        self.push(id);
    }

    /// `add` without the search, for many at once after `remove_all`.
    pub fn push(&mut self, id: Id) {
        self.0.push((0, id));
    }

    pub fn remove_all(&mut self, is_wanted: impl Fn(Id) -> bool) {
        self.0.retain(|(_, id)| !is_wanted(*id));
    }

    /// Things get other names and stay where they are.
    pub fn change_ids(&mut self, change: impl Fn(Id) -> Id) {
        for (_, id) in &mut self.0 {
            *id = change(*id);
        }
    }

    pub fn contains(&self, id: Id) -> bool {
        self.0.iter().any(|(_, other)| *other == id)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The first one in the order of the last [`List::sort`]
    pub fn first(&self) -> Option<(Z, Id)> {
        self.0.first().copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (Z, Id)> + '_ {
        self.0.iter().copied()
    }

    /// Asks everything for its `z`, `None` if it is gone, and sorts.
    pub fn sort(&mut self, z_of: impl Fn(Id) -> Option<Z>) {
        self.0.retain_mut(|(z, id)| match z_of(*id) {
            Some(new) => {
                *z = new;
                true
            }
            None => false,
        });
        // Fast if nothing has changed
        self.0.sort_by_key(|(z, _)| *z);
    }

    /// `TakeFrom`: moves things to the end of this list. Their order stays.
    fn take_from(&mut self, other: &mut List, is_wanted: impl Fn(Id) -> bool) {
        self.0
            .extend(other.0.extract_if(.., |(_, id)| is_wanted(*id)));
    }
}

/// `Graphics::UpdateSceneCallback`: the scene on top is shown now. Its list comes back and gets
/// what goes on from the scene before. What belongs to scenes that have ended is gone. Returns
/// the scene that was shown before.
pub fn change_scene(game: &mut Game) -> SceneKind {
    let (old, old_number) = (game.scenes.shown, game.scenes.shown_number);
    let Some(top) = game.scenes.stack.last() else {
        return old;
    };
    if top.number == old_number {
        game.scenes.ended.clear();
        return old;
    }
    let new = top.kind;
    scene::suspend(game, new);

    let Game { scenes, view, .. } = game;
    let Some((top, below)) = scenes.stack.split_last_mut() else {
        return old;
    };
    let mut old_list = std::mem::replace(&mut view.list, std::mem::take(&mut top.list));
    let old_sprites = std::mem::replace(&mut view.sprites, std::mem::take(&mut top.sprites));
    let takes_shared = uses_shared(new);
    view.list.take_from(&mut old_list, |id| {
        id.is_global() || (takes_shared && id.is_shared())
    });
    if takes_shared && !uses_shared(old) {
        // A menu does not take them, so they are still in the scene below it
        if let Some(entry) = { below }.iter_mut().rev().find(|e| uses_shared(e.kind)) {
            view.list.take_from(&mut entry.list, Id::is_shared);
        }
    }
    (scenes.shown, scenes.shown_number) = (new, top.number);

    let mut entries = scenes.stack.iter_mut();
    let has_ended = match entries.find(|entry| entry.number == old_number) {
        Some(entry) => {
            (entry.list, entry.sprites) = (old_list, old_sprites);
            false
        }
        None => true,
    };
    // Their destructors
    scenes.ended.clear();
    for kind in super::SCENES {
        if !game.scenes.contains(kind) || (has_ended && kind == old) {
            super::drop_scene(game, kind);
        }
    }
    old
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &List) -> Vec<Id> {
        list.iter().map(|(_, id)| id).collect()
    }

    #[test]
    fn equal_z_keep_their_order() {
        let mut list = List::default();
        let pictures = [3, 1, 2].map(Id::Picture);
        for id in pictures {
            list.add(id);
        }
        list.add(Id::Screen);
        let z_of = |id| match id {
            Id::Screen => Some(1),
            _ => Some(5),
        };
        list.sort(z_of);
        assert_eq!(ids(&list)[0], Id::Screen);
        assert_eq!(ids(&list)[1..], pictures);
        // A new one with the same name comes last, and what is gone leaves
        list.add(Id::Picture(3));
        list.sort(|id| (id != Id::Picture(1)).then(|| z_of(id).unwrap()));
        assert_eq!(ids(&list)[1..], [2, 3].map(Id::Picture));
    }

    #[test]
    fn layers_of_pictures() {
        assert_eq!(priority::for_map_layer(7), 101 << 56);
        assert_eq!(priority::for_map_layer(11), 0);
        assert_eq!(priority::for_battle_layer(2), 41 << 56);
    }
}
