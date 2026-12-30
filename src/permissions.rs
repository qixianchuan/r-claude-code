use crate::{USAGE, edit::Target, files, hooks::Hooks, tools::Registry};
use rcc::{Call, Kind, ToolInput};
use std::collections::HashMap;
use std::path::Path;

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    rules: Vec<Rule>,
}

impl Policy {
    pub fn new(rules: Vec<Rule>) -> Self {
        Self { rules }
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
}

pub const DENIAL_LIMIT: u32 = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DenialTracker {
    counts: HashMap<(Kind, String), u32>,
}

impl DenialTracker {
    fn key(call: &Call) -> (Kind, String) {
        let target = match &call.input {
            ToolInput::Read(s) | ToolInput::Glob(s) | ToolInput::Grep(s) => s.clone(),
            ToolInput::Edit(e) => e.file_path.clone(),
            ToolInput::Write(c) => c.file_path.clone(),
            ToolInput::Shell(s) => s.command.clone(),
            ToolInput::Subagent(prompt) => prompt.clone(),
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

pub fn registry(
    options: &[String],
    cancelled: &dyn Fn() -> bool,
) -> Result<Registry, &'static str> {
    let mut root = None;
    let mut trust = false;
    let mut editable = None;
    let mut hooks_dir = None;
    let mut mcp_config = None;
    let mut names = Vec::new();
    let (mut project, mut trace, mut shell, mut subagent) = (false, false, false, false);
    let mut args = options.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--root" if root.is_none() => root = Some(Path::new(args.next().ok_or(USAGE)?)),
            "--allow-read" => names.push(args.next().ok_or(USAGE)?.clone()),
            "--allow-edit" if editable.is_none() => editable = Some(args.next().ok_or(USAGE)?),
            "--share-project" if !project => project = true,
            "--allow-shell" if !shell => shell = true,
            "--allow-subagent" if !subagent => subagent = true,
            "--trace-tools" => trace = true,
            "--trust-rcc" if !trust => trust = true,
            "--trust-hooks" if hooks_dir.is_none() => {
                hooks_dir = Some(Path::new(args.next().ok_or(USAGE)?))
            }
            "--mcp-config" if mcp_config.is_none() => mcp_config = Some(args.next().ok_or(USAGE)?),
            _ => return Err(USAGE),
        }
    }
    if shell && (project || editable.is_some() || !names.is_empty()) {
        return Err("--allow-shell cannot be combined with file access flags");
    }
    if subagent && (shell || editable.is_some()) {
        return Err("--allow-subagent cannot be combined with --allow-edit or --allow-shell");
    }
    if subagent && !project && names.is_empty() {
        return Err("--allow-subagent requires --share-project or --allow-read");
    }
    let shell_root = if shell {
        let dir = root.ok_or(USAGE)?.canonicalize().map_err(|_| USAGE)?;
        if !dir.is_dir() {
            return Err(USAGE);
        }
        Some(dir)
    } else {
        None
    };
    let instructions = if trust {
        if editable.is_some() {
            return Err("--trust-rcc cannot be combined with --allow-edit");
        }
        let mut files = files::snapshot(root.ok_or(USAGE)?, vec!["RCC.md".into()])
            .ok_or("Cannot load trusted RCC.md")?;
        let text = files
            .remove("RCC.md")
            .filter(|s| s.len() <= 16384 && !s.trim().is_empty())
            .ok_or("RCC.md must be 1..16384 bytes of text")?;
        Some(text)
    } else {
        None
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
        (Some(_), false, None, true) if trust || shell => files::Files::new(),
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
    Ok(Registry {
        instructions,
        files,
        project,
        trace,
        target,
        shell: shell_root,
        hooks,
        mcp,
        read_first: false,
        policy: Policy::new(rules),
        denials: DenialTracker::default(),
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
            }),
        );
        let shell_other_timeout = call(
            "5",
            ToolInput::Shell(rcc::Shell {
                command: "echo hi".into(),
                timeout_ms: Some(1000),
            }),
        );
        let shell_other_command = call(
            "6",
            ToolInput::Shell(rcc::Shell {
                command: "echo bye".into(),
                timeout_ms: None,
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
}
