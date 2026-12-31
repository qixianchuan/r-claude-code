use crate::config::{Config, Protocol, Selection};
use crate::{
    stream::Stream,
    tools::{Registry, Tool},
};
use rcc::{Message, Outcome, Status, Stop, Turn};
use reqwest::{Client, redirect::Policy};
use serde_json::{Value, json};

pub trait ChatProvider {
    async fn request(
        &self,
        history: &[Message],
        registry: &Registry,
        past: crate::context::History<'_>,
        usage: Option<&mut crate::session::Usage>,
        emit: &mut dyn FnMut(&str),
    ) -> Result<Turn, Status>;
}

pub struct Provider {
    client: Client,
    config: Config,
}

impl Provider {
    pub fn new(selection: &Selection) -> Result<Self, &'static str> {
        let config = Config::load(selection)?;
        let client = Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .timeout(config.timeout)
            .build()
            .map_err(|_| "Cannot initialize HTTP client")?;
        Ok(Self { client, config })
    }

    pub fn identity(&self) -> (&str, &str) {
        (self.config.endpoint.as_str(), &self.config.model)
    }
    pub fn diagnostics(&self) -> crate::events::Level {
        self.config.diagnostics
    }

    async fn roundtrip(
        &self,
        mut body: Value,
        history: &[Message],
        emit: &mut dyn FnMut(&str),
    ) -> Result<(Turn, Option<u64>), Status> {
        let anthropic = self.config.protocol == Protocol::Anthropic;
        let request = self.client.post(self.config.endpoint.clone());
        let request = match self.config.protocol {
            Protocol::OpenAi => request.bearer_auth(&self.config.key),
            Protocol::Anthropic => {
                crate::anthropic::encode(&mut body, self.config.window, history)?;
                request
                    .header("x-api-key", &self.config.key)
                    .header("anthropic-version", "2023-06-01")
            }
        };
        let mut response = request.json(&body).send().await.map_err(transport_error)?;
        if !response.status().is_success() {
            return Err(Status::Http(response.status().as_u16()));
        }
        let mut stream = Stream::default();
        if anthropic {
            stream.anthropic = Some(crate::anthropic::Decoder::default());
        }
        while let Some(bytes) = response.chunk().await.map_err(transport_error)? {
            if let Some(turn) = stream.push(&bytes, emit)? {
                return Ok((turn, stream.tokens));
            }
        }
        Err(Status::ProtocolError)
    }

    /// Opt-in one-shot model summary of the older pairs. Sends no tools and
    /// accepts only a plain completed text answer; callers validate/bound it.
    pub async fn summarize(
        &self,
        pairs: &[crate::session::Pair],
    ) -> Result<(String, Option<u64>), Status> {
        let budget = crate::context::capacity(self.config.window)
            .saturating_sub(256)
            .clamp(128, crate::context::SUMMARY_INPUT_TOKENS);
        let prompt = crate::context::summary_prompt(pairs, budget).ok_or(Status::ContextFull)?;
        let mut body: Value = json!({
            "model": self.config.model,
            "messages": [{"role":"user","content":prompt}],
            "stream": true
        });
        if self.config.protocol == Protocol::OpenAi && self.config.include_usage {
            body["stream_options"] = json!({"include_usage":true});
        }
        let mut emit = |_: &str| {};
        let (turn, tokens) = self.roundtrip(body, &[], &mut emit).await?;
        match turn.stop {
            Stop::End(text) => Ok((text, tokens)),
            _ => Err(Status::ProtocolError),
        }
    }
}

impl ChatProvider for Provider {
    async fn request(
        &self,
        history: &[Message],
        registry: &Registry,
        past: crate::context::History<'_>,
        mut usage: Option<&mut crate::session::Usage>,
        emit: &mut dyn FnMut(&str),
    ) -> Result<Turn, Status> {
        let anthropic = self.config.protocol == Protocol::Anthropic;
        let mut messages = vec![];
        for msg in history {
            match msg {
                Message::User(text) => messages.push(json!({"role":"user","content":text})),
                Message::Answer(text) => messages.push(json!({"role":"assistant","content":text})),
                Message::Meta(text) => {
                    messages.push(json!({"role":"user","content":format!("[rcc-hook] {text}")}))
                }
                Message::Batch(items) | Message::AnnotatedBatch(_, items) => {
                    let calls: Vec<_> = items
                        .iter()
                        .map(|(call, _)| {
                            json!({
                                "id": call.id, "type": "function",
                                "function": {
                                    "name": call.kind().name(),
                                    "arguments": crate::tools::wire_args(call)
                                }
                            })
                        })
                        .collect();
                    let mut assistant = json!({"role":"assistant","tool_calls":calls});
                    if let Message::AnnotatedBatch(blocks, _) = msg {
                        assistant["content"] =
                            Value::String(blocks.iter().map(|(_, s)| s.as_str()).collect());
                    }
                    messages.push(assistant);
                    for (call, outcome) in items {
                        let content = match outcome {
                            Outcome::Content(text) | Outcome::Failed(text) => text.as_str(),
                            _ => "Read denied",
                        };
                        let mut result =
                            json!({"role":"tool","tool_call_id":call.id,"content":content});
                        if anthropic {
                            result["is_error"] = json!(!matches!(outcome, Outcome::Content(_)));
                        }
                        messages.push(result);
                    }
                }
            }
        }
        let mut body: Value = json!({"model":self.config.model,"messages":messages,"stream":true});
        if !anthropic && usage.is_some() && self.config.include_usage {
            body["stream_options"] = json!({"include_usage":true});
        }
        let schemas = registry.schemas();
        if !schemas.is_empty() {
            body["tools"] = Value::Array(schemas);
        }
        let stats = crate::context::fit(
            &mut body,
            past,
            self.config.window,
            registry.instructions.as_deref(),
            registry.skill_index(),
        )?;
        if stats.shortened > 0 {
            eprintln!("Context: shortened {} tool outputs", stats.shortened);
        }
        if stats.kept < past.pairs.len() && self.diagnostics() != crate::events::Level::Quiet {
            eprintln!(
                "Context: {} complete pairs, {} excerpts",
                stats.kept, stats.excerpts
            );
        }
        if let Some(counter) = usage.as_deref_mut() {
            counter.last = stats;
        }
        let (turn, tokens) = self.roundtrip(body, history, emit).await?;
        if let Some(counter) = usage {
            counter.record(tokens);
        }
        Ok(turn)
    }
}

fn transport_error(error: reqwest::Error) -> Status {
    if error.is_timeout() {
        Status::Timeout
    } else {
        Status::RequestFailed
    }
}
