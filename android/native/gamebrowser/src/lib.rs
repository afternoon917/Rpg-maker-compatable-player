//! Functions the game list and the settings screens call through JNI.
//!
//! `BaseActivity` refuses to start without this library. Everything here is a
//! placeholder that reports "nothing found" until the game list is ported.

use std::ffi::c_void;
use std::ptr;

type JniEnv = *mut c_void;
type JObject = *mut c_void;

/// `GameScanner.findGames(String, String): Game[]`, `null` means no games.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_game_1browser_GameScanner_findGames(
    _env: JniEnv,
    _class: JObject,
    _path: JObject,
    _main_folder_name: JObject,
) -> JObject {
    ptr::null_mut()
}

/// `Game.reencodeTitle()`
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_game_1browser_Game_reencodeTitle(
    _env: JniEnv,
    _this: JObject,
) {
}

/// `SettingsFontActivity.DrawText(String, int, boolean): byte[]`
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_settings_SettingsFontActivity_DrawText(
    _env: JniEnv,
    _class: JObject,
    _font: JObject,
    _size: i32,
    _first_font: u8,
) -> JObject {
    ptr::null_mut()
}

/// `SettingsGamesFolderActivity.DetectRtp(String, RtpHitInfo, int)`
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_settings_SettingsGamesFolderActivity_DetectRtp(
    _env: JniEnv,
    _this: JObject,
    _path: JObject,
    _hit_info: JObject,
    _version: i32,
) {
}
