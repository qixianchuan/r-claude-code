//! Hooks v0: trusted project event hooks (PreToolUse / PostToolUse / Stop / UserPromptSubmit).
//!
//! Hooks are loaded only when the user explicitly passes `--trust-hooks DIR`.
//! Commands run in `DIR` with a 5s default timeout, 32 KiB per-stream output cap and a
//! 4 MiB combined output cap.
//! Event data is passed through `RCC_HOOK_EVENT`, `RCC_HOOK_TOOL` and
//! `RCC_HOOK_PAYLOAD` (bounded JSON, legacy env vars truncated to 1024 chars) and
//! the same JSON event is written to stdin (bounded to 16 KiB). Decisions are JSON on stdout:
//! empty/`{"decision":"allow"}` allows; `{"decision":"block","reason":"..."}`
//! blocks; any non-zero exit, timeout, malformed output or truncation is
//! fail-closed for PreToolUse and Stop. PostToolUse only prints warnings.
use crate::files;
use crate::shell;
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const HOOK_TIMEOUT_MS: u64 = 5_000;
pub const MAX_HOOK_TIMEOUT_MS: u64 = 30_000;
pub const MIN_HOOK_TIMEOUT_MS: u64 = 100;
pub const MIN_TOTAL_HOOK_TIMEOUT_MS: u64 = 100;
pub const MAX_TOTAL_HOOK_TIMEOUT_MS: u64 = 300_000;
const CHAIN_BUDGET_EXCEEDED: &str = "hook chain total timeout exceeded";
const MAX_CONFIG_BYTES: u64 = 16 * 1024;
const MAX_COMMAND_BYTES: usize = 4096;
const MAX_HOOKS_PER_EVENT: usize = 16;
const MAX_TOTAL_HOOKS: usize = 32;
const MAX_PAYLOAD_CHARS: usize = 1024;
const MAX_STDIN_PAYLOAD_CHARS: usize = 3800;
const MAX_STDIN_PAYLOAD_BYTES: usize = 16 * 1024;
const TRUNCATED_SUFFIX: &str = "…[truncated]";
const MAX_REASON_CHARS: usize = 300;
const TOOL_NAMES: [&str; 9] = [
    "Read", "Glob", "Grep", "Edit", "Write", "Shell", "Subagent", "Skill", "Mcp",
];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(rename = "PreToolUse", default)]
    pre_tool_use: Vec<Entry>,
    #[serde(rename = "PostToolUse", default)]
    post_tool_use: Vec<Entry>,
    #[serde(rename = "UserPromptSubmit", default)]
    user_prompt_submit: Vec<Entry>,
    #[serde(rename = "Stop", default)]
    stop: Vec<Entry>,
    #[serde(default)]
    total_timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    #[serde(default)]
    matcher: Option<String>,
    command: String,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HookOutput {
    #[serde(default)]
    decision: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    warning: Option<String>,
    #[serde(default)]
    updated_input: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default)]
pub struct Hooks {
    root: Option<PathBuf>,
    config: Config,
    budget: ChainBudget,
}

fn validate_entries(
    entries: &[Entry],
    event: &str,
    require_tool: bool,
) -> Result<(), &'static str> {
    if entries.len() > MAX_HOOKS_PER_EVENT {
        return Err("Too many hooks for one event (max 16)");
    }
    for entry in entries {
        if entry.command.trim().is_empty()
            || entry.command.len() > MAX_COMMAND_BYTES
            || entry.command.contains('\0')
        {
            return Err("Invalid hook command");
        }
        match entry.matcher.as_deref() {
            None | Some("*") => {}
            Some(name) if require_tool && TOOL_NAMES.contains(&name) => {}
            Some(_) => return Err("Invalid hook matcher"),
        }
        if let Some(timeout_ms) = entry.timeout_ms
            && !(MIN_HOOK_TIMEOUT_MS..=MAX_HOOK_TIMEOUT_MS).contains(&timeout_ms)
        {
            return Err("Invalid hook timeout");
        }
        let _ = event;
    }
    Ok(())
}

impl Hooks {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Load and validate `DIR/.rcc/hooks.json` from an explicitly trusted directory.
    pub fn load(dir: &Path) -> Result<Self, &'static str> {
        let root = dir.canonicalize().map_err(|_| "Invalid hooks directory")?;
        if !root.is_dir() {
            return Err("Invalid hooks directory");
        }
        let state = root.join(".rcc");
        let meta = fs::symlink_metadata(&state)
            .map_err(|_| "Missing .rcc/hooks.json in trusted hooks directory")?;
        if files::linked(&meta) || !meta.is_dir() {
            return Err("Invalid .rcc directory for hooks");
        }
        let path = state.join("hooks.json");
        let meta = fs::symlink_metadata(&path)
            .map_err(|_| "Missing .rcc/hooks.json in trusted hooks directory")?;
        if files::linked(&meta) || !meta.is_file() {
            return Err("Invalid .rcc/hooks.json");
        }
        if meta.len() > MAX_CONFIG_BYTES {
            return Err(".rcc/hooks.json exceeds 16 KiB");
        }
        let file = fs::File::open(&path).map_err(|_| "Cannot read .rcc/hooks.json")?;
        let mut bytes = Vec::new();
        file.take(MAX_CONFIG_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Cannot read .rcc/hooks.json")?;
        if bytes.len() as u64 > MAX_CONFIG_BYTES {
            return Err(".rcc/hooks.json exceeds 16 KiB");
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| "Invalid UTF-8 in .rcc/hooks.json")?;
        let config: Config = serde_json::from_str(text).map_err(|_| "Invalid .rcc/hooks.json")?;
        validate_entries(&config.pre_tool_use, "PreToolUse", true)?;
        validate_entries(&config.post_tool_use, "PostToolUse", true)?;
        validate_entries(&config.user_prompt_submit, "UserPromptSubmit", false)?;
        validate_entries(&config.stop, "Stop", false)?;
        if let Some(total) = config.total_timeout_ms
            && !(MIN_TOTAL_HOOK_TIMEOUT_MS..=MAX_TOTAL_HOOK_TIMEOUT_MS).contains(&total)
        {
            return Err("Invalid hook total timeout");
        }
        if config.pre_tool_use.len()
            + config.post_tool_use.len()
            + config.stop.len()
            + config.user_prompt_submit.len()
            > MAX_TOTAL_HOOKS
        {
            return Err("Too many hooks (max 32 total)");
        }
        let budget = ChainBudget::new(config.total_timeout_ms);
        Ok(Self {
            root: Some(root),
            config,
            budget,
        })
    }

    fn matching<'a>(&'a self, entries: &'a [Entry], tool: &'a str) -> Vec<&'a Entry> {
        entries
            .iter()
            .filter(|entry| match entry.matcher.as_deref() {
                None | Some("*") => true,
                Some(name) => name == tool,
            })
            .collect()
    }

    /// Run matching PreToolUse hooks. Any block/error closes the call (and batch).
    /// An `allow` decision may carry `updated_input` (last wins) to rewrite the tool arguments.
    /// This raw form does not chain; `main` uses `pre_tool_use_chained` so each
    /// later hook sees the normalized input produced by the previous rewrite.
    #[cfg(test)]
    pub fn pre_tool_use(
        &self,
        tool: &str,
        input: &str,
        stop: &AtomicBool,
    ) -> Result<Option<serde_json::Value>, String> {
        self.pre_tool_use_with_timeout(tool, input, stop, HOOK_TIMEOUT_MS)
    }

    /// Run matching PreToolUse hooks and validate each rewrite before the next
    /// hook runs. `normalize` returns the hook-visible input for the next entry
    /// or an error that closes the whole batch.
    pub fn pre_tool_use_chained(
        &self,
        tool: &str,
        input: &str,
        stop: &AtomicBool,
        normalize: RewriteNormalizer<'_>,
    ) -> Result<Option<serde_json::Value>, String> {
        self.pre_tool_use_inner(tool, input, stop, HOOK_TIMEOUT_MS, Some(normalize))
    }

    #[cfg(test)]
    fn pre_tool_use_with_timeout(
        &self,
        tool: &str,
        input: &str,
        stop: &AtomicBool,
        timeout_ms: u64,
    ) -> Result<Option<serde_json::Value>, String> {
        self.pre_tool_use_inner(tool, input, stop, timeout_ms, None)
    }

    fn pre_tool_use_inner(
        &self,
        tool: &str,
        input: &str,
        stop: &AtomicBool,
        timeout_ms: u64,
        mut normalize: Option<RewriteNormalizer<'_>>,
    ) -> Result<Option<serde_json::Value>, String> {
        let Some(root) = &self.root else {
            return Ok(None);
        };
        let mut updated = None;
        let mut current = input.to_string();
        for entry in self.matching(&self.config.pre_tool_use, tool) {
            let (env_payload, stdin_payload) = pre_payloads(tool, &current);
            let output = run_entry(
                Invocation {
                    root,
                    entry,
                    event: "PreToolUse",
                    tool,
                    payloads: &(env_payload, stdin_payload),
                },
                timeout_ms,
                stop,
                &self.budget,
            )?;
            if output.stdout_total > output.stdout.len() as u64 {
                return Err("hook output exceeded 32 KiB".into());
            }
            if let Some(value) = decision_outcome(&output)? {
                if let Some(callback) = normalize.as_mut() {
                    current = callback(&value)?;
                }
                updated = Some(value);
            }
        }
        Ok(updated)
    }

    /// Run matching PostToolUse hooks. Failures are returned as warnings only.
    pub fn post_tool_use(&self, tool: &str, outcome: &str, stop: &AtomicBool) -> Vec<String> {
        let Some(root) = &self.root else {
            return Vec::new();
        };
        if stop.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let mut warnings = Vec::new();
        for entry in self.matching(&self.config.post_tool_use, tool) {
            let (env_payload, stdin_payload) = post_payloads(tool, outcome);
            match run_entry(
                Invocation {
                    root,
                    entry,
                    event: "PostToolUse",
                    tool,
                    payloads: &(env_payload, stdin_payload),
                },
                HOOK_TIMEOUT_MS,
                stop,
                &self.budget,
            ) {
                Err(reason) => {
                    warnings.push(format!("PostToolUse hook for {tool}: {reason}"));
                    if reason == CHAIN_BUDGET_EXCEEDED {
                        break;
                    }
                }
                Ok(output) => {
                    if output.stdout_total > output.stdout.len() as u64 {
                        warnings.push(format!(
                            "PostToolUse hook for {tool}: hook output exceeded 32 KiB"
                        ));
                        continue;
                    }
                    if output.code != Some(0) {
                        warnings.push(format!(
                            "PostToolUse hook for {tool}: {}",
                            status_reason(&output)
                        ));
                        continue;
                    }
                    let text = String::from_utf8_lossy(&output.stdout);
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<HookOutput>(trimmed) {
                        Ok(parsed) => {
                            if let Some(warning) = parsed
                                .warning
                                .or(parsed.reason)
                                .filter(|w| !w.trim().is_empty())
                            {
                                warnings.push(format!(
                                    "PostToolUse hook for {tool}: {}",
                                    clamp(warning.trim(), MAX_REASON_CHARS)
                                ));
                            }
                        }
                        Err(_) => warnings.push(format!(
                            "PostToolUse hook for {tool}: unexpected output: {}",
                            clamp(trimmed, MAX_REASON_CHARS)
                        )),
                    }
                }
            }
        }
        warnings
    }

    /// Run Stop hooks. A block returns the reason so the loop can add a meta message.
    pub fn stop(&self, answer: &str, stop: &AtomicBool) -> Result<(), String> {
        let Some(root) = &self.root else {
            return Ok(());
        };
        for entry in &self.config.stop {
            let (env_payload, stdin_payload) = stop_payloads(answer);
            let output = run_entry(
                Invocation {
                    root,
                    entry,
                    event: "Stop",
                    tool: "",
                    payloads: &(env_payload, stdin_payload),
                },
                HOOK_TIMEOUT_MS,
                stop,
                &self.budget,
            )?;
            if output.stdout_total > output.stdout.len() as u64 {
                return Err("hook output exceeded 32 KiB".into());
            }
            let _ = decision_outcome(&output)?;
        }
        Ok(())
    }

    /// Run UserPromptSubmit hooks before the prompt is sent to the model.
    /// Empty output or `{"decision":"allow"}` permits the prompt; a `block`
    /// decision, non-zero exit, timeout, malformed output or truncation fails
    /// closed and rejects the prompt without contacting the model.
    pub fn user_prompt_submit(&self, prompt: &str, stop: &AtomicBool) -> Result<(), String> {
        let Some(root) = &self.root else {
            return Ok(());
        };
        for entry in &self.config.user_prompt_submit {
            let (env_payload, stdin_payload) = prompt_payloads(prompt);
            let output = run_entry(
                Invocation {
                    root,
                    entry,
                    event: "UserPromptSubmit",
                    tool: "",
                    payloads: &(env_payload, stdin_payload),
                },
                HOOK_TIMEOUT_MS,
                stop,
                &self.budget,
            )?;
            if output.stdout_total > output.stdout.len() as u64 {
                return Err("hook output exceeded 32 KiB".into());
            }
            let _ = decision_outcome(&output)?;
        }
        Ok(())
    }
}

type RewriteNormalizer<'a> = &'a mut dyn FnMut(&serde_json::Value) -> Result<String, String>;

fn pre_payloads(tool: &str, input: &str) -> (String, String) {
    payload_pair("PreToolUse", Some(tool), "input", input)
}
fn post_payloads(tool: &str, outcome: &str) -> (String, String) {
    payload_pair("PostToolUse", Some(tool), "outcome", outcome)
}
fn stop_payloads(answer: &str) -> (String, String) {
    payload_pair("Stop", None, "answer", answer)
}
fn prompt_payloads(prompt: &str) -> (String, String) {
    payload_pair("UserPromptSubmit", None, "prompt", prompt)
}
fn payload_pair(event: &str, tool: Option<&str>, field: &str, value: &str) -> (String, String) {
    let build = |limit: usize| {
        let mut payload = serde_json::Map::new();
        payload.insert("event".into(), json!(event));
        if let Some(tool) = tool {
            payload.insert("tool".into(), json!(tool));
        }
        payload.insert(field.into(), json!(clamp(value, limit)));
        serde_json::Value::Object(payload).to_string()
    };
    let env_payload = build(MAX_PAYLOAD_CHARS);
    let stdin_payload = build(MAX_STDIN_PAYLOAD_CHARS);
    debug_assert!(stdin_payload.len() <= MAX_STDIN_PAYLOAD_BYTES);
    (env_payload, stdin_payload)
}

#[derive(Clone, Debug, Default)]
struct ChainBudget {
    /// One shared pool per Hooks instance (one user question): every
    /// PreToolUse / PostToolUse / Stop hook chain draws from it, and only
    /// actual hook runtime is deducted. `None` means unlimited.
    remaining: Option<Arc<Mutex<Duration>>>,
}
impl ChainBudget {
    fn new(total_ms: Option<u64>) -> Self {
        Self {
            remaining: total_ms.map(|ms| Arc::new(Mutex::new(Duration::from_millis(ms)))),
        }
    }
    fn timeout(&self, requested_ms: u64) -> Result<(u64, bool), String> {
        let Some(remaining) = &self.remaining else {
            return Ok((requested_ms, false));
        };
        let remaining = remaining.lock().unwrap_or_else(|error| error.into_inner());
        if remaining.is_zero() {
            return Err(CHAIN_BUDGET_EXCEEDED.into());
        }
        if *remaining < Duration::from_millis(requested_ms) {
            let capped = (remaining.as_millis().max(1) as u64).min(requested_ms);
            Ok((capped, true))
        } else {
            Ok((requested_ms, false))
        }
    }
    fn consume(&self, elapsed: Duration) {
        let Some(remaining) = &self.remaining else {
            return;
        };
        let mut remaining = remaining.lock().unwrap_or_else(|error| error.into_inner());
        *remaining = remaining.saturating_sub(elapsed);
    }
    fn check(&self) -> Result<(), String> {
        let Some(remaining) = &self.remaining else {
            return Ok(());
        };
        let remaining = remaining.lock().unwrap_or_else(|error| error.into_inner());
        if remaining.is_zero() {
            Err(CHAIN_BUDGET_EXCEEDED.into())
        } else {
            Ok(())
        }
    }
}

struct Invocation<'a> {
    root: &'a Path,
    entry: &'a Entry,
    event: &'a str,
    tool: &'a str,
    payloads: &'a (String, String),
}

fn run_entry(
    invocation: Invocation<'_>,
    timeout_ms: u64,
    stop: &AtomicBool,
    budget: &ChainBudget,
) -> Result<shell::Output, String> {
    let Invocation {
        root,
        entry,
        event,
        tool,
        payloads,
    } = invocation;
    let requested_ms = entry.timeout_ms.unwrap_or(timeout_ms);
    let (timeout_ms, capped_by_chain) = budget.timeout(requested_ms)?;
    let envs = [
        ("RCC_HOOK_EVENT", event),
        ("RCC_HOOK_TOOL", tool),
        ("RCC_HOOK_PAYLOAD", payloads.0.as_str()),
    ];
    let started = Instant::now();
    let result = shell::run_with_env_input(
        root,
        &entry.command,
        timeout_ms,
        stop,
        &envs,
        Some(&payloads.1),
    )
    .map_err(|error| match error {
        shell::Error::Timeout(ms) => format!("hook timed out after {ms} ms"),
        shell::Error::Cancelled => "hook cancelled".into(),
        shell::Error::OutputLimit => format!(
            "hook output exceeded {} MiB",
            shell::MAX_TOTAL_OUTPUT_BYTES / (1024 * 1024)
        ),
        shell::Error::Spawn
        | shell::Error::Wait
        | shell::Error::SandboxUnavailable
        | shell::Error::SandboxFailed => "hook failed to run".into(),
    });
    let elapsed = started.elapsed();
    let result = match result {
        Err(reason) if capped_by_chain && reason.starts_with("hook timed out") => {
            Err(CHAIN_BUDGET_EXCEEDED.into())
        }
        other => other,
    };
    budget.consume(elapsed);
    budget.check()?;
    result
}

/// Non-zero exit, malformed/truncated output and timeouts yield a block reason.
/// On `allow`, return an optional `updated_input` value (honored by PreToolUse only).
fn decision_outcome(output: &shell::Output) -> Result<Option<serde_json::Value>, String> {
    if output.code != Some(0) {
        return Err(status_reason(output));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    match serde_json::from_str::<HookOutput>(trimmed) {
        Ok(parsed) => match parsed.decision.as_deref() {
            Some("allow") => Ok(parsed.updated_input),
            Some("block") => Err(parsed
                .reason
                .filter(|r| !r.trim().is_empty())
                .map(|r| clamp(r.trim(), MAX_REASON_CHARS))
                .unwrap_or_else(|| "blocked by hook".into())),
            _ => Err("invalid hook output (decision must be allow or block)".into()),
        },
        Err(_) => Err("invalid hook output (expected JSON decision)".into()),
    }
}

fn status_reason(output: &shell::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = if !stderr.trim().is_empty() {
        stderr.trim()
    } else {
        stdout.trim()
    };
    match output.code {
        Some(code) if !detail.is_empty() => {
            format!("exit {code}: {}", clamp(detail, MAX_REASON_CHARS))
        }
        Some(code) => format!("exit {code}"),
        None => "terminated without exit code".into(),
    }
}

fn clamp(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().filter(|&ch| ch != '\0').collect();
    if chars.len() <= max_chars {
        return chars.into_iter().collect();
    }
    let suffix_chars = TRUNCATED_SUFFIX.chars().count();
    let keep = max_chars.saturating_sub(suffix_chars);
    let mut out: String = chars.into_iter().take(keep).collect();
    if max_chars >= suffix_chars {
        out.push_str(TRUNCATED_SUFFIX);
    } else {
        out = TRUNCATED_SUFFIX.chars().take(max_chars).collect();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::AtomicBool;

    fn script(root: &Path, name: &str, windows: &str, unix: &str) -> String {
        if cfg!(windows) {
            fs::write(root.join(format!("{name}.cmd")), windows).unwrap();
            format!("{name}.cmd")
        } else {
            fs::write(root.join(format!("{name}.sh")), unix).unwrap();
            format!("sh {name}.sh")
        }
    }

    #[test]
    fn load_rejects_missing_and_invalid_config() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Hooks::load(dir.path()).is_err());

        let missing = dir.path().join("missing");
        assert!(Hooks::load(&missing).is_err());

        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(state.join("hooks.json"), "{not json").unwrap();
        assert!(Hooks::load(dir.path()).is_err());
        fs::write(
            state.join("hooks.json"),
            r#"{"PreToolUse":[{"matcher":"Unknown","command":"x"}]}"#,
        )
        .unwrap();
        assert!(Hooks::load(dir.path()).is_err());
        fs::write(
            state.join("hooks.json"),
            r#"{"UserPromptSubmit":[{"matcher":"Read","command":"x"}]}"#,
        )
        .unwrap();
        assert!(Hooks::load(dir.path()).is_err());
        fs::write(
            state.join("hooks.json"),
            r#"{"PreToolUse":[{"matcher":"Read","command":"   "}]}"#,
        )
        .unwrap();
        assert!(Hooks::load(dir.path()).is_err());
        fs::write(
            state.join("hooks.json"),
            r#"{"PreToolUse":[{"command":"x"}],"Extra":[]}"#,
        )
        .unwrap();
        assert!(Hooks::load(dir.path()).is_err());
        for timeout in [0, 99, 30_001] {
            fs::write(
                state.join("hooks.json"),
                serde_json::to_string(&json!({
                    "PreToolUse": [{"command": "x", "timeout_ms": timeout}]
                }))
                .unwrap(),
            )
            .unwrap();
            assert_eq!(Hooks::load(dir.path()).unwrap_err(), "Invalid hook timeout");
        }
        fs::write(
            state.join("hooks.json"),
            r#"{"PreToolUse":[{"command":"x","timeout_ms":100}]}"#,
        )
        .unwrap();
        assert!(Hooks::load(dir.path()).is_ok());
    }

    #[test]
    fn event_payloads_keep_env_bounded_and_stdin_full() {
        let text = "x".repeat(2000);
        let (env, stdin) = pre_payloads("Subagent", &text);
        let env_json: serde_json::Value = serde_json::from_str(&env).unwrap();
        let stdin_json: serde_json::Value = serde_json::from_str(&stdin).unwrap();
        assert_eq!(env_json["input"].as_str().unwrap().chars().count(), 1024);
        assert!(
            env_json["input"]
                .as_str()
                .unwrap()
                .ends_with(TRUNCATED_SUFFIX)
        );
        assert_eq!(stdin_json["input"].as_str().unwrap(), text);
        assert_eq!(stdin_json["tool"], "Subagent");

        let huge = "😀".repeat(5000);
        let (_, stdin) = pre_payloads("Shell", &huge);
        assert!(stdin.len() <= MAX_STDIN_PAYLOAD_BYTES);
        let parsed: serde_json::Value = serde_json::from_str(&stdin).unwrap();
        let clipped = parsed["input"].as_str().unwrap();
        assert!(clipped.chars().count() <= 3800);
        assert!(clipped.ends_with(TRUNCATED_SUFFIX));

        let (env, stdin) = prompt_payloads("hello prompt");
        let env_json: serde_json::Value = serde_json::from_str(&env).unwrap();
        let stdin_json: serde_json::Value = serde_json::from_str(&stdin).unwrap();
        assert_eq!(
            env_json,
            serde_json::json!({"event": "UserPromptSubmit", "prompt": "hello prompt"})
        );
        assert_eq!(stdin_json, env_json);
        assert!(env_json.get("tool").is_none());
    }

    #[test]
    fn pre_blocks_allows_and_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let allow = script(
            dir.path(),
            "allow",
            "@echo off\r\nexit /b 0\r\n",
            "#!/bin/sh\nexit 0\n",
        );
        let allow_json = script(
            dir.path(),
            "allow_json",
            "@echo off\r\necho {\"decision\":\"allow\"}\r\n",
            "#!/bin/sh\nprintf '{\"decision\":\"allow\"}\\n'\n",
        );
        let block = script(
            dir.path(),
            "block",
            "@echo off\r\necho {\"decision\":\"block\",\"reason\":\"no shell\"}\r\n",
            "#!/bin/sh\nprintf '{\"decision\":\"block\",\"reason\":\"no shell\"}\\n'\n",
        );
        let invalid = script(
            dir.path(),
            "invalid",
            "@echo off\r\necho not-json\r\n",
            "#!/bin/sh\necho not-json\n",
        );
        let fail = script(
            dir.path(),
            "fail",
            "@echo off\r\necho bad >&2\r\nexit /b 1\r\n",
            "#!/bin/sh\necho bad >&2\nexit 1\n",
        );
        let tool = script(
            dir.path(),
            "tool",
            "@echo off\r\necho {\"decision\":\"block\",\"reason\":\"%RCC_HOOK_TOOL%\"}\r\n",
            "#!/bin/sh\nprintf '{\"decision\":\"block\",\"reason\":\"%s\"}\\n' \"$RCC_HOOK_TOOL\"\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "PreToolUse": [
                    {"matcher": "Read", "command": allow},
                    {"matcher": "Glob", "command": allow_json},
                    {"matcher": "Grep", "command": block},
                    {"matcher": "Edit", "command": invalid},
                    {"matcher": "Write", "command": fail},
                    {"matcher": "Shell", "command": tool}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let stop = AtomicBool::new(false);
        assert!(hooks.pre_tool_use("Read", "a.txt", &stop).is_ok());
        assert!(hooks.pre_tool_use("Glob", "*.rs", &stop).is_ok());
        assert_eq!(
            hooks.pre_tool_use("Grep", "x", &stop).unwrap_err(),
            "no shell"
        );
        assert!(
            hooks
                .pre_tool_use("Edit", "a.txt", &stop)
                .unwrap_err()
                .contains("invalid hook output")
        );
        assert!(
            hooks
                .pre_tool_use("Write", "a.txt", &stop)
                .unwrap_err()
                .contains("exit 1")
        );
        assert_eq!(
            hooks.pre_tool_use("Shell", "echo hi", &stop).unwrap_err(),
            "Shell"
        );
    }

    #[test]
    fn pre_rewrite_returns_updated_input() {
        let dir = tempfile::tempdir().unwrap();
        let rewrite = script(
            dir.path(),
            "rewrite",
            "@echo off\r\necho {\"decision\":\"allow\",\"updated_input\":{\"file_path\":\"b.txt\"}}\r\n",
            "#!/bin/sh\nprintf '{\"decision\":\"allow\",\"updated_input\":{\"file_path\":\"b.txt\"}}\\n'\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "PreToolUse": [{"matcher": "Read", "command": rewrite}]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let updated = hooks
            .pre_tool_use("Read", "a.txt", &AtomicBool::new(false))
            .unwrap();
        assert_eq!(updated, Some(json!({"file_path": "b.txt"})));
    }

    #[test]
    fn pre_chained_rewrites_feed_the_normalized_input_to_later_hooks() {
        let dir = tempfile::tempdir().unwrap();
        let rewrite = script(
            dir.path(),
            "rewrite_chain",
            "@echo off\r\necho {\"decision\":\"allow\",\"updated_input\":{\"file_path\":\"b.txt\"}}\r\n",
            "#!/bin/sh\nprintf '{\"decision\":\"allow\",\"updated_input\":{\"file_path\":\"b.txt\"}}\\n'\n",
        );
        let observe = script(
            dir.path(),
            "observe_chain",
            "@echo off\r\necho %RCC_HOOK_PAYLOAD%| findstr /C:\"b.txt\" >nul\r\nif errorlevel 1 (echo {\"decision\":\"block\",\"reason\":\"stale input\"}) else (echo {\"decision\":\"allow\"})\r\n",
            "#!/bin/sh\nprintf '%s' \"$RCC_HOOK_PAYLOAD\" | grep -q 'b.txt' && printf '{\"decision\":\"allow\"}\\n' || printf '{\"decision\":\"block\",\"reason\":\"stale input\"}\\n'\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "PreToolUse": [
                    {"matcher": "Read", "command": rewrite},
                    {"matcher": "Read", "command": observe}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let mut normalize = |value: &serde_json::Value| -> Result<String, String> {
            value["file_path"]
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| "invalid updated_input".to_string())
        };
        let stop = AtomicBool::new(false);
        let updated = hooks
            .pre_tool_use_chained("Read", "a.txt", &stop, &mut normalize)
            .unwrap();
        assert_eq!(updated, Some(json!({"file_path": "b.txt"})));
        let mut reject = |_value: &serde_json::Value| -> Result<String, String> {
            Err("invalid updated_input".to_string())
        };
        let reason = hooks
            .pre_tool_use_chained("Read", "a.txt", &stop, &mut reject)
            .unwrap_err();
        assert_eq!(reason, "invalid updated_input");
    }
    #[test]
    fn load_rejects_invalid_total_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        for total in [0, 99, 300_001] {
            fs::write(
                state.join("hooks.json"),
                serde_json::to_string(&json!({
                    "total_timeout_ms": total,
                    "PreToolUse": [{"command": "x"}]
                }))
                .unwrap(),
            )
            .unwrap();
            assert_eq!(
                Hooks::load(dir.path()).unwrap_err(),
                "Invalid hook total timeout"
            );
        }
        fs::write(
            state.join("hooks.json"),
            r#"{"total_timeout_ms":100,"PreToolUse":[{"command":"x"}]}"#,
        )
        .unwrap();
        assert!(Hooks::load(dir.path()).is_ok());
        fs::write(
            state.join("hooks.json"),
            r#"{"total_timeout_ms":300000,"PreToolUse":[{"command":"x"}]}"#,
        )
        .unwrap();
        assert!(Hooks::load(dir.path()).is_ok());
    }

    #[test]
    fn pre_total_timeout_is_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let sleep = script(
            dir.path(),
            "sleep_budget",
            "@echo off\r\nping -n 3 127.0.0.1 >nul\r\n",
            "#!/bin/sh\nsleep 3\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "total_timeout_ms": 150,
                "PreToolUse": [
                    {"matcher": "Read", "command": sleep},
                    {"matcher": "Read", "command": sleep}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let reason = hooks
            .pre_tool_use_with_timeout("Read", "a.txt", &AtomicBool::new(false), 5_000)
            .unwrap_err();
        assert_eq!(reason, "hook chain total timeout exceeded");
    }

    #[test]
    fn post_total_timeout_is_warning_only_and_stops_chain() {
        let dir = tempfile::tempdir().unwrap();
        let sleep = script(
            dir.path(),
            "post_sleep_budget",
            "@echo off\r\nping -n 3 127.0.0.1 >nul\r\n",
            "#!/bin/sh\nsleep 3\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "total_timeout_ms": 150,
                "PostToolUse": [
                    {"matcher": "Read", "command": sleep},
                    {"matcher": "Read", "command": sleep}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let warnings = hooks.post_tool_use("Read", "ok", &AtomicBool::new(false));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("hook chain total timeout exceeded"));
    }

    #[test]
    fn stop_total_timeout_is_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let sleep = script(
            dir.path(),
            "stop_sleep_budget",
            "@echo off\r\nping -n 3 127.0.0.1 >nul\r\n",
            "#!/bin/sh\nsleep 3\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "total_timeout_ms": 150,
                "Stop": [{"command": sleep}]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let reason = hooks
            .stop("final answer", &AtomicBool::new(false))
            .unwrap_err();
        assert_eq!(reason, "hook chain total timeout exceeded");
    }

    #[test]
    fn pre_output_over_total_limit_is_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("flood.txt"),
            vec![b'x'; shell::MAX_TOTAL_OUTPUT_BYTES as usize + 1],
        )
        .unwrap();
        let flood = script(dir.path(), "flood", "type flood.txt\r\n", "cat flood.txt\n");
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "PreToolUse": [{"matcher": "Read", "command": flood}]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let reason = hooks
            .pre_tool_use("Read", "a.txt", &AtomicBool::new(false))
            .unwrap_err();
        assert_eq!(reason, "hook output exceeded 4 MiB");
    }

    #[test]
    fn pre_timeout_is_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let sleep = script(
            dir.path(),
            "sleep",
            "@echo off\r\nping -n 3 127.0.0.1 >nul\r\n",
            "#!/bin/sh\nsleep 3\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "PreToolUse": [{"matcher": "Read", "command": sleep}]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let reason = hooks
            .pre_tool_use_with_timeout("Read", "a.txt", &AtomicBool::new(false), 150)
            .unwrap_err();
        assert!(reason.contains("timed out"), "{reason}");
    }

    #[test]
    fn per_hook_timeout_override_is_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let sleep = script(
            dir.path(),
            "sleep_entry",
            "@echo off\r\nping -n 3 127.0.0.1 >nul\r\n",
            "#!/bin/sh\nsleep 3\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "PreToolUse": [{"matcher": "Read", "command": sleep, "timeout_ms": 150}]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let reason = hooks
            .pre_tool_use("Read", "a.txt", &AtomicBool::new(false))
            .unwrap_err();
        assert!(reason.contains("timed out after 150 ms"), "{reason}");
    }

    #[test]
    fn post_reports_warnings_and_never_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let warn = script(
            dir.path(),
            "warn",
            "@echo off\r\necho {\"warning\":\"check it\"}\r\n",
            "#!/bin/sh\nprintf '{\"warning\":\"check it\"}\\n'\n",
        );
        let fail = script(
            dir.path(),
            "fail",
            "@echo off\r\necho oops >&2\r\nexit /b 2\r\n",
            "#!/bin/sh\necho oops >&2\nexit 2\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "PostToolUse": [
                    {"matcher": "Read", "command": warn},
                    {"matcher": "*", "command": fail}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let warnings = hooks.post_tool_use("Read", "ok", &AtomicBool::new(false));
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("check it"), "{warnings:?}");
        assert!(warnings[1].contains("exit 2"), "{warnings:?}");
    }

    #[test]
    fn stop_blocks_once_then_allows() {
        let dir = tempfile::tempdir().unwrap();
        let stop_script = script(
            dir.path(),
            "stop",
            "@echo off\r\nif exist stop.once exit /b 0\r\necho x> stop.once\r\necho {\"decision\":\"block\",\"reason\":\"keep going\"}\r\n",
            "#!/bin/sh\nif [ -f stop.once ]; then exit 0; fi\ntouch stop.once\nprintf '{\"decision\":\"block\",\"reason\":\"keep going\"}\\n'\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "Stop": [{"command": stop_script}]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let stop = AtomicBool::new(false);
        assert_eq!(hooks.stop("done", &stop).unwrap_err(), "keep going");
        assert!(hooks.stop("done", &stop).is_ok());
    }

    #[test]
    fn user_prompt_submit_blocks_and_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let allow = script(
            dir.path(),
            "prompt_allow",
            "@echo off\r\nexit /b 0\r\n",
            "#!/bin/sh\nexit 0\n",
        );
        let block = script(
            dir.path(),
            "prompt_block",
            "@echo off\r\necho {\"decision\":\"block\",\"reason\":\"no prompt\"}\r\n",
            "#!/bin/sh\nprintf '{\"decision\":\"block\",\"reason\":\"no prompt\"}\\n'\n",
        );
        let invalid = script(
            dir.path(),
            "prompt_invalid",
            "@echo off\r\necho not-json\r\n",
            "#!/bin/sh\necho not-json\n",
        );
        let fail = script(
            dir.path(),
            "prompt_fail",
            "@echo off\r\necho bad >&2\r\nexit /b 1\r\n",
            "#!/bin/sh\necho bad >&2\nexit 1\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        let stop = AtomicBool::new(false);
        for (command, expected) in [
            (allow, None),
            (block, Some("no prompt")),
            (invalid, Some("invalid hook output")),
            (fail, Some("exit 1")),
        ] {
            fs::write(
                state.join("hooks.json"),
                serde_json::to_string(&json!({
                    "UserPromptSubmit": [{"command": command}]
                }))
                .unwrap(),
            )
            .unwrap();
            let hooks = Hooks::load(dir.path()).unwrap();
            match expected {
                None => assert!(hooks.user_prompt_submit("hello", &stop).is_ok()),
                Some(part) => {
                    let reason = hooks.user_prompt_submit("hello", &stop).unwrap_err();
                    assert!(reason.contains(part), "{reason}");
                }
            }
        }
    }

    #[test]
    fn chain_budget_is_shared_but_counts_only_hook_runtime() {
        let budget = ChainBudget::new(Some(100));
        assert_eq!(budget.timeout(5_000), Ok((100, true)));
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(budget.timeout(5_000), Ok((100, true)));
        let shared = budget.clone();
        shared.consume(Duration::from_millis(60));
        assert_eq!(budget.timeout(5_000), Ok((40, true)));
        shared.consume(Duration::from_millis(40));
        assert_eq!(budget.check().unwrap_err(), CHAIN_BUDGET_EXCEEDED);
        assert_eq!(budget.timeout(5_000).unwrap_err(), CHAIN_BUDGET_EXCEEDED);

        let unlimited = ChainBudget::new(None);
        assert_eq!(unlimited.timeout(5_000), Ok((5_000, false)));
        unlimited.consume(Duration::from_secs(100));
        assert!(unlimited.check().is_ok());
    }

    #[test]
    fn total_timeout_is_shared_across_events() {
        let dir = tempfile::tempdir().unwrap();
        let sleep = script(
            dir.path(),
            "shared_sleep_budget",
            "@echo off\r\nping -n 3 127.0.0.1 >nul\r\n",
            "#!/bin/sh\nsleep 3\n",
        );
        let allow = script(
            dir.path(),
            "shared_allow",
            "@echo off\r\nexit /b 0\r\n",
            "#!/bin/sh\nexit 0\n",
        );
        let state = dir.path().join(".rcc");
        fs::create_dir(&state).unwrap();
        fs::write(
            state.join("hooks.json"),
            serde_json::to_string(&json!({
                "total_timeout_ms": 150,
                "PreToolUse": [{"matcher": "Read", "command": sleep}],
                "Stop": [{"command": allow}]
            }))
            .unwrap(),
        )
        .unwrap();
        let hooks = Hooks::load(dir.path()).unwrap();
        let stop = AtomicBool::new(false);
        let reason = hooks
            .pre_tool_use_with_timeout("Read", "a.txt", &stop, 5_000)
            .unwrap_err();
        assert_eq!(reason, CHAIN_BUDGET_EXCEEDED);
        let reason = hooks.stop("done", &stop).unwrap_err();
        assert_eq!(reason, CHAIN_BUDGET_EXCEEDED);
    }
}
