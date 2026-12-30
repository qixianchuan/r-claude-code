//! Hooks v0: trusted project event hooks (PreToolUse / PostToolUse / Stop).
//!
//! Hooks are loaded only when the user explicitly passes `--trust-hooks DIR`.
//! Commands run in `DIR` with a 5s timeout and 32 KiB per-stream output cap.
//! Event data is passed through `RCC_HOOK_EVENT`, `RCC_HOOK_TOOL` and
//! `RCC_HOOK_PAYLOAD` (bounded JSON). Decisions are JSON on stdout:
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

pub const HOOK_TIMEOUT_MS: u64 = 5_000;
pub const MAX_CONFIG_BYTES: u64 = 16 * 1024;
const MAX_COMMAND_BYTES: usize = 4096;
const MAX_HOOKS_PER_EVENT: usize = 16;
const MAX_TOTAL_HOOKS: usize = 32;
const MAX_PAYLOAD_CHARS: usize = 1024;
const MAX_REASON_CHARS: usize = 300;
const TOOL_NAMES: [&str; 8] = [
    "Read", "Glob", "Grep", "Edit", "Write", "Shell", "Subagent", "Mcp",
];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(rename = "PreToolUse", default)]
    pre_tool_use: Vec<Entry>,
    #[serde(rename = "PostToolUse", default)]
    post_tool_use: Vec<Entry>,
    #[serde(rename = "Stop", default)]
    stop: Vec<Entry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    #[serde(default)]
    matcher: Option<String>,
    command: String,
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
}

#[derive(Clone, Debug, Default)]
pub struct Hooks {
    root: Option<PathBuf>,
    config: Config,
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
        validate_entries(&config.stop, "Stop", false)?;
        if config.pre_tool_use.len() + config.post_tool_use.len() + config.stop.len()
            > MAX_TOTAL_HOOKS
        {
            return Err("Too many hooks (max 32 total)");
        }
        Ok(Self {
            root: Some(root),
            config,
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
    pub fn pre_tool_use(&self, tool: &str, input: &str, stop: &AtomicBool) -> Result<(), String> {
        self.pre_tool_use_with_timeout(tool, input, stop, HOOK_TIMEOUT_MS)
    }

    fn pre_tool_use_with_timeout(
        &self,
        tool: &str,
        input: &str,
        stop: &AtomicBool,
        timeout_ms: u64,
    ) -> Result<(), String> {
        let Some(root) = &self.root else {
            return Ok(());
        };
        for entry in self.matching(&self.config.pre_tool_use, tool) {
            let payload = json!({
                "event": "PreToolUse",
                "tool": tool,
                "input": clamp(input, MAX_PAYLOAD_CHARS),
            })
            .to_string();
            let output = run_entry(root, entry, "PreToolUse", tool, &payload, timeout_ms, stop)?;
            if output.stdout_total > output.stdout.len() as u64 {
                return Err("hook output exceeded 32 KiB".into());
            }
            if let Some(reason) = decision_block(&output) {
                return Err(reason);
            }
        }
        Ok(())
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
            let payload = json!({
                "event": "PostToolUse",
                "tool": tool,
                "outcome": clamp(outcome, MAX_PAYLOAD_CHARS),
            })
            .to_string();
            match run_entry(
                root,
                entry,
                "PostToolUse",
                tool,
                &payload,
                HOOK_TIMEOUT_MS,
                stop,
            ) {
                Err(reason) => warnings.push(format!("PostToolUse hook for {tool}: {reason}")),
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
            let payload = json!({
                "event": "Stop",
                "answer": clamp(answer, MAX_PAYLOAD_CHARS),
            })
            .to_string();
            let output = run_entry(root, entry, "Stop", "", &payload, HOOK_TIMEOUT_MS, stop)?;
            if output.stdout_total > output.stdout.len() as u64 {
                return Err("hook output exceeded 32 KiB".into());
            }
            if let Some(reason) = decision_block(&output) {
                return Err(reason);
            }
        }
        Ok(())
    }
}

fn run_entry(
    root: &Path,
    entry: &Entry,
    event: &str,
    tool: &str,
    payload: &str,
    timeout_ms: u64,
    stop: &AtomicBool,
) -> Result<shell::Output, String> {
    let envs = [
        ("RCC_HOOK_EVENT", event),
        ("RCC_HOOK_TOOL", tool),
        ("RCC_HOOK_PAYLOAD", payload),
    ];
    shell::run_with_env(root, &entry.command, timeout_ms, stop, &envs).map_err(
        |error| match error {
            shell::Error::Timeout(ms) => format!("hook timed out after {ms} ms"),
            shell::Error::Cancelled => "hook cancelled".into(),
            shell::Error::Spawn | shell::Error::Wait => "hook failed to run".into(),
        },
    )
}

/// Non-zero exit, malformed/truncated output and timeouts yield a block reason.
fn decision_block(output: &shell::Output) -> Option<String> {
    if output.code != Some(0) {
        return Some(status_reason(output));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    match serde_json::from_str::<HookOutput>(trimmed) {
        Ok(parsed) => match parsed.decision.as_deref() {
            Some("allow") => None,
            Some("block") => Some(
                parsed
                    .reason
                    .filter(|r| !r.trim().is_empty())
                    .map(|r| clamp(r.trim(), MAX_REASON_CHARS))
                    .unwrap_or_else(|| "blocked by hook".into()),
            ),
            _ => Some("invalid hook output (decision must be allow or block)".into()),
        },
        Err(_) => Some("invalid hook output (expected JSON decision)".into()),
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
    let mut out = String::new();
    for (i, ch) in text.chars().enumerate() {
        if i >= max_chars {
            break;
        }
        if ch == '\0' {
            continue;
        }
        out.push(ch);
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
}
