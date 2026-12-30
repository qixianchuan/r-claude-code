//! A synchronous agent loop for deterministic, offline runs.
use std::collections::HashSet;

#[derive(Debug, PartialEq, Eq)]
pub struct Read {
    pub id: String,
    pub path: String,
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
    Batch(Vec<(Read, Outcome)>),
    Answer(String),
}

pub enum Stop {
    Tools,
    End(String),
}

pub struct Turn {
    pub stop: Stop,
    pub calls: Vec<Read>,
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
    read: impl FnMut(&Read) -> Result<String, String>,
    cancelled: impl Fn() -> bool,
) -> Run {
    try_run(
        prompt,
        budget,
        |history| Ok(model(history)),
        read,
        cancelled,
    )
}

pub fn try_run(
    prompt: &str,
    budget: usize,
    mut model: impl FnMut(&[Message]) -> Result<Turn, Status>,
    mut read: impl FnMut(&Read) -> Result<String, String>,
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

        let mut batch = Vec::with_capacity(calls.len());
        let mut interrupted = false;
        for call in calls {
            interrupted |= cancelled();
            let outcome = if matches!(stop, Stop::End(_)) {
                Outcome::InvalidStop
            } else if interrupted {
                Outcome::Cancelled
            } else {
                match read(&call) {
                    Ok(text) => Outcome::Content(text),
                    Err(error) => Outcome::Failed(error),
                }
            };
            batch.push((call, outcome));
        }
        history.push(Message::Batch(batch));
        if matches!(stop, Stop::End(_)) {
            break Status::ProtocolError;
        }
        if interrupted {
            break Status::Cancelled;
        }
    };
    Run { history, status }
}
