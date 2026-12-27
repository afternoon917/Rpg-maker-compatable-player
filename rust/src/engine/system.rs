//! Music, sounds, graphics and settings of the system: `src/game_system.cpp`.

use std::io::{Read, Seek};
use std::ops::RangeInclusive;

use super::env::{Env, FPS};
use super::game::Game;
use super::view::{cache, spriteset_map};
use super::{ineluki, output, transition};
use crate::files::{Stream, path};
use crate::gfx::color::Color;
use crate::lcf::{Animation, Music, SaveSystem, Sound};
use crate::sound::Kind;
use crate::sound::mixer::Sounding;
use crate::sound::resampler::Resampler;

/// `sys_bgm`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bgm {
    Battle,
    Victory,
    Inn,
    Boat,
    Ship,
    Airship,
    GameOver,
}

impl Bgm {
    pub fn from_number(number: i32) -> Option<Self> {
        use Bgm::*;
        let all = [Battle, Victory, Inn, Boat, Ship, Airship, GameOver];
        all.get(usize::try_from(number).ok()?).copied()
    }
}

/// `sys_sfx`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    Cursor,
    Decision,
    Cancel,
    Buzzer,
    BeginBattle,
    Escape,
    EnemyAttacks,
    EnemyDamage,
    AllyDamage,
    Evasion,
    EnemyKill,
    UseItem,
}

impl Sfx {
    pub fn from_number(number: i32) -> Option<Self> {
        use Sfx::*;
        let all = [
            Cursor,
            Decision,
            Cancel,
            Buzzer,
            BeginBattle,
            Escape,
            EnemyAttacks,
            EnemyDamage,
            AllyDamage,
            Evasion,
            EnemyKill,
            UseItem,
        ];
        all.get(usize::try_from(number).ok()?).copied()
    }
}

/// `sys_transition`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemTransition {
    TeleportErase,
    TeleportShow,
    BeginBattleErase,
    BeginBattleShow,
    EndBattleErase,
    EndBattleShow,
}

impl SystemTransition {
    pub fn from_number(number: i32) -> Option<Self> {
        use SystemTransition::*;
        let all = [
            TeleportErase,
            TeleportShow,
            BeginBattleErase,
            BeginBattleShow,
            EndBattleErase,
            EndBattleShow,
        ];
        all.get(usize::try_from(number).ok()?).copied()
    }
}

/// What `Set game option` of the Maniac patch changes. It is not saved, and a new game begins with
/// these. (The patch itself keeps the first two.)
#[derive(Clone, Copy, Debug)]
pub struct GameOptions {
    /// `Game_Clock::GetTargetGameFps`: frames of the game in a second. The app asks for it.
    pub target_fps: i32,
    /// `Player::frame_draw_percentage`: how many of the pictures are drawn
    drawn_percentage: i32,
    /// `Player::frame_draw_accumulator`
    draw_accumulator: i32,
    /// `maniac_fast_forward_text`: the key that skips messages works without the debug mode.
    pub fast_forward_text: bool,
    /// `message_mouse`: the left button of the mouse goes on with a message.
    pub message_mouse: bool,
}

impl Default for GameOptions {
    fn default() -> Self {
        Self {
            target_fps: FPS,
            drawn_percentage: 100,
            draw_accumulator: 0,
            fast_forward_text: false,
            message_mouse: false,
        }
    }
}

impl GameOptions {
    /// `SetTargetGameFps`
    pub fn set_target_fps(&mut self, fps: i32) {
        self.target_fps = fps.clamp(10, 500);
    }

    /// `SetFrameSkip`
    pub fn set_drawn_percentage(&mut self, percentage: i32) {
        self.drawn_percentage = percentage;
        self.draw_accumulator = 0;
    }

    /// Whether the next picture is drawn, asked once for each (`Player::Draw`)
    pub fn draws_picture(&mut self) -> bool {
        self.draw_accumulator += self.drawn_percentage;
        let draws = self.draw_accumulator >= 100;
        if draws {
            self.draw_accumulator -= 100;
        }
        draws
    }

    /// What one frame of the game counts for a timer that measures the time of the player, 1
    /// for the usual speed
    pub fn frame_length(&self) -> f64 {
        f64::from(FPS) / f64::from(self.target_fps)
    }
}

#[derive(Default)]
pub struct System {
    /// `switches`, `variables` and `maniac_strings` are only used while loading and saving.
    /// Empty names and -1 stand for the values of the database.
    pub data: SaveSystem,
    /// `bg_color`: around the windows of the menus
    pub background_color: Color,
    pub options: GameOptions,
    /// The frame counter of the saved game that was loaded, 0 for a new game
    pub loaded_frame_count: i32,
}

impl System {
    /// `GetSystemName`
    pub fn graphic_name<'a>(&'a self, env: &'a Env) -> &'a str {
        match self.data.graphics_name.as_str() {
            "" => &env.db.system.system_name,
            name => name,
        }
    }

    /// `GetMessageStretch`
    pub fn message_stretch(&self, env: &Env) -> i32 {
        match self.data.graphics_name.is_empty() {
            true => env.db.system.message_stretch,
            false => self.data.message_stretch,
        }
    }

    pub fn message_continue_events(&self) -> bool {
        self.data.message_continue_events != 0
    }

    pub fn inc_frame_counter(&mut self) {
        self.data.frame_count = self.data.frame_count.wrapping_add(1);
    }

    /// True in the first frame after a saved game was loaded
    pub fn is_loaded_this_frame(&self) -> bool {
        let loaded = self.loaded_frame_count;
        loaded != 0 && loaded.wrapping_add(1) == self.data.frame_count
    }

    /// `GetSystemBGM`: from an event or from the database.
    pub fn system_bgm<'a>(&'a self, env: &'a Env, which: Bgm) -> &'a Music {
        let (data, db) = (&self.data, &env.db.system);
        let (own, default) = match which {
            Bgm::Battle => (&data.battle_music, &db.battle_music),
            Bgm::Victory => (&data.battle_end_music, &db.battle_end_music),
            Bgm::Inn => (&data.inn_music, &db.inn_music),
            Bgm::Boat => (&data.boat_music, &db.boat_music),
            Bgm::Ship => (&data.ship_music, &db.ship_music),
            Bgm::Airship => (&data.airship_music, &db.airship_music),
            Bgm::GameOver => (&data.gameover_music, &db.gameover_music),
        };
        if own.name.is_empty() { default } else { own }
    }

    pub fn set_system_bgm(&mut self, env: &Env, which: Bgm, music: Music) {
        let (data, db) = (&mut self.data, &env.db.system);
        let (own, default) = match which {
            Bgm::Battle => (&mut data.battle_music, &db.battle_music),
            Bgm::Victory => (&mut data.battle_end_music, &db.battle_end_music),
            Bgm::Inn => (&mut data.inn_music, &db.inn_music),
            Bgm::Boat => (&mut data.boat_music, &db.boat_music),
            Bgm::Ship => (&mut data.ship_music, &db.ship_music),
            Bgm::Airship => (&mut data.airship_music, &db.airship_music),
            Bgm::GameOver => (&mut data.gameover_music, &db.gameover_music),
        };
        if music == *default {
            own.name.clear();
        } else {
            *own = music;
        }
    }

    /// `GetSystemSE`
    pub fn system_se<'a>(&'a self, env: &'a Env, which: Sfx) -> &'a Sound {
        let (data, db) = (&self.data, &env.db.system);
        let (own, default) = match which {
            Sfx::Cursor => (&data.cursor_se, &db.cursor_se),
            Sfx::Decision => (&data.decision_se, &db.decision_se),
            Sfx::Cancel => (&data.cancel_se, &db.cancel_se),
            Sfx::Buzzer => (&data.buzzer_se, &db.buzzer_se),
            Sfx::BeginBattle => (&data.battle_se, &db.battle_se),
            Sfx::Escape => (&data.escape_se, &db.escape_se),
            Sfx::EnemyAttacks => (&data.enemy_attack_se, &db.enemy_attack_se),
            Sfx::EnemyDamage => (&data.enemy_damaged_se, &db.enemy_damaged_se),
            Sfx::AllyDamage => (&data.actor_damaged_se, &db.actor_damaged_se),
            Sfx::Evasion => (&data.dodge_se, &db.dodge_se),
            Sfx::EnemyKill => (&data.enemy_death_se, &db.enemy_death_se),
            Sfx::UseItem => (&data.item_se, &db.item_se),
        };
        if own.name.is_empty() { default } else { own }
    }

    pub fn set_system_se(&mut self, env: &Env, which: Sfx, sound: Sound) {
        let (data, db) = (&mut self.data, &env.db.system);
        let (own, default) = match which {
            Sfx::Cursor => (&mut data.cursor_se, &db.cursor_se),
            Sfx::Decision => (&mut data.decision_se, &db.decision_se),
            Sfx::Cancel => (&mut data.cancel_se, &db.cancel_se),
            Sfx::Buzzer => (&mut data.buzzer_se, &db.buzzer_se),
            Sfx::BeginBattle => (&mut data.battle_se, &db.battle_se),
            Sfx::Escape => (&mut data.escape_se, &db.escape_se),
            Sfx::EnemyAttacks => (&mut data.enemy_attack_se, &db.enemy_attack_se),
            Sfx::EnemyDamage => (&mut data.enemy_damaged_se, &db.enemy_damaged_se),
            Sfx::AllyDamage => (&mut data.actor_damaged_se, &db.actor_damaged_se),
            Sfx::Evasion => (&mut data.dodge_se, &db.dodge_se),
            Sfx::EnemyKill => (&mut data.enemy_death_se, &db.enemy_death_se),
            Sfx::UseItem => (&mut data.item_se, &db.item_se),
        };
        if sound == *default {
            own.name.clear();
        } else {
            *own = sound;
        }
    }

    /// `GetTransition`
    pub fn transition(&self, env: &Env, which: SystemTransition) -> transition::Type {
        let (data, db) = (&self.data, &env.db.system);
        let (own, default) = match which {
            SystemTransition::TeleportErase => (data.transition_out, db.transition_out),
            SystemTransition::TeleportShow => (data.transition_in, db.transition_in),
            SystemTransition::BeginBattleErase => {
                (data.battle_start_fadeout, db.battle_start_fadeout)
            }
            SystemTransition::BeginBattleShow => (data.battle_start_fadein, db.battle_start_fadein),
            SystemTransition::EndBattleErase => (data.battle_end_fadeout, db.battle_end_fadeout),
            SystemTransition::EndBattleShow => (data.battle_end_fadein, db.battle_end_fadein),
        };
        let number = if own >= 0 { i32::from(own) } else { default };
        if !(0..transition::TYPES).contains(&number) {
            output::warning(format_args!("Invalid transition value {number}"));
        }
        let number = number.clamp(0, transition::TYPES - 1);
        match which {
            SystemTransition::TeleportErase
            | SystemTransition::BeginBattleErase
            | SystemTransition::EndBattleErase => transition::erase_type(number),
            _ => transition::show_type(number),
        }
    }

    pub fn set_transition(&mut self, env: &Env, which: SystemTransition, number: i32) {
        let (data, db) = (&mut self.data, &env.db.system);
        let (own, default) = match which {
            SystemTransition::TeleportErase => (&mut data.transition_out, db.transition_out),
            SystemTransition::TeleportShow => (&mut data.transition_in, db.transition_in),
            SystemTransition::BeginBattleErase => {
                (&mut data.battle_start_fadeout, db.battle_start_fadeout)
            }
            SystemTransition::BeginBattleShow => {
                (&mut data.battle_start_fadein, db.battle_start_fadein)
            }
            SystemTransition::EndBattleErase => {
                (&mut data.battle_end_fadeout, db.battle_end_fadeout)
            }
            SystemTransition::EndBattleShow => (&mut data.battle_end_fadein, db.battle_end_fadein),
        };
        *own = if number == default { -1 } else { number as i8 };
    }

    /// The picture for windows: `System/<name>`.
    pub fn system_name<'a>(&'a self, env: &'a Env) -> &'a str {
        match self.data.graphics_name.as_str() {
            "" => &env.db.system.system_name,
            name => name,
        }
    }
}

/// The part of `IsStopFilename` that needs no file
fn is_stop_name(name: &str) -> bool {
    name.is_empty() || name == "(OFF)"
}

/// Whether a name means "no music" (`IsStopMusicFilename`): the editor writes something in
/// parentheses, in the language of the game. A file with such a name is still music.
pub fn is_stop_music_filename(game: &Game, name: &str) -> bool {
    is_stop_name(name) || (is_in_parentheses(name) && game.files.open_music(name).is_err())
}

/// `IsStopSoundFilename`
pub fn is_stop_sound_filename(game: &Game, name: &str) -> bool {
    is_stop_name(name) || (is_in_parentheses(name) && game.files.open_sound(name).is_err())
}

fn is_in_parentheses(name: &str) -> bool {
    name.starts_with('(') && name.ends_with(')')
}

/// `BgmPlay`. The files are always there at once, so `OnBgmReady` is a part of it.
pub fn bgm_play(game: &mut Game, music: &Music) {
    let data = &mut game.system.data;
    let previous = std::mem::replace(&mut data.current_music, music.clone());
    let current = &mut data.current_music;
    for (what, value, range) in [
        ("volume", &mut current.volume, VOLUME),
        ("fadein", &mut current.fadein, 0..=10000),
        ("tempo", &mut current.tempo, TEMPO),
        ("balance", &mut current.balance, BALANCE),
    ] {
        clamp(("BGM", &music.name), what, value, range);
    }
    let is_stopping = std::mem::take(&mut data.music_stopping);
    if is_stop_name(&music.name) {
        bgm_stop(game);
    } else if is_stopping || previous.name != music.name {
        game.audio.stop_music();
        load_bgm(game);
    } else {
        // Only what has changed: setting it again would end a fade
        let current = &data.current_music;
        game.audio.change_music(|music| {
            if previous.volume != current.volume {
                music.decoder_mut().set_volume(current.volume);
            }
            if previous.tempo != current.tempo {
                music.set_pitch(current.tempo);
            }
            if previous.balance != current.balance {
                music.decoder_mut().set_balance(current.balance);
            }
        });
    }
}

const VOLUME: RangeInclusive<i32> = 0..=100;
/// 50 to 200 in the editor, but Yume 2kki uses more.
const TEMPO: RangeInclusive<i32> = 10..=400;
const BALANCE: RangeInclusive<i32> = 0..=100;

fn clamp((kind, name): (&str, &str), what: &str, value: &mut i32, range: RangeInclusive<i32>) {
    if !range.contains(value) {
        output::debug(format_args!("{kind} {name} has invalid {what} {value}"));
        *value = (*value).clamp(*range.start(), *range.end());
    }
}

/// `OnBgmReady`: plays the file of the current music.
fn load_bgm(game: &mut Game) {
    if game.exit_flag {
        return;
    }
    let music = &game.system.data.current_music;
    let mut file = match game.files.open_music_with_name(&music.name) {
        Ok(file) => Some(file),
        Err(_) => {
            if !is_in_parentheses(&music.name) {
                output::debug(format_args!("Music not found: {}", music.name));
            }
            return;
        }
    };
    if let Some(path) = file
        .as_mut()
        .and_then(|file| read_link(game, &music.name, file))
    {
        file = game.files.folder().open_with_name(&path, &[]).ok();
    }
    let how = Sounding {
        volume: music.volume,
        pitch: music.tempo,
        balance: music.balance,
    };
    let settings = (&game.player_settings.audio, &game.files);
    (game.audio).play_music(file, (how, music.fadein), game.frames, settings);
}

/// `InelukiReadLink`: the KeyPatch plays MP3 files with a small text file in their place, which
/// has the path of the sound. `None` if this is another file.
fn read_link(game: &Game, name: &str, (path, file): &mut (String, Stream)) -> Option<String> {
    const TOO_LARGE: usize = 500;
    if !game.env.is_patch_key_patch() || !name.ends_with(".link") {
        return None;
    }
    let mut bytes = Vec::new();
    let size = file.take(TOO_LARGE as u64).read_to_end(&mut bytes).ok()?;
    if size == TOO_LARGE {
        file.rewind().ok()?;
        return None;
    }
    let line = bytes.split(|byte| matches!(byte, b'\r' | b'\n')).next();
    if bytes.is_empty() {
        output::warning(format_args!("Ineluki MP3: Link file is empty: {path}"));
    }
    let line = game.env.encoding.decode(line.unwrap_or_default());
    output::debug(format_args!("Ineluki MP3: Link file: {path} -> {line}"));
    Some(path::canonical(&line))
}

pub fn bgm_stop(game: &mut Game) {
    game.system.data.current_music.name = "(OFF)".into();
    game.audio.stop_music();
}

/// The music fades out in `duration` milliseconds. For events it still plays until then.
pub fn bgm_fade(game: &mut Game, duration: i32, clear_current_music: bool) {
    let fade = |music: &mut Resampler| music.decoder_mut().fade(0, duration);
    game.audio.change_music(fade);
    let data = &mut game.system.data;
    if clear_current_music {
        data.current_music.name = "(OFF)".into();
    }
    data.music_stopping = true;
}

/// `BgmPlayedOnce`: the music has begun again.
pub fn bgm_played_once(game: &Game) -> bool {
    game.audio.has_music_played_once(game.frames)
        && (game.env.has_easyrpg_extensions()
            || match game.audio.music_kind() {
                // The original engine does not tell it
                Some(Kind::Wav) => false,
                // Nor do newer versions of this patch
                Some(Kind::Ogg) => game.env.config.patch_maniac < 210_519,
                _ => true,
            })
}

/// `BgmGetTicks`: the position in the music. Mostly in seconds, but for MIDI in the unit of the
/// file.
pub fn bgm_ticks(game: &Game) -> i32 {
    let ticks = game.audio.music_ticks(game.frames);
    let in_samples = game.env.is_patch_maniac() && !game.env.has_easyrpg_extensions();
    match game.audio.music_kind() {
        Some(Kind::Midi) => ticks,
        Some(Kind::Ogg) if in_samples => ticks,
        _ => {
            let format = game.audio.music_format();
            let rate = format.and_then(|format| i32::try_from(format.rate).ok());
            ticks.checked_div(rate.unwrap_or(0)).unwrap_or(0)
        }
    }
}

pub fn memorize_bgm(game: &mut Game) {
    let data = &mut game.system.data;
    data.stored_music.clone_from(&data.current_music);
}

pub fn play_memorized_bgm(game: &mut Game) {
    let music = game.system.data.stored_music.clone();
    bgm_play(game, &music);
}

/// `GetAtbMode`: `SaveSystem::ATB_MODE_ATB_ACTIVE` or `_WAIT`
pub fn atb_mode(game: &Game) -> i32 {
    match game.system.data.atb_mode {
        // Unspecified: the English engine waits
        SaveSystem::ATB_MODE_ATB_UNSPECIFIED if game.env.is_english() => {
            SaveSystem::ATB_MODE_ATB_WAIT
        }
        SaveSystem::ATB_MODE_ATB_UNSPECIFIED => SaveSystem::ATB_MODE_ATB_ACTIVE,
        mode => mode,
    }
}

/// `ToggleAtbMode`
pub fn toggle_atb_mode(game: &mut Game) {
    game.system.data.atb_mode = match atb_mode(game) {
        SaveSystem::ATB_MODE_ATB_ACTIVE => SaveSystem::ATB_MODE_ATB_WAIT,
        _ => SaveSystem::ATB_MODE_ATB_ACTIVE,
    };
}

/// `SePlay` and `OnSeReady`. With `stop_sounds` a sound with the name "(OFF)" ends all others.
pub fn se_play(game: &mut Game, sound: &Sound, stop_sounds: bool) {
    let name = &sound.name;
    if name.is_empty() {
        return;
    }
    if name == "(OFF)" {
        if stop_sounds {
            game.audio.stop_sounds();
        }
        return;
    }
    // Yume Nikki plays hundreds of sounds without volume at its start
    if sound.volume == 0 {
        return;
    }
    let mut how = Sounding {
        volume: sound.volume,
        pitch: sound.tempo,
        balance: sound.balance,
    };
    clamp(("SE", name), "volume", &mut how.volume, VOLUME);
    clamp(("SE", name), "tempo", &mut how.pitch, TEMPO);
    clamp(("SE", name), "balance", &mut how.balance, BALANCE);
    if game.exit_flag {
        return;
    }
    if game.env.is_patch_key_patch() && name.ends_with(".script") {
        ineluki::execute(game, name);
        return;
    }

    if game.audio.play_known_sound(name, how, game.time) {
        return;
    }
    let Ok(mut file) = game.files.open_sound_with_name(name) else {
        if !is_in_parentheses(name) {
            output::debug(format_args!("Sound not found: {name}"));
        } else if stop_sounds {
            game.audio.stop_sounds();
        }
        return;
    };
    match read_link(game, name, &mut file) {
        None => play_sound_file(game, name, Some(file.1), how),
        Some(path) if !game.audio.play_known_sound(&path, how, game.time) => {
            let file = game.files.folder().open(&path, &[]).ok();
            play_sound_file(game, &path, file, how);
        }
        Some(_) => {}
    }
}

fn play_sound_file(game: &mut Game, name: &str, file: Option<Stream>, how: Sounding) {
    let settings = (&game.player_settings.audio, &game.files);
    let is_supported =
        file.is_some_and(|file| (game.audio).play_sound((name, file), how, game.time, settings));
    if !is_supported {
        output::warning(format_args!("Sound {name}: Format not supported"));
    }
}

/// `SePlay(GetSystemSE(which))`
pub fn se_play_system(game: &mut Game, which: Sfx) {
    let sound = game.system.system_se(&game.env, which).clone();
    se_play(game, &sound, false);
}

/// The sound of the cursor, once for each of its moves in this frame. Two keys at once are
/// two moves.
pub fn play_cursor_moves(game: &mut Game, moves: i32) {
    for _ in 0..moves {
        se_play_system(game, Sfx::Cursor);
    }
}

/// `SePlay(animation)`: the first sound of a battle animation.
pub fn se_play_animation(game: &mut Game, animation: &Animation) {
    let sounds = animation.timings.iter().map(|timing| &timing.se);
    let first = { sounds }.find(|sound| !is_stop_sound_filename(game, &sound.name));
    if let Some(sound) = first {
        se_play(game, sound, false);
    }
}

pub fn set_system_graphic(game: &mut Game, name: &str, stretch: i32, font: i32) {
    let has_changed = game.system.graphic_name(&game.env) != name;
    let data = &mut game.system.data;
    data.graphics_name = name.to_owned();
    data.message_stretch = stretch;
    data.font_id = font;
    if has_changed {
        reload_system_graphic(game);
    }
}

/// `ResetSystemGraphic`: the one of the database.
pub fn reset_system_graphic(game: &mut Game) {
    let data = &mut game.system.data;
    data.graphics_name.clear();
    data.message_stretch = 0;
    data.font_id = 0;
    reload_system_graphic(game);
}

/// `ReloadSystemGraphic` and `OnChangeSystemGraphicReady`. Windows take the new one in their
/// next update.
pub fn reload_system_graphic(game: &mut Game) {
    let name = game.system.graphic_name(&game.env).to_owned();
    game.images.request("System", &name);
    game.images.set_system_name(name);
    game.system.background_color = cache::system_or_black(game, false).background_color();
    spriteset_map::system_graphic_updated(game);
}

pub fn clear_message_face(game: &mut Game) {
    let data = &mut game.system.data;
    data.face_name.clear();
    data.face_id = 0;
}
