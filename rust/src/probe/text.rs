//! Encodings, text normalisation and INI files. The cases come line by line on stdin,
//! see `reference/host/text.cpp` for their form.

use std::io::{self, BufWriter, Read, Write};

use super::{Failure, Outcome};
use crate::lcf::Database;
use crate::text::{self, Encoding, Ini, detect};

pub fn run(args: &[String]) -> Outcome {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["decode", name] => {
            let encoding = encoding(name)?;
            each_line(|line, out| write_hex(out, encoding.decode(&from_hex(line)?).as_bytes()))
        }
        ["encode", name] => {
            let encoding = encoding(name)?;
            each_line(|line, out| write_hex(out, &encoding.encode(&text_from_hex(line)?)))
        }
        ["normalize"] => {
            each_line(|line, out| write_hex(out, text::normalize(&text_from_hex(line)?).as_bytes()))
        }
        ["characters"] => each_line(|line, out| {
            let mut text = text::read_utf8(&from_hex(line)?);
            text.retain(|character| character != '\0');
            write_hex(out, text.as_bytes())
        }),
        ["lines"] => each_line(|line, out| {
            let data = from_hex(line)?;
            let mut rest = data.as_slice();
            while let Some(line) = text::read_line(&mut rest) {
                write_hex(out, line)?;
            }
            Ok(writeln!(out, "end")?)
        }),
        ["placeholders"] => each_line(placeholders),
        ["detect"] => each_line(|line, out| {
            let bytes = from_hex(line)?;
            for (name, confidence) in detect::detect_all(&bytes) {
                write!(out, "{name}={confidence} ")?;
            }
            Ok(writeln!(
                out,
                "> {}",
                detect::detect_encodings(&bytes).join(" ")
            )?)
        }),
        ["detect-database"] => each_line(|line, out| {
            let db = Database::read(&from_hex(line)?, Encoding::BYTES);
            let db = db.map_err(|error| refused(&error.to_string()))?;
            let names = detect::detect_database_encodings(&db);
            Ok(writeln!(out, "{}", names.join(" "))?)
        }),
        ["ini", file] => {
            let ini = Ini::parse(&std::fs::read(file)?);
            each_line(|line, out| query(&ini, line, out))
        }
        ["encoding", file] => {
            let ini = Ini::parse(&std::fs::read(file)?);
            let name = ini.encoding();
            println!("{}", name.as_deref().unwrap_or_default());
            let used = name.as_deref().unwrap_or("1252");
            let title = Encoding::for_name(used).map_or(Some(String::new()), |e| ini.game_title(e));
            println!("{}", title.as_deref().unwrap_or("EasyRPG Player"));
            Ok(())
        }
        _ => Err(Failure::Usage(
            "usage: headless text decode|encode ENC\n       \
             headless text normalize|characters|lines|placeholders\n       \
             headless text detect|detect-database\n       \
             headless text ini|encoding FILE"
                .to_owned(),
        )),
    }
}

fn refused(why: &str) -> Failure {
    Failure::Refused(why.to_owned())
}

fn encoding(name: &str) -> Result<Encoding, Failure> {
    // liblcf leaves texts as they are without a name
    let name = if name.is_empty() { "UTF-8" } else { name };
    Encoding::for_name(name).ok_or_else(|| refused("unknown encoding"))
}

type Output<'a> = BufWriter<io::StdoutLock<'a>>;

fn each_line(mut run: impl FnMut(&str, &mut Output) -> Outcome) -> Outcome {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let mut out = BufWriter::new(io::stdout().lock());
    for line in input.lines() {
        run(line, &mut out)?;
    }
    Ok(out.flush()?)
}

fn from_hex(hex: &str) -> Result<Vec<u8>, Failure> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
    let bytes = pairs
        .iter()
        .map(|&[high, low]| Some((digit(high)? << 4 | digit(low)?) as u8));
    match bytes.collect() {
        Some(bytes) if rest.is_empty() => Ok(bytes),
        _ => Err(refused("a line is not hex")),
    }
}

fn text_from_hex(hex: &str) -> Result<String, Failure> {
    String::from_utf8(from_hex(hex)?).map_err(|_| refused("a line is not UTF-8"))
}

fn write_hex(out: &mut Output, bytes: &[u8]) -> Outcome {
    let digit = |value: u8| b"0123456789abcdef"[usize::from(value)];
    for &byte in bytes {
        out.write_all(&[digit(byte >> 4), digit(byte & 15)])?;
    }
    Ok(out.write_all(b"\n")?)
}

fn placeholders(line: &str, out: &mut Output) -> Outcome {
    let mut fields = line.split('\t');
    let template = text_from_hex(fields.next().unwrap_or_default())?;
    let letters = fields.next().unwrap_or_default().chars();
    let values: Vec<String> = fields.map(text_from_hex).collect::<Result<_, _>>()?;
    let values: Vec<_> = letters.zip(values.iter().map(String::as_str)).collect();
    write_hex(
        out,
        text::replace_placeholders(&template, &values).as_bytes(),
    )
}

fn query(ini: &Ini, line: &str, out: &mut Output) -> Outcome {
    let fields: Vec<&str> = line.split('\t').collect();
    let &[kind, section, name, default] = fields.as_slice() else {
        return Err(refused("a query needs four fields"));
    };
    match kind {
        "get" => {
            let value = ini.get(section, name).unwrap_or(default.as_bytes());
            return write_hex(out, value);
        }
        "string" => {
            let value = ini.get_string(section, name).unwrap_or(default.as_bytes());
            return write_hex(out, value);
        }
        "integer" => {
            let default = default.parse().map_err(|_| refused("not a number"))?;
            let value = ini.get_integer(section, name).unwrap_or(default);
            writeln!(out, "{value}")?;
        }
        "boolean" => {
            let value = ini.get_boolean(section, name).unwrap_or(default == "1");
            writeln!(out, "{}", u8::from(value))?;
        }
        "has" => writeln!(out, "{}", u8::from(ini.get(section, name).is_some()))?,
        "section" => writeln!(out, "{}", u8::from(ini.has_section(section)))?,
        "error" => writeln!(out, "{}", ini.error_line())?,
        _ => return Err(refused("unknown kind of query")),
    }
    Ok(())
}
