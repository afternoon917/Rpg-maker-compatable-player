//! What plugins of the DynRPG patch draw: texts and particles.

use super::drawing_effects::{picture_files, show};
use super::interpreter::Numbers;
use super::scene_menu::{images, menu_database};
use super::*;
use crate::engine::game::Game;
use crate::lcf::EventCommand as C;

const NO_EFFECT: [i32; 6] = [100, 100, 100, 100, 0, 0];

/// A comment that calls a function
fn call(comment: impl AsRef<str>) -> EventCommand {
    text_command(C::COMMENT, 0, comment.as_ref(), &[])
}

fn calls(comments: &[&str]) -> Vec<EventCommand> {
    comments.iter().map(call).collect()
}

/// Shows a picture without effects.
fn picture(id: i32, name: &str, x: i32, y: i32, transparency: i32) -> EventCommand {
    let first = [id, 0, x, y, 0, 100, transparency, 1];
    show(name, &[&first[..], &NO_EFFECT].concat())
}

fn scroll(direction: i32, tiles: i32, speed: i32) -> EventCommand {
    command(C::PAN_SCREEN, &[2, direction, tiles, speed, 0])
}

const RIGHT: i32 = 1;
const DOWN: i32 = 2;

fn shake() -> EventCommand {
    command(C::SHAKE_SCREEN, &[6, 6, 10, 0])
}

fn database() -> Database {
    database_of(2003)
}

fn database_of(ldb_id: i32) -> Database {
    let mut database = menu_database(ldb_id);
    for (number, actor) in (1..).zip(&mut database.actors) {
        actor.title = format!("Title {number}");
    }
    database.items[1].description = "Costs \\v[3], $A".into();
    database.enemies = vec![lcf::Enemy {
        id: 1,
        name: "Enemy".into(),
        max_hp: 1000,
        ..Default::default()
    }];
    database.troops = vec![lcf::Troop {
        id: 1,
        members: vec![lcf::TroopMember {
            id: 1,
            enemy_id: 1,
            x: 160,
            y: 100,
            ..Default::default()
        }],
        ..Default::default()
    }];
    database
}

fn files(settings: &str) -> Vec<(&'static str, Vec<u8>)> {
    let palette = [
        [255, 0, 255],
        [255, 255, 255],
        [250, 130, 20],
        [40, 90, 200],
    ];
    let star = |width, height, seed: usize| {
        Image::new(width, height, &palette, |x, y| {
            (x * y + x / 2 + seed * y) % 4
        })
    };
    let mut files = [images(), picture_files()].concat();
    files.extend([
        ("DynPlugins/Particle.png", star(4, 4, 1).png()),
        ("DynPlugins/other.bmp", star(7, 5, 2).bmp()),
        ("Picture/star.png", star(6, 9, 3).png()),
        ("Broken.png", b"\x89PNG\r\n\x1a\nnothing".to_vec()),
        ("DynRPG.ini", settings.as_bytes().to_vec()),
    ]);
    files
}

/// The commands run in a map that is larger than the screen.
fn case<'a>(name: &'a str, database: &'a Database, settings: &str, events: &[Vec<C>]) -> Case<'a> {
    let events = (1..).zip(events).map(|(id, commands)| {
        let erase = command(C::ERASE_EVENT, &[]);
        let commands = [&commands[..], &[erase]].concat();
        event(id, id, 0, EventPage::TRIGGER_PARALLEL, commands)
    });
    Case {
        pixels: Some(2),
        files: files(settings),
        options: &["--patch-dynrpg"],
        ..Case::new(name, database, vec![map_of_size(40, 30, events.collect())])
    }
}

fn play(name: &str, settings: &str, commands: Vec<C>, frames: i32) -> Game {
    let game = compare_with_original(&Case {
        frames,
        ..case(name, &database(), settings, &[commands])
    });
    let is_over = !game.map.events[0].data.base.active;
    assert!(is_over, "{name}: {frames} frames are not enough");
    game
}

/// All functions of the texts, and all commands in them
#[test]
fn texts() {
    let mut commands = vec![
        set_variable(1, 2),
        set_variable(2, 1),
        set_variable(3, 77),
        picture(1, "small", 40, 30, 0),
        picture(5, "wall", 200, 130, 60),
        picture(3, "small", 200, 60, 20),
    ];
    commands.extend(calls(&[
        // Token, number of a variable
        "@write_text \"first\", 10, 20, \"Hello, World $A\"",
        "@write_text \"color\", 10, V3, \"In \\n[1]'s color\", \"\", 4",
        "@write_text third, 20, 100, \"Fixed\", fixed, 3, 5",
        "@write_text \"4\", 30, 120, \"\\N[1] \\n[2] \\N[0] \\n[0]\", \"no\", 13, 3",
        "@write_text \"5\", 5, 140, \"\\i[1] \\I[2] \\t[1] \\T[2] \\a[3] \\A[1]!\", x, 1",
        "@write_text \"6\", 5, 160, \"\\x[first] \\X[\\V[2]] \\v[\\v[1]] \\\\ \\c[1]\", x, 19",
        // Exists already
        "@write_text \"first\", 0, 0, \"Nothing\"",
        // Its ID is 77 after the commands. The second one takes its place
        "@write_text \"\\v[3]\", 150, 10, \"Old\"",
        "@write_text \"\\v[3]\", 150, 30, \"New \\x[77]\"",
        "@write_text \"77\", 150, 50, \"Nothing\"",
    ]));
    commands.push(wait(2));
    commands.extend(calls(&[
        "@append_line first, \"The second line is \\v[3] and very long\"",
        "@append_line first, \"\"",
        "@append_text first, \"End\"",
        "@append_text \"color\", \" and more\"",
        "@append_line \"7\\v[1]7\", \"nothing\"",
        "@append_line \"\\v[3]\", \"below\"",
        "@change_position third, 200, 200",
    ]));
    commands.push(wait(2));
    // Values are kept, they do not change with the variable
    commands.push(set_variable(3, 5));
    commands.extend(calls(&[
        "@append_line first, \"\\v[3]\"",
        "@change_text \"4\", \"Now it is \\v[3]\", end",
        "@change_text \"5\", \"Other\", \"7\"",
        "@change_text \"color\", \"No number\", \"abc\"",
        "@change_text \"6\", \"Far\", 1234567",
    ]));
    commands.extend([
        command(C::TINT_SCREEN, &[50, 100, 150, 30, 3, 0]),
        scroll(RIGHT, 4, 5),
        scroll(DOWN, 3, 4),
        shake(),
        wait(8),
        // The text goes with its picture and comes back with it
        command(C::ERASE_PICTURE, &[1]),
        wait(1),
        call("@append_line first, \"While the picture is not there\""),
        wait(1),
        picture(1, "small", 40, 30, 70),
        wait(2),
    ]);
    commands.extend(calls(&[
        "@remove_text \"\\x[none]third\"",
        "@remove_text \"4\"",
    ]));
    commands.push(wait(1));
    commands.extend(calls(&[
        "@write_text \"4\", 60, 60, \"Again\", fixed, 2",
        "@remove_all",
        "@write_text \"last\", 60, 80, \"Last\", fixed, 2",
    ]));
    commands.push(wait(2));
    for settings in ["", "[DynTextPlugin]\nPictureID=3\n"] {
        play("dynrpg-texts", settings, commands.clone(), 260);
    }
}

/// Texts of pictures that are not there, not yet there or in another place of the order
#[test]
fn texts_without_a_picture() {
    let mut commands = calls(&[
        "@write_text a, 10, 20, \"Picture 1\"",
        "@write_text b, 10, 40, \"Picture 9\", \"\", 3, 9",
        "@write_text c, 10, 60, \"Picture 0\", \"\", 3, 0",
        "@write_text d, 10, 60, \"Picture -5\", \"\", 3, -5",
    ]);
    commands.extend([
        wait(1),
        picture(9, "wall", 160, 120, 0),
        wait(1),
        picture(1, "wall", 160, 120, 50),
        wait(1),
    ]);
    commands.extend(calls(&[
        // Its picture is there now, so it is above it from the start, and stays there with another
        "@write_text e, 10, 80, \"Moves\", \"\", 5, 9",
        "@write_text f, 10, 80, \"Below\", \"\", 6, 1",
        "@write_text g, 10, 100, \"Not there\", \"\", 6, 40",
        "@write_text g, 10, 100, \"Not there\", \"\", 6, 40",
    ]));
    commands.extend([
        wait(1),
        command(C::ERASE_PICTURE, &[9]),
        wait(1),
        picture(40, "small", 100, 100, 0),
        wait(1),
        // Nothing is visible of these
        picture(9, "wall", 160, 120, 100),
        picture(1, "small", 500, 400, 0),
        wait(2),
    ]);
    play("dynrpg-text-pictures", "", commands, 150);
}

#[test]
fn texts_with_wrong_arguments() {
    let mut commands = vec![picture(1, "small", 40, 30, 0)];
    commands.extend(calls(&[
        "@write_text",
        "@write_text a, 1, 2",
        "@write_text a, x, 2, \"text\"",
        "@write_text a, 1, y, \"text\"",
        "@write_text b, , , \"Empty is 0\"",
        "@write_text c, 100, 10, \"Wrong color\", fixed, red, 9",
        "@write_text d, 100, 30, \"Wrong picture\", fixed, 2, none",
        "@write_text e, 100, 50, \"Color -3\", fixed, -3",
        "@write_text f, 100, 70, \"Color 2000000000\", fixed, 2000000000",
        "@write_text g, 2147483647, -2147483648, \"Far away\", fixed",
        "@write_text h, 0, 0, \"\"",
        "@write_text \"\", 100, 90, \"No ID\"",
        "@write_text \"i\", 100, 110, \"\\i[0]\\i[999]\\t[-1]\\a[]\\n[99]\\N[99]\\v[-1]\\v\\i\\x\\\"",
        "@write_text \"\u{fc}\u{e4}\", 100, 130, \"\u{fc}\u{e4} \\x[\u{fc}\u{e4}]\\x[\u{fc}]|\\\u{fc}\\v[1]\\\u{fc}\"",
        "@append_line",
        "@append_line a",
        "@append_line a, \"text\"",
        "@append_line h, \"second\"",
        "@append_text",
        "@append_text nobody, \"text\"",
        "@append_text h, \"third\"",
        "@change_text b, \"text\"",
        "@change_text nobody, \"text\", 1",
        "@change_text i, \"\\x[i]\\x[i]\\x[i\", 2",
        "@append_text i, \"\"",
        "@change_position b, 1",
        "@change_position b, 1, x",
        "@change_position nobody, 1, 1",
        "@change_position b, 10, 200",
        "@remove_text",
        "@remove_text nobody",
        "@remove_all 1, 2, 3",
        "@write_text z, 10, 10, \"End\"",
        "@write_texts z, 10, 10, \"End\"",
    ]));
    // One in each frame
    let commands = commands.into_iter().flat_map(|call| [call, wait(0)]);
    play("dynrpg-text-errors", "", commands.collect(), 150);
}

/// All functions of the first particle effects
#[test]
fn particles_v1() {
    let mut commands = calls(&[
        "@new_effect",
        "@new_effect",
        "@new_effect",
        "@effect_burst 0, 100, 100",
        "@effect_color 1, 200, 100, 30",
        "@effect_colorfade 1, 0, 255, 100",
        "@effect_amount 1, 20",
        "@effect_random 1, 30, 10",
        "@effect_angle 1, 45, 135.5",
        "@effect_growth 1, 3, 20",
        "@effect_speed 1, 1.5",
        "@effect_file 1, \"DynPlugins/other.bmp\", false",
        "@effect_burst 1, 160, 60",
        "@effect_heart 2, 200, 120",
    ]);
    commands.push(wait(1));
    commands.extend(calls(&[
        "@effect_speed 1, 3, 0.25",
        "@effect_timeout 1, 20",
        "@effect_delay 1, 7.5",
        "@effect_growth 1, 10, -5",
        // The time counts from the delay now
        "@effect_timeout 1, 20.5",
        "@effect_burst 1, 100, 150",
        "@effect_burst 1, 200, 150",
        "@effect_file 2, \"Picture/star\", TRUEish",
        "@effect_speed 2, 0.1",
        "@effect_growth 2, 8, 12",
        "@effect_heart 2, 160, 120",
    ]));
    commands.extend([wait(1), scroll(RIGHT, 3, 4), shake(), wait(3)]);
    commands.extend([call("@stop"), call("@new_effect"), wait(2)]);
    commands.extend(calls(&[
        "@effect_burst 3, 200, 100",
        "@effect_burst 0, 200, 60",
        "@effect_burst 0, 220, 60",
        "@start",
    ]));
    commands.push(wait(1));
    commands.extend(calls(&[
        "@effect_kill 0",
        // Its image stays, a file that is no image takes it away
        "@effect_file 1, \"DynPlugins/missing\", true",
        "@effect_burst 1, 150, 100",
        "@effect_file 2, \"Broken\", true",
        "@effect_burst 2, 250, 100",
        "@effect_file 3, \"\", true",
        "@effect_color 3, 70, 80, 90",
        "@effect_colorfade 3, 300, -300, 50",
        "@effect_burst 3, 100, 100",
    ]));
    commands.push(wait(5));
    for settings in ["", "[ParticleEffects]\nBugfix=1\n"] {
        play("dynrpg-particles", settings, commands.clone(), 210);
    }
}

#[test]
fn particles_v1_with_wrong_arguments() {
    let commands = calls(&[
        "@effect_burst 0, 1, 1",
        "@new_effect 1, 2",
        "@effect_burst",
        "@effect_burst x, 100, 100",
        "@effect_burst 5, 100, 100",
        "@effect_burst -1, 100, 100",
        // These burst nevertheless
        "@effect_burst 0",
        "@effect_burst 0, 80",
        "@effect_burst 0, 80, x",
        "@effect_burst 0, x, 80",
        "@effect_heart 0, 50",
        "@effect_heart 0, x, 80",
        "@effect_color 0, 1, 2",
        "@effect_colorfade 0, 1, 2, z",
        "@effect_amount 0",
        "@effect_amount 0, -5",
        "@effect_burst 0, 80, 80",
        "@effect_amount 0, 7",
        "@effect_random 0, 3",
        "@effect_random 0, -20, 2000000000",
        "@effect_burst 0, 80, 80",
        "@effect_random 0, -20, 20",
        "@effect_burst 0, 80, 80",
        "@effect_angle 0, 3",
        "@effect_angle 0, 3, x",
        "@effect_angle 0, -1000, 1e20",
        "@effect_burst 0, 90, 80",
        "@effect_growth 0, 3",
        "@effect_growth 0, 3.7, 2000000000",
        "@effect_burst 0, 100, 80",
        "@effect_growth 0, -2147483648, 3",
        "@effect_burst 0, 100, 90",
        "@effect_growth 0, 0, 90",
        "@effect_speed 0",
        "@effect_speed 0, x, 3",
        "@effect_speed 0, 1e30, x",
        "@effect_burst 0, 100, 90",
        "@effect_speed 0, -1.5, 1e999",
        "@effect_heart 0, 100, 90",
        "@effect_timeout 0",
        "@effect_timeout 0, -3",
        "@effect_burst 0, 100, 90",
        "@effect_delay 0, x",
        "@effect_delay 0, 1e10",
        "@effect_burst 0, 100, 90",
        "@effect_colorfade 0, 2000000000, -2000000000, 100",
        "@effect_color 0, 2000000000, -2000000000, 100",
        "@effect_burst 0, 100, 110",
        "@effect_delay 0, 0",
        "@effect_file 0, \"DynPlugins/other\"",
        "@effect_file 0, \".png\", 1",
        "@effect_burst 0, 100, 120",
        "@effect_kill",
        "@effect_unknown 0",
        "@effect_unknown 1",
        "@effect_",
        "@stop 1",
        "@start 2",
    ]);
    let commands = commands.into_iter().flat_map(|call| [call, wait(0)]);
    play("dynrpg-particles-errors", "", commands.collect(), 220);
}

const BUGFIX_V2: [&str; 2] = ["", "[KazeParticles]\nBugfix=true\n"];

/// Bursts of the second particle effects with all that they can do
#[test]
fn particles_v2_bursts() {
    let mut commands = calls(&[
        "@pfx_create_effect \"b\", \"BURSTs\"",
        "@pfx_create_effect \"a\", \"burst\"",
        "@pfx_create_effect \"a\", \"stream\"",
        "@pfx_burst a, 100, 100",
        "@pfx_set_initial_color a, 255, 200, 40",
        "@pfx_set_final_color a, 0, 30, 300",
        "@pfx_burst a, 200, 100",
        "@pfx_set_growth b, 1.5, 30",
        "@pfx_set_velocity b, 90, 30.5",
        "@pfx_set_angle b, -30, 60",
        "@pfx_set_random_position b, 20, -10",
        "@pfx_set_timeout b, 40, 10",
        "@pfx_burst b, 60, 120",
    ]);
    commands.push(wait(1));
    commands.extend(calls(&[
        "@pfx_burst b, 60, 180",
        "@pfx_burst b, 90, 180",
        "@pfx_set_gravity_direction b, 90, 60",
        "@pfx_set_acceleration_point a, 160, 120, 100",
        "@pfx_burst a, 160, 60",
    ]));
    commands.extend([wait(1), scroll(RIGHT, 3, 4), shake(), wait(3)]);
    commands.extend(calls(&[
        "@pfx_set_generating_function a, \"Radially\"",
        "@pfx_set_radius a, 40",
        "@pfx_set_random_radius a, -15",
        "@pfx_set_secondary_angle a, 450",
        "@pfx_set_amount a, 33",
        "@pfx_set_texture a, \"star.png\"",
        "@pfx_burst a, 160, 120",
        "@pfx_use_screen_relative b, true",
        "@pfx_unload_texture b",
        "@pfx_set_texture b, \"star\"",
        "@pfx_burst b, 160, 120",
    ]));
    commands.push(wait(2));
    commands.extend(calls(&[
        // From now on it has other colors
        "@pfx_set_initial_color a, 0, 0, 255",
        "@pfx_burst a, 80, 120",
        "@pfx_set_secondary_angle a, -800.5",
        "@pfx_burst a, 80, 60",
        "@pfx_set_generating_function a, unknown",
        "@pfx_burst a, 90, 70",
        "@pfx_set_generating_function a, standard",
        "@pfx_burst a, 200, 70",
        "@pfx_use_screen_relative b, no",
        "@pfx_does_effect_exist a, 1",
        "@pfx_does_effect_exist c, 2",
    ]));
    commands.push(wait(2));
    commands.extend(calls(&[
        "@pfx_set_simul_effects b, 5",
        "@pfx_unload_texture a",
        "@pfx_destroy_effect b",
        "@pfx_does_effect_exist b, 3",
        "@pfx_create_effect b, burst",
        "@pfx_burst b, 200, 200",
    ]));
    commands.push(wait(2));
    commands.extend([call("@pfx_destroy_all"), wait(1)]);
    commands.extend(calls(&[
        "@pfx_does_effect_exist a, 4",
        "@pfx_burst a, 200, 200",
    ]));
    for settings in BUGFIX_V2 {
        let game = play("dynrpg-bursts", settings, commands.clone(), 230);
        let switches = [1, 2, 3, 4].map(|id| game.switches.get(id));
        assert_eq!(switches, [true, false, false, false]);
    }
}

/// Streams start, run and stop at different times.
#[test]
fn particles_v2_streams() {
    let mut commands = calls(&[
        "@pfx_create_effect s, \"Stream\"",
        "@pfx_set_growth s, 3, 8",
        "@pfx_set_timeout s, 12, 4",
        "@pfx_set_initial_color s, 255, 0, 0",
        "@pfx_set_final_color s, 0, 255, 0",
        "@pfx_set_velocity s, 100, 60",
        "@pfx_start s, one, 50, 100",
    ]);
    commands.push(wait(1));
    commands.extend(calls(&[
        "@pfx_start s, one, 200, 200",
        "@pfx_start s, two, 100, 100",
        "@pfx_start s, three, 150, 100",
    ]));
    commands.push(wait(1));
    commands.extend(calls(&["@pfx_stop s, one", "@pfx_start s, four, 200, 100"]));
    commands.push(wait(3));
    commands.extend(calls(&[
        "@pfx_set_position s, three, 150, 200",
        "@pfx_set_position s, four, 200, 200",
    ]));
    commands.push(wait(2));
    commands.extend(calls(&["@pfx_start s, five, 250, 100", "@pfx_stopall s"]));
    commands.push(wait(1));
    commands.extend(calls(&[
        "@pfx_start s, six, 70000, 40",
        "@pfx_start s, seven, 60, 40",
        "@pfx_set_generating_function s, radial",
        "@pfx_set_texture s, star",
    ]));
    commands.push(wait(3));
    commands.extend(calls(&[
        "@pfx_stop s, seven",
        "@pfx_stop s, seven",
        "@pfx_stop s, six",
    ]));
    commands.push(wait(3));
    commands.extend(calls(&[
        "@pfx_set_simul_effects s, 3",
        "@pfx_start s, one, 100, 100",
    ]));
    commands.push(wait(1));
    // All of it ends
    commands.extend([call("@pfx_set_amount s, 4"), wait(1)]);
    // These have no meaning for the other kind
    commands.extend(calls(&[
        "@pfx_burst s, 10, 10",
        "@pfx_create_effect b, burst",
        "@pfx_start b, one, 10, 10",
        "@pfx_stop b, one",
        "@pfx_stopall b",
        "@pfx_set_position b, one, 10, 10",
    ]));
    commands.push(wait(1));
    for settings in BUGFIX_V2 {
        play("dynrpg-streams", settings, commands.clone(), 260);
    }
}

#[test]
fn particles_v2_with_wrong_arguments() {
    let functions = [
        "burst",
        "start",
        "stop",
        "stopall",
        "set_simul_effects",
        "set_amount",
        "set_timeout",
        "set_initial_color",
        "set_final_color",
        "set_growth",
        "set_position",
        "set_random_position",
        "set_random_radius",
        "set_radius",
        "set_texture",
        "set_acceleration_point",
        "set_gravity_direction",
        "set_velocity",
        "set_angle",
        "set_secondary_angle",
        "set_generating_function",
        "use_screen_relative",
        "destroy_effect",
        "does_effect_exist",
        "create_effect",
        "load_effect",
        "unknown",
    ];
    let mut commands = calls(&[
        "@pfx_create_effect b, unknown",
        "@pfx_create_effect b, burst",
        "@pfx_create_effect s, stream",
        "@pfx_start s, one, 100, 100",
    ]);
    for function in functions {
        for arguments in ["", " b", " s, \"\"", " b, x, x, x", " s, , x"] {
            commands.push(call(format!("@pfx_{function}{arguments}")));
        }
        commands.push(call("@pfx_burst b, 100, 100"));
        commands.push(wait(0));
    }
    // Numbers that are too large, for new effects
    let settings = [
        "amount b, 65546",
        "timeout b, 1000, -1000",
        "growth b, 1e30, -1e30",
        "growth b, 0, 0.5",
        "random_position b, -2147483648, 2147483647",
        "random_position b, 0, 0",
        "velocity b, 1e30, 1e20",
        "velocity b, 60, -60",
        "angle b, 1e30, -5",
        "angle b, 20, -500",
        "acceleration_point b, 1e25, 0, 1e25",
        "acceleration_point b, 100, 100, 1",
        "gravity_direction b, 1e20, 1e20",
        "gravity_direction b, 0, 0",
        "growth b, 5, 500",
        "timeout b, 0, 7",
        "timeout b, 5, 70",
        "texture b, \"\"",
        "texture b, missing",
        "amount b, 0",
        "amount b, 3",
        "simul_effects b, -1",
    ];
    commands.extend(calls(&[
        "@pfx_destroy_all",
        "@pfx_create_effect b, burst",
        "@pfx_create_effect s, stream",
        "@pfx_set_timeout s, 1, 1",
        "@pfx_start s, one, 200, 100",
        "@pfx_burst b, 2000000000, -2000000000",
    ]));
    for setting in settings {
        commands.push(call(format!("@pfx_set_{setting}")));
        commands.push(call("@pfx_burst b, 100, 180"));
        commands.push(wait(1));
    }
    commands.extend([call("@pfx_stop s, one"), wait(1)]);
    play("dynrpg-pfx-errors", "", commands, 330);
}

fn one_of<'a>(numbers: &mut Numbers, list: &[&'a str]) -> &'a str {
    list[numbers.below(list.len() as u32) as usize]
}

/// The order of streams changes when they are started and stopped, in both programs in the same
/// way.
#[test]
fn particles_v2_at_random() {
    for seed in 0..12 {
        let mut numbers = Numbers(seed);
        let mut commands = Vec::new();
        for (name, kind) in [("a", "stream"), ("b", "burst"), ("c", "stream")] {
            commands.push(call(format!("@pfx_create_effect {name}, {kind}")));
            commands.push(call(format!("@pfx_set_timeout {name}, 9, 2")));
            commands.push(call(format!("@pfx_set_growth {name}, 4, 2")));
            commands.push(call(format!("@pfx_set_velocity {name}, 90, 30")));
        }
        for _ in 0..260 {
            let effect = one_of(&mut numbers, &["a", "a", "b", "c"]);
            let name = one_of(&mut numbers, &["one", "two", "three", "four", "five"]);
            let mut number = |end| numbers.below(end);
            let (x, y) = (number(320), number(240));
            let comment = match number(30) {
                0..9 => format!("start {effect}, {name}, {x}, {y}"),
                9..14 => format!("stop {effect}, {name}"),
                14 => format!("stopall {effect}"),
                15..18 => format!("set_position {effect}, {name}, {x}, {y}"),
                18 => format!("set_amount {effect}, {}", number(8)),
                19 => format!("set_timeout {effect}, {}, {}", number(15), number(9)),
                20 => format!("set_simul_effects {effect}, {}", number(4) + 1),
                21 => format!("set_final_color {effect}, {x}, {y}, 100"),
                22 => format!("set_growth {effect}, {}, {}", number(9), number(20)),
                23 => format!("set_gravity_direction {effect}, {x}, {y}"),
                24 => format!("set_acceleration_point {effect}, {x}, {y}, {x}"),
                25 => match number(2) {
                    0 => format!("set_generating_function {effect}, radial"),
                    _ => format!("set_generating_function {effect}, standard"),
                },
                26 => match number(2) {
                    0 => format!("set_texture {effect}, star"),
                    _ => format!("unload_texture {effect}"),
                },
                _ => format!("burst {effect}, {x}, {y}"),
            };
            commands.push(call(format!("@pfx_{comment}")));
            if numbers.below(2) == 0 {
                commands.push(wait(numbers.below(8) as i32 / 7));
            }
        }
        let settings = BUGFIX_V2[seed as usize % 2];
        play("dynrpg-random", settings, commands, 420);
    }
}

#[test]
fn texts_and_particles_v1_at_random() {
    const PARTS: [&str; 14] = [
        "\\v[1]",
        "\\V[\\v[2]]",
        "\\x[a]",
        "\\X[b\\v[2]]",
        "\\x[\\v[3]]",
        "\\n[1]",
        "\\N[2]",
        "\\i[2]",
        "\\T[1]",
        "\\",
        "]",
        "$A",
        "Some words ",
        "\u{e4}\u{df}",
    ];
    for seed in 0..12 {
        let mut numbers = Numbers(seed + 100);
        let mut commands = calls(&["@new_effect", "@new_effect"]);
        for _ in 0..180 {
            let id = one_of(&mut numbers, &["a", "a", "b1", "b", "77", "\\v[3]"]);
            let parts = 1 + numbers.below(4);
            let text: String = (0..parts).map(|_| one_of(&mut numbers, &PARTS)).collect();
            let fixed = one_of(&mut numbers, &["fixed", "x"]);
            let mut number = |end| numbers.below(end);
            let (x, y) = (number(300), number(220));
            let effect = number(2);
            let (few, many) = (number(9), number(60));
            commands.push(match number(24) {
                0..5 => {
                    let rest = [
                        String::new(),
                        format!(", {fixed}"),
                        format!(", {fixed}, {few}"),
                        format!(", {fixed}, {few}, {}", number(4)),
                    ];
                    let rest = &rest[number(4) as usize];
                    call(format!("@write_text \"{id}\", {x}, {y}, \"{text}\"{rest}"))
                }
                5..8 => call(format!("@append_line \"{id}\", \"{text}\"")),
                8 | 9 => call(format!("@append_text \"{id}\", \"{text}\"")),
                10 => call(format!("@change_text \"{id}\", \"{text}\", {few}")),
                11 => call(format!("@change_position \"{id}\", {x}, {y}")),
                12 => call(format!("@remove_text \"{id}\"")),
                13 => set_variable(1 + few as i32 % 3, [1, 2, 77][number(3) as usize]),
                14 | 15 => {
                    let transparency = few as i32 * 10;
                    picture(
                        1 + number(3) as i32,
                        "small",
                        x as i32,
                        y as i32,
                        transparency,
                    )
                }
                16 => command(C::ERASE_PICTURE, &[1 + number(3) as i32]),
                17 | 18 => call(format!("@effect_burst {effect}, {x}, {y}")),
                19 => call(format!("@effect_heart {effect}, {x}, {y}")),
                20 => call(format!("@effect_growth {effect}, {few}, {many}")),
                21 => call(format!("@effect_timeout {effect}, {many}.5")),
                22 => match number(3) {
                    0 => call(format!("@effect_delay {effect}, {few}")),
                    1 => call(format!("@effect_random {effect}, {few}, {many}")),
                    _ => call(format!("@effect_file {effect}, \"Picture/star\", true")),
                },
                _ => match number(3) {
                    0 => call(format!("@effect_color {effect}, {x}, {y}, {many}")),
                    1 => call(format!("@effect_colorfade {effect}, {many}, {x}, {y}")),
                    _ => call(format!("@effect_speed {effect}, 0.{many}, 1.{few}")),
                },
            });
            if numbers.below(2) == 0 {
                commands.push(wait(numbers.below(8) as i32 / 7));
            }
        }
        play("dynrpg-random-texts", "", commands, 330);
    }
}

/// Some of everything
fn all_plugins() -> Vec<C> {
    let mut commands = vec![picture(1, "small", 40, 30, 0)];
    commands.extend(calls(&[
        "@write_text a, 10, 20, \"On the map\", fixed, 3",
        "@new_effect",
        "@effect_timeout 0, 300",
        "@effect_speed 0, 0.2, 0.3",
        "@effect_burst 0, 100, 100",
        "@pfx_create_effect s, stream",
        "@pfx_set_growth s, 3, 9",
        "@pfx_start s, one, 200, 100",
        "@pfx_create_effect b, burst",
        "@pfx_set_timeout b, 200, 0",
        "@pfx_set_velocity b, 10, 5",
        "@pfx_burst b, 200, 180",
    ]));
    commands.push(wait(3));
    commands
}

/// What was made on a map stays there, what was made in a battle ends with it.
#[test]
fn plugins_and_other_scenes() {
    let mut in_battle = calls(&[
        "@append_line a, \"Changed in the battle\"",
        "@write_text battle, 10, 60, \"In the battle\"",
        "@new_effect",
        "@effect_burst 1, 100, 50",
        "@effect_burst 0, 100, 50",
        "@pfx_create_effect c, burst",
        "@pfx_burst c, 200, 50",
        "@pfx_burst b, 200, 50",
        "@pfx_does_effect_exist c, 5",
    ]);
    in_battle.push(wait(5));
    in_battle.push(command(C::TERMINATE_BATTLE, &[]));
    let mut page = lcf::TroopPage {
        id: 1,
        event_commands: in_battle,
        ..Default::default()
    };
    // The start of the battle
    page.condition.flags.turn = true;

    let mut commands = all_plugins();
    commands.extend([
        command(C::OPEN_MAIN_MENU, &[]),
        wait(3),
        command(C::ENEMY_ENCOUNTER, &[0, 1, 0, 0, 0, 0, 0, 0, 0, 0]),
        wait(3),
        call("@append_line a, \"After the battle\""),
        call("@effect_burst 1, 100, 80"),
        call("@pfx_burst c, 100, 200"),
        call("@write_text battle, 10, 80, \"Not again\""),
        wait(3),
        command(C::TELEPORT, &[2, 3, 3]),
        wait(3),
        call("@effect_burst 0, 60, 80"),
        wait(3),
    ]);
    for ldb_id in [2000, 2003] {
        let mut database = database_of(ldb_id);
        database.troops[0].pages = vec![page.clone()];
        let mut case = case("dynrpg-scenes", &database, "", &[commands.clone()]);
        case.maps.push(map_with(vec![]));
        let game = compare_with_original(&Case {
            frames: 330,
            // Leaves the menu
            keys: |frame| match frame {
                45 => vec![Button::Cancel],
                _ => vec![],
            },
            ..case
        });
        assert!(game.switches.get(5), "the battle");
        assert_eq!(game.map_id(), 2);
    }
}

/// Nothing is written for the plugins, though the original looks as if it did for texts.
#[test]
fn plugins_and_the_save_menu() {
    let mut commands = all_plugins();
    commands.extend([
        command(C::OPEN_SAVE_MENU, &[]),
        wait(3),
        call("@append_line a, \"After the menu\""),
        call("@pfx_burst b, 60, 80"),
        wait(3),
    ]);
    let game = compare_with_original(&Case {
        frames: 200,
        keys: |frame| match frame {
            45 | 60 => vec![Button::Decision],
            _ => vec![],
        },
        ..case("dynrpg-save-menu", &database(), "", &[commands])
    });
    assert_eq!(game.system.data.save_count, 1);
}

/// The file with texts that the plugin of RPG Maker writes, for a saved game
fn saved_texts(texts: &[u8]) -> Vec<u8> {
    let mut file = b"DYNSAVE1".to_vec();
    for part in [&b"DynTextPlugin"[..], texts] {
        file.extend((part.len() as u32).to_le_bytes());
        file.extend(part);
    }
    file
}

/// Everything is gone in a loaded game, except for texts from another program.
#[test]
fn plugins_and_saved_games() {
    let database = database();
    let mut commands = all_plugins();
    commands.extend([
        wait(10),
        call("@append_line a, \"There?\""),
        call("@append_line t, \"There!\""),
        call("@change_text u, \"\\x[t]\", end"),
        call("@write_text a, 10, 180, \"New\""),
        call("@effect_burst 0, 60, 80"),
        call("@pfx_burst b, 60, 80"),
        call("@pfx_does_effect_exist b, 5"),
        wait(5),
    ]);
    let case = Case {
        frames: 260,
        ..case("dynrpg-saved", &database, "", &[commands])
    };
    let saved = save_at(&case, &[70]).pop();
    let texts: [&[u8]; 6] = [
        b"",
        b"10,40,Two lines\nwith a \x01 comma,3,t,255,1,1",
        b"10,40,Two lines\nwith a \x01 comma,3,255,1,1,t,20,90,\\v[1] \\x[t],x,1,0,1,u,1,2,three",
        b"1,2,\xc3\xa4\n\n\nx,3,4,0,9,t,1,2,3",
        // Windows-1252, as RPG Maker has it
        b"10,40,Gr\xfc\xdfe\nzur\xfcck\xfc,3,255,1,1,t,20,90,\xd6l,3,255,1,1,u",
        b",,,,,,,",
    ];
    for texts in texts {
        let mut case = Case {
            load: saved.clone(),
            pixels: Some(72),
            ..case.clone()
        };
        case.files.push(("Save01.dyn", saved_texts(texts)));
        compare_with_original(&case);
    }
}
