//! MCP phase one: local, explicit and isolated from the Agent tool registry.
mod mock;
use rmcp::{
    ClientLifecycleMode, ClientServiceExt,
    model::{CallToolRequestParams, ClientConfig, ProtocolVersion, Tool},
    service::RunningService,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    io,
    io::Read,
    pin::Pin,
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, ReadBuf},
    process::Command,
};

const VERSION: &str = "2026-07-28";
pub const MAX_ARGS_BYTES: usize = 16 * 1024;
pub const MAX_RESULT_BYTES: usize = 16 * 1024;
const MAX_TOOL_SCHEMA_BYTES: usize = 16 * 1024;
/// The most an MCP server may write to stdout over one run. A `tools/list` reply can hold
/// 64 tools with a 16 KiB schema each; this leaves room for several of those. The 16 KiB
/// result budget applies only once a reply is in memory, so without this bound a server
/// could make rcc buffer any amount.
const MAX_STDOUT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 2048;
const MAX_STDERR_HEAD: usize = 1024;
const MAX_STDERR_TAIL: usize = MAX_STDERR_BYTES - MAX_STDERR_HEAD;
const MAX_STDERR_TEXT: usize = 512;
const TRUNCATED_NOTICE: &str = "\n[mcp result truncated to 16 KiB]";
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
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Server {
    name: String,
    mode: Mode,
    transport: String,
    #[serde(default)]
    delay_ms: u64,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    cwd: Option<String>,
}
impl Server {
    fn is_stdio(&self) -> bool {
        self.transport == "stdio"
    }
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
#[derive(Debug, PartialEq, Eq)]
pub enum CallFailure {
    Cancelled,
    Timeout,
    Failed(String),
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
    pub fn message(&self) -> &'static str {
        match self {
            Self::Usage => {
                "Usage: mcp [--config FILE] [status | list | schema openai|anthropic | call SERVER.TOOL TEXT]"
            }
            Self::Config => "Invalid MCP configuration",
            Self::Protocol => "MCP protocol or capability mismatch",
            Self::Timeout => "MCP request timed out",
            Self::Cancelled => "MCP cancelled",
            Self::Declined => "MCP call declined",
            Self::Tool => "MCP tool failed",
        }
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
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
fn valid_text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.contains('\0')
}

impl Config {
    fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 16384 {
            return Err(Error::Config);
        }
        let config: Self = serde_json::from_slice(bytes).map_err(|_| Error::Config)?;
        let mut names = HashSet::new();
        let mut valid_server = |s: &Server| {
            if !valid(&s.name) || !names.insert(s.name.clone()) {
                return false;
            }
            if s.args.len() > 32 {
                return false;
            }
            if s.args.iter().any(|a| a.len() > 4096 || a.contains('\0')) {
                return false;
            }
            if s.cwd
                .as_deref()
                .is_some_and(|c| !valid_text(c, 4096) || c.chars().any(char::is_control))
            {
                return false;
            }
            match s.transport.as_str() {
                "memory" => {
                    s.command.is_none()
                        && s.args.is_empty()
                        && s.cwd.is_none()
                        && s.delay_ms <= 30000
                }
                "stdio" => {
                    s.delay_ms == 0
                        && s.command.as_deref().is_some_and(|c| {
                            valid_text(c, 4096) && !c.chars().any(char::is_control)
                        })
                }
                _ => false,
            }
        };
        if !(1..=8).contains(&config.servers.len())
            || !(10..=30000).contains(&config.timeout_ms)
            || config.servers.iter().any(|s| !valid_server(s))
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
    interactive: bool,
) -> Result<T> {
    let cancel = async move {
        if interactive {
            crate::editor::cancel().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    request_cancelable(ms, future, failure, cancel).await
}

async fn request_cancelable<T, E>(
    ms: u64,
    future: impl Future<Output = std::result::Result<T, E>>,
    failure: Error,
    cancel: impl Future<Output = ()>,
) -> Result<T> {
    tokio::select! {
        biased;
        _=cancel=>Err(Error::Cancelled),
        _=tokio::signal::ctrl_c()=>Err(Error::Cancelled),
        result=tokio::time::timeout(Duration::from_millis(ms),future)=>result.map_err(|_|Error::Timeout)?.map_err(|_|failure),
    }
}

async fn list_tools<S: rmcp::Service<rmcp::RoleClient>>(
    client: &mut RunningService<rmcp::RoleClient, S>,
    server: &Server,
    timeout: u64,
    interactive: bool,
) -> Result<Vec<Tool>> {
    let version = server.mode.version();
    let info = client.peer_info().ok_or(Error::Protocol)?;
    if info.protocol_version != version || info.capabilities.tools.is_none() {
        return Err(Error::Protocol);
    }
    let mut tools = request(
        timeout,
        client.list_all_tools_with_max_pages(8),
        Error::Protocol,
        interactive,
    )
    .await?
    .items;
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    if tools.len() > 64
        || tools.windows(2).any(|w| w[0].name == w[1].name)
        || tools.iter().any(|t| {
            !valid(&t.name)
                || t.input_schema.get("type").and_then(Value::as_str) != Some("object")
                || serde_json::to_string(t.input_schema.as_ref())
                    .map(|s| s.len() > MAX_TOOL_SCHEMA_BYTES)
                    .unwrap_or(true)
        })
    {
        return Err(Error::Protocol);
    }
    Ok(tools)
}

async fn run_action<S: rmcp::Service<rmcp::RoleClient>>(
    client: &mut RunningService<rmcp::RoleClient, S>,
    server: &Server,
    timeout: u64,
    action: &Action<'_>,
    approve: &dyn Fn(&str) -> Result<()>,
) -> Result<Vec<Value>> {
    let tools = list_tools(client, server, timeout, false).await?;
    let result = match action {
        Action::Status => vec![json!(format!(
            "{}  {}  {}  ready  tools={}",
            server.name,
            server.transport,
            server.mode.version(),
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
            let preview = format!(
                "MCP {} {}.{tool} {}",
                server.transport,
                server.name,
                json!({"text":text})
            );
            approve(&preview)?;
            let params = CallToolRequestParams::new(tool.to_string()).with_arguments(
                serde_json::Map::from_iter([("text".to_string(), json!(text))]),
            );
            let outcome = request(timeout, client.call_tool(params), Error::Tool, false).await;
            if matches!(outcome, Err(Error::Timeout | Error::Cancelled)) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let result = outcome?;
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
    Ok(result)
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
            .with_protocol_version(version)
            .serve_with_lifecycle(transport, lifecycle),
        Error::Protocol,
        false,
    )
    .await?;
    let result = run_action(&mut client, server, timeout, action, approve).await;
    if result.is_ok() {
        request(timeout, client.close(), Error::Protocol, false).await?;
    }
    result
}

async fn spawn_stdio(
    server: &Server,
) -> Result<(
    tokio::process::Child,
    BoundedStdout<tokio::process::ChildStdout>,
    tokio::process::ChildStdin,
    tokio::process::ChildStderr,
)> {
    let command = server.command.as_deref().ok_or(Error::Config)?;
    let mut cmd = Command::new(command);
    cmd.args(&server.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // A stdio server is a background child: never let it allocate a console window of its own.
    #[cfg(windows)]
    cmd.creation_flags(crate::shell::CREATE_NO_WINDOW);
    if let Some(cwd) = &server.cwd {
        cmd.current_dir(cwd);
    }
    let mut child = cmd.spawn().map_err(|_| Error::Protocol)?;
    let stdin = child.stdin.take().ok_or(Error::Protocol)?;
    let stdout = child.stdout.take().ok_or(Error::Protocol)?;
    let stderr = child.stderr.take().ok_or(Error::Protocol)?;
    Ok((child, BoundedStdout::new(stdout), stdin, stderr))
}

/// A server's stdout, which fails once more than `MAX_STDOUT_BYTES` came through.
struct BoundedStdout<R> {
    inner: R,
    seen: u64,
}

impl<R> BoundedStdout<R> {
    fn new(inner: R) -> Self {
        Self { inner, seen: 0 }
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for BoundedStdout<R> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let filled = buf.filled().len();
        std::task::ready!(Pin::new(&mut this.inner).poll_read(cx, buf))?;
        this.seen += (buf.filled().len() - filled) as u64;
        if this.seen > MAX_STDOUT_BYTES {
            return Poll::Ready(Err(io::Error::other("MCP server wrote more than 4 MiB")));
        }
        Poll::Ready(Ok(()))
    }
}

#[derive(Default)]
struct StderrCapture {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    truncated: bool,
}

impl StderrCapture {
    fn push(&mut self, byte: u8) {
        if self.head.len() < MAX_STDERR_HEAD {
            self.head.push(byte);
        } else {
            if self.tail.len() == MAX_STDERR_TAIL {
                self.tail.pop_front();
                self.truncated = true;
            }
            self.tail.push_back(byte);
        }
    }

    fn bytes(&self) -> Vec<u8> {
        self.head
            .iter()
            .copied()
            .chain(self.tail.iter().copied())
            .collect()
    }
}

async fn capture_stderr(mut stderr: tokio::process::ChildStderr) -> StderrCapture {
    let mut capture = StderrCapture::default();
    let mut chunk = [0u8; 512];
    loop {
        match stderr.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                for &byte in &chunk[..n] {
                    capture.push(byte);
                }
            }
        }
    }
    capture
}

async fn collect_stderr(mut task: tokio::task::JoinHandle<StderrCapture>) -> StderrCapture {
    match tokio::time::timeout(Duration::from_millis(300), &mut task).await {
        Ok(Ok(capture)) => capture,
        _ => {
            task.abort();
            StderrCapture::default()
        }
    }
}

fn clean_stderr(bytes: &[u8]) -> String {
    let lossy = String::from_utf8_lossy(bytes);
    let mut clean = String::new();
    let mut space = false;
    for ch in lossy.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !space && !clean.is_empty() {
                clean.push(' ');
                space = true;
            }
        } else {
            clean.push(ch);
            space = false;
        }
    }
    clean.trim().to_string()
}

fn stderr_text(capture: &StderrCapture) -> String {
    if !capture.truncated {
        let clean = clean_stderr(&capture.bytes());
        let tail: String = clean
            .chars()
            .rev()
            .take(MAX_STDERR_TEXT)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        return tail.trim_start().to_string();
    }
    let head = clean_stderr(&capture.head);
    let tail = clean_stderr(&capture.tail.iter().copied().collect::<Vec<u8>>());
    let head_part: String = head.chars().take(MAX_STDERR_TEXT / 2).collect();
    let tail_part: String = tail
        .chars()
        .rev()
        .take(MAX_STDERR_TEXT - MAX_STDERR_TEXT / 2 - 3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let head_part = head_part.trim_end();
    let tail_part = tail_part.trim_start();
    if head_part.is_empty() {
        tail_part.to_string()
    } else if tail_part.is_empty() {
        head_part.to_string()
    } else {
        format!("{head_part} ... {tail_part}")
    }
}

fn report_stderr(capture: &StderrCapture) {
    let text = stderr_text(capture);
    if !text.is_empty() {
        eprintln!("MCP stderr: {text}");
    }
}

async fn finish_stdio(
    child: &mut tokio::process::Child,
    stderr: tokio::task::JoinHandle<StderrCapture>,
) -> StderrCapture {
    finish_child(child).await;
    collect_stderr(stderr).await
}

async fn kill_child(child: &mut tokio::process::Child) {
    if let Some(pid) = child.id() {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .creation_flags(crate::shell::CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let _ = pid;
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

async fn finish_child(child: &mut tokio::process::Child) {
    if tokio::time::timeout(Duration::from_millis(200), child.wait())
        .await
        .is_err()
    {
        kill_child(child).await;
    }
}

async fn perform_stdio(
    server: &Server,
    timeout: u64,
    action: &Action<'_>,
    approve: &dyn Fn(&str) -> Result<()>,
) -> Result<Vec<Value>> {
    let (mut child, stdout, stdin, stderr) = spawn_stdio(server).await?;
    let stderr = tokio::spawn(capture_stderr(stderr));
    let outcome = async {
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
                .with_protocol_version(version)
                .serve_with_lifecycle((stdout, stdin), lifecycle),
            Error::Protocol,
            false,
        )
        .await?;
        let result = run_action(&mut client, server, timeout, action, approve).await;
        if result.is_ok() {
            let _ = request(timeout, client.close(), Error::Protocol, false).await;
        }
        result
    }
    .await;
    let stderr = finish_stdio(&mut child, stderr).await;
    if matches!(
        &outcome,
        Err(Error::Protocol | Error::Timeout | Error::Cancelled)
    ) {
        report_stderr(&stderr);
    }
    outcome
}

pub fn truncate_result(text: &str) -> String {
    if text.len() <= MAX_RESULT_BYTES {
        return text.to_string();
    }
    let budget = MAX_RESULT_BYTES - TRUNCATED_NOTICE.len();
    let mut end = budget;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = String::with_capacity(end + TRUNCATED_NOTICE.len());
    out.push_str(&text[..end]);
    out.push_str(TRUNCATED_NOTICE);
    out
}

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub full_name: String,
    pub server: String,
    pub tool: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, Default)]
pub struct Bridge {
    timeout_ms: u64,
    servers: Vec<Server>,
    tools: Vec<ToolSpec>,
}

impl Bridge {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn load(path: &str) -> std::result::Result<Self, Error> {
        let config = Config::load(Some(path))?;
        if config.servers.iter().any(|s| !s.is_stdio()) {
            return Err(Error::Config);
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Error::Protocol)?;
        let mut tools = Vec::new();
        for server in &config.servers {
            let listed = runtime.block_on(list_stdio(server, config.timeout_ms))?;
            for tool in listed {
                let full_name = format!("mcp__{}__{}", server.name, tool.name);
                if full_name.len() > 128 {
                    return Err(Error::Protocol);
                }
                let description = tool
                    .description
                    .as_deref()
                    .unwrap_or_default()
                    .chars()
                    .take(1024)
                    .collect::<String>();
                let input_schema = serde_json::to_value(tool.input_schema.as_ref())
                    .map_err(|_| Error::Protocol)?;
                tools.push(ToolSpec {
                    full_name,
                    server: server.name.clone(),
                    tool: tool.name.to_string(),
                    description,
                    input_schema,
                });
            }
        }
        tools.sort_by(|a, b| a.full_name.cmp(&b.full_name));
        Ok(Self {
            timeout_ms: config.timeout_ms,
            servers: config.servers,
            tools,
        })
    }

    pub fn schemas(&self) -> Vec<Value> {
        self.tools
            .iter()
            .map(|spec| {
                json!({"type":"function","function":{
                    "name":spec.full_name,
                    "description":spec.description,
                    "parameters":spec.input_schema
                }})
            })
            .collect()
    }

    pub fn has_tool(&self, full_name: &str) -> bool {
        self.tools.iter().any(|spec| spec.full_name == full_name)
    }

    pub fn call(
        &self,
        runtime: &tokio::runtime::Runtime,
        full_name: &str,
        arguments: &str,
        live: bool,
        stop: &AtomicBool,
    ) -> std::result::Result<String, CallFailure> {
        let spec = self
            .tools
            .iter()
            .find(|spec| spec.full_name == full_name)
            .ok_or_else(|| CallFailure::Failed("MCP tool is not configured".into()))?;
        let server = self
            .servers
            .iter()
            .find(|server| server.name == spec.server)
            .ok_or_else(|| CallFailure::Failed("MCP server is not configured".into()))?;
        let parsed: Value = serde_json::from_str(arguments)
            .map_err(|_| CallFailure::Failed("Invalid MCP arguments".into()))?;
        let Value::Object(map) = parsed else {
            return Err(CallFailure::Failed("Invalid MCP arguments".into()));
        };
        let raw = if live {
            Some(
                crate::editor::Raw::enter()
                    .map_err(|_| CallFailure::Failed("MCP terminal unavailable".into()))?,
            )
        } else {
            None
        };
        let interactive = raw.is_some();
        let result = runtime.block_on(call_stdio(
            server,
            &spec.tool,
            map,
            self.timeout_ms,
            interactive,
        ));
        drop(raw);
        if matches!(result, Err(CallFailure::Cancelled)) {
            stop.store(true, Ordering::Relaxed);
        }
        result
    }
}

async fn list_stdio(server: &Server, timeout: u64) -> Result<Vec<Tool>> {
    let (mut child, stdout, stdin, stderr) = spawn_stdio(server).await?;
    let stderr = tokio::spawn(capture_stderr(stderr));
    let outcome = async {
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
                .with_protocol_version(version)
                .serve_with_lifecycle((stdout, stdin), lifecycle),
            Error::Protocol,
            false,
        )
        .await?;
        let tools = list_tools(&mut client, server, timeout, false).await?;
        let _ = request(timeout, client.close(), Error::Protocol, false).await;
        Ok(tools)
    }
    .await;
    let stderr = finish_stdio(&mut child, stderr).await;
    if matches!(
        &outcome,
        Err(Error::Protocol | Error::Timeout | Error::Cancelled)
    ) {
        report_stderr(&stderr);
    }
    outcome
}

fn map_error(error: Error) -> CallFailure {
    match error {
        Error::Cancelled => CallFailure::Cancelled,
        Error::Timeout => CallFailure::Timeout,
        other => CallFailure::Failed(other.message().to_string()),
    }
}

fn result_text(result: &rmcp::model::CallToolResult) -> String {
    let mut lines = Vec::new();
    for block in &result.content {
        if let Some(text) = block.as_text() {
            lines.push(text.text.clone());
        } else if let Ok(value) = serde_json::to_string(block) {
            lines.push(value);
        }
    }
    truncate_result(&lines.join("\n"))
}

async fn call_stdio(
    server: &Server,
    tool: &str,
    arguments: serde_json::Map<String, Value>,
    timeout: u64,
    interactive: bool,
) -> std::result::Result<String, CallFailure> {
    let (mut child, stdout, stdin, stderr) = spawn_stdio(server).await.map_err(map_error)?;
    let stderr = tokio::spawn(capture_stderr(stderr));
    let timeout_ms = timeout;
    let outcome = async {
        let version = server.mode.version();
        let lifecycle = match server.mode {
            Mode::Initialize => ClientLifecycleMode::Initialize,
            Mode::Discover => ClientLifecycleMode::Discover {
                preferred_versions: vec![version.clone()],
            },
        };
        let mut client = request(
            timeout_ms,
            ClientConfig::default()
                .with_protocol_version(version)
                .serve_with_lifecycle((stdout, stdin), lifecycle),
            Error::Protocol,
            interactive,
        )
        .await
        .map_err(map_error)?;
        let tools = list_tools(&mut client, server, timeout_ms, interactive)
            .await
            .map_err(map_error)?;
        if !tools.iter().any(|t| t.name.as_ref() == tool) {
            let _ = request(timeout_ms, client.close(), Error::Protocol, false).await;
            return Err(CallFailure::Failed("MCP tool is not configured".into()));
        }
        let params = CallToolRequestParams::new(tool.to_string()).with_arguments(arguments);
        let call = client.call_tool(params);
        let result = tokio::select! {
            biased;
            _=crate::editor::cancel(), if interactive => Err(CallFailure::Cancelled),
            _=tokio::signal::ctrl_c() => Err(CallFailure::Cancelled),
            result=tokio::time::timeout(Duration::from_millis(timeout_ms), call) => match result {
                Ok(Ok(result)) => Ok(result),
                Ok(Err(_)) => Err(CallFailure::Failed("MCP tool failed".into())),
                Err(_) => Err(CallFailure::Timeout),
            },
        };
        if matches!(result, Err(CallFailure::Cancelled | CallFailure::Timeout)) {
            // Let rmcp's cancel-on-drop notification flush before closing.
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let _ = request(timeout_ms, client.close(), Error::Protocol, false).await;
        let result = result?;
        let text = result_text(&result);
        if result.is_error == Some(true) {
            return Err(CallFailure::Failed(if text.is_empty() {
                "MCP tool failed".into()
            } else {
                text
            }));
        }
        Ok(text)
    }
    .await;
    let stderr = finish_stdio(&mut child, stderr).await;
    if matches!(
        &outcome,
        Err(CallFailure::Failed(_) | CallFailure::Timeout | CallFailure::Cancelled)
    ) {
        report_stderr(&stderr);
    }
    outcome
}

fn approve(preview: &str) -> Result<()> {
    eprintln!("{preview}");
    crate::approval::confirm(preview).map(|_| ()).map_err(|e| {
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
            if server.is_stdio() {
                perform_stdio(server, config.timeout_ms, &action, &approve).await
            } else {
                perform(
                    server,
                    mock::transport(server),
                    config.timeout_ms,
                    &action,
                    &approve,
                )
                .await
            }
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
    #[tokio::test(flavor = "current_thread")]
    async fn request_cancellation_preempts_handshake_and_list_waits() {
        let cancelled: Result<()> = request_cancelable(
            30_000,
            std::future::pending::<std::result::Result<(), ()>>(),
            Error::Protocol,
            std::future::ready(()),
        )
        .await;
        assert_eq!(cancelled, Err(Error::Cancelled));
        let ok: Result<u8> = request_cancelable(
            30_000,
            std::future::ready(Ok::<u8, ()>(7)),
            Error::Protocol,
            std::future::pending::<()>(),
        )
        .await;
        assert_eq!(ok, Ok(7));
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

    #[test]
    fn stdio_config_validation() {
        let base = json!({
            "name": "demo",
            "mode": "discover",
            "transport": "stdio",
            "command": "python",
            "args": ["server.py"]
        });
        let valid = |server: Value| {
            Config::parse(
                json!({"servers":[server],"timeout_ms":2000})
                    .to_string()
                    .as_bytes(),
            )
            .is_ok()
        };
        assert!(valid(base.clone()));
        let mut initialize = base.clone();
        initialize["mode"] = json!("initialize");
        assert!(valid(initialize));

        for bad in [
            json!({"servers":[{"name":"demo","mode":"discover","transport":"stdio"}],"timeout_ms":2000}),
            json!({"servers":[{"name":"demo","mode":"discover","transport":"stdio","command":""}],"timeout_ms":2000}),
            json!({"servers":[{"name":"demo","mode":"discover","transport":"stdio","command":"python","delay_ms":1}],"timeout_ms":2000}),
            json!({"servers":[{"name":"demo","mode":"discover","transport":"stdio","command":"python","args":["a".repeat(4097)]}],"timeout_ms":2000}),
            json!({"servers":[{"name":"demo","mode":"discover","transport":"stdio","command":"python","args":(0..33).map(|_| "x").collect::<Vec<_>>()}],"timeout_ms":2000}),
            json!({"servers":[{"name":"demo","mode":"discover","transport":"stdio","command":"python","cwd":" "}],"timeout_ms":2000}),
            json!({"servers":[{"name":"demo","mode":"discover","transport":"http"}],"timeout_ms":2000}),
        ] {
            assert!(!valid(bad.clone()), "{bad}");
        }
    }

    #[tokio::test]
    async fn stdout_is_bounded() {
        // An endless server: reading fails just past the limit, so never more than one
        // buffer beyond it is held.
        let mut reader = BoundedStdout::new(tokio::io::repeat(b'x'));
        let mut chunk = vec![0u8; 256 * 1024];
        let mut total = 0;
        let failure = loop {
            match reader.read(&mut chunk).await {
                Ok(0) => panic!("an endless server must not look like a closed stream"),
                Ok(count) => {
                    total += count as u64;
                }
                Err(error) => break error,
            }
        };
        assert_eq!(failure.to_string(), "MCP server wrote more than 4 MiB");
        // Everything up to the limit was delivered; the read that crossed it failed.
        assert!(
            MAX_STDOUT_BYTES - (chunk.len() as u64) < total && total <= MAX_STDOUT_BYTES,
            "{total}"
        );
        // Below the limit everything passes through unchanged.
        let mut small = BoundedStdout::new(&b"ok"[..]);
        let mut out = Vec::new();
        small.read_to_end(&mut out).await.unwrap();
        assert_eq!(out, b"ok");
    }

    #[test]
    fn result_truncation_is_bounded_and_utf8_safe() {
        assert_eq!(truncate_result("ok"), "ok");
        let long = "x".repeat(MAX_RESULT_BYTES + 10);
        let out = truncate_result(&long);
        assert_eq!(out.len(), MAX_RESULT_BYTES);
        assert!(out.ends_with(TRUNCATED_NOTICE));
        let long = "蓝".repeat(7000);
        let out = truncate_result(&long);
        assert!(out.len() <= MAX_RESULT_BYTES);
        assert!(out.ends_with(TRUNCATED_NOTICE));
        assert!(out.starts_with('蓝'));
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
