//! Agent loop: validate a whole turn before admitting a tool batch.
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub id: String,
    pub input: ToolInput,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub file_path: String,
    pub old_string: String,
    pub new_string: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replace_all: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    pub file_path: String,
    pub content: String,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shell {
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// Optional text piped to the command's stdin (SH-01, 0.3.59); stdin is closed when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolInput {
    Read(String),
    Glob(String),
    Grep(String),
    Edit(Edit),
    Write(Create),
    Shell(Shell),
    Subagent {
        prompt: String,
        description: Option<String>,
    },
    Skill(String),
    Mcp {
        name: String,
        arguments: String,
    },
}
impl Call {
    pub fn kind(&self) -> Kind {
        match self.input {
            ToolInput::Read(_) => Kind::Read,
            ToolInput::Glob(_) => Kind::Glob,
            ToolInput::Grep(_) => Kind::Grep,
            ToolInput::Edit(_) => Kind::Edit,
            ToolInput::Write(_) => Kind::Write,
            ToolInput::Shell(_) => Kind::Shell,
            ToolInput::Subagent { .. } => Kind::Subagent,
            ToolInput::Skill(_) => Kind::Skill,
            ToolInput::Mcp { .. } => Kind::Mcp,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Read,
    Glob,
    Grep,
    Edit,
    Write,
    Shell,
    Subagent,
    Skill,
    Mcp,
}
impl Kind {
    pub fn side_effecting(self) -> bool {
        matches!(
            self,
            Self::Edit | Self::Write | Self::Shell | Self::Subagent | Self::Mcp
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Content(String),
    Failed(String),
    Cancelled,
    InvalidStop,
    BudgetExhausted,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Message {
    User(String),
    Batch(Vec<(Call, Outcome)>),
    AnnotatedBatch(Vec<(usize, String)>, Vec<(Call, Outcome)>),
    Answer(String),
    /// Local hook/system feedback sent to the model without being user input.
    Meta(String),
}

pub enum Stop {
    Tools,
    /// Text blocks keyed by the number of tool calls preceding them.
    ToolsWithText(Vec<(usize, String)>),
    End(String),
}

pub struct Turn {
    pub stop: Stop,
    pub calls: Vec<Call>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Complete,
    Blocked,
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
            Self::Blocked => 2,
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
            Self::Blocked => f.write_str("Blocked by UserPromptSubmit hook"),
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
        |_| Ok(()),
        &cancelled,
    )
}

pub fn try_run(
    prompt: &str,
    budget: usize,
    mut model: impl FnMut(&[Message]) -> Result<Turn, Status>,
    mut execute: impl FnMut(&[Call]) -> Vec<Outcome>,
    mut stop_hook: impl FnMut(&str) -> Result<(), String>,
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
            if !answer
                .chars()
                .any(|c| !c.is_whitespace() && !c.is_control())
            {
                break Status::ProtocolError;
            }
            match stop_hook(&answer) {
                Ok(()) => {
                    history.push(Message::Answer(answer));
                    break Status::Complete;
                }
                Err(reason) => {
                    if cancelled() {
                        break Status::Cancelled;
                    }
                    history.push(Message::Answer(answer));
                    history.push(Message::Meta(format!(
                        "Stop hook blocked the previous answer: {reason}. Continue working or answer again."
                    )));
                    continue;
                }
            }
        }

        let results = if matches!(stop, Stop::End(_)) {
            calls.iter().map(|_| Outcome::InvalidStop).collect()
        } else if cancelled() {
            calls.iter().map(|_| Outcome::Cancelled).collect()
        } else if remaining == 0 && calls.iter().any(|c| c.kind().side_effecting()) {
            calls.iter().map(|_| Outcome::BudgetExhausted).collect()
        } else {
            execute(&calls)
        };
        if calls.len() != results.len() {
            break Status::ProtocolError;
        }
        let interrupted = results.contains(&Outcome::Cancelled);
        let invalid = matches!(stop, Stop::End(_));
        let items = calls.into_iter().zip(results).collect();
        history.push(match stop {
            Stop::ToolsWithText(text) => Message::AnnotatedBatch(text, items),
            _ => Message::Batch(items),
        });
        if invalid {
            break Status::ProtocolError;
        }
        if interrupted {
            break Status::Cancelled;
        }
    };
    Run { history, status }
}
