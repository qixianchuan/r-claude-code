//! Anthropic Messages: map the budgeted request and consume typed SSE blocks.
use rcc::{Call, Status, Status::ProtocolError, Stop, Turn};
use serde_json::{Value, json};

pub fn encode(body: &mut Value, window: usize, history: &[rcc::Message]) -> Result<(), Status> {
    let mut batches = history.iter().filter_map(|m| match m {
        rcc::Message::Batch(_) => Some(&[][..]),
        rcc::Message::AnnotatedBatch(text, _) => Some(text.as_slice()),
        _ => None,
    });
    body["max_tokens"] = json!(window.div_ceil(8).min(4096));
    if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
        for tool in tools {
            let f = &tool["function"];
            *tool = json!({"name":f["name"],"description":f["description"],"input_schema":f["parameters"]});
        }
    }
    let mut messages: Vec<Value> = vec![];
    for mut msg in std::mem::take(body["messages"].as_array_mut().ok_or(ProtocolError)?) {
        match msg["role"].as_str() {
            Some("system") => body["system"] = msg["content"].take(),
            Some("assistant") if msg.get("tool_calls").is_some() => {
                let mut blocks = Vec::new();
                let mut text = batches.next().ok_or(ProtocolError)?.iter().peekable();
                for (i, call) in msg["tool_calls"]
                    .as_array()
                    .ok_or(ProtocolError)?
                    .iter()
                    .enumerate()
                {
                    while let Some((_, s)) = text.next_if(|(n, _)| *n == i) {
                        blocks.push(json!({"type":"text","text":s}));
                    }
                    let function = &call["function"];
                    let input: Value =
                        serde_json::from_str(function["arguments"].as_str().ok_or(ProtocolError)?)
                            .map_err(|_| ProtocolError)?;
                    blocks.push(json!({"type":"tool_use","id":call["id"],"name":function["name"],"input":input}));
                }
                for (_, s) in text {
                    blocks.push(json!({"type":"text","text":s}));
                }
                messages.push(json!({"role":"assistant","content":blocks}));
            }
            Some("tool") => {
                if messages
                    .last()
                    .is_none_or(|m| m["role"] != "user" || !m["content"].is_array())
                {
                    messages.push(json!({"role":"user","content":[]}));
                }
                let block = json!({"type":"tool_result","tool_use_id":msg["tool_call_id"],"content":msg["content"],"is_error":msg["is_error"]});
                messages
                    .last_mut()
                    .and_then(|m| m["content"].as_array_mut())
                    .ok_or(ProtocolError)?
                    .push(block);
            }
            Some("user" | "assistant") => messages.push(msg),
            _ => return Err(ProtocolError),
        }
    }
    body["messages"] = Value::Array(messages);
    Ok(())
}

enum Block {
    Text,
    Tool {
        id: String,
        name: String,
        initial: Value,
        args: String,
    },
}
#[derive(Default)]
pub struct Decoder {
    finishing: bool,
    started: bool,
    index: u64,
    block: Option<Block>,
    text: String,
    text_blocks: Vec<(usize, String)>,
    calls: Vec<Call>,
    stop: Option<String>,
    input: Option<u64>,
    output: Option<u64>,
}
fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, Status> {
    value[key].as_str().ok_or(ProtocolError)
}
impl Decoder {
    pub fn tokens(&self) -> Option<u64> {
        Some(self.input?.saturating_add(self.output?))
    }
    pub fn event(
        &mut self,
        bytes: &[u8],
        emit: &mut dyn FnMut(&str),
    ) -> Result<Option<Turn>, Status> {
        let v: Value = serde_json::from_slice(bytes).map_err(|_| ProtocolError)?;
        let ty = string(&v, "type")?;
        match ty {
            "ping" => return Ok(None),
            "error" => return Err(Status::StreamError),
            "message_start" if !self.started => {
                let m = &v["message"];
                if m["role"] != "assistant" || !m["content"].as_array().is_some_and(Vec::is_empty) {
                    return Err(ProtocolError);
                }
                self.started = true;
                self.input = m["usage"]["input_tokens"].as_u64();
                return Ok(None);
            }
            _ if !self.started => return Err(ProtocolError),
            "message_stop" if self.block.is_none() => {
                let stop = match self.stop.as_deref() {
                    Some("end_turn" | "stop_sequence") if self.calls.is_empty() => {
                        Stop::End(self.text_blocks.drain(..).map(|(_, text)| text).collect())
                    }
                    Some("tool_use") if !self.calls.is_empty() => {
                        if self.text_blocks.is_empty() {
                            Stop::Tools
                        } else {
                            Stop::ToolsWithText(std::mem::take(&mut self.text_blocks))
                        }
                    }
                    Some("max_tokens") => return Err(Status::OutputLimit),
                    _ => return Err(ProtocolError),
                };
                return Ok(Some(Turn {
                    stop,
                    calls: std::mem::take(&mut self.calls),
                }));
            }
            _ if self.stop.is_some() => return Err(ProtocolError),
            "message_delta" if self.block.is_none() => {
                self.finishing = true;
                if !v["delta"].is_object() {
                    return Err(ProtocolError);
                }
                if !v["delta"]["stop_reason"].is_null() {
                    self.stop = Some(string(&v["delta"], "stop_reason")?.into());
                }
                if let Some(n) = v["usage"]["output_tokens"].as_u64() {
                    self.output = Some(n);
                }
                return Ok(None);
            }
            _ if self.finishing || v["index"].as_u64() != Some(self.index) => {
                return Err(ProtocolError);
            }
            "content_block_start" if self.block.is_none() => {
                let b = &v["content_block"];
                self.block = Some(match string(b, "type")? {
                    "text" => {
                        let text = string(b, "text")?;
                        emit(text);
                        self.text.push_str(text);
                        Block::Text
                    }
                    "tool_use" if self.calls.len() < 16 && b["input"].is_object() => Block::Tool {
                        id: string(b, "id")?.into(),
                        name: string(b, "name")?.into(),
                        initial: b["input"].clone(),
                        args: String::new(),
                    },
                    _ => return Err(ProtocolError),
                });
            }
            "content_block_delta" => {
                let d = &v["delta"];
                match (&mut self.block, string(d, "type")?) {
                    (Some(Block::Text), "text_delta") => {
                        let s = string(d, "text")?;
                        emit(s);
                        self.text.push_str(s);
                    }
                    (Some(Block::Tool { args, initial, .. }), "input_json_delta")
                        if initial.as_object().is_some_and(serde_json::Map::is_empty) =>
                    {
                        args.push_str(string(d, "partial_json")?)
                    }
                    _ => return Err(ProtocolError),
                }
            }
            "content_block_stop" => {
                if let Block::Tool {
                    id,
                    name,
                    args,
                    initial,
                } = self.block.take().ok_or(ProtocolError)?
                {
                    let raw = if args.is_empty() {
                        initial.to_string()
                    } else {
                        args
                    };
                    let input = crate::tools::parse(&name, &raw).ok_or(ProtocolError)?;
                    self.calls.push(Call { id, input });
                } else if !self.text.is_empty() {
                    self.text_blocks
                        .push((self.calls.len(), std::mem::take(&mut self.text)));
                }
                self.index += 1;
            }
            _ => return Err(ProtocolError),
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_utf8_events() {
        let events = [
            json!({"type":"message_start","message":{"role":"assistant","content":[]}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"中🙂"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
            json!({"type":"message_stop"}),
        ];
        let wire: String = events
            .iter()
            .map(|e| format!("event: {}\r\ndata: {}\r\n\r\n", e["type"], e))
            .collect();
        for n in [1, 5, wire.len()] {
            let mut stream = crate::stream::Stream::default();
            stream.anthropic = Some(Decoder::default());
            let mut seen = String::new();
            let result = wire
                .as_bytes()
                .chunks(n)
                .find_map(|b| stream.push(b, &mut |s| seen.push_str(s)).unwrap())
                .unwrap();
            assert_eq!(seen, "中🙂");
            assert!(matches!(result.stop,Stop::End(text) if text==seen));
            assert_eq!(stream.tokens, None);
        }
    }
}
