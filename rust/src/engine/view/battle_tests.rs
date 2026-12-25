//! Tests of the pictures and windows of battles, with a small game that has all their images.

use std::rc::{Rc, Weak};

use super::background::Background;
use super::sprite_actor::{self, LoopState, SpriteActor, state};
use super::sprite_enemy;
use super::sprite_weapon::{self, SpriteWeapon};
use super::spriteset_battle::{self, facing};
use super::window_actorsp::WindowActorSp;
use super::window_battlestatus::{ChoiceMode, WindowBattleStatus};
use crate::engine::battle_animation::BattleAnimation;
use crate::engine::battler::{BattlerId, MAX_ATB_GAUGE};
use crate::engine::enemy::Enemy;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::output::{Level, take_messages};
use crate::engine::party;
use crate::engine::testing::{Image, TestFolder, database_of, game_with, map_with};
use crate::files::{GameFiles, View};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Tone;
use crate::gfx::rect::Rect;
use crate::lcf::{
    self, Actor, Animation, AnimationCellData, AnimationFrame, AnimationTiming, BattleCommands,
    BattlerAnimation, BattlerAnimationPose, BattlerAnimationWeapon, Database, Parameters, State,
    System, Terrain, TroopMember,
};

const HERO: BattlerId = BattlerId::Actor(1);
const MONSTER: BattlerId = BattlerId::Enemy(0);

/// Four actors with 100 HP and 50 SP; pose 4 is battle animation 1, all others are pictures.
fn database(ldb_id: i32) -> Database {
    let mut db = database_of(ldb_id);
    db.system.party = vec![1, 2, 3, 4];
    db.system.system2_name = "gauges".into();
    db.actors = (1..=4)
        .map(|id| Actor {
            id,
            initial_level: 1,
            final_level: 50,
            battler_animation: 1,
            parameters: Parameters {
                maxhp: vec![100; 99],
                maxsp: vec![50; 99],
                ..Default::default()
            },
            ..Default::default()
        })
        .collect();
    db.states = [(1, 4), (2, 6)]
        .map(|(id, battler_animation_id)| State {
            id,
            battler_animation_id,
            ..Default::default()
        })
        .to_vec();
    let poses = (1..=12).map(|id| BattlerAnimationPose {
        id,
        battler_name: "figures".into(),
        battler_index: id % 8,
        animation_type: i32::from(id == state::SKILL_USE),
        battle_animation_id: 1,
        ..Default::default()
    });
    db.battleranimations = vec![BattlerAnimation {
        id: 1,
        poses: poses.collect(),
        weapons: vec![BattlerAnimationWeapon {
            id: 1,
            weapon_name: "weapons".into(),
            weapon_index: 3,
            ..Default::default()
        }],
        ..Default::default()
    }];
    db.animations = vec![animation(1, 3), animation(2, 5)];
    db.enemies = vec![
        lcf::Enemy {
            id: 1,
            battler_name: "monster".into(),
            max_hp: 30,
            ..Default::default()
        },
        lcf::Enemy {
            id: 2,
            battler_name: "monster".into(),
            battler_hue: 120,
            max_hp: 30,
            transparent: true,
            ..Default::default()
        },
    ];
    db
}

/// One cell in the middle in each frame. The first frame flashes the target, the second one the
/// screen, and both shake.
fn animation(id: i32, frames: i32) -> Animation {
    let cells = vec![AnimationCellData {
        id: 1,
        ..Default::default()
    }];
    let timing = |frame, flash_scope, screen_shake| AnimationTiming {
        id: frame,
        frame,
        flash_scope,
        flash_red: 31,
        flash_power: 30,
        screen_shake,
        ..Default::default()
    };
    Animation {
        id,
        animation_name: "sparks".into(),
        scope: Animation::SCOPE_TARGET,
        frames: (1..=frames)
            .map(|id| AnimationFrame {
                id,
                cells: cells.clone(),
            })
            .collect(),
        timings: vec![
            timing(
                1,
                AnimationTiming::FLASH_SCOPE_TARGET,
                AnimationTiming::SCREEN_SHAKE_TARGET,
            ),
            timing(
                2,
                AnimationTiming::FLASH_SCOPE_SCREEN,
                AnimationTiming::SCREEN_SHAKE_SCREEN,
            ),
        ],
        ..Default::default()
    }
}

/// Color of the pixel at x, y: tells the place in the image
fn mark(x: usize, y: usize) -> usize {
    1 + (x / 8 + y / 8 * 20) % 255
}

fn palette() -> Vec<[u8; 3]> {
    (0..=255u8)
        .map(|index| [index, index.wrapping_mul(7), index.wrapping_mul(31)])
        .collect()
}

fn game_of(name: &str, database: Database) -> (TestFolder, Game) {
    let folder = TestFolder::new(name);
    for (path, width, height) in [
        ("System2/gauges.png", 80, 96),
        ("Backdrop/field.png", 320, 240),
        ("Backdrop/low.png", 320, 160),
        ("Frame/clouds.png", 320, 240),
        ("Monster/monster.png", 48, 64),
        ("BattleCharSet/figures.png", 144, 384),
        ("BattleWeapon/weapons.png", 192, 512),
        ("Battle/sparks.png", 480, 480),
    ] {
        let path = folder.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let image = Image::new(width, height, &palette(), mark);
        std::fs::write(path, image.png()).unwrap();
    }
    let mut game = game_with(database, map_with(vec![]));
    let view = View::disk(None).enter(folder.0.to_str().unwrap()).unwrap();
    game.files = GameFiles::new(view);
    party::setup_new_game(&mut game);
    let system2 = game.env.db.system.system2_name.clone();
    game.images.set_system2_name(system2);
    take_messages();
    (folder, game)
}

/// A battle of 2003 with an enemy of each kind, without the functions that begin one
fn battle(name: &str, change: impl FnOnce(&mut Database)) -> (TestFolder, Game) {
    let mut database = database(2003);
    change(&mut database);
    let (folder, mut game) = game_of(name, database);
    game.env.is_battle_running = true;
    game.battle.background_name = "field".into();
    for enemy_id in [1, 2] {
        let member = TroopMember {
            id: enemy_id,
            enemy_id,
            x: 60 * enemy_id,
            y: 100,
            ..Default::default()
        };
        let enemy = Enemy::new(&game.env, &mut game.rand, &member);
        game.battle.enemies.push(enemy);
    }
    game.actors.get_mut(1).unwrap().battle.position = (240, 100);
    spriteset_battle::create(&mut game);
    (folder, game)
}

fn hero(game: &mut Game) -> &mut SpriteActor {
    sprite_actor::sprite_mut(game, 1).unwrap()
}

fn warnings() -> Vec<String> {
    let messages = take_messages().into_iter();
    let warnings = messages.filter(|message| message.level == Level::Warning);
    warnings.map(|message| message.text).collect()
}

fn screen() -> Bitmap {
    Bitmap::new(320, 240, false).unwrap()
}

/// Color of the marked images at this place, as [`mark`] made it
fn color_at(x: usize, y: usize) -> u32 {
    let [red, green, blue] = palette()[mark(x, y)];
    u32::from_be_bytes([0, red, green, blue])
}

fn pixel(bitmap: &Bitmap, x: i32, y: i32) -> u32 {
    bitmap.pixels()[(y * bitmap.width() + x) as usize] & 0xFF_FFFF
}

fn is_empty(bitmap: &Bitmap, rect: Rect) -> bool {
    let places = (rect.y..rect.y + rect.height)
        .flat_map(|y| (rect.x..rect.x + rect.width).map(move |x| (x, y)));
    places
        .map(|(x, y)| bitmap.pixels()[(y * bitmap.width() + x) as usize])
        .all(|pixel| pixel >> 24 == 0)
}

// Backgrounds

#[test]
fn a_terrain_has_a_picture_or_frames_that_scroll() {
    let mut db = database(2003);
    let frames = Terrain {
        id: 3,
        background_type: Terrain::BG_ASSOCIATION_FRAME,
        background_a_name: "clouds".into(),
        background_a_scrollh: true,
        background_a_scrollh_speed: 5,
        // Without its switch the speed does not count
        background_a_scrollv_speed: 5,
        ..Default::default()
    };
    db.terrains.push(Terrain {
        id: 2,
        background_type: Terrain::BG_ASSOCIATION_BACKGROUND,
        background_name: "field".into(),
        ..Default::default()
    });
    db.terrains.push(frames);
    let (_folder, game) = game_of("background-terrain", db);

    let mut dst = screen();
    let mut background = Background::from_terrain(&game, 2);
    background.update();
    background.draw(&game, &mut dst);
    assert_eq!(pixel(&dst, 0, 0), color_at(0, 0));
    assert_eq!(pixel(&dst, 100, 50), color_at(100, 50));

    // A speed of 5 is one pixel in each frame, to the right
    let mut background = Background::from_terrain(&game, 3);
    for _ in 0..10 {
        background.update();
    }
    background.draw(&game, &mut dst);
    assert_eq!(pixel(&dst, 100, 50), color_at(90, 50));
    assert!(warnings().is_empty());

    let nothing = Background::from_terrain(&game, 4);
    assert_eq!(warnings(), ["Background: Invalid terrain ID 4"]);
    let before = dst.clone();
    nothing.draw(&game, &mut dst);
    assert_eq!(dst.pixels(), before.pixels());
}

#[test]
fn a_background_repeats_and_takes_the_tone() {
    let (_folder, game) = game_of("background-low", database(2003));
    let mut dst = screen();
    let mut background = Background::from_name(&game, "low");
    background.draw(&game, &mut dst);
    assert_eq!(pixel(&dst, 9, 170), color_at(9, 10));
    background.tone = Tone::new(0, 0, 0, 128);
    background.draw(&game, &mut dst);
    assert_eq!(pixel(&dst, 9, 170), 0);
}

// Battle animations

#[test]
fn only_a_shorter_cutoff_shortens_an_animation() {
    let data = animation(1, 5);
    let frames = |cutoff| BattleAnimation::for_battle(1, &data, vec![], false, cutoff).num_frames;
    assert_eq!([-1, 0, 7, 10, 99].map(frames), [10, 0, 7, 10, 10]);
}

/// Flash of the screen, shaking of the screen and end for each frame
fn play(game: &mut Game, mut animation: BattleAnimation) -> Vec<(u32, bool)> {
    let mut frames = Vec::new();
    while !animation.is_done() {
        animation.update(game);
        let flash = animation.flash;
        assert_eq!(flash, game.screen.flash_color());
        frames.push((flash.alpha.into(), game.screen.data.shake_time_left > 0));
    }
    frames
}

#[test]
fn an_animation_flashes_and_shakes_the_screen_in_a_battle() {
    let (_folder, mut game) = game_of("animation-screen", database(2003));
    game.env.is_battle_running = true;
    let data = animation(1, 3);
    let animation = BattleAnimation::for_battle(1, &data, vec![], false, -1);
    let frames = play(&mut game, animation);
    assert_eq!(frames.len(), 6);
    // It begins with the second of three frames, and gets weaker
    assert!(frames[..2].iter().all(|frame| *frame == (0, false)));
    assert!(
        frames[2..]
            .iter()
            .all(|(flash, shakes)| *flash > 0 && *shakes),
        "{frames:?}"
    );
    assert!(frames[5].0 < frames[2].0);
}

#[test]
fn an_animation_with_only_sound_shows_nothing() {
    let (_folder, mut game) = game_of("animation-sound", database(2003));
    game.env.is_battle_running = true;
    let data = animation(1, 3);
    let animation = BattleAnimation::for_battle(1, &data, vec![], true, -1);
    assert_eq!(play(&mut game, animation), [(0, false); 6]);
}

#[test]
fn an_animation_flashes_and_shakes_its_targets() {
    let (_folder, mut game) = battle("animation-targets", |_| {});
    let data = animation(1, 3);
    let mut animation = BattleAnimation::for_battle(1, &data, vec![HERO, MONSTER], false, -1);
    animation.update(&mut game);
    for battler in [HERO, MONSTER] {
        assert_eq!(game.battler_data(battler).shake.time_left, 32);
        assert!(game.battler_data(battler).flash_color().alpha > 0);
    }
    assert_eq!(game.screen.data.shake_time_left, 0);
}

#[test]
fn a_pose_flashes_its_actor_for_the_screen_and_never_shakes() {
    let (_folder, mut game) = battle("animation-pose", |_| {});
    let data = animation(1, 3);
    let mut animation = BattleAnimation::for_pose(1, &data, 1);
    let mut flashes = Vec::new();
    while !animation.is_done() {
        animation.update(&mut game);
        flashes.push(game.battler_data(HERO).flash_color().alpha > 0);
        assert_eq!(game.battler_data(HERO).shake.time_left, 0);
        assert_eq!(game.screen.data.shake_time_left, 0);
        assert_eq!(game.screen.flash_color().alpha, 0);
    }
    assert_eq!(flashes, [false, false, true, true, true, true]);
}

// Sprites

#[test]
fn a_fixed_direction_counts_only_in_the_usual_formation() {
    let (_folder, mut game) = game_of("facing", database(2003));
    let mut fixed = |condition| {
        game.battle.condition = condition;
        facing::fixed(&game, facing::NEVER_FLIPPED)
    };
    assert_eq!(fixed(System::BATTLE_CONDITION_NONE), facing::NEVER_FLIPPED);
    let initiative = System::BATTLE_CONDITION_INITIATIVE;
    assert_eq!(fixed(initiative), facing::NEVER_FLIPPED);
    assert_eq!(fixed(System::BATTLE_CONDITION_BACK), facing::DISABLED);
    assert_eq!(fixed(System::BATTLE_CONDITION_PINCERS), facing::DISABLED);
}

#[test]
fn figures_move_in_four_steps() {
    let (_folder, mut game) = battle("figure-steps", |_| {});
    sprite_actor::add(&mut game, 1);
    assert!(sprite_actor::is_idling(&game, 1));
    let mut places = Vec::new();
    for _ in 0..80 {
        sprite_actor::update(&mut game, 1);
        places.push(hero(&mut game).sprite.src_rect);
    }
    assert!(places.iter().all(|rect| rect.y == 48));
    let columns: Vec<i32> = places.iter().step_by(10).map(|rect| rect.x / 48).collect();
    assert_eq!(columns, [0, 1, 2, 1, 0, 1, 2, 1]);
}

#[test]
fn what_comes_after_a_pose() {
    let (_folder, mut game) = battle("figure-loops", |_| {});
    sprite_actor::add(&mut game, 1);
    let mut play = |loop_state| {
        sprite_actor::set_animation_state(&mut game, 1, state::DAMAGE, loop_state, 0);
        assert!(!sprite_actor::is_idling(&game, 1));
        for _ in 0..29 {
            sprite_actor::update(&mut game, 1);
        }
        assert!(!sprite_actor::is_idling(&game, 1));
        sprite_actor::update(&mut game, 1);
        let is_idling = sprite_actor::is_idling(&game, 1);
        sprite_actor::update(&mut game, 1);
        (is_idling, hero(&mut game).sprite.src_rect.y / 48)
    };
    assert_eq!(play(LoopState::DefaultAfterFinish), (true, state::IDLE));
    assert_eq!(play(LoopState::Loop), (false, state::DAMAGE));
    assert_eq!(play(LoopState::WaitAfterFinish), (true, state::DAMAGE));
}

#[test]
fn the_idle_pose_shows_the_state() {
    let (_folder, mut game) = battle("figure-state", |_| {});
    sprite_actor::add(&mut game, 1);
    let mut row = |state_id: Option<usize>, defending| {
        let actor = game.actors.get_mut(1).unwrap();
        actor.data.status = vec![0, 0];
        if let Some(id) = state_id {
            actor.data.status[id - 1] = 1;
        }
        actor.battle.defending = defending;
        sprite_actor::detect_state_change(&mut game, 1);
        hero(&mut game).sprite.src_rect.y / 48
    };
    assert_eq!(row(None, false), state::IDLE);
    assert_eq!(row(Some(2), false), state::BAD_STATUS);
    assert_eq!(row(Some(1), false), state::DEAD);
    assert_eq!(row(None, true), state::DEFENDING % 8);
}

#[test]
fn a_pose_can_be_a_battle_animation() {
    let (_folder, mut game) = battle("figure-animation", |_| {});
    sprite_actor::add(&mut game, 1);
    assert_eq!(hero(&mut game).sprite.width(), 48);
    let loop_state = LoopState::DefaultAfterFinish;
    sprite_actor::set_animation_state(&mut game, 1, state::SKILL_USE, loop_state, 0);
    assert!(hero(&mut game).sprite.bitmap().is_none());
    assert_eq!(spriteset_battle::sprite_size(&game, HERO), Some((48, 48)));
    // Three frames for two frames of the game each
    for _ in 0..5 {
        sprite_actor::update(&mut game, 1);
        assert!(!sprite_actor::is_idling(&game, 1));
    }
    sprite_actor::update(&mut game, 1);
    assert!(sprite_actor::is_idling(&game, 1));
    assert!(hero(&mut game).animation.is_none());

    // An attack can have another animation than the pose
    sprite_actor::set_animation_state(&mut game, 1, state::SKILL_USE, loop_state, 2);
    let pose = hero(&mut game).animation.as_ref().unwrap();
    assert_eq!(pose.animation.num_frames, 10);
    warnings();
    sprite_actor::set_animation_state(&mut game, 1, state::SKILL_USE, loop_state, 9);
    assert_eq!(warnings(), ["Invalid battle animation ID 9"]);
    assert!(hero(&mut game).animation.is_none());
}

/// Loading an image is when the cache forgets others, but none that a sprite still has.
#[test]
fn a_new_pose_gives_the_old_image_back_first() {
    let only_one = |db: &mut Database| db.system.party.truncate(1);
    let (_folder, mut game) = battle("figure-images", only_one);
    sprite_actor::add(&mut game, 1);
    let change = |game: &mut Game, image: Weak<Bitmap>, pose| {
        // More than three seconds
        (0..181).for_each(|_| game.images.next_frame());
        sprite_actor::set_animation_state(game, 1, pose, LoopState::Loop, 0);
        assert!(image.upgrade().is_none(), "pose {pose}");
    };
    let figure = Rc::downgrade(hero(&mut game).sprite.bitmap().unwrap());
    change(&mut game, figure, state::SKILL_USE);
    let pose = hero(&mut game).animation.as_ref().unwrap();
    let cells = Rc::downgrade(pose.cells.sprite.bitmap().unwrap());
    change(&mut game, cells, state::IDLE);
}

/// The original asks for the number twice, and each question warns.
#[test]
fn an_actor_without_an_animation_warns_in_every_frame() {
    let (_folder, mut game) = battle("figure-missing", |db| {
        db.actors[0].battler_animation = 99;
    });
    sprite_actor::add(&mut game, 1);
    let mut weapon = SpriteWeapon::new(&game, 1);
    let check = || {
        let messages = take_messages().into_iter();
        let messages: Vec<_> = messages.map(|m| (m.text, m.count)).collect();
        let missing = "Actor 1: Invalid battle animation ID 99".to_owned();
        let figure = "Invalid battler animation ID 0".to_owned();
        assert_eq!(messages, [(missing, 2), (figure, 1)]);
    };
    take_messages();
    sprite_actor::update(&mut game, 1);
    check();
    weapon.update(&game);
    check();
}

#[test]
fn afterimages_follow_and_fade() {
    let (_folder, mut game) = battle("figure-afterimages", |_| {});
    sprite_actor::add(&mut game, 1);
    hero(&mut game).set_afterimage_amount(3);
    // How many figures are drawn, each one 40 pixels further
    let figures = |game: &mut Game| {
        let actor = &mut game.actors.get_mut(1).unwrap().battle;
        actor.position.0 = 64 + (actor.position.0 + 40) % 200;
        sprite_actor::update_position(game, 1);
        let mut sprites = game.view.battle.take().unwrap();
        let mut dst = Bitmap::new(320, 240, true).unwrap();
        sprites.actors.get_mut(&1).unwrap().draw(game, &mut dst);
        game.view.battle = Some(sprites);
        let columns = (0..320).step_by(8);
        let covered = columns.filter(|x| !is_empty(&dst, Rect::new(*x, 100, 1, 1)));
        covered.count()
    };
    let begin = figures(&mut game);
    figures(&mut game);
    let all = figures(&mut game);
    assert!(all > begin, "{all} {begin}");
    hero(&mut game).do_afterimage_fade();
    let counts: Vec<usize> = (0..4).map(|_| figures(&mut game)).collect();
    assert_eq!(counts[3], 6, "one figure of 48 pixels: {counts:?}");
    assert!(counts[2] > 6, "{counts:?}");
}

#[test]
fn who_stands_lower_is_in_front() {
    let (_folder, mut game) = battle("sprites-z", |_| {});
    for id in 1..=2 {
        sprite_actor::add(&mut game, id);
    }
    for index in 0..2 {
        sprite_enemy::add(&mut game, index);
    }
    let z = |game: &Game, id| spriteset_battle::sprite_z(game, id).unwrap();
    let place = |game: &mut Game, id, y| {
        game.battler_data_mut(id).position.1 = y;
        spriteset_battle::reset_z(game, id);
        z(game, id)
    };
    let (other_hero, other_monster) = (BattlerId::Actor(2), BattlerId::Enemy(1));
    // Lower ends: actors are 48 pixels high, the monster 64
    let hero = place(&mut game, HERO, 108);
    assert_eq!(place(&mut game, other_hero, 108), hero - 1, "larger ID");
    let monster = place(&mut game, MONSTER, 100);
    assert_eq!(monster, hero + 128, "an enemy in the same row");
    assert_eq!(place(&mut game, other_monster, 100), monster - 1);
    assert!(place(&mut game, other_hero, 110) > monster);
}

#[test]
fn enemies_blink_and_fade_away() {
    let (_folder, mut game) = battle("enemy-effects", |_| {});
    for index in 0..2 {
        sprite_enemy::add(&mut game, index);
    }
    // The hue makes another image of the same size
    let sprites = &game.view.battle.as_ref().unwrap().enemies;
    let [first, second] = [0, 1].map(|index| sprites[&index].sprite.bitmap().unwrap().clone());
    assert_eq!(first.rect(), second.rect());
    assert_eq!(second.id(), format!("{},hue=120", first.id()));
    assert_ne!(first.pixels(), second.pixels());

    // The brightest value of a pixel of the enemy, on black
    let light = |game: &mut Game, index: usize| {
        let mut sprites = game.view.battle.take().unwrap();
        let mut dst = screen();
        let sprite = sprites.enemies.get_mut(&index).unwrap();
        sprite.draw(game, &mut dst);
        game.view.battle = Some(sprites);
        let colors = dst.pixels().iter().map(|pixel| pixel & 0xFF);
        colors.max().unwrap()
    };
    let (full, transparent) = (light(&mut game, 0), light(&mut game, 1));
    assert!(full > 200);
    assert!((full * 160 / 255).abs_diff(transparent) < 40);

    game.battle.enemies[0].blink_timer = 5;
    assert_eq!(light(&mut game, 0), 0);
    game.battle.enemies[0].blink_timer = 4;
    assert_eq!(light(&mut game, 0), full);

    game.battle.enemies[0].blink_timer = 0;
    game.battle.enemies[0].hp = 0;
    game.battle.enemies[0].states = vec![1, 0];
    assert_eq!(light(&mut game, 0), 0, "dead");
    game.battle.enemies[0].death_timer = 18;
    let half = light(&mut game, 0);
    assert!(half.abs_diff(full / 2) < 5, "{half} of {full}");
}

#[test]
fn a_weapon_is_in_front_of_or_behind_its_actor() {
    let (_folder, mut game) = battle("weapon-z", |_| {});
    sprite_actor::add(&mut game, 1);
    sprite_weapon::add(&mut game, 1);
    let actor_z = hero(&mut game).z;
    let mut z = |is_flipped, is_second| {
        game.actors.get_mut(1).unwrap().battle.direction_flipped = is_flipped;
        let mut weapon = SpriteWeapon::new(&game, 1);
        weapon.set_weapon_animation(1);
        weapon.start_attack(&game, is_second);
        assert_eq!(weapon.sprite.flip_x, is_flipped);
        weapon.z.wrapping_sub(actor_z) as i64
    };
    assert_eq!([z(false, false), z(false, true)], [-1, 1]);
    assert_eq!([z(true, false), z(true, true)], [1, -1]);
}

#[test]
fn a_weapon_has_three_frames_and_keeps_the_last_one() {
    let (_folder, mut game) = battle("weapon-frames", |_| {});
    sprite_actor::add(&mut game, 1);
    let mut columns = |is_flipped| {
        game.actors.get_mut(1).unwrap().battle.direction_flipped = is_flipped;
        let mut weapon = SpriteWeapon::new(&game, 1);
        weapon.set_weapon_animation(1);
        weapon.start_attack(&game, false);
        let mut columns = Vec::new();
        for _ in 0..40 {
            weapon.update(&game);
            assert_eq!(weapon.sprite.src_rect.y, 3 * 64);
            columns.push(weapon.sprite.src_rect.x / 64);
        }
        [columns[0], columns[9], columns[19], columns[39]]
    };
    assert_eq!(columns(false), [0, 1, 2, 2]);
    assert_eq!(columns(true), [2, 1, 0, 0]);

    let mut weapon = SpriteWeapon::new(&game, 1);
    weapon.set_weapon_animation(7);
    warnings();
    weapon.start_attack(&game, false);
    assert_eq!(warnings(), ["Invalid weapon animation ID 7"]);
}

#[test]
fn numbers_jump_and_disappear() {
    let (_folder, mut game) = game_of("float-text", database(2003));
    spriteset_battle::create(&mut game);
    spriteset_battle::add_float_text(&mut game, (100, 80), 0, "12");
    let places = |game: &Game| {
        let texts = &game.view.battle.as_ref().unwrap().float_texts;
        texts.values().map(|text| text.sprite.y).collect::<Vec<_>>()
    };
    assert_eq!(places(&game), [85]);
    let mut highest = 85;
    let mut frames = 0;
    while let [y] = places(&game)[..] {
        highest = highest.min(y);
        frames += 1;
        spriteset_battle::update_float_texts(&mut game);
    }
    assert_eq!((frames, highest), (30, 79));
    // Two at the same time have different numbers
    for text in ["1", "2"] {
        spriteset_battle::add_float_text(&mut game, (0, 0), 0, text);
    }
    assert_eq!(places(&game).len(), 2);
}

#[test]
fn another_background_replaces_that_of_the_terrain() {
    let (_folder, mut game) = game_of("background-change", database(2003));
    game.battle.terrain_id = 1;
    spriteset_battle::create(&mut game);
    let draw = |game: &mut Game| {
        spriteset_battle::update(game);
        let view = game.view.battle.take().unwrap();
        let mut dst = screen();
        if let Some(background) = &view.background {
            background.draw(game, &mut dst);
        }
        game.view.battle = Some(view);
        pixel(&dst, 100, 50)
    };
    assert_eq!(draw(&mut game), 0);
    game.battle.background_name = "field".into();
    assert_eq!(draw(&mut game), color_at(100, 50));
    // The original crashes after this
    game.battle.background_name.clear();
    assert_eq!(draw(&mut game), 0);
}

// Windows

/// The window as the scenes make it
fn status_window(game: &mut Game) -> WindowBattleStatus {
    WindowBattleStatus::new(game, 76, 160, 244, 80)
}

fn set_gauge(game: &mut Game, actor_id: i32, value: i32) {
    let actor = game.actors.get_mut(actor_id).unwrap();
    actor.battle.set_atb_gauge(value);
}

/// HP and SP of the first actor
fn set_points(game: &mut Game, hp: i32, sp: i32) {
    let actor = game.actors.get_mut(1).unwrap();
    actor.set_hp(&game.env, hp);
    actor.set_sp(&game.env, sp);
}

#[test]
fn the_window_of_the_status_has_a_size_for_each_look() {
    let sizes = |battle_type, window_size| {
        let mut db = database(2003);
        db.battlecommands.battle_type = battle_type;
        db.battlecommands.window_size = window_size;
        let (_folder, mut game) = game_of("status-sizes", db);
        let status = status_window(&mut game);
        let window = &status.window;
        (window.height, window.contents_size(), window.opacity)
    };
    let (large, small) = (
        BattleCommands::WINDOW_SIZE_LARGE,
        BattleCommands::WINDOW_SIZE_SMALL,
    );
    for battle_type in [
        BattleCommands::BATTLE_TYPE_TRADITIONAL,
        BattleCommands::BATTLE_TYPE_ALTERNATIVE,
    ] {
        assert_eq!(sizes(battle_type, large), (80, (236, 64), 255));
        assert_eq!(sizes(battle_type, small), (68, (236, 58), 255));
    }
    let gauge = BattleCommands::BATTLE_TYPE_GAUGE;
    assert_eq!(sizes(gauge, large), (80, (244, 80), 0));
    assert_eq!(sizes(gauge, small), (68, (244, 68), 0));
}

#[test]
fn the_cursor_of_the_status_goes_only_to_those_who_can_be_chosen() {
    let (_folder, mut game) = game_of("status-cursor", database(2003));
    let mut status = status_window(&mut game);
    status.window.active = true;
    status.list.set_index(&mut status.window, 0);
    assert_eq!(status.window.cursor_rect, Rect::new(0, 0, 236, 16));
    let press = |status: &mut WindowBattleStatus, game: &mut Game, button| {
        game.input.update(&[]);
        game.input.update(&[button]);
        status.update(game);
        status.list.index
    };
    assert_eq!(press(&mut status, &mut game, Button::Right), 1);
    assert_eq!(status.window.cursor_rect, Rect::new(0, 16, 236, 16));
    assert_eq!(press(&mut status, &mut game, Button::Up), 0);
    assert_eq!(press(&mut status, &mut game, Button::Left), 3);
    assert_eq!(press(&mut status, &mut game, Button::ScrollDown), 0);

    set_gauge(&mut game, 3, MAX_ATB_GAUGE);
    status.set_choice_mode(&game, ChoiceMode::Ready);
    assert_eq!(press(&mut status, &mut game, Button::Down), 2);
    assert_eq!(
        press(&mut status, &mut game, Button::Down),
        2,
        "nobody else"
    );

    status.set_choice_mode(&game, ChoiceMode::Dead);
    assert_eq!(press(&mut status, &mut game, Button::Up), 2);
    game.actors.get_mut(2).unwrap().data.current_hp = 0;
    assert_eq!(press(&mut status, &mut game, Button::Up), 1);
    status.set_choice_mode(&game, ChoiceMode::Alive);
    assert_eq!(press(&mut status, &mut game, Button::Up), 0);
    assert_eq!(press(&mut status, &mut game, Button::Down), 2);
    status.set_choice_mode(&game, ChoiceMode::None);
    assert_eq!(press(&mut status, &mut game, Button::Down), 2);
}

#[test]
fn the_next_actor_with_a_full_gauge_is_chosen() {
    let (_folder, mut game) = game_of("status-choose", database(2003));
    let mut status = status_window(&mut game);
    assert_eq!(status.choose_active_character(&game), -1);
    set_gauge(&mut game, 2, MAX_ATB_GAUGE);
    set_gauge(&mut game, 4, MAX_ATB_GAUGE);
    set_gauge(&mut game, 1, MAX_ATB_GAUGE - 1);
    assert_eq!(status.choose_active_character(&game), 1);
    assert_eq!(status.choose_active_character(&game), 1, "still full");
    set_gauge(&mut game, 2, 0);
    assert_eq!(status.choose_active_character(&game), 3);
    set_gauge(&mut game, 2, MAX_ATB_GAUGE);
    set_gauge(&mut game, 4, 0);
    assert_eq!(status.choose_active_character(&game), 1, "from the start");
}

#[test]
fn the_window_becomes_active_at_the_first_actor_who_can_be_chosen() {
    let (_folder, mut game) = game_of("status-valid", database(2003));
    let mut status = status_window(&mut game);
    status.window.active = false;
    status.set_choice_mode(&game, ChoiceMode::Ready);
    set_gauge(&mut game, 3, MAX_ATB_GAUGE);
    status.refresh_active_from_valid(&game);
    assert_eq!((status.window.active, status.list.index), (true, 2));
    // It is active already
    set_gauge(&mut game, 1, MAX_ATB_GAUGE);
    status.refresh_active_from_valid(&game);
    assert_eq!((status.window.active, status.list.index), (true, 2));
    status.window.active = false;
    status.refresh_active_from_valid(&game);
    assert_eq!((status.window.active, status.list.index), (true, 0));
    status.set_choice_mode(&game, ChoiceMode::None);
    status.refresh_active_from_valid(&game);
    assert_eq!((status.window.active, status.list.index), (false, -1));
}

#[test]
fn gauges_and_numbers_are_parts_of_the_image() {
    let mut db = database(2003);
    db.battlecommands.battle_type = BattleCommands::BATTLE_TYPE_GAUGE;
    let (_folder, mut game) = game_of("status-gauges", db);
    set_points(&mut game, 20, 50);
    let mut status = status_window(&mut game);
    let contents = status.window.contents.as_ref().unwrap();
    let y = 24;
    let gauge_color =
        |column: usize, row: usize, x: usize| color_at(column + x * 16 / 25, 32 + row * 16 + 12);
    // The numbers are above the gauges, right aligned in four places
    for (row, digits) in [(0, [2, 0]), (1, [5, 0])] {
        for (x, digit) in [56, 64].into_iter().zip(digits) {
            assert_eq!(pixel(contents, x, y + row * 16), color_at(digit * 8, 80));
        }
    }
    // Of 25 pixels. Only a full gauge has the other color
    let bar = |x: usize, row: usize| {
        let at = (48 + x as i32, y + row as i32 * 16 + 12);
        pixel(contents, at.0, at.1)
    };
    assert_eq!(bar(0, 0), gauge_color(48, 0, 0));
    assert_eq!(bar(5, 0), gauge_color(16, 0, 5), "after a fifth");
    assert_eq!(bar(0, 1), gauge_color(64, 1, 0));
    assert_eq!(bar(24, 1), gauge_color(64, 1, 24));

    set_points(&mut game, 0, 50);
    status.update(&mut game);
    let contents = status.window.contents.as_ref().unwrap();
    assert_eq!(pixel(contents, 48, y + 12), gauge_color(16, 0, 0));
    assert_eq!(pixel(contents, 64, y), color_at(0, 80));
    assert_ne!(pixel(contents, 56, y), color_at(0, 80));
}

/// Only settings of EasyRPG can do this.
#[test]
fn numbers_below_0_are_not_in_the_image() {
    for (points, is_shown) in [(-10, false), (-7, false), (i32::MIN, true)] {
        let mut db = database(2003);
        db.battlecommands.battle_type = BattleCommands::BATTLE_TYPE_GAUGE;
        db.system.easyrpg_max_actor_sp = points;
        let (_folder, mut game) = game_of("status-below-0", db);
        set_points(&mut game, 100, 5);
        assert_eq!(game.actors.get(1).unwrap().sp(), points);
        let status = status_window(&mut game);
        let contents = status.window.contents.as_ref().unwrap();
        let places = [40, 48, 56, 64].map(|x| pixel(contents, x, 24 + 16) == color_at(0, 80));
        assert_eq!(places, [false, false, false, is_shown], "{points}");
    }
}

#[test]
fn transparent_windows_hide_the_gauge_of_the_chosen_actor() {
    let mut db = database(2003);
    db.battlecommands.battle_type = BattleCommands::BATTLE_TYPE_ALTERNATIVE;
    db.battlecommands.transparency = BattleCommands::TRANSPARENCY_TRANSPARENT;
    let (_folder, mut game) = game_of("status-transparent", db);
    let mut status = status_window(&mut game);
    let mut has_gauge = |index| {
        status.list.set_index(&mut status.window, index);
        status.update(&mut game);
        let contents = status.window.contents.as_ref().unwrap();
        // Its right end is the only part without text
        [0, 1].map(|row| !is_empty(contents, Rect::new(233, row * 16, 3, 16)))
    };
    assert_eq!(has_gauge(-1), [true, true]);
    assert_eq!(has_gauge(1), [true, false]);
}

#[test]
fn a_smaller_party_changes_the_list() {
    let (_folder, mut game) = game_of("status-party", database(2003));
    let mut status = status_window(&mut game);
    assert_eq!(status.list.item_max, 4);
    game.party.data.party = vec![2];
    status.update(&mut game);
    assert_eq!(status.list.item_max, 1);
    let contents = status.window.contents.as_ref().unwrap();
    assert!(is_empty(contents, Rect::new(0, 16, 236, 48)));
}

#[test]
fn the_window_of_the_sp_is_empty_without_an_actor() {
    let (_folder, mut game) = game_of("actor-sp", database(2003));
    let mut window = WindowActorSp::new(&game, 0, 0, 60, 32);
    let all = Rect::new(0, 0, 44, 16);
    assert!(is_empty(window.window.contents.as_ref().unwrap(), all));
    set_points(&mut game, 100, 7);
    window.set_battler(&game, game.actors.get(1).unwrap());
    let contents = window.window.contents.as_ref().unwrap();
    // " 7/ 50": right aligned in three places of 6 pixels
    assert!(is_empty(contents, Rect::new(0, 0, 12, 16)));
    for x in [12, 18, 30, 36] {
        assert!(!is_empty(contents, Rect::new(x, 0, 6, 16)), "{x}");
    }
    // One pixel is the shadow of the "/"
    assert!(is_empty(contents, Rect::new(25, 0, 5, 16)));
    window.refresh(&game);
    assert!(is_empty(window.window.contents.as_ref().unwrap(), all));
}
