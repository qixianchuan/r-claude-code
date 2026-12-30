//! MCP phase one: local, explicit and isolated from the Agent tool registry.
mod mock;
use rmcp::{
    ClientLifecycleMode, ClientServiceExt,
    model::{CallToolRequestParams, ClientConfig, ProtocolVersion, Tool},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, io::Read, time::Duration};

const VERSION: &str = "2026-07-28";
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Discover,
    Initialize,
}
impl Mode {
    fn version(self) -> ProtocolVersion {
        match self {
            Self::Discover => ProtocolVersion::V_2026_07_28,
            Self::Initialize => ProtocolVersion::V_2025_11_25,
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Server {
    name: String,
    mode: Mode,
    transport: String,
    #[serde(default)]
    delay_ms: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    servers: Vec<Server>,
    timeout_ms: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Usage,
    Config,
    Protocol,
    Timeout,
    Cancelled,
    Declined,
    Tool,
}
impl Error {
    pub fn code(&self) -> u8 {
        match self {
            Self::Usage | Self::Config | Self::Declined => 2,
            Self::Protocol => 3,
            Self::Timeout | Self::Tool => 5,
            Self::Cancelled => 130,
        }
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::Usage => {
                "Usage: mcp [--config FILE] [status | list | schema openai|anthropic | call SERVER.TOOL TEXT]"
            }
            Self::Config => "Invalid MCP configuration (memory transport only)",
            Self::Protocol => "MCP protocol or capability mismatch",
            Self::Timeout => "MCP request timed out",
            Self::Cancelled => "MCP cancelled",
            Self::Declined => "MCP call declined",
            Self::Tool => "MCP tool failed",
        };
        f.write_str(message)
    }
}
type Result<T> = std::result::Result<T, Error>;
fn valid(s: &str) -> bool {
    (1..=24).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}
impl Config {
    fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 16384 {
            return Err(Error::Config);
        }
        let config: Self = serde_json::from_slice(bytes).map_err(|_| Error::Config)?;
        let mut names = HashSet::new();
        if !(1..=8).contains(&config.servers.len())
            || !(10..=30000).contains(&config.timeout_ms)
            || config.servers.iter().any(|s| {
                s.transport != "memory"
                    || s.delay_ms > 30000
                    || !valid(&s.name)
                    || !names.insert(&s.name)
            })
        {
            return Err(Error::Config);
        }
        Ok(config)
    }
    fn load(path: Option<&str>) -> Result<Self> {
        let Some(path) = path else {
            return Self::parse(include_bytes!("../../examples/mcp-memory.json"));
        };
        let meta = std::fs::symlink_metadata(path).map_err(|_| Error::Config)?;
        if !meta.is_file() || crate::files::linked(&meta) {
            return Err(Error::Config);
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(16385).read_to_end(&mut bytes))
            .map_err(|_| Error::Config)?;
        Self::parse(&bytes)
    }
}

fn schema(server: &str, tool: &Tool, format: &str) -> Value {
    let name = format!("mcp__{server}__{}", tool.name);
    let description = tool.description.as_deref().unwrap_or_default();
    match format {
        "openai" => {
            json!({"type":"function","function":{"name":name,"description":description,"parameters":tool.input_schema.as_ref()}})
        }
        _ => {
            json!({"name":name,"description":description,"input_schema":tool.input_schema.as_ref()})
        }
    }
}
enum Action<'a> {
    Status,
    List,
    Schema(&'a str),
    Call { tool: &'a str, text: String },
}

async fn request<T, E>(
    ms: u64,
    future: impl Future<Output = std::result::Result<T, E>>,
    failure: Error,
) -> Result<T> {
    tokio::select! {
        biased;
        _=tokio::signal::ctrl_c()=>Err(Error::Cancelled),
        result=tokio::time::timeout(Duration::from_millis(ms),future)=>result.map_err(|_|Error::Timeout)?.map_err(|_|failure),
    }
}

async fn perform(
    server: &Server,
    transport: tokio::io::DuplexStream,
    timeout: u64,
    action: &Action<'_>,
    approve: &dyn Fn(&str) -> Result<()>,
) -> Result<Vec<Value>> {
    let version = server.mode.version();
    let lifecycle = match server.mode {
        Mode::Initialize => ClientLifecycleMode::Initialize,
        Mode::Discover => ClientLifecycleMode::Discover {
            preferred_versions: vec![version.clone()],
        },
    };
    let mut client = request(
        timeout,
        ClientConfig::default()
            .with_protocol_version(version.clone())
            .serve_with_lifecycle(transport, lifecycle),
        Error::Protocol,
    )
    .await?;
    let info = client.peer_info().ok_or(Error::Protocol)?;
    if info.protocol_version != version || info.capabilities.tools.is_none() {
        return Err(Error::Protocol);
    }
    let mut tools = request(
        timeout,
        client.list_all_tools_with_max_pages(8),
        Error::Protocol,
    )
    .await?
    .items;
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    if tools.len() > 64
        || tools.windows(2).any(|w| w[0].name == w[1].name)
        || tools.iter().any(|t| {
            !valid(&t.name) || t.input_schema.get("type").and_then(Value::as_str) != Some("object")
        })
    {
        return Err(Error::Protocol);
    }
    let result = match action {
        Action::Status => vec![json!(format!(
            "{}  memory  {}  ready  tools={}",
            server.name,
            version,
            tools.len()
        ))],
        Action::List => tools
            .iter()
            .map(|t| {
                json!(format!(
                    "{}.{}  {}",
                    server.name,
                    t.name,
                    t.description.as_deref().unwrap_or_default()
                ))
            })
            .collect(),
        Action::Schema(format) => tools
            .iter()
            .map(|t| schema(&server.name, t, format))
            .collect(),
        Action::Call { tool, text } => {
            if !tools.iter().any(|t| t.name.as_ref() == *tool) {
                return Err(Error::Usage);
            }
            let preview = format!("MCP memory {}.{tool} {}", server.name, json!({"text":text}));
            approve(&preview)?;
            let params = CallToolRequestParams::new(tool.to_string()).with_arguments(
                serde_json::Map::from_iter([("text".to_string(), json!(text))]),
            );
            let result = request(timeout, client.call_tool(params), Error::Tool).await?;
            if result.is_error == Some(true) {
                return Err(Error::Tool);
            }
            let mut lines = vec![];
            for block in result.content {
                let text = block.as_text().ok_or(Error::Protocol)?;
                lines.push(json!(text.text));
            }
            lines
        }
    };
    request(timeout, client.close(), Error::Protocol).await?;
    Ok(result)
}

fn approve(preview: &str) -> Result<()> {
    eprintln!("{preview}");
    crate::approval::confirm(preview).map_err(|e| {
        if e == crate::approval::CANCELLED {
            Error::Cancelled
        } else {
            Error::Declined
        }
    })
}

pub fn cli(args: &[String]) -> Result<()> {
    let (config, args) = match args {
        [flag, file, rest @ ..] if flag == "--config" => (Config::load(Some(file))?, rest),
        _ => (Config::load(None)?, args),
    };
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    let mut selected = None;
    let action = match words.as_slice() {
        [] | ["status"] => Action::Status,
        ["list"] => Action::List,
        ["schema", format @ ("openai" | "anthropic")] => Action::Schema(format),
        ["call", name, tail @ ..] => {
            let (alias, tool) = name.split_once('.').ok_or(Error::Usage)?;
            let text = tail.join(" ");
            if text.is_empty()
                || text.chars().count() > 1024
                || text.chars().any(char::is_control)
                || !config.servers.iter().any(|s| s.name == alias)
            {
                return Err(Error::Usage);
            }
            selected = Some(alias);
            Action::Call { tool, text }
        }
        _ => return Err(Error::Usage),
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Error::Protocol)?;
    let mut output = vec![];
    for server in config
        .servers
        .iter()
        .filter(|s| selected.is_none_or(|name| s.name == name))
    {
        let values = rt.block_on(async {
            perform(
                server,
                mock::transport(server),
                config.timeout_ms,
                &action,
                &approve,
            )
            .await
        })?;
        output.extend(values);
    }
    if matches!(action, Action::Schema(_)) {
        println!("{}", Value::Array(output));
    } else {
        for value in output {
            crate::print_safe(value.as_str().ok_or(Error::Protocol)?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    #[tokio::test(flavor = "current_thread")]
    async fn denial_sends_no_tool_call() {
        let config = Config::load(None).unwrap();
        let server = &config.servers[0];
        let (wire, peer) = tokio::io::duplex(8192);
        let observer = tokio::spawn(async move {
            let (r, mut w) = tokio::io::split(peer);
            let mut lines = BufReader::new(r).lines();
            let mut methods = vec![];
            while let Some(line) = lines.next_line().await.unwrap() {
                let msg: Value = serde_json::from_str(&line).unwrap();
                let method = msg["method"].as_str().unwrap();
                methods.push(method.to_owned());
                let result = match method {
                    "server/discover" => {
                        json!({"supportedVersions":[VERSION],"capabilities":{"tools":{}},"_meta":{"io.modelcontextprotocol/serverInfo":{"name":"demo","version":"1"}},"cacheScope":"public","ttlMs":0,"resultType":"complete"})
                    }
                    "tools/list" => {
                        json!({"tools":[{"name":"echo","inputSchema":{"type":"object"}}],"cacheScope":"public","ttlMs":0,"resultType":"complete"})
                    }
                    _ => break,
                };
                let response = json!({"jsonrpc":"2.0","id":msg["id"],"result":result});
                w.write_all(format!("{response}\n").as_bytes())
                    .await
                    .unwrap();
            }
            methods
        });
        let action = Action::Call {
            tool: "echo",
            text: "a".into(),
        };
        assert_eq!(
            perform(server, wire, 1000, &action, &|_| Err(Error::Declined)).await,
            Err(Error::Declined)
        );
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), observer)
                .await
                .unwrap()
                .unwrap(),
            ["server/discover", "tools/list"]
        );
    }
    #[test]
    fn name_boundaries() {
        for invalid in [
            "",
            "-s",
            "a-",
            "a.b",
            "demo__read",
            "Demo",
            "普通",
            &"a".repeat(25),
        ] {
            assert!(!valid(invalid));
        }
        assert!(valid(&"a".repeat(24)));
    }
    #[tokio::test(flavor = "current_thread")]
    async fn missing_capability_stops_before_list() {
        let mut config = Config::load(None).unwrap();
        let server = &mut config.servers[0];
        server.mode = Mode::Initialize;
        let (wire, mut peer) = tokio::io::duplex(8192);
        let observer = tokio::spawn(async move {
            let mut req = String::new();
            BufReader::new(&mut peer).read_line(&mut req).await.unwrap();
            let msg: Value = serde_json::from_str(&req).unwrap();
            let response = json!({"jsonrpc":"2.0","id":msg["id"],"result":{"protocolVersion":"2025-11-25","serverInfo":{"name":"demo","version":"1"},"capabilities":{}}});
            peer.write_all(format!("{response}\n").as_bytes())
                .await
                .unwrap();
            let mut reader = BufReader::new(peer).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                assert!(!line.contains("tools/list"));
            }
        });
        assert_eq!(
            perform(server, wire, 1000, &Action::List, &|_| panic!()).await,
            Err(Error::Protocol)
        );
        tokio::time::timeout(Duration::from_secs(2), observer)
            .await
            .unwrap()
            .unwrap();
    }
}
