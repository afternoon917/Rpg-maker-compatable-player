//! `headless exe`: what the engine finds out about a `RPG_RT.exe`. The same output as
//! `reference/host/exe.cpp`.

use super::{Failure, Outcome, fnv1a};
use crate::setup::exe_reader::{ExeReader, MachineType};

pub fn run(args: &[String]) -> Outcome {
    let [path] = args else {
        return Err(Failure::Usage("usage: headless exe FILE".into()));
    };
    let data = std::fs::read(path)?;
    let exe = ExeReader::new(&data);
    let info = exe.file_info();
    println!("version {:x} {}", info.version, info.version_str);
    println!("logos {}", info.logos);
    let (code, cherry, geep) = (info.code_size, info.cherry_size, info.geep_size);
    println!("sections {code:x} {cherry:x} {geep:x}");
    let machine = match info.machine_type {
        MachineType::Unknown => "Unknown",
        MachineType::X86 => "x86",
        MachineType::Amd64 => "amd64",
    };
    println!("machine {machine}");
    println!("player {}", i32::from(info.is_easyrpg_player));
    let (engine, maniac) = info.engine_type();
    println!("engine {engine} {maniac}");

    for (name, value) in exe.overridden_game_constants().iter() {
        println!("{name} {value}");
    }
    for logo in exe.logos() {
        println!("logo {} {:016x}", logo.len(), fnv1a(logo));
    }
    if let Some(exfont) = exe.exfont() {
        println!("exfont {} {:016x}", exfont.len(), fnv1a(&exfont));
    }
    Ok(())
}
