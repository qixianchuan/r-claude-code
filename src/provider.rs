use crate::config::Config;
use crate::{
    stream::Stream,
    tools::{Registry, Tool},
};
use rcc::{Message, Outcome, Status, Turn};
use reqwest::{Client, redirect::Policy};
use serde_json::{Value, json};
use std::time::Duration;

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
    pub fn from_env() -> Result<Self, &'static str> {
        let config = Config::load()?;
        let client = Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|_| "Cannot initialize HTTP client")?;
        Ok(Self { client, config })
    }

    pub fn identity(&self) -> (&str, &str) {
        (self.config.endpoint.as_str(), &self.config.model)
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
        let mut messages = vec![];
        for msg in history {
            match msg {
                Message::User(text) => messages.push(json!({"role":"user","content":text})),
                Message::Answer(text) => messages.push(json!({"role":"assistant","content":text})),
                Message::Batch(items) => {
                    let calls: Vec<_> = items
                        .iter()
                        .map(|(call, _)| {
                            json!({
                                "id": call.id, "type": "function",
                                "function": {
                                    "name": call.tool.name(),
                                    "arguments": if matches!(call.tool,rcc::Kind::Edit|rcc::Kind::Write) {call.argument.clone()}else{json!({(call.tool.field()):call.argument}).to_string()}
                                }
                            })
                        })
                        .collect();
                    messages.push(json!({"role":"assistant","tool_calls":calls}));
                    for (call, outcome) in items {
                        let content = match outcome {
                            Outcome::Content(text) | Outcome::Failed(text) => text.as_str(),
                            _ => "Read denied",
                        };
                        messages
                            .push(json!({"role":"tool","tool_call_id":call.id,"content":content}));
                    }
                }
            }
        }
        let mut body: Value = json!({"model":self.config.model,"messages":messages,"stream":true});
        if usage.is_some() && self.config.include_usage {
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
        )?;
        if stats.shortened > 0 {
            eprintln!("Context: shortened {} tool outputs", stats.shortened);
        }
        if stats.kept < past.pairs.len() {
            eprintln!(
                "Context: {} complete pairs, {} excerpts",
                stats.kept, stats.excerpts
            );
        }
        if let Some(counter) = usage.as_deref_mut() {
            counter.last = stats;
        }
        let mut response = self
            .client
            .post(self.config.endpoint.clone())
            .bearer_auth(&self.config.key)
            .json(&body)
            .send()
            .await
            .map_err(transport_error)?;
        if !response.status().is_success() {
            return Err(Status::Http(response.status().as_u16()));
        }
        let mut stream = Stream::default();
        while let Some(bytes) = response.chunk().await.map_err(transport_error)? {
            if let Some(turn) = stream.push(&bytes, emit)? {
                if let Some(counter) = usage {
                    counter.record(stream.tokens);
                }
                return Ok(turn);
            }
        }
        Err(Status::ProtocolError)
    }
}

fn transport_error(error: reqwest::Error) -> Status {
    if error.is_timeout() {
        Status::Timeout
    } else {
        Status::RequestFailed
    }
}
