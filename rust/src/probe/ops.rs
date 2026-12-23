use super::{Failure, Outcome};

pub fn run(_args: &[String]) -> Outcome {
    Err(Failure::Usage("headless ops: not written yet".to_owned()))
}
