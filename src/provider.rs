use crate::{
    stream::Stream,
    tools::{Registry, Tool},
};
use rcc::{Message, Outcome, Status, Turn};
use reqwest::{Client, Url, redirect::Policy};
use serde_json::{Value, json};
use std::{env, net::IpAddr, time::Duration};

pub struct Provider {
    client: Client,
    endpoint: Url,
    model: String,
    key: String,
}

impl Provider {
    pub fn from_env() -> Option<Self> {
        let base = match env::var("OPENAI_BASE_URL") {
            Ok(base) if !base.trim().is_empty() => base,
            Err(env::VarError::NotPresent) => "https://api.openai.com/v1".into(),
            _ => return None,
        };
        let endpoint =
            Url::parse(&format!("{}/chat/completions", base.trim_end_matches('/'))).ok()?;
        let host = endpoint.host_str()?.trim_matches(['[', ']']);
        let local = host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
        if !(endpoint.scheme() == "https" || endpoint.scheme() == "http" && local)
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
        {
            return None;
        }
        let key = env::var("OPENAI_API_KEY").ok()?;
        let model = env::var("OPENAI_MODEL").ok()?;
        if key.trim().is_empty() || model.trim().is_empty() {
            return None;
        }
        let client = Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(90))
            .build()
            .ok()?;
        Some(Self {
            client,
            endpoint,
            key,
            model,
        })
    }

    pub fn identity(&self) -> (&str, &str) {
        (self.endpoint.as_str(), &self.model)
    }

    pub async fn request(
        &self,
        history: &[Message],
        registry: &Registry,
        past: &[crate::session::Pair],
        usage: Option<&mut crate::session::Usage>,
    ) -> Result<Turn, Status> {
        let mut messages = vec![];
        for pair in past {
            messages.push(json!({"role":"user","content":pair.question}));
            messages.push(json!({"role":"assistant","content":pair.answer}));
        }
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
        let mut body: Value = json!({"model":self.model,"messages":messages,"stream":true});
        if usage.is_some() {
            body["stream_options"] = json!({"include_usage":true});
        }
        let schemas = registry.schemas();
        if !schemas.is_empty() {
            body["tools"] = Value::Array(schemas);
        }
        let mut response = self
            .client
            .post(self.endpoint.clone())
            .bearer_auth(&self.key)
            .json(&body)
            .send()
            .await
            .map_err(|_| Status::RequestFailed)?;
        if !response.status().is_success() {
            return Err(Status::RequestFailed);
        }
        let mut stream = Stream::default();
        while let Some(bytes) = response.chunk().await.map_err(|_| Status::RequestFailed)? {
            if let Some(turn) = stream.push(&bytes)? {
                if let Some(counter) = usage {
                    counter.record(stream.tokens);
                }
                return Ok(turn);
            }
        }
        Err(Status::ProtocolError)
    }
}
