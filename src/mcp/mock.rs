//! Deterministic, line-delimited JSON-RPC peer for the in-memory transport.
use super::{Mode, Server, VERSION};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

pub fn transport(config: &Server) -> DuplexStream {
    let (client, server) = tokio::io::duplex(8192);
    let config = config.clone();
    tokio::spawn(async move {
        let _ = run(server, config).await;
    });
    client
}

fn definition(name: &str) -> Value {
    let description = if name == "echo" {
        "Return the supplied text"
    } else {
        "Count Unicode scalar values in text"
    };
    json!({"name":name,"description":description,"inputSchema":{
        "type":"object","properties":{"text":{"type":"string","maxLength":1024}},
        "required":["text"],"additionalProperties":false
    }})
}

struct Peer {
    config: Server,
    initialized: bool,
    ready: bool,
}
impl Peer {
    fn receive(&mut self, msg: &Value) -> Option<Value> {
        let method = msg["method"].as_str()?;
        let params = &msg["params"];
        let modern = self.config.mode == Mode::Discover;
        if msg["jsonrpc"] != "2.0" {
            return None;
        }
        if method == "notifications/initialized"
            && !modern
            && self.initialized
            && msg.get("id").is_none()
        {
            self.ready = true;
            return None;
        }
        let id = msg.get("id")?;
        let error = |code| {
            Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":"Mock request rejected"}}),
            )
        };
        if !(id.is_number() || id.is_string()) {
            return error(-32600);
        }
        let meta = &params["_meta"];
        if modern
            && (meta["io.modelcontextprotocol/protocolVersion"] != VERSION
                || !meta["io.modelcontextprotocol/clientInfo"].is_object()
                || !meta["io.modelcontextprotocol/clientCapabilities"].is_object())
        {
            return error(-32602);
        }
        let info = json!({"name":self.config.name,"version":"1.0.0"});
        let caps = json!({"tools":{}});
        let mut result = match method {
            "initialize" if !modern && !self.initialized => {
                self.initialized = true;
                json!({"protocolVersion":params["protocolVersion"],"serverInfo":info,"capabilities":caps})
            }
            "server/discover" if modern => {
                self.ready = true;
                json!({"supportedVersions":[VERSION],"capabilities":caps,"_meta":{"io.modelcontextprotocol/serverInfo":info}})
            }
            _ if !self.ready => return error(-32600),
            "tools/list" => match params.get("cursor") {
                None | Some(Value::Null) => {
                    json!({"tools":[definition("echo")],"nextCursor":"second"})
                }
                Some(c) if c == "second" => json!({"tools":[definition("count")]}),
                _ => return error(-32602),
            },
            "tools/call" => {
                let Some(text) = params["arguments"]["text"].as_str() else {
                    return error(-32602);
                };
                let output = match params["name"].as_str() {
                    Some("echo") => text.to_owned(),
                    Some("count") => text.chars().count().to_string(),
                    _ => return error(-32602),
                };
                json!({"content":[{"type":"text","text":output}],"isError":false})
            }
            _ => return error(-32601),
        };
        if modern {
            result["resultType"] = json!("complete");
            if method != "tools/call" {
                result["ttlMs"] = json!(0);
                result["cacheScope"] = json!("public");
            }
        }
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

async fn run(stream: DuplexStream, config: Server) -> std::io::Result<()> {
    let mut peer = Peer {
        config,
        initialized: false,
        ready: false,
    };
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        if line.len() > 65536 {
            break;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            break;
        };
        if let Some(response) = peer.receive(&msg) {
            if crate::events::Level::load() == Ok(crate::events::Level::Trace) {
                eprintln!(
                    "mcp.memory.request {}",
                    msg["method"].as_str().unwrap_or_default()
                );
            }
            if peer.config.delay_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(peer.config.delay_ms)).await;
            }
            writer.write_all(format!("{response}\n").as_bytes()).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_requires_notification() {
        let mut config = super::super::Config::load(None).unwrap().servers.remove(0);
        config.mode = Mode::Initialize;
        let mut peer = Peer {
            config,
            initialized: false,
            ready: false,
        };
        let list = json!({"jsonrpc":"2.0","id":"l","method":"tools/list"});
        assert!(peer.receive(&list).unwrap().get("error").is_some());
        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}});
        assert_eq!(peer.receive(&init).unwrap()["id"], 1);
        assert!(peer.receive(&list).unwrap().get("error").is_some());
        assert!(
            peer.receive(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
                .is_none()
        );
        let response = peer.receive(&list).unwrap();
        assert_eq!(response["id"], "l");
        assert_eq!(response["result"]["nextCursor"], "second");
    }
    #[test]
    fn modern_requires_metadata() {
        let config = super::super::Config::load(None).unwrap().servers.remove(0);
        let mut peer = Peer {
            config,
            initialized: false,
            ready: false,
        };
        let discover = json!({"jsonrpc":"2.0","id":0,"method":"server/discover"});
        assert_eq!(peer.receive(&discover).unwrap()["error"]["code"], -32602);
        assert!(!peer.ready);
    }
}
