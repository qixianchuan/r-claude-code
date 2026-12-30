use rcc::{Call, Status, Stop, Turn};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Chunk {
    choices: Option<Vec<Choice>>,
    error: Option<serde::de::IgnoredAny>,
    usage: Option<Usage>,
}
#[derive(Deserialize)]
struct Usage {
    total_tokens: Option<u64>,
}
#[derive(Deserialize)]
struct Choice {
    index: usize,
    delta: Delta,
    finish_reason: Option<String>,
}
#[derive(Deserialize)]
struct Delta {
    content: Option<String>,
    refusal: Option<String>,
    tool_calls: Option<Vec<Fragment>>,
}
#[derive(Deserialize)]
struct Fragment {
    index: usize,
    id: Option<String>,
    r#type: Option<String>,
    function: Option<Function>,
}
#[derive(Deserialize)]
struct Function {
    name: Option<String>,
    arguments: Option<String>,
}

#[derive(Default)]
struct Draft {
    id: Option<String>,
    name: Option<String>,
    arguments: String,
}

#[derive(Default)]
pub struct Stream {
    pub anthropic: Option<crate::anthropic::Decoder>,
    pub tokens: Option<u64>,
    bytes: usize,
    line: Vec<u8>,
    after_cr: bool,
    data: Vec<u8>,
    text: String,
    refused: bool,
    calls: BTreeMap<usize, Draft>,
    finish: Option<String>,
}

impl Stream {
    pub fn push(
        &mut self,
        bytes: &[u8],
        emit: &mut dyn FnMut(&str),
    ) -> Result<Option<Turn>, Status> {
        use Status::ProtocolError;
        for &b in bytes {
            self.bytes += 1;
            if self.bytes > 4 * 1024 * 1024 {
                return Err(ProtocolError);
            }
            let skip = self.after_cr && b == b'\n';
            self.after_cr = b == b'\r';
            if skip {
                continue;
            }
            if !matches!(b, b'\r' | b'\n') {
                self.line.push(b);
                continue;
            }
            if self.line.is_empty() {
                if self.data.is_empty() {
                    continue;
                }
                self.data.pop();
                if self.data.is_empty() {
                    continue;
                }
                if let Some(decoder) = &mut self.anthropic {
                    let result = decoder.event(&self.data, emit)?;
                    self.data.clear();
                    if result.is_some() {
                        self.tokens = decoder.tokens();
                        return Ok(result);
                    }
                    continue;
                }
                if self.data == b"[DONE]" {
                    return self.complete().map(Some);
                }
                let chunk: Chunk = serde_json::from_slice(&self.data).map_err(|_| ProtocolError)?;
                self.data.clear();
                self.merge(chunk, emit)?;
            } else {
                let line = if self.bytes == self.line.len() + 1 {
                    self.line
                        .strip_prefix(b"\xef\xbb\xbf")
                        .unwrap_or(&self.line)
                } else {
                    &self.line
                };
                if let Some(value) = line.strip_prefix(b"data:") {
                    self.data
                        .extend_from_slice(value.strip_prefix(b" ").unwrap_or(value));
                    self.data.push(b'\n');
                }
                self.line.clear();
            }
        }
        Ok(None)
    }

    fn merge(&mut self, chunk: Chunk, emit: &mut dyn FnMut(&str)) -> Result<(), Status> {
        use Status::ProtocolError;
        if chunk.error.is_some() {
            return Err(Status::StreamError);
        }
        let mut choices = chunk.choices.ok_or(ProtocolError)?;
        if let Some(total) = chunk.usage.and_then(|u| u.total_tokens) {
            self.tokens = Some(total);
        }
        let Some(choice) = choices.pop() else {
            return Ok(());
        };
        if self.finish.is_some() || !choices.is_empty() || choice.index != 0 {
            return Err(ProtocolError);
        }
        self.finish = choice.finish_reason;
        for text in choice
            .delta
            .content
            .iter()
            .chain(choice.delta.refusal.iter())
        {
            emit(text);
            self.text.push_str(text);
        }
        self.refused |= choice.delta.refusal.is_some_and(|s| !s.is_empty());
        if self.refused
            && (!self.calls.is_empty()
                || choice
                    .delta
                    .tool_calls
                    .as_ref()
                    .is_some_and(|v| !v.is_empty()))
        {
            return Err(ProtocolError);
        }
        for f in choice.delta.tool_calls.into_iter().flatten() {
            if f.index >= 16 || f.r#type.is_some_and(|t| t != "function") {
                return Err(ProtocolError);
            }
            let draft = self.calls.entry(f.index).or_default();
            if let Some(id) = f.id
                && draft.id.replace(id).is_some()
            {
                return Err(ProtocolError);
            }
            if let Some(fun) = f.function {
                if let Some(name) = fun.name
                    && draft.name.replace(name).is_some()
                {
                    return Err(ProtocolError);
                }
                if let Some(args) = fun.arguments {
                    draft.arguments.push_str(&args);
                }
            }
        }
        Ok(())
    }

    fn complete(&mut self) -> Result<Turn, Status> {
        use Status::ProtocolError;
        let stop = match self.finish.as_deref() {
            Some("stop") => Stop::End(std::mem::take(&mut self.text)),
            Some("tool_calls") if !self.text.is_empty() => {
                Stop::ToolsWithText(vec![(0, std::mem::take(&mut self.text))])
            }
            Some("tool_calls") => Stop::Tools,
            Some("length") => return Err(Status::OutputLimit),
            _ => return Err(ProtocolError),
        };
        let mut calls = Vec::new();
        for (index, draft) in std::mem::take(&mut self.calls) {
            if index != calls.len() {
                return Err(ProtocolError);
            }
            let input = crate::tools::parse(
                draft.name.as_deref().ok_or(ProtocolError)?,
                &draft.arguments,
            )
            .ok_or(ProtocolError)?;
            calls.push(Call {
                id: draft.id.ok_or(ProtocolError)?,
                input,
            });
        }
        Ok(Turn { stop, calls })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_response_ceiling() {
        let mut stream = Stream {
            bytes: 4 * 1024 * 1024 - 1,
            ..Default::default()
        };
        assert!(matches!(stream.push(b"x", &mut |_| {}), Ok(None)));
        assert!(matches!(
            stream.push(b"x", &mut |_| {}),
            Err(Status::ProtocolError)
        ));
    }
    #[test]
    fn refusal_survives_empty_frames() {
        let mut stream = Stream::default();
        for delta in [
            serde_json::json!({"refusal":"declined"}),
            serde_json::json!({}),
            serde_json::json!({"tool_calls":[{"index":0,"id":"id"}]}),
        ] {
            let wire = format!("data: {{\"choices\":[{{\"index\":0,\"delta\":{delta}}}]}}\n\n");
            let result = stream.push(wire.as_bytes(), &mut |_| {});
            if delta.get("tool_calls").is_some() {
                assert!(matches!(result, Err(Status::ProtocolError)));
            } else {
                assert!(matches!(result, Ok(None)));
            }
        }
    }
    #[test]
    fn every_split_preserves_text() {
        let wire="data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"蓝🙂\"},\"finish_reason\":\"stop\"}]}\r\n\r\ndata: [DONE]\r\n\r\n".as_bytes();
        for at in 0..=wire.len() {
            let mut stream = super::Stream::default();
            let mut seen = String::new();
            let turn = [&wire[..at], &wire[at..]]
                .into_iter()
                .find_map(|b| stream.push(b, &mut |s| seen.push_str(s)).unwrap())
                .unwrap();
            assert!(matches!(turn.stop,rcc::Stop::End(s) if s=="蓝🙂"));
            assert_eq!(seen, "蓝🙂");
        }
    }
    #[test]
    fn a06_interleaved_calls() {
        let input = r#": ping

data: {"choices":[{"index":0,"delta":{"tool_calls":[{"index":1,"id":"b","function":{"name":"Read","arguments":"{\"file_path\":\"蓝"}},{"index":0,"id":"a","function":{"name":"Read","arguments":"{\"file_path\":\"红"}}]}}]}

data: {"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"色\"}"}},{"index":1,"function":{"arguments":"色\"}"}}]},
data: "finish_reason":"tool_calls"}]}

data: [DONE]

"#;
        for separator in ["\r\n", "\n", "\r"] {
            let bytes = input.replace('\n', separator);
            for size in [1, 7, bytes.len()] {
                let mut stream = Stream::default();
                let turn = bytes
                    .as_bytes()
                    .chunks(size)
                    .find_map(|piece| {
                        stream
                            .push(piece, &mut |_| panic!("tool args leaked"))
                            .unwrap()
                    })
                    .unwrap();
                assert_eq!(
                    turn.calls,
                    vec![
                        Call {
                            id: "a".into(),
                            input: rcc::ToolInput::Read("红色".into())
                        },
                        Call {
                            id: "b".into(),
                            input: rcc::ToolInput::Read("蓝色".into())
                        }
                    ]
                );
            }
        }
    }
}
