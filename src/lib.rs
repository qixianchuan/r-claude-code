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
    Http(u16),
    Timeout,
    ContextFull,
    StreamError,
    OutputLimit,
    Limit,
    Cancelled,
}

pub struct Run {
    pub history: Vec<Message>,
    pub status: Status,
}

impl Status {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Complete => 0,
            Self::ProtocolError => 3,
            Self::Limit | Self::ContextFull | Self::OutputLimit => 4,
            Self::Http(_) | Self::Timeout | Self::RequestFailed | Self::StreamError => 5,
            Self::Cancelled => 130,
        }
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(code) => write!(
                f,
                "HTTP {code}: {}",
                match code {
                    401 | 403 => "check credentials and access",
                    429 => "rate limit or quota reached",
                    400 | 422 =>
                        "check model and parameters; for OpenAI chat try RCC_INCLUDE_USAGE=0",
                    _ => "model request rejected",
                }
            ),
            Self::ContextFull => {
                f.write_str("ContextFull: shorten the prompt, instructions or tool arguments")
            }
            Self::Timeout => f.write_str("Model request timed out"),
            Self::StreamError => f.write_str("Provider reported a streaming error"),
            Self::OutputLimit => f.write_str("Model output truncated at max_tokens"),
            Self::ProtocolError => {
                f.write_str("ProtocolError: invalid or incomplete model response")
            }
            Self::RequestFailed => f.write_str("RequestFailed: check network, endpoint and TLS"),
            _ => write!(f, "{self:?}"),
        }
    }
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
