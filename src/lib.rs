//! Agent loop: validate a whole turn before admitting a tool batch.
use std::collections::HashSet;

#[derive(Debug, PartialEq, Eq)]
pub struct Call {
    pub id: String,
    pub tool: Kind,
    pub argument: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Read,
    Glob,
    Grep,
    Edit,
    Write,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Content(String),
    Failed(String),
    Cancelled,
    InvalidStop,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Message {
    User(String),
    Batch(Vec<(Call, Outcome)>),
    Answer(String),
}

pub enum Stop {
    Tools,
    End(String),
}

pub struct Turn {
    pub stop: Stop,
    pub calls: Vec<Call>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Complete,
    ProtocolError,
    RequestFailed,
    Limit,
    Cancelled,
}

pub struct Run {
    pub history: Vec<Message>,
    pub status: Status,
}

pub fn run(
    prompt: &str,
    budget: usize,
    mut model: impl FnMut(&[Message]) -> Turn,
    mut execute: impl FnMut(&Call) -> Result<String, String>,
    cancelled: impl Fn() -> bool,
) -> Run {
    try_run(
        prompt,
        budget,
        |history| Ok(model(history)),
        |calls| {
            calls
                .iter()
                .map(|call| {
                    if cancelled() {
                        return Outcome::Cancelled;
                    }
                    match execute(call) {
                        Ok(text) => Outcome::Content(text),
                        Err(e) => Outcome::Failed(e),
                    }
                })
                .collect()
        },
        &cancelled,
    )
}

pub fn try_run(
    prompt: &str,
    budget: usize,
    mut model: impl FnMut(&[Message]) -> Result<Turn, Status>,
    mut execute: impl FnMut(&[Call]) -> Vec<Outcome>,
    cancelled: impl Fn() -> bool,
) -> Run {
    let mut history = vec![Message::User(prompt.into())];
    let mut remaining = budget;
    let status = loop {
        if cancelled() {
            break Status::Cancelled;
        }
        if remaining == 0 {
            break Status::Limit;
        }
        remaining -= 1;
        let Turn { stop, calls } = match model(&history) {
            Ok(turn) => turn,
            Err(status) => break status,
        };
        // Validate the entire batch before the first tool can have side effects.
        let mut ids = HashSet::new();
        if calls
            .iter()
            .any(|c| c.id.trim().is_empty() || !ids.insert(&c.id))
        {
            break Status::ProtocolError;
        }
        if calls.is_empty() {
            let Stop::End(answer) = stop else {
                break Status::ProtocolError;
            };
            if cancelled() {
                break Status::Cancelled;
            }
            history.push(Message::Answer(answer));
            break Status::Complete;
        }

        let results = if matches!(stop, Stop::End(_)) {
            calls.iter().map(|_| Outcome::InvalidStop).collect()
        } else if cancelled() {
            calls.iter().map(|_| Outcome::Cancelled).collect()
        } else {
            execute(&calls)
        };
        if calls.len() != results.len() {
            break Status::ProtocolError;
        }
        let interrupted = results.contains(&Outcome::Cancelled);
        history.push(Message::Batch(calls.into_iter().zip(results).collect()));
        if matches!(stop, Stop::End(_)) {
            break Status::ProtocolError;
        }
        if interrupted {
            break Status::Cancelled;
        }
    };
    Run { history, status }
}
