//! `headless lcf`: reading and writing RPG Maker data files. The commands are described in
//! `reference/host/lcf.cpp`.

use std::fmt::Write as _;
use std::io::Write as _;

use super::{Failure, Outcome, fnv1a};
use crate::lcf::{
    Actor, Database, Engine, Error, Map, Save, Terms, TreeMap, default_struct_xml, struct_names,
    struct_xml, to_date_time, to_unix_time,
};
use crate::text::Encoding;

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure::Refused(error.to_string())
    }
}

enum File {
    Map(Map),
    TreeMap(TreeMap),
    Database(Box<Database>),
    Save(Box<Save>),
}

impl File {
    fn read(path: &str, encoding: Encoding) -> Result<Self, Failure> {
        let data = std::fs::read(path)?;
        Ok(match data.get(1..11) {
            Some(b"LcfMapUnit") => File::Map(Map::read(&data, encoding)?),
            Some(b"LcfMapTree") => File::TreeMap(TreeMap::read(&data, encoding)?),
            Some(b"LcfDataBas") => File::Database(Database::read(&data, encoding)?.into()),
            Some(b"LcfSaveDat") => File::Save(Save::read(&data, encoding)?.into()),
            _ => return Err(Failure::Refused("not an RPG Maker file".to_owned())),
        })
    }

    /// Chooses the engine. Returns the one to use for files that do not say it themselves.
    fn set_engine(&mut self, engine: Option<Engine>) -> Engine {
        if let (File::Database(database), Some(engine)) = (self, engine) {
            database.system.ldb_id = match engine {
                Engine::Rm2k => 2000,
                Engine::Rm2k3 => 2003,
            };
        }
        engine.unwrap_or(Engine::Rm2k3)
    }

    fn xml(&mut self, engine: Option<Engine>) -> String {
        let engine = self.set_engine(engine);
        match self {
            File::Map(map) => map.to_xml(engine),
            File::TreeMap(tree) => tree.to_xml(engine),
            File::Database(database) => database.to_xml(),
            File::Save(save) => save.to_xml(engine),
        }
    }

    fn write(&mut self, engine: Option<Engine>, encoding: Encoding) -> Result<Vec<u8>, Failure> {
        let engine = self.set_engine(engine);
        Ok(match self {
            File::Map(map) => map.write(engine, encoding),
            File::TreeMap(tree) => tree.write(engine, encoding),
            File::Database(database) => database.write(encoding),
            File::Save(save) => save.write(engine, encoding)?,
        })
    }
}

fn digest(path: &str, encoding: Encoding) -> Result<String, Failure> {
    let mut file = File::read(path, encoding)?;
    Ok(format!(
        "{path} {:016x} {:016x} {:016x}\n",
        fnv1a(file.xml(None).as_bytes()),
        fnv1a(&file.write(Some(Engine::Rm2k), encoding)?),
        fnv1a(&file.write(Some(Engine::Rm2k3), encoding)?),
    ))
}

fn helpers(number: i32) -> String {
    let mut line = format!(
        "{number} date {:016x} time {} actor",
        to_date_time(number.into()).to_bits(),
        to_unix_time(f64::from(number) / 1000.0),
    );
    for engine in [Engine::Rm2k, Engine::Rm2k3] {
        let mut actor = Actor {
            final_level: number,
            exp_base: number,
            ..Actor::default()
        };
        actor.parameters.maxhp = vec![7; number as usize & 127];
        actor.parameters.agility = vec![8; (number >> 8) as usize & 127];
        actor.setup(engine);
        let _ = write!(
            line,
            " {:016x}",
            fnv1a(struct_xml(&actor, engine).as_bytes())
        );
    }

    let mut map = Map {
        save_count: number,
        ..Map::default()
    };
    map.prepare_save();
    let mut database = Database::default();
    database.system.save_count = number;
    database.prepare_save();
    let mut save = Save::default();
    save.system.save_count = number;
    save.prepare_save(number, number / 2, 0);
    let _ = write!(
        line,
        " save {} {} {} {} {}",
        map.save_count,
        database.system.save_count,
        save.system.save_count,
        save.easyrpg_data.version,
        save.easyrpg_data.codepage
    );

    let text = number.to_string();
    let _ = writeln!(
        line,
        " term {} {}",
        Terms::term_or_default(&Terms::default().yes, &text),
        Terms::term_or_default(&text, "x")
    );
    line
}

pub fn run(args: &[String]) -> Outcome {
    let usage = || Failure::Usage("wrong usage, see reference/host/lcf.cpp".to_owned());
    let mut encoding = "1252";
    let mut engine = None;
    let mut names = Vec::new();
    let mut args = args.iter().map(String::as_str);
    let command = args.next().ok_or_else(usage)?;
    while let Some(arg) = args.next() {
        match arg {
            "--encoding" => encoding = args.next().ok_or_else(usage)?,
            "--engine" => {
                engine = Some(match args.next() {
                    Some("2k") => Engine::Rm2k,
                    Some("2k3") => Engine::Rm2k3,
                    _ => return Err(usage()),
                });
            }
            _ if arg.starts_with("--") => return Err(usage()),
            _ => names.push(arg),
        }
    }
    let encoding = Encoding::for_name(encoding);
    let encoding = || encoding.ok_or(Failure::Refused("unknown encoding".to_owned()));

    let mut out = std::io::stdout().lock();
    match (command, &names[..]) {
        ("dump", [path]) => {
            let xml = File::read(path, encoding()?)?.xml(engine);
            out.write_all(xml.as_bytes())?;
        }
        ("rewrite", [from, to]) => {
            let encoding = encoding()?;
            let data = File::read(from, encoding)?.write(engine, encoding)?;
            std::fs::write(to, data)?;
        }
        ("digest", [_, ..]) => {
            let mut refused = Ok(());
            for path in names {
                match encoding().and_then(|encoding| digest(path, encoding)) {
                    Ok(line) => out.write_all(line.as_bytes())?,
                    Err(failure) => {
                        writeln!(out, "{path} refused")?;
                        refused = Err(failure);
                    }
                }
            }
            return refused;
        }
        ("texts", [path]) => {
            let mut database = Database::read(&std::fs::read(path)?, encoding()?)?;
            let mut lines = String::new();
            database.each_text(&mut |list, field, _| {
                let _ = writeln!(lines, "{list}.{field}");
            });
            out.write_all(lines.as_bytes())?;
        }
        ("new", [kind]) => {
            let mut file = match *kind {
                "lmu" => File::Map(Map::default()),
                "lmt" => File::TreeMap(TreeMap::default()),
                "ldb" => File::Database(Box::default()),
                "lsd" => File::Save(Box::default()),
                _ => return Err(usage()),
            };
            out.write_all(file.xml(engine).as_bytes())?;
        }
        ("new-struct", []) => {
            for name in struct_names() {
                writeln!(out, "{name}")?;
            }
        }
        ("new-struct", [name]) => {
            let engine = engine.unwrap_or(Engine::Rm2k3);
            let xml = default_struct_xml(name, engine).ok_or_else(usage)?;
            out.write_all(xml.as_bytes())?;
        }
        ("helpers", [_, ..]) => {
            for name in names {
                let number = name.parse().map_err(|_| usage())?;
                out.write_all(helpers(number).as_bytes())?;
            }
        }
        _ => return Err(usage()),
    }
    Ok(())
}
