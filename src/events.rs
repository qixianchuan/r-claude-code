//! Only fixed event names, tool kinds and counts cross this diagnostic boundary.
use crate::tools::Tool;
use rcc::{Call, Outcome};

#[derive(Clone, Copy, PartialEq)]
pub enum Level {
    Quiet,
    Normal,
    Trace,
}
impl Level {
    pub fn load() -> Result<Self, &'static str> {
        match std::env::var("RCC_LOG").as_deref() {
            Ok("quiet") => Ok(Self::Quiet),
            Ok("normal") | Err(std::env::VarError::NotPresent) => Ok(Self::Normal),
            Ok("trace") => Ok(Self::Trace),
            _ => Err("RCC_LOG must be quiet, normal or trace"),
        }
    }
}
pub struct Sink {
    level: Level,
    live: bool,
    trace: bool,
}
impl Sink {
    pub fn new(level: Level, live: bool, trace: bool) -> Self {
        Self {
            level,
            live,
            trace: trace || level == Level::Trace,
        }
    }
    pub fn request(&self, round: usize) {
        if self.level == Level::Trace {
            eprintln!("model.request round={round}");
        }
    }
    pub fn tool(&self, call: &Call, result: Option<&Outcome>) {
        let name = call.kind().name();
        let (marker, event) = match result {
            None => ("·", "start"),
            Some(Outcome::Content(_)) => ("✓", "ok"),
            _ => ("!", "error"),
        };
        if self.trace {
            if result.is_none() {
                eprintln!("tool.start {name}");
            } else {
                eprintln!("tool.end {name} {event}");
            }
        } else if self.live && self.level != Level::Quiet {
            eprintln!("  {marker} {name}");
        }
    }
}
