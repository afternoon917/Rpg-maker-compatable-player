//! `libgamebrowser.so`: what the game list and the settings ask for
//! (`org_easyrpg_player_game_browser.cpp`).

mod font_preview;
mod games;
mod system_log;
mod title_picture;

use std::rc::Rc;

use bridge::{SafStorage, attempt, for_java, text};
use easyrpg::engine::output;
use easyrpg::files::{FoundRtp, Storages, View};
use games::{Listed, Playable};
use jni::errors::Error;
use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString};
use jni::{Env, EnvUnowned, jni_sig, jni_str};

/// `GameScanner.findGames(String, String): Game[]`. The games in a folder or an archive in the
/// games folder; `null` for none. `path` is the address, `name` how Android calls it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_game_1browser_GameScanner_findGames<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
    name: JString<'local>,
) -> JObjectArray<'local, JObject<'local>> {
    system_log::start();
    for_java(&mut env, |env| {
        let Some(folder) = open(env, path)? else {
            return Ok(Default::default());
        };
        let games = games::list(&folder, &text(env, name.into())?);
        if games.is_empty() {
            return Ok(Default::default());
        }
        let class = env.find_class(jni_str!("org/easyrpg/player/game_browser/Game"))?;
        let array = env.new_object_array(games.len() as i32, &class, JObject::null())?;
        for (index, game) in games.into_iter().enumerate() {
            // The list leaves out what is `null`
            attempt(env, |env| {
                let game = make_game(env, &class, game)?;
                array.set_element(env, index, &game)
            });
        }
        Ok(array)
    })
}

/// A folder of Android, or an archive there
fn open(env: &mut Env, path: JString) -> Result<Option<View>, Error> {
    let path = text(env, path.into())?;
    Ok(storages().enter(&path))
}

/// The files of the computer and those of Android
fn storages() -> Storages {
    let mut storages = Storages::default();
    match SafStorage::new() {
        Ok(storage) => storages.add(SafStorage::START, Rc::new(storage)),
        Err(error) => output::warning(format_args!("{error}")),
    }
    storages
}

fn make_game<'local>(
    env: &mut Env<'local>,
    class: &JClass,
    game: Listed,
) -> Result<JObject<'local>, Error> {
    let kind = game.kind as i32;
    let object = match &game.playable {
        None => env.new_object(class, jni_sig!("(I)V"), &[kind.into()])?,
        Some(Playable {
            path,
            save_folder,
            picture,
            ..
        }) => {
            let path = env.new_string(path)?;
            let save_folder = env.new_string(save_folder)?;
            let picture = match picture {
                Some(picture) => env.byte_array_from_slice(picture)?,
                None => JByteArray::null(),
            };
            let sig = jni_sig!("(Ljava/lang/String;Ljava/lang/String;[BI)V");
            let arguments = [
                (&path).into(),
                (&save_folder).into(),
                (&picture).into(),
                kind.into(),
            ];
            env.new_object(class, sig, &arguments)?
        }
    };
    let folder_name = env.new_string(&game.folder_name)?;
    match game.playable.map(|playable| playable.title) {
        Some(Some(title)) => {
            // Java keeps the bytes, because the player can choose another encoding
            let title = env.byte_array_from_slice(&title)?;
            let sig = jni_sig!("[B");
            env.set_field(&object, jni_str!("titleRaw"), sig, (&title).into())?;
            set_title(env, &object)?;
        }
        None => {}
        Some(None) => {
            let sig = jni_sig!("(Ljava/lang/String;)V");
            env.call_method(&object, jni_str!("setTitle"), sig, &[(&folder_name).into()])?;
        }
    }
    let method = jni_str!("setGameFolderName");
    let sig = jni_sig!("(Ljava/lang/String;)V");
    env.call_method(&object, method, sig, &[(&folder_name).into()])?;
    Ok(object)
}

/// `Game.reencodeTitle()`: the title again, with the encoding that the player has chosen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_game_1browser_Game_reencodeTitle<'local>(
    mut env: EnvUnowned<'local>,
    this: JObject<'local>,
) {
    system_log::start();
    for_java(&mut env, |env| set_title(env, &this));
}

fn set_title(env: &mut Env, game: &JObject) -> Result<(), Error> {
    let raw = env.get_field(game, jni_str!("titleRaw"), jni_sig!("[B"))?;
    let raw = env.cast_local::<JByteArray>(raw.l()?)?;
    if raw.is_null() {
        return Ok(());
    }
    let raw = env.convert_byte_array(&raw)?;
    let sig = jni_sig!("()Ljava/lang/String;");
    let encoding = env.call_method(game, jni_str!("getEncodingCode"), sig, &[])?;
    let encoding = encoding.l()?;
    let encoding = text(env, encoding)?;
    let title = games::decode_title(&raw, &encoding);
    if !title.is_empty() {
        let title = env.new_string(title)?;
        let sig = jni_sig!("(Ljava/lang/String;)V");
        env.call_method(game, jni_str!("setTitle"), sig, &[(&title).into()])?;
    }
    Ok(())
}

/// `SettingsFontActivity.DrawText(String, int, boolean): byte[]`. `null` if the file is not a font.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_settings_SettingsFontActivity_DrawText<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    font: JString<'local>,
    size: i32,
    is_first_font: bool,
) -> JByteArray<'local> {
    system_log::start();
    for_java(&mut env, |env| {
        let path = text(env, font.into())?;
        let mut file = None;
        if !path.is_empty() {
            let (top, name) = storages().locate(&path);
            let Ok(stream) = top.open_exact(&name) else {
                return Ok(JByteArray::null());
            };
            file = Some((stream, size));
        }
        match font_preview::draw(file, is_first_font) {
            Some(picture) => env.byte_array_from_slice(&picture),
            None => Ok(JByteArray::null()),
        }
    })
}

/// `SettingsGamesFolderActivity.DetectRtp(String, RtpHitInfo, int)`: which RTP is in a folder.
/// Nothing is written into `hit_info` if there is none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_settings_SettingsGamesFolderActivity_DetectRtp<
    'local,
>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
    hit_info: JObject<'local>,
    version: i32,
) {
    system_log::start();
    for_java(&mut env, |env| {
        let folder = open(env, path)?;
        let found = folder.and_then(|folder| FoundRtp::detect(&folder, &version.to_string()));
        let Some(found) = found else {
            return Ok(());
        };
        let name = env.new_string(found.name)?;
        let sig = jni_sig!("Ljava/lang/String;");
        env.set_field(&hit_info, jni_str!("name"), sig, (&name).into())?;
        let numbers = [
            (jni_str!("version"), version),
            (jni_str!("hits"), found.hits as i32),
            (jni_str!("max"), found.count as i32),
        ];
        for (field, number) in numbers {
            env.set_field(&hit_info, field, jni_sig!("I"), number.into())?;
        }
        Ok(())
    });
}
