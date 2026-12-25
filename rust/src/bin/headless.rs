//! Runs parts of the engine from the command line, for the comparison with the
//! original (`reference/host`).

use std::process::ExitCode;

use easyrpg::probe::{self, Failure};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = match args.first().map(String::as_str) {
        Some("lcf") => probe::lcf::run,
        Some("text") => probe::text::run,
        Some("files") => probe::files::run,
        Some("ops") => probe::ops::run,
        Some("exe") => probe::exe::run,
        Some("play") => probe::play::run,
        Some("rules") => probe::rules::run,
        Some("sound") => probe::sound::run,
        _ => {
            eprintln!("usage: headless lcf|text|files|ops|exe|play|rules|sound ...");
            return ExitCode::from(2);
        }
    };
    match run(&args[1..]) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Refused(why)) => {
            eprintln!("{why}");
            ExitCode::from(1)
        }
        Err(Failure::Usage(why)) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
        Err(Failure::FrameLimit) => ExitCode::from(3),
    }
}
