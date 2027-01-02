use crate::{
    USAGE,
    edit::Target,
    files,
    hooks::Hooks,
    tools::{Registry, Tool},
};
use globset::GlobBuilder;
use rcc::{Call, Kind, ToolInput};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask,
    Deny,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub kind: Option<Kind>,
    pub decision: Decision,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleSource {
    Cli,
    Project,
    User,
}

impl RuleSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cli => "cli",
            Self::Project => "project",
            Self::User => "user",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TargetRule {
    kind: Kind,
    pattern: String,
    decision: Decision,
    path_mode: bool,
    source: RuleSource,
    arguments: Vec<ArgumentRule>,
}

/// One `arguments` constraint of an `Mcp` rule: an argument name and a glob
/// matched against the argument's scalar text (strings as-is, numbers and
/// booleans as their JSON text; null, arrays and objects never match).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ArgumentRule {
    name: String,
    pattern: String,
}

impl ArgumentRule {
    fn matches(&self, value: &serde_json::Value) -> bool {
        let text = match value {
            serde_json::Value::String(text) => text.clone(),
            serde_json::Value::Number(number) => number.to_string(),
            serde_json::Value::Bool(flag) => flag.to_string(),
            _ => return false,
        };
        rule_glob(&self.pattern, true).is_ok_and(|glob| glob.compile_matcher().is_match(text))
    }
}

impl TargetRule {
    fn matches(&self, target: &str) -> bool {
        GlobBuilder::new(&self.pattern)
            .literal_separator(self.path_mode)
            .backslash_escape(true)
            .build()
            .is_ok_and(|glob| glob.compile_matcher().is_match(target))
    }

    /// Whether this rule applies to a call: same kind, name glob matches the
    /// target text and every `arguments` constraint matches a scalar argument.
    fn applies(&self, call: &Call) -> bool {
        if self.kind != call.kind() || !self.matches(target_of(call)) {
            return false;
        }
        if self.arguments.is_empty() {
            return true;
        }
        let ToolInput::Mcp { arguments, .. } = &call.input else {
            return false;
        };
        let Ok(serde_json::Value::Object(map)) =
            serde_json::from_str::<serde_json::Value>(arguments)
        else {
            return false;
        };
        self.arguments
            .iter()
            .all(|rule| map.get(&rule.name).is_some_and(|value| rule.matches(value)))
    }
}

/// One target rule that matched a call, kept in policy (load) order for audit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RuleHit<'a> {
    pub(crate) decision: Decision,
    pub(crate) source: RuleSource,
    pub(crate) pattern: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    rules: Vec<Rule>,
    target_rules: Vec<TargetRule>,
}

impl Policy {
    pub fn new(rules: Vec<Rule>) -> Self {
        Self {
            rules,
            target_rules: Vec::new(),
        }
    }

    pub(crate) fn with_target_rules(mut self, target_rules: Vec<TargetRule>) -> Self {
        self.target_rules = target_rules;
        self
    }

    pub(crate) fn target_rules_for(&self, kinds: &[Kind]) -> Vec<TargetRule> {
        self.target_rules
            .iter()
            .filter(|rule| kinds.contains(&rule.kind))
            .cloned()
            .collect()
    }

    pub fn set_kind(&mut self, kind: Kind, decision: Option<Decision>) {
        self.rules.retain(|rule| rule.kind != Some(kind));
        if let Some(decision) = decision {
            self.rules.push(Rule {
                kind: Some(kind),
                decision,
            });
        }
    }

    /// Deny always wins, then Ask, then Allow; no matching rule is Deny.
    pub fn decide(&self, kind: Kind) -> Decision {
        let mut allowed = false;
        let mut asked = false;
        for rule in &self.rules {
            if rule.kind.is_some_and(|k| k != kind) {
                continue;
            }
            match rule.decision {
                Decision::Deny => return Decision::Deny,
                Decision::Ask => asked = true,
                Decision::Allow => allowed = true,
            }
        }
        if asked {
            Decision::Ask
        } else if allowed {
            Decision::Allow
        } else {
            Decision::Deny
        }
    }

    /// Base CLI capabilities are a hard floor: target rules only tune calls
    /// whose tool kind is already enabled. Matching rules combine Deny > Ask > Allow.
    pub fn decide_call(&self, call: &Call) -> Decision {
        self.explain_call(call).0
    }

    pub(crate) fn explain_call(&self, call: &Call) -> (Decision, Option<(RuleSource, &str)>) {
        let base = self.decide(call.kind());
        if base == Decision::Deny {
            return (Decision::Deny, None);
        }
        // Glob/Grep 规则匹配候选文件路径，在搜索时逐文件过滤，不按 pattern 参数裁决。
        if matches!(call.kind(), Kind::Glob | Kind::Grep) {
            return (base, None);
        }
        let mut matched: Option<(Decision, RuleSource, &str)> = None;
        for rule in &self.target_rules {
            if !rule.applies(call) {
                continue;
            }
            let better = match matched {
                None => true,
                Some((Decision::Deny, _, _)) => false,
                Some(_) if rule.decision == Decision::Deny => true,
                Some((Decision::Ask, _, _)) => false,
                Some(_) if rule.decision == Decision::Ask => true,
                Some(_) => false,
            };
            if better {
                matched = Some((rule.decision, rule.source, &rule.pattern));
            }
        }
        match matched {
            Some((decision, source, pattern)) => (decision, Some((source, pattern))),
            None => (base, None),
        }
    }

    /// Enumerate every target rule matching this call's target text, in load order.
    /// The base capability floor and denial tracking do not filter this list; Glob/Grep
    /// rules match candidate paths while searching and have no call-level matches.
    pub(crate) fn matched_rules(&self, call: &Call) -> Vec<RuleHit<'_>> {
        if matches!(call.kind(), Kind::Glob | Kind::Grep) {
            return Vec::new();
        }
        self.target_rules
            .iter()
            .filter(|rule| rule.applies(call))
            .map(|rule| RuleHit {
                decision: rule.decision,
                source: rule.source,
                pattern: &rule.pattern,
            })
            .collect()
    }

    /// 搜索类工具按实际文件路径过滤：Deny 命中即隐藏；只要存在 Allow 规则，
    /// 则只保留命中 Allow 且未命中 Deny 的路径（Allow 规则充当白名单）。
    pub(crate) fn path_allowed(&self, kind: Kind, path: &str) -> bool {
        if matches!(kind, Kind::Glob | Kind::Grep)
            && self.target_rules.iter().any(|rule| {
                rule.kind == Kind::Read && rule.decision == Decision::Deny && rule.matches(path)
            })
        {
            return false;
        }
        let mut has_allow = false;
        let mut allow_match = false;
        for rule in &self.target_rules {
            if rule.kind != kind || rule.decision == Decision::Ask {
                continue;
            }
            if rule.decision == Decision::Deny && rule.matches(path) {
                return false;
            }
            if rule.decision == Decision::Allow {
                has_allow = true;
                if rule.matches(path) {
                    allow_match = true;
                }
            }
        }
        !has_allow || allow_match
    }
}

pub(crate) fn target_of(call: &Call) -> &str {
    match &call.input {
        ToolInput::Read(s) | ToolInput::Glob(s) | ToolInput::Grep(s) => s,
        ToolInput::Edit(edit) => &edit.file_path,
        ToolInput::Write(create) => &create.file_path,
        ToolInput::Shell(shell) => &shell.command,
        ToolInput::Subagent { prompt, .. } => prompt,
        ToolInput::Skill(name) => name,
        ToolInput::Mcp { name, .. } => name,
    }
}

pub const MAX_RULES: usize = 64;
pub const MAX_RULES_BYTES: usize = 16 * 1024;
pub const MAX_RULE_PATTERN_BYTES: usize = 512;
pub const MAX_RULE_ARGUMENTS: usize = 8;
pub const MAX_RULE_ARGUMENT_NAME_BYTES: usize = 64;

#[derive(Clone, Debug, Default)]
pub struct Rules {
    target_rules: Vec<TargetRule>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesFile {
    rules: Vec<RawRule>,
}

fn rule_glob(pattern: &str, path_mode: bool) -> Result<globset::Glob, globset::Error> {
    GlobBuilder::new(pattern)
        .literal_separator(path_mode)
        .backslash_escape(true)
        .build()
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    tool: String,
    #[serde(rename = "match")]
    pattern: String,
    decision: String,
    /// `Mcp` only: argument name -> glob on the argument's scalar text.
    #[serde(default)]
    arguments: Option<std::collections::BTreeMap<String, String>>,
}

impl Rules {
    pub fn load(path: &Path) -> Result<Self, &'static str> {
        let meta = std::fs::metadata(path).map_err(|_| "Cannot read rules file")?;
        if !meta.is_file() {
            return Err("Rules file must be a regular file");
        }
        if meta.len() > MAX_RULES_BYTES as u64 {
            return Err("Rules file exceeds 16 KiB");
        }
        let text = read_limited(path, "Rules file exceeds 16 KiB", "Cannot read rules file")?;
        Self::parse_source(&text, RuleSource::Cli)
    }

    /// Load `DIR/.rcc/rules.json` from an explicitly trusted project directory.
    pub fn load_project(dir: &Path) -> Result<Self, &'static str> {
        let state = dir.join(".rcc");
        let meta = std::fs::symlink_metadata(&state)
            .map_err(|_| "Missing .rcc/rules.json in trusted rules directory")?;
        if files::linked(&meta) || !meta.is_dir() {
            return Err("Invalid .rcc directory for rules");
        }
        let path = state.join("rules.json");
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|_| "Missing .rcc/rules.json in trusted rules directory")?;
        if files::linked(&meta) || !meta.is_file() {
            return Err("Invalid .rcc/rules.json");
        }
        if meta.len() > MAX_RULES_BYTES as u64 {
            return Err(".rcc/rules.json exceeds 16 KiB");
        }
        let text = read_limited(
            &path,
            ".rcc/rules.json exceeds 16 KiB",
            "Cannot read .rcc/rules.json",
        )?;
        Self::parse_source(&text, RuleSource::Project)
    }

    /// Load the user-level `~/.rcc/rules.json` if present; missing file is not an error.
    pub fn load_user() -> Result<Self, &'static str> {
        let disabled = match std::env::var("RCC_NO_USER_RULES").as_deref() {
            Err(std::env::VarError::NotPresent) | Ok("0") => false,
            Ok("1") => true,
            _ => return Err("RCC_NO_USER_RULES must be 0 or 1"),
        };
        if disabled {
            return Ok(Self::default());
        }
        let Some(home) = user_state_home() else {
            return Ok(Self::default());
        };
        Self::load_user_from(&home)
    }

    pub fn load_user_from(home: &Path) -> Result<Self, &'static str> {
        let state = home.join(".rcc");
        let meta = match std::fs::symlink_metadata(&state) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(_) => return Err("Cannot read user rules directory"),
        };
        if files::linked(&meta) || !meta.is_dir() {
            return Err("Invalid user rules directory");
        }
        let path = state.join("rules.json");
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(_) => return Err("Cannot read user rules file"),
        };
        if files::linked(&meta) || !meta.is_file() {
            return Err("Invalid user rules file");
        }
        if meta.len() > MAX_RULES_BYTES as u64 {
            return Err("User rules file exceeds 16 KiB");
        }
        let text = read_limited(
            &path,
            "User rules file exceeds 16 KiB",
            "Cannot read user rules file",
        )?;
        Self::parse_source(&text, RuleSource::User)
    }
    /// Implicitly discover deny-only ROOT/.rcc/rules.json when a root is set;
    /// allow and ask rules require the explicit --trust-rules contract.
    pub fn load_project_auto(root: Option<&Path>) -> Result<Self, &'static str> {
        let disabled = match std::env::var("RCC_NO_PROJECT_RULES") {
            Ok(value) => match value.as_str() {
                "0" => false,
                "1" => true,
                _ => return Err("RCC_NO_PROJECT_RULES must be 0 or 1"),
            },
            Err(std::env::VarError::NotPresent) => false,
            Err(_) => return Err("RCC_NO_PROJECT_RULES must be 0 or 1"),
        };
        if disabled {
            return Ok(Self::default());
        }
        match root {
            Some(root) => Self::load_project_auto_from(root),
            None => Ok(Self::default()),
        }
    }

    fn load_project_auto_from(root: &Path) -> Result<Self, &'static str> {
        let state = root.join(".rcc");
        let meta = match std::fs::symlink_metadata(&state) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(_) => return Err("Cannot read .rcc directory for rules"),
        };
        if files::linked(&meta) || !meta.is_dir() {
            return Err("Invalid .rcc directory for rules");
        }
        let path = state.join("rules.json");
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(_) => return Err("Cannot read .rcc/rules.json"),
        };
        if files::linked(&meta) || !meta.is_file() {
            return Err("Invalid .rcc/rules.json");
        }
        if meta.len() > MAX_RULES_BYTES as u64 {
            return Err(".rcc/rules.json exceeds 16 KiB");
        }
        let text = read_limited(
            &path,
            ".rcc/rules.json exceeds 16 KiB",
            "Cannot read .rcc/rules.json",
        )?;
        let rules = Self::parse_source(&text, RuleSource::Project)?;
        if rules
            .target_rules
            .iter()
            .any(|entry| entry.decision != Decision::Deny)
        {
            return Err("Implicit .rcc/rules.json only supports deny rules");
        }
        Ok(rules)
    }

    #[cfg(test)]
    fn parse(text: &str) -> Result<Self, &'static str> {
        Self::parse_source(text, RuleSource::Cli)
    }

    fn parse_source(text: &str, source: RuleSource) -> Result<Self, &'static str> {
        if text.contains('\0') {
            return Err("Invalid rules file");
        }
        let file: RulesFile = serde_json::from_str(text).map_err(|_| "Invalid rules file")?;
        if file.rules.is_empty() || file.rules.len() > MAX_RULES {
            return Err("Rules file requires 1..64 rules");
        }
        let mut target_rules = Vec::with_capacity(file.rules.len());
        for raw in file.rules {
            let kind = match raw.tool.as_str() {
                "Read" => Kind::Read,
                "Glob" => Kind::Glob,
                "Grep" => Kind::Grep,
                "Edit" => Kind::Edit,
                "Write" => Kind::Write,
                "Shell" => Kind::Shell,
                "Subagent" => Kind::Subagent,
                "Skill" => Kind::Skill,
                "Mcp" => Kind::Mcp,
                _ => return Err("Invalid tool name in rules file"),
            };
            let decision = match raw.decision.as_str() {
                "allow" => Decision::Allow,
                "ask" => Decision::Ask,
                "deny" => Decision::Deny,
                _ => return Err("Invalid decision in rules file"),
            };
            if decision == Decision::Ask
                && !matches!(
                    kind,
                    Kind::Read
                        | Kind::Edit
                        | Kind::Write
                        | Kind::Shell
                        | Kind::Subagent
                        | Kind::Mcp
                )
            {
                return Err(
                    "Ask is only supported for Read, Edit, Write, Shell, Mcp and Subagent rules",
                );
            }
            if raw.pattern.is_empty()
                || raw.pattern.len() > MAX_RULE_PATTERN_BYTES
                || raw.pattern.contains('\0')
            {
                return Err("Invalid match pattern in rules file");
            }
            let path_mode = matches!(
                kind,
                Kind::Read | Kind::Glob | Kind::Grep | Kind::Edit | Kind::Write
            );
            rule_glob(&raw.pattern, path_mode).map_err(|_| "Invalid glob in rules file")?;
            let arguments = raw.arguments.unwrap_or_default();
            if !arguments.is_empty() && kind != Kind::Mcp {
                return Err("arguments is only supported for Mcp rules");
            }
            if arguments.len() > MAX_RULE_ARGUMENTS {
                return Err("arguments supports 1..8 constraints");
            }
            let mut constraints = Vec::with_capacity(arguments.len());
            for (name, pattern) in arguments {
                if name.is_empty()
                    || name.len() > MAX_RULE_ARGUMENT_NAME_BYTES
                    || name.contains('\0')
                {
                    return Err("Invalid argument name in rules file");
                }
                if pattern.is_empty()
                    || pattern.len() > MAX_RULE_PATTERN_BYTES
                    || pattern.contains('\0')
                {
                    return Err("Invalid match pattern in rules file");
                }
                rule_glob(&pattern, true).map_err(|_| "Invalid glob in rules file")?;
                constraints.push(ArgumentRule { name, pattern });
            }
            target_rules.push(TargetRule {
                kind,
                pattern: raw.pattern,
                decision,
                path_mode,
                source,
                arguments: constraints,
            });
        }
        Ok(Self { target_rules })
    }
}

fn user_state_home() -> Option<std::path::PathBuf> {
    let home = std::path::PathBuf::from(std::env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })?);
    home.is_absolute().then_some(home)
}

fn read_limited(
    path: &Path,
    too_large: &'static str,
    unreadable: &'static str,
) -> Result<String, &'static str> {
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|file| {
            file.take((MAX_RULES_BYTES + 1) as u64)
                .read_to_string(&mut text)
        })
        .map_err(|_| unreadable)?;
    if text.len() > MAX_RULES_BYTES {
        return Err(too_large);
    }
    Ok(text)
}

pub const DENIAL_LIMIT: u32 = 3;

fn decision_name(decision: Decision) -> &'static str {
    match decision {
        Decision::Allow => "allow",
        Decision::Ask => "ask",
        Decision::Deny => "deny",
    }
}

fn audit_sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn audit_max_bytes() -> Result<u64, &'static str> {
    const SETTING: &str = "RCC_AUDIT_ROTATE_BYTES must be 0 or 1024..=1073741824";
    match std::env::var("RCC_AUDIT_ROTATE_BYTES") {
        Ok(value) => match value.parse::<u64>() {
            Ok(bytes) if bytes == 0 || (1024..=1_073_741_824).contains(&bytes) => Ok(bytes),
            _ => Err(SETTING),
        },
        Err(std::env::VarError::NotPresent) => Ok(0),
        Err(_) => Err(SETTING),
    }
}

fn audit_generations() -> Result<usize, &'static str> {
    const SETTING: &str = "RCC_AUDIT_ROTATE_GENERATIONS must be 1..=16";
    match std::env::var("RCC_AUDIT_ROTATE_GENERATIONS") {
        Ok(value) => match value.parse::<usize>() {
            Ok(count) if (1..=16).contains(&count) => Ok(count),
            _ => Err(SETTING),
        },
        Err(std::env::VarError::NotPresent) => Ok(1),
        Err(_) => Err(SETTING),
    }
}

/// Rotate `path` through `<path>.1` .. `<path>.N`, keeping `generations` backups.
/// Every existing backup slot is checked before anything is deleted or renamed.
fn rotate_audit(path: &Path, generations: usize) -> Result<(), &'static str> {
    let backups: Vec<PathBuf> = (1..=generations)
        .map(|index| audit_sibling(path, &format!(".{index}")))
        .collect();
    for backup in &backups {
        match std::fs::symlink_metadata(backup) {
            Ok(meta) => {
                if files::linked(&meta) || !meta.is_file() {
                    return Err("Invalid rules audit backup file");
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("rotating audit file failed"),
        }
    }
    if std::fs::symlink_metadata(&backups[generations - 1]).is_ok() {
        std::fs::remove_file(&backups[generations - 1])
            .map_err(|_| "rotating audit file failed")?;
    }
    for index in (0..generations - 1).rev() {
        if std::fs::symlink_metadata(&backups[index]).is_ok() {
            std::fs::rename(&backups[index], &backups[index + 1])
                .map_err(|_| "rotating audit file failed")?;
        }
    }
    std::fs::rename(path, &backups[0]).map_err(|_| "rotating audit file failed")?;
    Ok(())
}

/// Reject unsafe audit targets and verify the file is writable before any model request.
pub fn check_audit_path(path: &Path) -> Result<(), &'static str> {
    audit_max_bytes()?;
    audit_generations()?;
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && (files::linked(&meta) || !meta.is_file())
    {
        return Err("Invalid rules audit file");
    }
    let lock = audit_sibling(path, ".lock");
    if let Ok(meta) = std::fs::symlink_metadata(&lock)
        && (files::linked(&meta) || !meta.is_file())
    {
        return Err("Invalid rules audit lock file");
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|_| "Cannot open rules audit file")?;
    Ok(())
}

fn append_audit_line(
    path: &Path,
    line: &[u8],
    write_error: &'static str,
) -> Result<(), &'static str> {
    let max_bytes = audit_max_bytes()?;
    let generations = audit_generations()?;
    let lock_path = audit_sibling(path, ".lock");
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|_| "opening audit lock failed")?;
    lock.lock().map_err(|_| "locking audit file failed")?;
    if max_bytes > 0
        && let Ok(meta) = std::fs::metadata(path)
        && meta.len() > 0
        && meta.len().saturating_add(line.len() as u64) > max_bytes
    {
        rotate_audit(path, generations)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|_| "opening audit file failed")?;
    file.write_all(line).map_err(|_| write_error)?;
    drop(file);
    drop(lock);
    Ok(())
}

fn audit_clamp(text: &str) -> String {
    let mut out: String = text.chars().take(256).collect();
    if text.chars().count() > 256 {
        out.push('…');
    }
    out
}

pub(crate) fn append_audit(
    path: &Path,
    call: &Call,
    base: Decision,
    decision: Decision,
    repeated: bool,
    matched: Option<(RuleSource, &str)>,
    hits: &[RuleHit<'_>],
) -> Result<(), &'static str> {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let (source, pattern) = if repeated {
        ("repeated_denial", None)
    } else {
        match matched {
            Some((source, pattern)) => (source.as_str(), Some(pattern)),
            None => ("base", None),
        }
    };
    let rule_matches: Vec<serde_json::Value> = hits
        .iter()
        .map(|hit| {
            serde_json::json!({
                "source": hit.source.as_str(),
                "decision": decision_name(hit.decision),
                "match": hit.pattern,
            })
        })
        .collect();
    let record = serde_json::json!({
        "time_ms": since as u64,
        "phase": "precheck",
        "tool": call.kind().name(),
        "target": audit_clamp(target_of(call)),
        "base": decision_name(base),
        "decision": decision_name(decision),
        "repeated_denial": repeated,
        "rule_source": source,
        "rule_match": pattern,
        "rule_matches": rule_matches,
    });
    let mut line = record.to_string();
    line.push('\n');
    append_audit_line(path, line.as_bytes(), "writing audit record failed")
}

pub(crate) fn append_result_audit(
    path: &Path,
    call: &Call,
    status: &str,
    approval: &str,
    message: Option<&str>,
    reason: Option<&str>,
) -> Result<(), &'static str> {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let mut record = serde_json::json!({
        "time_ms": since as u64,
        "phase": "result",
        "tool": call.kind().name(),
        "target": audit_clamp(target_of(call)),
        "status": status,
        "approval": approval,
    });
    if let Some(message) = message {
        // Why a tool failed, bounded like the target: no arguments, no result body.
        record["message"] = serde_json::json!(audit_clamp(message));
    }
    if status == "denied"
        && let Some(reason) = reason
    {
        // Why a call was denied: a closed set of causes, never free-form tool output.
        record["reason"] = serde_json::json!(reason);
    }
    let mut line = record.to_string();
    line.push('\n');
    append_audit_line(path, line.as_bytes(), "writing audit result failed")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DenialTracker {
    counts: HashMap<(Kind, String), u32>,
}

impl DenialTracker {
    pub(crate) fn key(call: &Call) -> (Kind, String) {
        let target = match &call.input {
            ToolInput::Read(s) | ToolInput::Glob(s) | ToolInput::Grep(s) => s.clone(),
            ToolInput::Edit(e) => e.file_path.clone(),
            ToolInput::Write(c) => c.file_path.clone(),
            ToolInput::Shell(s) => s.command.clone(),
            ToolInput::Subagent { prompt, .. } => prompt.clone(),
            ToolInput::Skill(name) => name.clone(),
            ToolInput::Mcp { name, arguments } => format!("{name}:{arguments}"),
        };
        (call.kind(), target)
    }

    pub fn blocked(&self, call: &Call) -> bool {
        self.counts
            .get(&Self::key(call))
            .is_some_and(|count| *count >= DENIAL_LIMIT)
    }

    pub fn record(&mut self, call: &Call) {
        let count = self.counts.entry(Self::key(call)).or_insert(0);
        *count = (*count).saturating_add(1).min(DENIAL_LIMIT);
    }

    pub fn reset(&mut self, call: &Call) {
        self.counts.remove(&Self::key(call));
    }
}

pub const MAX_RCC_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RccStatus {
    Disabled,
    Absent,
    Loaded { path: PathBuf, bytes: usize },
    Invalid(&'static str),
}

#[derive(Clone, Debug)]
pub struct RccDocument {
    pub path: PathBuf,
    pub bytes: usize,
    pub text: String,
}

enum RccLoad {
    Disabled,
    Absent,
    Loaded(RccDocument),
}

fn load_rcc(root: Option<&Path>, explicit: bool) -> Result<RccLoad, &'static str> {
    if explicit && root.is_none() {
        return Err(USAGE);
    }
    let disabled = match std::env::var("RCC_NO_RCC").as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("0") => false,
        Ok("1") => true,
        _ => return Err("RCC_NO_RCC must be 0 or 1"),
    };
    if disabled {
        return Ok(RccLoad::Disabled);
    }
    let Some(root) = root else {
        return Ok(RccLoad::Absent);
    };
    if !root.is_dir() {
        return Err(if explicit {
            "Cannot load trusted RCC.md"
        } else {
            "Invalid root directory"
        });
    }
    let path = root.join("RCC.md");
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if explicit {
                return Err("Cannot load trusted RCC.md");
            }
            return Ok(RccLoad::Absent);
        }
        Err(_) => return Err("Cannot load RCC.md"),
    };
    if files::linked(&meta) || !meta.is_file() {
        return Err("RCC.md must be a regular file");
    }
    if meta.len() > MAX_RCC_BYTES as u64 {
        return Err("RCC.md must be 1..16384 bytes of text");
    }
    let mut files = files::snapshot(root, vec!["RCC.md".into()])
        .ok_or("RCC.md must be 1..16384 bytes of UTF-8 text")?;
    let text = files
        .remove("RCC.md")
        .filter(|s| s.len() <= MAX_RCC_BYTES && !s.trim().is_empty())
        .ok_or("RCC.md must be 1..16384 bytes of text")?;
    let path = root
        .canonicalize()
        .map_err(|_| "Cannot load RCC.md")?
        .join("RCC.md");
    Ok(RccLoad::Loaded(RccDocument {
        path,
        bytes: text.len(),
        text,
    }))
}

pub fn rcc_state(options: &[String]) -> RccStatus {
    let root = options
        .windows(2)
        .find(|pair| pair[0] == "--root")
        .map(|pair| Path::new(pair[1].as_str()));
    let explicit = options.iter().any(|s| s == "--trust-rcc");
    match load_rcc(root, explicit) {
        Ok(RccLoad::Disabled) => RccStatus::Disabled,
        Ok(RccLoad::Absent) => RccStatus::Absent,
        Ok(RccLoad::Loaded(doc)) => RccStatus::Loaded {
            path: doc.path,
            bytes: doc.bytes,
        },
        Err(message) => RccStatus::Invalid(message),
    }
}

pub fn registry(
    options: &[String],
    cancelled: &dyn Fn() -> bool,
) -> Result<Registry, &'static str> {
    let mut root = None;
    let mut trust = false;
    let mut editable = None;
    let mut hooks_dir = None;
    let mut mcp_config = None;
    let mut skills_dir: Option<PathBuf> = None;
    let mut skill_discovery = true;
    let mut rules_dir = None;
    let mut rules_path = None;
    let mut audit_path: Option<PathBuf> = None;
    let mut names = Vec::new();
    let (mut project, mut trace, mut shell, mut subagent, mut sandbox) =
        (false, false, false, false, false);
    let mut args = options.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--root" if root.is_none() => root = Some(Path::new(args.next().ok_or(USAGE)?)),
            "--allow-read" => names.push(args.next().ok_or(USAGE)?.clone()),
            "--allow-edit" if editable.is_none() => editable = Some(args.next().ok_or(USAGE)?),
            "--share-project" if !project => project = true,
            "--allow-shell" if !shell => shell = true,
            "--sandbox" if !sandbox => sandbox = true,
            "--allow-subagent" if !subagent => subagent = true,
            "--trace-tools" => trace = true,
            "--trust-rcc" if !trust => trust = true,
            "--trust-hooks" if hooks_dir.is_none() => {
                hooks_dir = Some(Path::new(args.next().ok_or(USAGE)?))
            }
            "--trust-skills" if skills_dir.is_none() => {
                skills_dir = Some(PathBuf::from(args.next().ok_or(USAGE)?))
            }
            "--no-skill-discovery" if skill_discovery => skill_discovery = false,
            "--mcp-config" if mcp_config.is_none() => mcp_config = Some(args.next().ok_or(USAGE)?),
            "--rules" if rules_path.is_none() => {
                rules_path = Some(Path::new(args.next().ok_or(USAGE)?))
            }
            "--trust-rules" if rules_dir.is_none() => rules_dir = Some(args.next().ok_or(USAGE)?),
            "--rules-audit" if audit_path.is_none() => {
                audit_path = Some(PathBuf::from(args.next().ok_or(USAGE)?))
            }
            _ => return Err(USAGE),
        }
    }
    if shell && (project || editable.is_some() || !names.is_empty()) {
        return Err("--allow-shell cannot be combined with file access flags");
    }
    if sandbox && !shell {
        return Err("--sandbox requires --allow-shell");
    }
    if sandbox && !crate::sandbox::Sandbox::supported() {
        return Err("Shell sandbox is not supported on this platform");
    }
    if subagent && (shell || editable.is_some()) {
        return Err("--allow-subagent cannot be combined with --allow-edit or --allow-shell");
    }
    if subagent && !project && names.is_empty() {
        return Err("--allow-subagent requires --share-project or --allow-read");
    }
    let skills = if skill_discovery && editable.is_none() && !shell {
        Some(crate::skills::Catalog::load(skills_dir.as_deref())?)
    } else {
        None
    };
    let shell_root = if shell {
        let dir = root.ok_or(USAGE)?.canonicalize().map_err(|_| USAGE)?;
        if !dir.is_dir() {
            return Err(USAGE);
        }
        Some(dir)
    } else {
        None
    };
    let instructions = match load_rcc(root, trust)? {
        RccLoad::Loaded(doc) => Some(doc.text),
        RccLoad::Disabled | RccLoad::Absent => None,
    };
    let mut target = None;
    let has_names = !names.is_empty();
    let files = match (root, project, editable, !has_names) {
        (Some(dir), false, Some(name), true) => {
            let t = Target::new(dir, name)?;
            let mut files = files::Files::new();
            if let Some(text) = t.read()? {
                files.insert(t.name.clone(), text);
            }
            target = Some(t);
            files
        }
        (Some(dir), true, None, true) => files::project_until(dir, cancelled)?,
        (Some(dir), false, None, false) => {
            files::snapshot(dir, names).ok_or("Read authorization rejected")?
        }
        (None, false, None, true) => files::Files::new(),
        (Some(_), false, None, true) => files::Files::new(),
        _ => return Err(USAGE),
    };
    let hooks = match hooks_dir {
        Some(dir) => Hooks::load(dir)?,
        None => Hooks::empty(),
    };
    let mcp = match mcp_config {
        Some(path) => crate::mcp::Bridge::load(path).map_err(|e| e.message())?,
        None => crate::mcp::Bridge::empty(),
    };
    let mut rule_file = Rules::load_user()?;
    if let Some(path) = rules_path {
        let cli = Rules::load(path)?;
        rule_file.target_rules.extend(cli.target_rules);
    }
    if rules_dir.is_none() {
        rule_file
            .target_rules
            .extend(Rules::load_project_auto(root)?.target_rules);
    }
    if let Some(dir) = rules_dir {
        let project = Rules::load_project(Path::new(dir))?;
        rule_file.target_rules.extend(project.target_rules);
    }
    if let Some(path) = &audit_path {
        check_audit_path(path)?;
    }
    let mut rules = Vec::new();
    if project {
        for kind in [Kind::Read, Kind::Glob, Kind::Grep] {
            rules.push(Rule {
                kind: Some(kind),
                decision: Decision::Allow,
            });
        }
    }
    if has_names {
        rules.push(Rule {
            kind: Some(Kind::Read),
            decision: Decision::Allow,
        });
    }
    if let Some(t) = &target {
        if files.contains_key(&t.name) {
            rules.push(Rule {
                kind: Some(Kind::Read),
                decision: Decision::Allow,
            });
            rules.push(Rule {
                kind: Some(Kind::Edit),
                decision: Decision::Ask,
            });
        } else {
            rules.push(Rule {
                kind: Some(Kind::Write),
                decision: Decision::Ask,
            });
        }
    }
    if shell_root.is_some() {
        rules.push(Rule {
            kind: Some(Kind::Shell),
            decision: Decision::Ask,
        });
    }
    if subagent {
        rules.push(Rule {
            kind: Some(Kind::Subagent),
            decision: Decision::Allow,
        });
    }
    if mcp_config.is_some() {
        rules.push(Rule {
            kind: Some(Kind::Mcp),
            decision: Decision::Ask,
        });
    }
    if skills.is_some() {
        rules.push(Rule {
            kind: Some(Kind::Skill),
            decision: Decision::Allow,
        });
    }
    Ok(Registry {
        instructions,
        files,
        project,
        trace,
        target,
        shell: shell_root,
        sandbox,
        guard: Default::default(),
        hooks,
        mcp,
        skills,
        audit: audit_path,
        read_first: false,
        policy: Policy::new(rules).with_target_rules(rule_file.target_rules),
        denials: DenialTracker::default(),
        pending_approval: Default::default(),
        remembered_approvals: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(kind: Option<Kind>, decision: Decision) -> Rule {
        Rule { kind, decision }
    }

    #[test]
    fn policy_uses_deny_over_ask_over_allow_and_defaults_to_deny() {
        let allow = rule(Some(Kind::Read), Decision::Allow);
        let ask = rule(Some(Kind::Read), Decision::Ask);
        let deny = rule(Some(Kind::Read), Decision::Deny);
        assert_eq!(Policy::default().decide(Kind::Read), Decision::Deny);
        assert_eq!(Policy::new(vec![allow]).decide(Kind::Read), Decision::Allow);
        assert_eq!(Policy::new(vec![allow]).decide(Kind::Grep), Decision::Deny);
        assert_eq!(
            Policy::new(vec![allow, ask]).decide(Kind::Read),
            Decision::Ask
        );
        assert_eq!(
            Policy::new(vec![allow, deny]).decide(Kind::Read),
            Decision::Deny
        );
        assert_eq!(
            Policy::new(vec![ask, deny]).decide(Kind::Read),
            Decision::Deny
        );
        assert_eq!(
            Policy::new(vec![rule(None, Decision::Ask), allow]).decide(Kind::Read),
            Decision::Ask
        );
        assert_eq!(
            Policy::new(vec![rule(None, Decision::Deny), allow]).decide(Kind::Read),
            Decision::Deny
        );
    }

    #[test]
    fn cli_flags_translate_to_allow_ask_and_deny() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let root = dir.to_str().unwrap().to_string();
        let flags = |parts: &[&str]| -> Vec<String> {
            parts
                .iter()
                .map(|s| {
                    if *s == "ROOT" {
                        root.clone()
                    } else {
                        s.to_string()
                    }
                })
                .collect()
        };

        let reg = registry(&[], &|| false).unwrap();
        for kind in [
            Kind::Read,
            Kind::Glob,
            Kind::Grep,
            Kind::Edit,
            Kind::Write,
            Kind::Shell,
        ] {
            assert_eq!(reg.decision(kind), Decision::Deny);
        }

        let reg = registry(
            &flags(&["--root", "ROOT", "--allow-read", "a.txt"]),
            &|| false,
        )
        .unwrap();
        assert_eq!(reg.decision(Kind::Read), Decision::Allow);
        for kind in [Kind::Glob, Kind::Grep, Kind::Edit, Kind::Write, Kind::Shell] {
            assert_eq!(reg.decision(kind), Decision::Deny);
        }

        let reg = registry(&flags(&["--root", "ROOT", "--share-project"]), &|| false).unwrap();
        for kind in [Kind::Read, Kind::Glob, Kind::Grep] {
            assert_eq!(reg.decision(kind), Decision::Allow);
        }
        for kind in [Kind::Edit, Kind::Write, Kind::Shell] {
            assert_eq!(reg.decision(kind), Decision::Deny);
        }

        let reg = registry(
            &flags(&["--root", "ROOT", "--allow-edit", "a.txt"]),
            &|| false,
        )
        .unwrap();
        assert_eq!(reg.decision(Kind::Read), Decision::Allow);
        assert_eq!(reg.decision(Kind::Edit), Decision::Ask);
        assert_eq!(reg.decision(Kind::Write), Decision::Deny);
        assert_eq!(reg.decision(Kind::Shell), Decision::Deny);

        let reg = registry(
            &flags(&["--root", "ROOT", "--allow-edit", "new.txt"]),
            &|| false,
        )
        .unwrap();
        assert_eq!(reg.decision(Kind::Write), Decision::Ask);
        assert_eq!(reg.decision(Kind::Read), Decision::Deny);
        assert_eq!(reg.decision(Kind::Edit), Decision::Deny);

        let reg = registry(&flags(&["--root", "ROOT", "--allow-shell"]), &|| false).unwrap();
        assert_eq!(reg.decision(Kind::Shell), Decision::Ask);
        assert_eq!(reg.decision(Kind::Read), Decision::Deny);

        std::fs::write(dir.join("RCC.md"), "project note").unwrap();
        let reg = registry(
            &flags(&["--root", "ROOT", "--trust-rcc", "--allow-shell"]),
            &|| false,
        )
        .unwrap();
        assert_eq!(reg.decision(Kind::Shell), Decision::Ask);
        assert_eq!(reg.decision(Kind::Read), Decision::Deny);
        assert_eq!(reg.instructions.as_deref(), Some("project note"));
    }

    #[test]
    fn sandbox_flag_requires_shell_and_platform_support() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_str().unwrap().to_string();
        let missing = registry(
            &["--root".into(), root.clone(), "--sandbox".into()],
            &|| false,
        );
        assert_eq!(missing.err(), Some("--sandbox requires --allow-shell"));
        let reg = registry(
            &[
                "--root".into(),
                root,
                "--allow-shell".into(),
                "--sandbox".into(),
            ],
            &|| false,
        );
        if cfg!(any(windows, target_os = "linux")) {
            let reg = reg.unwrap();
            assert!(reg.sandbox);
            assert_eq!(reg.decision(Kind::Shell), Decision::Ask);
        } else {
            assert_eq!(
                reg.err(),
                Some("Shell sandbox is not supported on this platform")
            );
        }
    }

    #[test]
    fn rcc_auto_loads_with_root_and_combines_with_edit() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("RCC.md"), "project note").unwrap();
        let root = dir.to_str().unwrap().to_string();
        let flags = |parts: &[&str]| -> Vec<String> {
            parts
                .iter()
                .map(|s| {
                    if *s == "ROOT" {
                        root.clone()
                    } else {
                        s.to_string()
                    }
                })
                .collect()
        };

        let reg = registry(&flags(&["--root", "ROOT"]), &|| false).unwrap();
        assert_eq!(reg.instructions.as_deref(), Some("project note"));
        assert_eq!(reg.decision(Kind::Read), Decision::Deny);

        let reg = registry(
            &flags(&["--root", "ROOT", "--allow-edit", "a.txt"]),
            &|| false,
        )
        .unwrap();
        assert_eq!(reg.instructions.as_deref(), Some("project note"));
        assert_eq!(reg.decision(Kind::Edit), Decision::Ask);
        let legacy = registry(
            &flags(&["--root", "ROOT", "--trust-rcc", "--allow-edit", "a.txt"]),
            &|| false,
        )
        .unwrap();
        assert_eq!(legacy.instructions.as_deref(), Some("project note"));
        assert_eq!(legacy.decision(Kind::Edit), Decision::Ask);
        assert!(matches!(
            rcc_state(&flags(&["--root", "ROOT"])),
            RccStatus::Loaded { bytes, .. } if bytes == "project note".len()
        ));

        let missing = tempfile::tempdir().unwrap();
        let missing_root = missing.path().to_str().unwrap().to_string();
        let reg = registry(&["--root".into(), missing_root], &|| false).unwrap();
        assert_eq!(reg.instructions, None);
        assert_eq!(reg.decision(Kind::Read), Decision::Deny);

        let invalid = tempfile::tempdir().unwrap();
        std::fs::create_dir(invalid.path().join("RCC.md")).unwrap();
        let invalid_root = invalid.path().to_str().unwrap().to_string();
        assert_eq!(
            registry(&["--root".into(), invalid_root], &|| false).err(),
            Some("RCC.md must be a regular file")
        );
    }

    #[test]
    fn readonly_child_inherits_the_parent_project_preferences() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::write(dir.join("RCC.md"), "project note").unwrap();
        let root = dir.to_str().unwrap().to_string();
        let options = || -> Vec<String> {
            vec![
                "--root".into(),
                root.clone(),
                "--allow-read".into(),
                "a.txt".into(),
                "--allow-subagent".into(),
            ]
        };
        let parent = registry(&options(), &|| false).unwrap();
        assert_eq!(parent.instructions.as_deref(), Some("project note"));
        let child = parent.readonly_child();
        assert_eq!(child.instructions.as_deref(), Some("project note"));
        assert_eq!(child.decision(Kind::Read), Decision::Allow);
        assert_eq!(child.decision(Kind::Edit), Decision::Deny);
        assert_eq!(child.decision(Kind::Subagent), Decision::Deny);
        assert!(child.skills.is_none());

        std::fs::remove_file(dir.join("RCC.md")).unwrap();
        let parent = registry(&options(), &|| false).unwrap();
        assert_eq!(parent.instructions, None);
        assert_eq!(parent.readonly_child().instructions, None);
    }

    #[test]
    fn skill_catalog_trust_and_edit_shell_gates() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let skill_dir = dir.join(".rcc").join("skills").join("demo");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: demo\ndescription: \"项目描述: 检查\"\n---\nprivate body",
        )
        .unwrap();
        let root = dir.to_str().unwrap().to_string();
        let flags = |extra: &[&str]| -> Vec<String> {
            extra
                .iter()
                .map(|s| {
                    if *s == "ROOT" {
                        root.clone()
                    } else {
                        s.to_string()
                    }
                })
                .collect()
        };

        let untrusted = registry(
            &flags(&["--root", "ROOT", "--allow-read", "a.txt"]),
            &|| false,
        )
        .unwrap();
        assert_eq!(untrusted.decision(Kind::Skill), Decision::Allow);
        let index = untrusted.skill_index().unwrap();
        assert!(index.contains("builtin:rust-review"));
        assert!(!index.contains("project:demo"));

        let trusted = registry(&flags(&["--trust-skills", "ROOT"]), &|| false).unwrap();
        let index = trusted.skill_index().unwrap();
        assert!(index.contains("project:demo: 项目描述: 检查"));
        assert!(!index.contains("private body"));
        assert!(
            trusted
                .schemas()
                .iter()
                .any(|s| s["function"]["name"] == "Skill")
        );
        let child = trusted.readonly_child();
        assert_eq!(child.decision(Kind::Skill), Decision::Deny);
        assert!(child.skill_index().is_none());
        assert!(
            child
                .schemas()
                .iter()
                .all(|s| s["function"]["name"] != "Skill")
        );

        for options in [
            flags(&[
                "--trust-skills",
                "ROOT",
                "--root",
                "ROOT",
                "--allow-edit",
                "a.txt",
            ]),
            flags(&["--trust-skills", "ROOT", "--root", "ROOT", "--allow-shell"]),
        ] {
            let gated = registry(&options, &|| false).unwrap();
            assert_eq!(gated.decision(Kind::Skill), Decision::Deny);
            assert!(gated.skill_index().is_none());
            assert!(
                gated
                    .schemas()
                    .iter()
                    .all(|s| s["function"]["name"] != "Skill")
            );
        }
        let edit = registry(
            &flags(&["--root", "ROOT", "--allow-edit", "a.txt"]),
            &|| false,
        )
        .unwrap();
        assert_eq!(edit.decision(Kind::Skill), Decision::Deny);
        assert!(edit.skill_index().is_none());
    }

    #[test]
    fn subagent_flag_requires_read_mode_and_child_is_read_only() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let root = dir.to_str().unwrap().to_string();
        let flags = |parts: &[&str]| -> Vec<String> {
            parts
                .iter()
                .map(|s| {
                    if *s == "ROOT" {
                        root.clone()
                    } else {
                        s.to_string()
                    }
                })
                .collect()
        };
        let base = registry(
            &flags(&["--root", "ROOT", "--allow-read", "a.txt"]),
            &|| false,
        )
        .unwrap();
        assert_eq!(base.decision(Kind::Subagent), Decision::Deny);

        let reg = registry(
            &flags(&[
                "--root",
                "ROOT",
                "--allow-read",
                "a.txt",
                "--allow-subagent",
            ]),
            &|| false,
        )
        .unwrap();
        assert_eq!(reg.decision(Kind::Subagent), Decision::Allow);
        let child = reg.readonly_child();
        assert_eq!(child.decision(Kind::Read), Decision::Allow);
        for kind in [
            Kind::Glob,
            Kind::Grep,
            Kind::Edit,
            Kind::Write,
            Kind::Shell,
            Kind::Subagent,
            Kind::Skill,
        ] {
            assert_eq!(child.decision(kind), Decision::Deny);
        }
        let schemas = child.schemas();
        assert_eq!(schemas.len(), 1);
        assert_eq!(schemas[0]["function"]["name"], "Read");

        for args in [
            &["--root", "ROOT", "--allow-subagent"][..],
            &[
                "--root",
                "ROOT",
                "--allow-edit",
                "a.txt",
                "--allow-subagent",
            ][..],
            &["--root", "ROOT", "--allow-shell", "--allow-subagent"][..],
        ] {
            assert!(registry(&flags(args), &|| false).is_err(), "{args:?}");
        }
    }

    #[test]
    fn denial_tracker_keys_by_tool_and_target_and_resets() {
        let mut tracker = DenialTracker::default();
        let call = |id: &str, input: ToolInput| Call {
            id: id.into(),
            input,
        };
        let a1 = call("1", ToolInput::Read("a.txt".into()));
        let a2 = call("2", ToolInput::Read("a.txt".into()));
        let b = call("3", ToolInput::Read("b.txt".into()));
        let shell = call(
            "4",
            ToolInput::Shell(rcc::Shell {
                command: "echo hi".into(),
                timeout_ms: None,
                stdin: None,
            }),
        );
        let shell_other_timeout = call(
            "5",
            ToolInput::Shell(rcc::Shell {
                command: "echo hi".into(),
                timeout_ms: Some(1000),
                stdin: None,
            }),
        );
        let shell_other_command = call(
            "6",
            ToolInput::Shell(rcc::Shell {
                command: "echo bye".into(),
                timeout_ms: None,
                stdin: None,
            }),
        );
        for _ in 0..(DENIAL_LIMIT - 1) {
            tracker.record(&a1);
        }
        assert!(!tracker.blocked(&a2));
        tracker.record(&a2);
        assert!(tracker.blocked(&a1));
        assert!(!tracker.blocked(&b));
        tracker.reset(&a1);
        assert!(!tracker.blocked(&a2));
        for _ in 0..DENIAL_LIMIT {
            tracker.record(&shell);
        }
        assert!(tracker.blocked(&shell_other_timeout));
        assert!(!tracker.blocked(&shell_other_command));
    }

    fn call(id: &str, input: ToolInput) -> Call {
        Call {
            id: id.into(),
            input,
        }
    }

    #[test]
    fn result_audit_records_failure_reason() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("audit.jsonl");
        let target = call(
            "m1",
            ToolInput::Shell(rcc::Shell {
                command: "false".into(),
                timeout_ms: None,
                stdin: None,
            }),
        );
        let long = "失".repeat(300);
        append_result_audit(&path, &target, "failed", "auto", Some(&long), None).unwrap();
        append_result_audit(&path, &target, "denied", "none", None, Some("base_deny")).unwrap();
        append_result_audit(
            &path,
            &target,
            "failed",
            "auto",
            Some("boom"),
            Some("rule_deny"),
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let records: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 3);
        assert!(records[0].get("reason").is_none());
        let message = records[0]["message"].as_str().unwrap();
        assert_eq!(message.chars().count(), 257);
        assert!(message.ends_with('…'));
        assert_eq!(records[0]["status"], "failed");
        assert_eq!(records[0]["approval"], "auto");
        assert!(records[1].get("message").is_none());
        assert_eq!(records[1]["status"], "denied");
        assert_eq!(records[1]["reason"], "base_deny");
        assert_eq!(records[2]["status"], "failed");
        assert!(records[2].get("reason").is_none());
    }

    fn rules(json: &str) -> Rules {
        Rules::parse(json).unwrap()
    }

    #[test]
    fn target_rules_tune_only_enabled_tools_and_keep_precedence() {
        let base = vec![
            Rule {
                kind: Some(Kind::Read),
                decision: Decision::Allow,
            },
            Rule {
                kind: Some(Kind::Shell),
                decision: Decision::Ask,
            },
            Rule {
                kind: Some(Kind::Write),
                decision: Decision::Ask,
            },
        ];
        let target = rules(
            r#"{"rules":[
                {"tool":"Read","match":"secret/**","decision":"deny"},
                {"tool":"Read","match":"ok.txt","decision":"allow"},
                {"tool":"Shell","match":"git *","decision":"allow"},
                {"tool":"Shell","match":"git push*","decision":"ask"},
                {"tool":"Shell","match":"git push --force*","decision":"deny"},
                {"tool":"Write","match":"ok.txt","decision":"allow"}
            ]}"#,
        );
        let policy = Policy::new(base).with_target_rules(target.target_rules);
        let read = |path: &str| call("r", ToolInput::Read(path.into()));
        let shell = |command: &str| {
            call(
                "s",
                ToolInput::Shell(rcc::Shell {
                    command: command.into(),
                    timeout_ms: None,
                    stdin: None,
                }),
            )
        };
        let write = |path: &str| {
            call(
                "w",
                ToolInput::Write(rcc::Create {
                    file_path: path.into(),
                    content: "x".into(),
                }),
            )
        };

        assert_eq!(policy.decide_call(&read("secret/a.txt")), Decision::Deny);
        assert_eq!(policy.decide_call(&read("secret/a/b.txt")), Decision::Deny);
        assert_eq!(policy.decide_call(&read("ok.txt")), Decision::Allow);
        assert_eq!(policy.decide_call(&read("other.txt")), Decision::Allow);
        assert_eq!(
            policy.decide_call(&shell("git status --short")),
            Decision::Allow
        );
        assert_eq!(
            policy.decide_call(&shell("git status /tmp/x")),
            Decision::Allow
        );
        assert_eq!(policy.decide_call(&shell("git push origin")), Decision::Ask);
        assert_eq!(
            policy.decide_call(&shell("git push --force origin")),
            Decision::Deny
        );
        assert_eq!(policy.decide_call(&shell("echo hi")), Decision::Ask);
        assert_eq!(policy.decide_call(&write("ok.txt")), Decision::Allow);

        // A target rule cannot grant a tool that CLI flags left unavailable.
        let floor = Policy::new(Vec::new()).with_target_rules(
            rules(r#"{"rules":[{"tool":"Read","match":"*","decision":"allow"}]}"#).target_rules,
        );
        assert_eq!(floor.decide_call(&read("ok.txt")), Decision::Deny);
    }

    #[test]
    fn search_rules_filter_actual_paths_and_allow_lists() {
        let target = rules(
            r#"{"rules":[
                {"tool":"Grep","match":"secret/**","decision":"deny"},
                {"tool":"Glob","match":"src/**","decision":"allow"},
                {"tool":"Glob","match":"src/generated/**","decision":"deny"}
            ]}"#,
        );
        let base = vec![
            Rule {
                kind: Some(Kind::Glob),
                decision: Decision::Allow,
            },
            Rule {
                kind: Some(Kind::Grep),
                decision: Decision::Allow,
            },
        ];
        let policy = Policy::new(base).with_target_rules(target.target_rules);
        let grep = call("g", ToolInput::Grep("secret/**".into()));
        let glob = call("l", ToolInput::Glob("secret/**".into()));
        // Glob/Grep 规则不按 pattern 参数裁决，而交给 path_allowed 逐文件过滤。
        assert_eq!(policy.decide_call(&grep), Decision::Allow);
        assert_eq!(policy.decide_call(&glob), Decision::Allow);
        assert!(!policy.path_allowed(Kind::Grep, "secret/a.txt"));
        assert!(policy.path_allowed(Kind::Grep, "src/a.txt"));
        assert!(policy.path_allowed(Kind::Glob, "src/a.rs"));
        assert!(!policy.path_allowed(Kind::Glob, "secret/a.txt"));
        assert!(!policy.path_allowed(Kind::Glob, "src/generated/a.rs"));
        assert!(policy.path_allowed(Kind::Read, "anything"));
    }

    #[test]
    fn search_path_rules_filter_glob_and_grep_results() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::create_dir(dir.join("secret")).unwrap();
        std::fs::write(dir.join("ok.txt"), "needle\n").unwrap();
        std::fs::write(dir.join("secret/a.txt"), "needle\n").unwrap();
        std::fs::write(dir.join("secret/b.txt"), "needle\n").unwrap();
        let rules_file = dir.join("rules.json");
        std::fs::write(
            &rules_file,
            r#"{"rules":[
                {"tool":"Glob","match":"secret/**","decision":"deny"},
                {"tool":"Grep","match":"secret/**","decision":"deny"}
            ]}"#,
        )
        .unwrap();
        let root = dir.to_str().unwrap().to_string();
        let mut reg = registry(
            &[
                "--root".into(),
                root,
                "--share-project".into(),
                "--rules".into(),
                rules_file.to_str().unwrap().into(),
            ],
            &|| false,
        )
        .unwrap();
        let stop = std::sync::atomic::AtomicBool::new(false);
        let calls = vec![
            call("l", ToolInput::Glob("**/*".into())),
            call("g", ToolInput::Grep("needle".into())),
        ];
        let results = reg.batch(&calls, &stop);
        let rcc::Outcome::Content(glob) = &results[0] else {
            panic!("glob failed: {results:?}");
        };
        assert!(glob.contains("ok.txt"), "{glob}");
        assert!(!glob.contains("secret"), "{glob}");
        let rcc::Outcome::Content(grep) = &results[1] else {
            panic!("grep failed: {results:?}");
        };
        assert!(grep.contains("ok.txt:1:needle"), "{grep}");
        assert!(!grep.contains("secret"), "{grep}");
    }

    #[test]
    fn mcp_rules_match_scalar_arguments_only_when_constrained() {
        let target = rules(
            r#"{"rules":[
                {"tool":"Mcp","match":"mcp__demo__*","decision":"deny","arguments":{"text":"*secret*"}},
                {"tool":"Mcp","match":"mcp__demo__echo","decision":"allow","arguments":{"text":"hello*"}},
                {"tool":"Mcp","match":"mcp__demo__big","decision":"deny","arguments":{"count":"4","flag":"true"}},
                {"tool":"Mcp","match":"mcp__demo__obj","decision":"deny","arguments":{"o":"*"}},
                {"tool":"Mcp","match":"mcp__demo__num","decision":"deny","arguments":{"n":"1.5"}}
            ]}"#,
        );
        let policy = Policy::new(vec![Rule {
            kind: Some(Kind::Mcp),
            decision: Decision::Ask,
        }])
        .with_target_rules(target.target_rules);
        let mcp = |name: &str, arguments: &str| {
            call(
                "m",
                ToolInput::Mcp {
                    name: name.into(),
                    arguments: arguments.into(),
                },
            )
        };
        let echo = |text: &str| mcp("mcp__demo__echo", &format!(r#"{{"text":"{text}"}}"#));
        let demo_deny = RuleHit {
            decision: Decision::Deny,
            source: RuleSource::Cli,
            pattern: "mcp__demo__*",
        };

        assert_eq!(
            policy.explain_call(&echo("secret plan")),
            (Decision::Deny, Some((RuleSource::Cli, "mcp__demo__*"))),
        );
        assert_eq!(policy.matched_rules(&echo("secret plan")), vec![demo_deny]);
        assert_eq!(
            policy.explain_call(&echo("hello world")),
            (Decision::Allow, Some((RuleSource::Cli, "mcp__demo__echo"))),
        );
        assert_eq!(policy.explain_call(&echo("other")), (Decision::Ask, None));
        assert!(policy.matched_rules(&echo("other")).is_empty());
        // A matching deny outranks the argument-constrained allow.
        assert_eq!(policy.decide_call(&echo("hello secret")), Decision::Deny);
        for arguments in [
            r#"{"count":4,"flag":true}"#,
            r#"{"count":"4","flag":"true"}"#,
            r#"{"count":4,"flag":true,"extra":"x"}"#,
        ] {
            let big = mcp("mcp__demo__big", arguments);
            assert_eq!(policy.decide_call(&big), Decision::Deny, "{arguments}");
        }
        for arguments in [r#"{"count":5,"flag":true}"#, r#"{"flag":true}"#, "{}"] {
            let big = mcp("mcp__demo__big", arguments);
            assert_eq!(policy.decide_call(&big), Decision::Ask, "{arguments}");
        }
        assert_eq!(
            policy.decide_call(&mcp("mcp__demo__obj", r#"{"o":"x"}"#)),
            Decision::Deny,
        );
        for arguments in [r#"{"o":null}"#, r#"{"o":[1]}"#, r#"{"o":{"x":1}}"#, "{}"] {
            let obj = mcp("mcp__demo__obj", arguments);
            assert_eq!(policy.decide_call(&obj), Decision::Ask, "{arguments}");
        }
        assert_eq!(
            policy.decide_call(&mcp("mcp__demo__num", r#"{"n":1.5}"#)),
            Decision::Deny,
        );
        assert_eq!(
            policy.decide_call(&mcp("mcp__demo__num", r#"{"n":15}"#)),
            Decision::Ask,
        );
        // The audit target stays the tool name; arguments are never part of it.
        assert_eq!(target_of(&echo("x")), "mcp__demo__echo");
    }

    #[test]
    fn read_ask_rules_decide_calls_and_leave_search_filters_alone() {
        let target = rules(
            r#"{"rules":[{"tool":"Read","match":"**/.env","decision":"ask"},{"tool":"Read","match":"secret.txt","decision":"deny"}]}"#,
        );
        let policy = Policy::new(vec![Rule {
            kind: Some(Kind::Read),
            decision: Decision::Allow,
        }])
        .with_target_rules(target.target_rules);
        assert_eq!(
            policy.explain_call(&call("a", ToolInput::Read(".env".into()))),
            (Decision::Ask, Some((RuleSource::Cli, "**/.env")))
        );
        assert_eq!(
            policy
                .explain_call(&call("b", ToolInput::Read("sub/.env".into())))
                .0,
            Decision::Ask
        );
        assert_eq!(
            policy.explain_call(&call("c", ToolInput::Read("secret.txt".into()))),
            (Decision::Deny, Some((RuleSource::Cli, "secret.txt")))
        );
        assert_eq!(
            policy.explain_call(&call("d", ToolInput::Read("a.txt".into()))),
            (Decision::Allow, None)
        );
        assert_eq!(
            policy.matched_rules(&call("e", ToolInput::Read(".env".into()))),
            vec![RuleHit {
                decision: Decision::Ask,
                source: RuleSource::Cli,
                pattern: "**/.env",
            }]
        );
        // Ask 规则不过滤搜索候选（只在 Read 时确认）；Deny 仍然隐藏。
        assert!(policy.path_allowed(Kind::Grep, ".env"));
        assert!(!policy.path_allowed(Kind::Grep, "secret.txt"));
        assert!(policy.path_allowed(Kind::Glob, "a.txt"));
    }

    #[test]
    fn rules_file_validation_and_load_bounds() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let write = |name: &str, text: &str| {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            path
        };
        let ok = write(
            "ok.json",
            r#"{"rules":[{"tool":"Shell","match":"echo *","decision":"ask"}]}"#,
        );
        assert_eq!(Rules::load(&ok).unwrap().target_rules.len(), 1);
        assert_eq!(
            Rules::load(dir).unwrap_err(),
            "Rules file must be a regular file"
        );
        assert_eq!(
            Rules::load(&dir.join("missing.json")).unwrap_err(),
            "Cannot read rules file"
        );

        for (name, text, expected) in [
            ("bad-json", "{", "Invalid rules file"),
            (
                "unknown-field",
                r#"{"rules":[],"extra":1}"#,
                "Invalid rules file",
            ),
            (
                "empty",
                r#"{"rules":[]}"#,
                "Rules file requires 1..64 rules",
            ),
            (
                "tool",
                r#"{"rules":[{"tool":"Nope","match":"*","decision":"deny"}]}"#,
                "Invalid tool name in rules file",
            ),
            (
                "decision",
                r#"{"rules":[{"tool":"Read","match":"*","decision":"maybe"}]}"#,
                "Invalid decision in rules file",
            ),
            (
                "ask-glob",
                r#"{"rules":[{"tool":"Glob","match":"*","decision":"ask"}]}"#,
                "Ask is only supported for Read, Edit, Write, Shell, Mcp and Subagent rules",
            ),
            (
                "ask-skill",
                r#"{"rules":[{"tool":"Skill","match":"*","decision":"ask"}]}"#,
                "Ask is only supported for Read, Edit, Write, Shell, Mcp and Subagent rules",
            ),
            (
                "empty-pattern",
                r#"{"rules":[{"tool":"Read","match":"","decision":"deny"}]}"#,
                "Invalid match pattern in rules file",
            ),
            (
                "bad-glob",
                r#"{"rules":[{"tool":"Read","match":"[","decision":"deny"}]}"#,
                "Invalid glob in rules file",
            ),
            (
                "arguments-non-mcp",
                r#"{"rules":[{"tool":"Read","match":"a.txt","decision":"deny","arguments":{"a":"b"}}]}"#,
                "arguments is only supported for Mcp rules",
            ),
            (
                "arguments-too-many",
                r#"{"rules":[{"tool":"Mcp","match":"mcp__demo__*","decision":"deny","arguments":{"a":"1","b":"1","c":"1","d":"1","e":"1","f":"1","g":"1","h":"1","i":"1"}}]}"#,
                "arguments supports 1..8 constraints",
            ),
            (
                "arguments-long-name",
                r#"{"rules":[{"tool":"Mcp","match":"mcp__demo__*","decision":"deny","arguments":{"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa":"b"}}]}"#,
                "Invalid argument name in rules file",
            ),
            (
                "arguments-empty-name",
                r#"{"rules":[{"tool":"Mcp","match":"mcp__demo__*","decision":"deny","arguments":{"":"b"}}]}"#,
                "Invalid argument name in rules file",
            ),
            (
                "arguments-nul-name",
                r#"{"rules":[{"tool":"Mcp","match":"mcp__demo__*","decision":"deny","arguments":{"a\u0000b":"x"}}]}"#,
                "Invalid argument name in rules file",
            ),
            (
                "arguments-empty-pattern",
                r#"{"rules":[{"tool":"Mcp","match":"mcp__demo__*","decision":"deny","arguments":{"a":""}}]}"#,
                "Invalid match pattern in rules file",
            ),
            (
                "arguments-bad-glob",
                r#"{"rules":[{"tool":"Mcp","match":"mcp__demo__*","decision":"deny","arguments":{"a":"["}}]}"#,
                "Invalid glob in rules file",
            ),
            (
                "arguments-non-string",
                r#"{"rules":[{"tool":"Mcp","match":"mcp__demo__*","decision":"deny","arguments":{"a":1}}]}"#,
                "Invalid rules file",
            ),
        ] {
            let path = write(name, text);
            assert_eq!(Rules::load(&path).unwrap_err(), expected, "{name}");
        }
        let long_pattern = "a".repeat(MAX_RULE_PATTERN_BYTES + 1);
        let path = write(
            "long-pattern",
            &format!(
                r#"{{"rules":[{{"tool":"Read","match":"{long_pattern}","decision":"deny"}}]}}"#
            ),
        );
        assert_eq!(
            Rules::load(&path).unwrap_err(),
            "Invalid match pattern in rules file"
        );
        let many = (0..=MAX_RULES)
            .map(|i| format!(r#"{{"tool":"Read","match":"f{i}","decision":"deny"}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let path = write("many", &format!(r#"{{"rules":[{many}]}}"#));
        assert_eq!(
            Rules::load(&path).unwrap_err(),
            "Rules file requires 1..64 rules"
        );
        let path = write("large", &" ".repeat(MAX_RULES_BYTES + 1));
        assert_eq!(Rules::load(&path).unwrap_err(), "Rules file exceeds 16 KiB");
    }

    #[test]
    fn rules_audit_logs_precheck_and_fails_closed_on_write_error() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("ok.txt"), "hello").unwrap();
        std::fs::write(dir.join("secret.txt"), "hidden").unwrap();
        let rules_file = dir.join("rules.json");
        std::fs::write(
            &rules_file,
            r#"{"rules":[{"tool":"Read","match":"secret.txt","decision":"deny"}]}"#,
        )
        .unwrap();
        let audit = dir.join("audit.jsonl");
        let root = dir.to_str().unwrap().to_string();
        let reg = registry(
            &[
                "--root".into(),
                root,
                "--share-project".into(),
                "--rules".into(),
                rules_file.to_str().unwrap().into(),
                "--rules-audit".into(),
                audit.to_str().unwrap().into(),
            ],
            &|| false,
        )
        .unwrap();
        let secret = call("r1", ToolInput::Read("secret.txt".into()));
        let ok = call("r2", ToolInput::Read("ok.txt".into()));
        assert_eq!(
            reg.precheck(&secret),
            Err(rcc::Outcome::Failed("Tool denied".into()))
        );
        assert_eq!(reg.precheck(&ok), Ok(()));
        let lines: Vec<serde_json::Value> = std::fs::read_to_string(&audit)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["tool"], "Read");
        assert_eq!(lines[0]["target"], "secret.txt");
        assert_eq!(lines[0]["base"], "allow");
        assert_eq!(lines[0]["decision"], "deny");
        assert_eq!(lines[0]["repeated_denial"], false);
        assert_eq!(lines[0]["rule_source"], "cli");
        assert_eq!(lines[0]["rule_match"], "secret.txt");
        assert_eq!(
            lines[0]["rule_matches"],
            serde_json::json!([{
                "source": "cli",
                "decision": "deny",
                "match": "secret.txt",
            }])
        );
        assert_eq!(lines[1]["target"], "ok.txt");
        assert_eq!(lines[1]["decision"], "allow");
        assert_eq!(lines[1]["rule_source"], "base");
        assert_eq!(lines[1]["rule_match"], serde_json::Value::Null);
        assert_eq!(lines[1]["rule_matches"], serde_json::json!([]));

        std::fs::remove_file(&audit).unwrap();
        std::fs::create_dir(&audit).unwrap();
        match reg.precheck(&ok) {
            Err(rcc::Outcome::Failed(message)) => {
                assert!(message.contains("permission audit failed"), "{message}")
            }
            other => panic!("expected fail-closed audit error, got {other:?}"),
        }
    }

    #[test]
    fn matched_rules_lists_every_hit_while_explain_call_keeps_the_winner() {
        let mut target_rules = Vec::new();
        target_rules.extend(
            Rules::parse_source(
                r#"{"rules":[{"tool":"Shell","match":"echo *","decision":"allow"}]}"#,
                RuleSource::User,
            )
            .unwrap()
            .target_rules,
        );
        target_rules.extend(
            Rules::parse(
                r#"{"rules":[{"tool":"Shell","match":"echo multi","decision":"deny"},{"tool":"Glob","match":"*","decision":"deny"}]}"#,
            )
            .unwrap()
            .target_rules,
        );
        target_rules.extend(
            Rules::parse_source(
                r#"{"rules":[{"tool":"Shell","match":"echo *","decision":"ask"}]}"#,
                RuleSource::Project,
            )
            .unwrap()
            .target_rules,
        );
        let policy = Policy::new(vec![
            Rule {
                kind: Some(Kind::Shell),
                decision: Decision::Ask,
            },
            Rule {
                kind: Some(Kind::Glob),
                decision: Decision::Allow,
            },
        ])
        .with_target_rules(target_rules);
        let shell = call(
            "s",
            ToolInput::Shell(rcc::Shell {
                command: "echo multi".into(),
                timeout_ms: None,
                stdin: None,
            }),
        );
        assert_eq!(
            policy.explain_call(&shell),
            (Decision::Deny, Some((RuleSource::Cli, "echo multi")))
        );
        assert_eq!(
            policy.matched_rules(&shell),
            vec![
                RuleHit {
                    decision: Decision::Allow,
                    source: RuleSource::User,
                    pattern: "echo *",
                },
                RuleHit {
                    decision: Decision::Deny,
                    source: RuleSource::Cli,
                    pattern: "echo multi",
                },
                RuleHit {
                    decision: Decision::Ask,
                    source: RuleSource::Project,
                    pattern: "echo *",
                },
            ]
        );
        let base_denied = Policy::new(Vec::new()).with_target_rules(policy.target_rules.clone());
        assert_eq!(base_denied.explain_call(&shell), (Decision::Deny, None));
        assert_eq!(base_denied.matched_rules(&shell).len(), 3);
        let glob = call("g", ToolInput::Glob("*".into()));
        assert_eq!(policy.explain_call(&glob), (Decision::Allow, None));
        assert!(policy.matched_rules(&glob).is_empty());
    }

    #[test]
    fn user_rules_load_from_state_home() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        assert_eq!(Rules::load_user_from(dir).unwrap().target_rules.len(), 0);
        std::fs::create_dir(dir.join(".rcc")).unwrap();
        assert_eq!(Rules::load_user_from(dir).unwrap().target_rules.len(), 0);
        let path = dir.join(".rcc").join("rules.json");
        std::fs::write(
            &path,
            r#"{"rules":[{"tool":"Read","match":"secret.txt","decision":"deny"}]}"#,
        )
        .unwrap();
        let loaded = Rules::load_user_from(dir).unwrap();
        assert_eq!(loaded.target_rules.len(), 1);
        assert_eq!(loaded.target_rules[0].source, RuleSource::User);
        std::fs::write(&path, "{").unwrap();
        assert_eq!(
            Rules::load_user_from(dir).unwrap_err(),
            "Invalid rules file"
        );
        std::fs::write(&path, " ".repeat(MAX_RULES_BYTES + 1)).unwrap();
        assert_eq!(
            Rules::load_user_from(dir).unwrap_err(),
            "User rules file exceeds 16 KiB"
        );
        std::fs::remove_dir_all(dir.join(".rcc")).unwrap();
        std::fs::write(dir.join(".rcc"), "not a dir").unwrap();
        assert_eq!(
            Rules::load_user_from(dir).unwrap_err(),
            "Invalid user rules directory"
        );
    }

    #[test]
    fn project_rules_load_only_from_safe_trusted_layout() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        assert_eq!(
            Rules::load_project(dir).unwrap_err(),
            "Missing .rcc/rules.json in trusted rules directory"
        );
        std::fs::write(dir.join(".rcc"), "not a dir").unwrap();
        assert_eq!(
            Rules::load_project(dir).unwrap_err(),
            "Invalid .rcc directory for rules"
        );
        std::fs::remove_file(dir.join(".rcc")).unwrap();
        std::fs::create_dir(dir.join(".rcc")).unwrap();
        assert_eq!(
            Rules::load_project(dir).unwrap_err(),
            "Missing .rcc/rules.json in trusted rules directory"
        );
        let path = dir.join(".rcc").join("rules.json");
        std::fs::write(
            &path,
            r#"{"rules":[{"tool":"Shell","match":"echo *","decision":"allow"}]}"#,
        )
        .unwrap();
        let project = Rules::load_project(dir).unwrap();
        assert_eq!(project.target_rules.len(), 1);
        assert_eq!(project.target_rules[0].source, RuleSource::Project);
        std::fs::write(&path, "{").unwrap();
        assert_eq!(Rules::load_project(dir).unwrap_err(), "Invalid rules file");
        std::fs::write(&path, " ".repeat(MAX_RULES_BYTES + 1)).unwrap();
        assert_eq!(
            Rules::load_project(dir).unwrap_err(),
            ".rcc/rules.json exceeds 16 KiB"
        );
    }

    #[test]
    fn cli_and_project_rules_merge_with_most_restrictive_decision() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::create_dir(dir.join("work")).unwrap();
        std::fs::create_dir(dir.join("work/.rcc")).unwrap();
        std::fs::write(
            dir.join("work/.rcc/rules.json"),
            r#"{"rules":[
                {"tool":"Shell","match":"echo project*","decision":"allow"},
                {"tool":"Read","match":"secret.txt","decision":"deny"}
            ]}"#,
        )
        .unwrap();
        let cli_rules = dir.join("cli.json");
        std::fs::write(
            &cli_rules,
            r#"{"rules":[{"tool":"Shell","match":"echo project*","decision":"ask"}]}"#,
        )
        .unwrap();
        let work = dir.join("work");
        let work_text = work.to_str().unwrap().to_string();
        let reg = registry(
            &[
                "--root".into(),
                work_text.clone(),
                "--allow-shell".into(),
                "--rules".into(),
                cli_rules.to_str().unwrap().into(),
                "--trust-rules".into(),
                work_text.clone(),
            ],
            &|| false,
        )
        .unwrap();
        let shell = call(
            "s",
            ToolInput::Shell(rcc::Shell {
                command: "echo project ok".into(),
                timeout_ms: None,
                stdin: None,
            }),
        );
        // CLI ask + project allow -> Ask 更严格。
        assert_eq!(reg.decision_call(&shell), Decision::Ask);

        let reg = registry(
            &[
                "--root".into(),
                work_text.clone(),
                "--share-project".into(),
                "--trust-rules".into(),
                work_text,
            ],
            &|| false,
        )
        .unwrap();
        let read = call("r", ToolInput::Read("secret.txt".into()));
        assert_eq!(reg.decision_call(&read), Decision::Deny);
    }

    #[test]
    fn rules_file_wires_into_registry_and_readonly_child() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("ok.txt"), "hello").unwrap();
        std::fs::write(dir.join("secret.txt"), "hidden").unwrap();
        let rules_file = dir.join("rules.json");
        std::fs::write(
            &rules_file,
            r#"{"rules":[{"tool":"Read","match":"secret.txt","decision":"deny"}]}"#,
        )
        .unwrap();
        let root = dir.to_str().unwrap().to_string();
        let options = vec![
            "--root".into(),
            root,
            "--share-project".into(),
            "--allow-subagent".into(),
            "--rules".into(),
            rules_file.to_str().unwrap().into(),
        ];
        let reg = registry(&options, &|| false).unwrap();
        let read = |path: &str| call("r", ToolInput::Read(path.into()));
        assert_eq!(reg.decision_call(&read("ok.txt")), Decision::Allow);
        assert_eq!(reg.decision_call(&read("secret.txt")), Decision::Deny);
        let child = reg.readonly_child();
        assert_eq!(child.decision_call(&read("ok.txt")), Decision::Allow);
        assert_eq!(child.decision_call(&read("secret.txt")), Decision::Deny);
        let mut dup = options.clone();
        dup.push("--rules".into());
        dup.push(rules_file.to_str().unwrap().into());
        assert!(registry(&dup, &|| false).is_err());
    }

    #[test]
    fn subagent_ask_rules_match_prompts_without_changing_the_child() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let rules_file = dir.join("rules.json");
        std::fs::write(
            &rules_file,
            r#"{"rules":[{"tool":"Subagent","match":"summarize *","decision":"ask"}]}"#,
        )
        .unwrap();
        let root = dir.to_str().unwrap().to_string();
        let reg = registry(
            &[
                "--root".into(),
                root,
                "--share-project".into(),
                "--allow-subagent".into(),
                "--rules".into(),
                rules_file.to_str().unwrap().into(),
            ],
            &|| false,
        )
        .unwrap();
        let subagent = |prompt: &str, description: Option<&str>| {
            call(
                "s",
                ToolInput::Subagent {
                    prompt: prompt.into(),
                    description: description.map(str::to_string),
                },
            )
        };
        assert_eq!(
            reg.decision_call(&subagent("summarize a.txt", None)),
            Decision::Ask
        );
        assert_eq!(
            reg.decision_call(&subagent("summarize a.txt", Some("unrelated label"))),
            Decision::Ask
        );
        assert_eq!(
            reg.decision_call(&subagent("other task", Some("summarize a.txt"))),
            Decision::Allow
        );
        assert_eq!(
            reg.readonly_child()
                .decision_call(&subagent("summarize a.txt", None)),
            Decision::Deny
        );
    }

    #[test]
    fn project_rules_auto_discovery_is_deny_only() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        assert_eq!(
            Rules::load_project_auto_from(dir)
                .unwrap()
                .target_rules
                .len(),
            0
        );
        std::fs::create_dir(dir.join(".rcc")).unwrap();
        assert_eq!(
            Rules::load_project_auto_from(dir)
                .unwrap()
                .target_rules
                .len(),
            0
        );
        std::fs::write(
            dir.join(".rcc").join("rules.json"),
            r#"{"rules":[
                {"tool":"Read","match":"secret.txt","decision":"deny"},
                {"tool":"Shell","match":"rm *","decision":"deny"}
            ]}"#,
        )
        .unwrap();
        let rules = Rules::load_project_auto_from(dir).unwrap();
        assert_eq!(rules.target_rules.len(), 2);
        assert!(
            rules.target_rules.iter().all(
                |entry| entry.decision == Decision::Deny && entry.source == RuleSource::Project
            )
        );
        std::fs::write(
            dir.join(".rcc").join("rules.json"),
            r#"{"rules":[{"tool":"Mcp","match":"mcp__demo__*","decision":"deny","arguments":{"text":"secret*"}}]}"#,
        )
        .unwrap();
        let rules = Rules::load_project_auto_from(dir).unwrap();
        assert_eq!(rules.target_rules.len(), 1);
        assert_eq!(rules.target_rules[0].decision, Decision::Deny);
        assert_eq!(rules.target_rules[0].source, RuleSource::Project);
        assert_eq!(rules.target_rules[0].arguments.len(), 1);
        for decision in ["allow", "ask"] {
            std::fs::write(
                dir.join(".rcc").join("rules.json"),
                format!(
                    r#"{{"rules":[{{"tool":"Shell","match":"echo *","decision":"{decision}"}}]}}"#
                ),
            )
            .unwrap();
            assert_eq!(
                Rules::load_project_auto_from(dir).unwrap_err(),
                "Implicit .rcc/rules.json only supports deny rules"
            );
        }
        std::fs::write(dir.join(".rcc").join("rules.json"), "{").unwrap();
        assert_eq!(
            Rules::load_project_auto_from(dir).unwrap_err(),
            "Invalid rules file"
        );
        std::fs::write(
            dir.join(".rcc").join("rules.json"),
            " ".repeat(MAX_RULES_BYTES + 1),
        )
        .unwrap();
        assert_eq!(
            Rules::load_project_auto_from(dir).unwrap_err(),
            ".rcc/rules.json exceeds 16 KiB"
        );
        std::fs::remove_dir_all(dir.join(".rcc")).unwrap();
        std::fs::write(dir.join(".rcc"), "not a dir").unwrap();
        assert_eq!(
            Rules::load_project_auto_from(dir).unwrap_err(),
            "Invalid .rcc directory for rules"
        );
    }

    #[test]
    fn project_rules_auto_wires_into_registry() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("ok.txt"), "hello").unwrap();
        std::fs::write(dir.join("secret.txt"), "hidden").unwrap();
        std::fs::create_dir(dir.join(".rcc")).unwrap();
        std::fs::write(
            dir.join(".rcc").join("rules.json"),
            r#"{"rules":[{"tool":"Read","match":"secret.txt","decision":"deny"}]}"#,
        )
        .unwrap();
        let root = dir.to_str().unwrap().to_string();
        let reg = registry(&["--root".into(), root, "--share-project".into()], &|| {
            false
        })
        .unwrap();
        let read = |path: &str| call("r", ToolInput::Read(path.into()));
        assert_eq!(reg.decision_call(&read("ok.txt")), Decision::Allow);
        assert_eq!(reg.decision_call(&read("secret.txt")), Decision::Deny);
        let child = reg.readonly_child();
        assert_eq!(child.decision_call(&read("secret.txt")), Decision::Deny);
    }

    #[test]
    fn project_rules_auto_yields_to_explicit_trust() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::create_dir(dir.join(".rcc")).unwrap();
        std::fs::write(
            dir.join(".rcc").join("rules.json"),
            r#"{"rules":[{"tool":"Shell","match":"echo *","decision":"allow"}]}"#,
        )
        .unwrap();
        let root = dir.to_str().unwrap().to_string();
        assert_eq!(
            registry(
                &["--root".into(), root.clone(), "--allow-shell".into()],
                &|| false
            )
            .err(),
            Some("Implicit .rcc/rules.json only supports deny rules")
        );
        let reg = registry(
            &[
                "--root".into(),
                root.clone(),
                "--allow-shell".into(),
                "--trust-rules".into(),
                root,
            ],
            &|| false,
        )
        .unwrap();
        let shell = call(
            "s",
            ToolInput::Shell(rcc::Shell {
                command: "echo hi".into(),
                timeout_ms: None,
                stdin: None,
            }),
        );
        // 显式信任后，项目 allow 在已授权能力内跳过确认（Ask → Allow）。
        assert_eq!(reg.decision_call(&shell), Decision::Allow);
    }

    #[test]
    fn rotate_audit_keeps_requested_generations_and_rejects_non_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let audit = dir.join("audit.jsonl");
        std::fs::write(&audit, "current\n").unwrap();
        std::fs::write(dir.join("audit.jsonl.1"), "one\n").unwrap();
        std::fs::write(dir.join("audit.jsonl.2"), "two\n").unwrap();
        rotate_audit(&audit, 3).unwrap();
        assert!(!audit.exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("audit.jsonl.1")).unwrap(),
            "current\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("audit.jsonl.2")).unwrap(),
            "one\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("audit.jsonl.3")).unwrap(),
            "two\n"
        );
        std::fs::write(&audit, "fresh\n").unwrap();
        std::fs::remove_file(dir.join("audit.jsonl.2")).unwrap();
        std::fs::create_dir(dir.join("audit.jsonl.2")).unwrap();
        assert_eq!(
            rotate_audit(&audit, 3).unwrap_err(),
            "Invalid rules audit backup file"
        );
        assert_eq!(std::fs::read_to_string(&audit).unwrap(), "fresh\n");
        assert_eq!(
            std::fs::read_to_string(dir.join("audit.jsonl.1")).unwrap(),
            "current\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("audit.jsonl.3")).unwrap(),
            "two\n"
        );
    }
}
