mod anthropic;
mod approval;
mod config;
mod context;
mod edit;
mod editor;
mod events;
mod files;
mod hooks;
mod mcp;
mod permissions;
mod provider;
mod repl;
mod sandbox;
mod search;
mod session;
mod shell;
mod skills;
mod stream;
mod subagent;
mod terminal;
mod tools;
use rcc::{Call, Message, Outcome, Run, Status, Stop, Turn, run, try_run};
use std::process::ExitCode;
use tools::Tool;

fn scripted(history: &[Message]) -> Turn {
    if let Some(Message::Batch(results)) = history.last() {
        let answer = match results.first() {
            Some((_, Outcome::Content(text))) => text.clone(),
            _ => "读取失败".into(),
        };
        return Turn {
            stop: Stop::End(answer),
            calls: vec![],
        };
    }
    Turn {
        stop: Stop::Tools,
        calls: vec![Call {
            id: "c1".into(),
            input: rcc::ToolInput::Read("a.txt".into()),
        }],
    }
}

fn demo() -> Run {
    let files = std::collections::HashMap::from([("a.txt", "蓝色")]);
    run(
        "a.txt 文件里是什么颜色？",
        3,
        scripted,
        |call| {
            let rcc::ToolInput::Read(path) = &call.input else {
                return Err("Expected Read".into());
            };
            files
                .get(path.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| "找不到文件".into())
        },
        || false,
    )
}

fn online(prompt: &str, options: &[String]) -> Result<Run, &'static str> {
    let engine = Engine::new(&config::Selection::default_env()?)?;
    let mut denials = permissions::DenialTracker::default();
    ask(
        prompt,
        options,
        &engine,
        context::History::default(),
        None,
        false,
        &mut denials,
    )
}

struct Engine<P = provider::Provider> {
    provider: P,
    runtime: tokio::runtime::Runtime,
    diagnostics: events::Level,
}
impl Engine {
    fn new(selection: &config::Selection) -> Result<Self, &'static str> {
        let provider = provider::Provider::new(selection)?;
        let diagnostics = provider.diagnostics();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "Runtime unavailable")?;
        Ok(Self {
            provider,
            runtime,
            diagnostics,
        })
    }
}

use std::sync::atomic::{AtomicBool, Ordering};

// Scoped workers borrow this task's snapshot. Cancel cooperatively and join before returning.
fn interruptible<T: Send>(
    runtime: &tokio::runtime::Runtime,
    live: bool,
    stop: &AtomicBool,
    work: impl FnOnce() -> T + Send,
) -> Option<T> {
    let raw = if live {
        editor::Raw::enter().ok()
    } else {
        None
    };
    std::thread::scope(|scope| {
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        let worker = scope.spawn(move || {
            let _ = tx.send(work());
        });
        let result = runtime.block_on(async {
            tokio::select! {
                biased;
                _=tokio::signal::ctrl_c()=>(),
                _=editor::cancel(),if raw.is_some()=>(),
                result=&mut rx=>return result.ok(),
            }
            stop.store(true, Ordering::Relaxed);
            rx.await.ok()
        });
        worker.join().ok()?;
        result
    })
}

fn hook_input(call: &Call) -> String {
    match &call.input {
        rcc::ToolInput::Read(path) | rcc::ToolInput::Glob(path) | rcc::ToolInput::Grep(path) => {
            path.clone()
        }
        rcc::ToolInput::Edit(edit) => edit.file_path.clone(),
        rcc::ToolInput::Write(create) => create.file_path.clone(),
        rcc::ToolInput::Shell(shell) => shell.command.clone(),
        rcc::ToolInput::Subagent { prompt, .. } => prompt.clone(),
        rcc::ToolInput::Skill(name) => name.clone(),
        rcc::ToolInput::Mcp { name, arguments } => format!("{name} {arguments}"),
    }
}

fn ask(
    prompt: &str,
    options: &[String],
    engine: &Engine<impl provider::ChatProvider>,
    past: context::History<'_>,
    usage: Option<&mut session::Usage>,
    live: bool,
    denials: &mut permissions::DenialTracker,
) -> Result<Run, &'static str> {
    let Engine {
        runtime,
        provider,
        diagnostics,
    } = engine;
    let usage = std::cell::RefCell::new(usage);
    let stop = AtomicBool::new(false);
    let setup = if options.iter().any(|s| s == "--share-project") {
        let setup = interruptible(runtime, live, &stop, || {
            if *diagnostics == events::Level::Trace {
                eprintln!("snapshot.start");
            }
            permissions::registry(options, &|| stop.load(Ordering::Relaxed))
        })
        .ok_or("Scan worker failed")?;
        if stop.load(Ordering::Relaxed) {
            return Ok(Run {
                status: Status::Cancelled,
                history: vec![],
            });
        }
        setup
    } else {
        permissions::registry(options, &|| false)
    };
    let mut setup = setup?;
    std::mem::swap(&mut setup.denials, denials);
    let registry = std::cell::RefCell::new(setup);
    let prompt_hook = {
        let registry = registry.borrow();
        registry.hooks.user_prompt_submit(prompt, &stop)
    };
    if let Err(reason) = prompt_hook {
        let mut finished = registry.into_inner();
        std::mem::swap(&mut finished.denials, denials);
        if stop.load(Ordering::Relaxed) {
            return Ok(Run {
                status: Status::Cancelled,
                history: vec![],
            });
        }
        return Ok(Run {
            status: Status::Blocked,
            history: vec![Message::Meta(format!("Hook blocked: {reason}"))],
        });
    }
    let events = events::Sink::new(*diagnostics, live, registry.borrow().trace);
    let mut interrupt = Box::pin(tokio::signal::ctrl_c());
    let run = try_run(
        prompt,
        8,
        |history| {
            let registry = registry.borrow();
            let raw = live
                .then(editor::Raw::enter)
                .transpose()
                .map_err(|_| Status::RequestFailed)?;
            let mut output = terminal::Live::default();
            let mut emit = |s: &str| {
                if live {
                    output.push(s)
                }
            };
            events.request(history.len());
            let mut usage = usage.borrow_mut();
            let result=runtime.block_on(async {
                tokio::select! {
                    biased;
                    _=editor::cancel(),if raw.is_some()=>Err(Status::Cancelled),
                    signal = &mut interrupt => match signal {
                        Ok(()) => Err(Status::Cancelled),
                        Err(_) => Err(Status::RequestFailed),
                    },
                    result = provider.request(history,&registry,past,usage.as_deref_mut(),&mut emit) => result,
                }
            });
            drop(raw);
            if live {
                output.finish(result.is_err());
            }
            result
        },
        |calls| {
            for call in calls {
                events.tool(call, None);
            }
            let mut registry = registry.borrow_mut();
            let mut effective: Vec<Call> = calls.to_vec();
            let mut blocked: Option<(usize, String)> = None;
            let mut rewrites: Vec<(usize, serde_json::Value)> = Vec::new();
            for (index, call) in calls.iter().enumerate() {
                let mut normalize = |updated: &serde_json::Value| -> Result<String, String> {
                    let serialized = updated.to_string();
                    let parsed = match &call.input {
                        rcc::ToolInput::Mcp { name, .. } => tools::parse(name, &serialized),
                        _ => tools::parse(call.kind().name(), &serialized),
                    };
                    parsed
                        .map(|input| {
                            hook_input(&Call {
                                input,
                                ..call.clone()
                            })
                        })
                        .ok_or_else(|| "invalid updated_input".to_string())
                };
                match registry.hooks.pre_tool_use_chained(
                    call.kind().name(),
                    &hook_input(call),
                    &stop,
                    &mut normalize,
                ) {
                    Err(reason) => {
                        blocked = Some((index, reason));
                        break;
                    }
                    Ok(Some(updated)) => rewrites.push((index, updated)),
                    Ok(None) => {}
                }
            }
            if blocked.is_none() {
                for (index, updated) in rewrites {
                    let original = &calls[index];
                    let serialized = updated.to_string();
                    let parsed = match &original.input {
                        rcc::ToolInput::Mcp { name, .. } => tools::parse(name, &serialized),
                        _ => tools::parse(original.kind().name(), &serialized),
                    };
                    match parsed {
                        Some(input) => effective[index].input = input,
                        None => {
                            blocked = Some((index, "invalid updated_input".into()));
                            break;
                        }
                    }
                }
            }
            let calls: &[Call] = &effective;
            let results = if let Some((blocked_index, reason)) = &blocked {
                calls
                    .iter()
                    .enumerate()
                    .map(|(index, _)| {
                        if index == *blocked_index {
                            Outcome::Failed(format!("Hook blocked: {reason}"))
                        } else {
                            Outcome::Failed(format!(
                                "Hook blocked: batch skipped after another call's PreToolUse hook blocked: {reason}"
                            ))
                        }
                    })
                    .collect()
            } else if calls.iter().any(|c| c.kind() == rcc::Kind::Mcp) {
                if calls.len() != 1 || calls[0].kind() != rcc::Kind::Mcp {
                    return calls
                        .iter()
                        .map(|_| Outcome::Failed("Submit MCP call alone".into()))
                        .collect();
                }
                let call = &calls[0];
                let decision = registry.decision_call(call);
                let outcome = match registry.precheck(call) {
                    Err(outcome) => outcome,
                    Ok(()) => match registry
                        .prepare_mcp(calls, decision != permissions::Decision::Allow)
                    {
                        Err(e) if e == crate::approval::CANCELLED => Outcome::Cancelled,
                        Err(e) => Outcome::Failed(e.into()),
                        Ok(()) => {
                            let rcc::ToolInput::Mcp { name, arguments } = &call.input else {
                                return vec![Outcome::Failed("Requires approval".into())];
                            };
                            match registry.mcp.call(runtime, name, arguments, live, &stop) {
                                Ok(text) => Outcome::Content(text),
                                Err(crate::mcp::CallFailure::Cancelled) => Outcome::Cancelled,
                                Err(crate::mcp::CallFailure::Timeout) => {
                                    Outcome::Failed("MCP request timed out".into())
                                }
                                Err(crate::mcp::CallFailure::Failed(message)) => {
                                    Outcome::Failed(message)
                                }
                            }
                        }
                    },
                };
                registry.finish(call, &outcome);
                vec![outcome]
            } else if calls.iter().any(|c| c.kind() == rcc::Kind::Subagent) {
                if calls.len() != 1 || calls[0].kind() != rcc::Kind::Subagent {
                    return calls
                        .iter()
                        .map(|_| Outcome::Failed("Submit Subagent alone".into()))
                        .collect();
                }
                let call = &calls[0];
                let decision = registry.decision_call(call);
                let outcome = match registry.precheck(call) {
                    Err(outcome) => outcome,
                    Ok(()) => match registry
                        .prepare_subagent(calls, decision != permissions::Decision::Allow)
                    {
                        Err(e) if e == crate::approval::CANCELLED => Outcome::Cancelled,
                        Err(e) => Outcome::Failed(e.into()),
                        Ok(()) => {
                            let child = registry.readonly_child();
                            let mut usage = usage.borrow_mut();
                            subagent::run(
                                call,
                                runtime,
                                provider,
                                child,
                                live,
                                &stop,
                                usage.as_deref_mut(),
                            )
                        }
                    },
                };
                registry.finish(call, &outcome);
                vec![outcome]
            } else if calls
                .iter()
                .any(|c| matches!(c.kind(), rcc::Kind::Edit | rcc::Kind::Write))
            {
                registry.batch(calls, &stop)
            } else if calls.iter().any(|c| c.kind() == rcc::Kind::Shell) {
                if calls.len() != 1 || calls[0].kind() != rcc::Kind::Shell {
                    registry.batch(calls, &stop)
                } else {
                    let call = &calls[0];
                    let decision = registry.decision_call(call);
                    let outcome = match registry.precheck(call) {
                        Err(outcome) => outcome,
                        Ok(()) => match registry
                            .prepare_shell(calls, decision != permissions::Decision::Allow)
                        {
                            Err(e) if e == crate::approval::CANCELLED => Outcome::Cancelled,
                            Err(e) => Outcome::Failed(e.into()),
                            Ok(()) => {
                                let result = {
                                    let registry = &*registry;
                                    interruptible(runtime, live, &stop, || {
                                        registry.execute_shell(call, &stop)
                                    })
                                };
                                result.unwrap_or(Outcome::Cancelled)
                            }
                        },
                    };
                    registry.finish(call, &outcome);
                    vec![outcome]
                }
            } else {
                let registry = &mut *registry;
                interruptible(runtime, live, &stop, || registry.batch(calls, &stop))
                    .unwrap_or_else(|| calls.iter().map(|_| Outcome::Cancelled).collect())
            };
            for (call, result) in calls.iter().zip(&results) {
                events.tool(call, Some(result));
            }
            if blocked.is_none() {
                for (call, result) in calls.iter().zip(&results) {
                    let outcome = match result {
                        Outcome::Content(_) => "ok".to_string(),
                        Outcome::Failed(message) => format!("failed: {message}"),
                        Outcome::Cancelled => "cancelled".to_string(),
                        Outcome::InvalidStop => "invalid_stop".to_string(),
                        Outcome::BudgetExhausted => "budget_exhausted".to_string(),
                    };
                    for warning in registry
                        .hooks
                        .post_tool_use(call.kind().name(), &outcome, &stop)
                    {
                        eprintln!("Hook warning: {warning}");
                    }
                }
            }
            results
        },
        |answer| {
            let registry = registry.borrow();
            let hooks = &registry.hooks;
            match interruptible(runtime, live, &stop, || hooks.stop(answer, &stop)) {
                Some(Ok(())) => Ok(()),
                Some(Err(reason)) => Err(reason),
                None => Err("cancelled".to_string()),
            }
        },
        || stop.load(Ordering::Relaxed),
    );
    if run.status != Status::Complete
        && run.history.iter().any(|msg| match msg {
            Message::Batch(items) | Message::AnnotatedBatch(_, items) => {
                items.iter().any(|(c, r)| {
                    matches!(c.kind(), rcc::Kind::Edit | rcc::Kind::Write)
                        && matches!(r, Outcome::Content(_))
                })
            }
            _ => false,
        })
    {
        eprintln!(
            "Partial completion: approved changes already applied. Check the checkpoint before retrying."
        );
    }
    if run.status != Status::Complete
        && run.history.iter().any(|msg| match msg {
            Message::Batch(items) | Message::AnnotatedBatch(_, items) => items
                .iter()
                .any(|(c, r)| c.kind() == rcc::Kind::Shell && matches!(r, Outcome::Content(_))),
            _ => false,
        })
    {
        eprintln!(
            "Partial completion: an approved Shell command already ran; review its output before retrying."
        );
    }
    let mut finished = registry.into_inner();
    std::mem::swap(&mut finished.denials, denials);
    Ok(run)
}

const USAGE: &str = "Usage: rcc demo | rcc glob PATTERN --root DIR | rcc grep REGEX --root DIR
       rcc [chat] [--plain] [--resume [ID|PATH] | --no-save] [--history-budget N] [file options]
       rcc sessions | rcc sessions prune KEEP [--dry-run] [--older-than DAYS] | rcc --resume [ID|PATH] | rcc doctor | rcc models
       --resume ID|PATH loads a saved session for this directory; PATH may be a snapshot written by /save PATH.
       (sessions prune KEEP deletes oldest sessions for this directory, KEEP 0..=100000; busy sessions are skipped; each deleted session takes its <.lock> sidecar with it and sidecars without a log are reclaimed; --dry-run only reports counts; --older-than DAYS (1..=36500) only deletes sessions whose last recorded pair is older than that many 24-hour periods, while still keeping the newest KEEP sessions and the current session)
       rcc mcp [--config FILE] [status | list | schema openai|anthropic | call SERVER.TOOL TEXT]
       rcc skills [--trust-skills DIR] [NAME]    (offline list or preview)
       rcc skill [--trust-skills DIR] NAME [--ref NAME.md] [TASK]
       rcc chat [--trust-skills DIR] [--trust-hooks DIR] [--rules FILE] [--trust-rules DIR] [--rules-audit FILE]    (enable project skills/hooks or rules for this chat)
       rcc -p PROMPT [--trace-tools] [--trust-skills DIR] [--root DIR [--trust-rcc] [--allow-read FILE ... | --share-project [--allow-subagent] | --allow-edit FILE | --allow-shell [--sandbox]] [--mcp-config FILE] [--trust-hooks DIR] [--rules FILE] [--trust-rules DIR] [--rules-audit FILE]]
--trust-skills DIR exposes DIR/.rcc/skills to the model for this chat: the system prompt lists names and descriptions, and the Skill tool loads one body on demand (max 32 KiB). Untrusted project dirs are not indexed; skills are unavailable with --allow-edit or --allow-shell.
--root DIR auto-sends DIR/RCC.md as project preferences when present (1..16384 bytes UTF-8 regular file); set RCC_NO_RCC=1 to disable. A deny-only DIR/.rcc/rules.json is also discovered automatically for --root runs unless --trust-rules is given; allow or ask rules there require --trust-rules, and RCC_NO_PROJECT_RULES=1 skips the discovery (0/1; other values rejected before any model request). --trust-rcc is accepted as a compatibility flag. RCC.md does not grant tool permissions and may be combined with --allow-edit.
--trust-hooks DIR loads DIR/.rcc/hooks.json (PreToolUse/PostToolUse/Stop/UserPromptSubmit; event JSON on stdin up to 16 KiB; optional timeout_ms 100..30000, default 5s; optional total_timeout_ms 100..300000 is shared across all hook events and same-batch calls of one question, counting hook runtime only; 32 KiB output cap; PreToolUse allow may return updated_input arguments, validated before execution; UserPromptSubmit fails closed before the model request and blocks the prompt without sending it).
--allow-subagent enables one synchronous read-only Subagent tool on top of --share-project or --allow-read; fresh context, 8 KiB summary; child token usage counts toward the parent turn's /usage totals. The flag alone runs without a prompt, while an ask rule for Subagent previews the prompt and requires six-digit approval before the child starts.
--mcp-config FILE loads explicit stdio MCP servers; every mcp__server__tool call requires approval and returns at most 16 KiB. In the enhanced terminal, ESC cancels an in-flight MCP handshake, tool list, or call.
--rules FILE adds target-scoped allow/ask/deny rules for already enabled tools; matches file paths, commands or tool names by glob; Allow skips six-digit approval for Edit/Write/Shell/Mcp, and Ask adds approval for Edit/Write/Shell/Mcp/Subagent and for Read before the file is read (Glob/Grep/Skill still reject ask); Deny always wins. Glob/Grep rules filter actual candidate files by path (Deny hides; Allow rules act as allow-list).
--trust-rules DIR loads DIR/.rcc/rules.json as a trusted project rule source; merged with --rules FILE using Deny > Ask > Allow; chat revokes it on /clear, model switch and resume.
User-level ~/.rcc/rules.json (LOCALAPPDATA on Windows) is auto-loaded when present, validated strictly and merged with CLI/project rules under the same precedence; set RCC_NO_USER_RULES=1 to skip it (0/1; other values rejected before any model request).
--rules-audit FILE appends one JSONL precheck record plus one result record per tool call (phase/tool/bounded target/base/decision/repeated_denial/status; a failed call adds its bounded reason as message); rejects links/non-files; precheck write failure fails closed, result write failure warns only. Appends hold an exclusive <FILE>.lock sidecar; set RCC_AUDIT_ROTATE_BYTES=1024..=1073741824 to rotate FILE before a write that would exceed the limit (0/unset disables; other values rejected before any model request), and RCC_AUDIT_ROTATE_GENERATIONS=1..=16 (default 1) to keep that many numbered backups FILE.1..FILE.N; other values rejected before any model request.
       rcc edit FILE --root DIR OLD NEW [--all] [--apply]
       rcc write FILE --root DIR CONTENT [--apply]
       rcc restore FILE --root DIR CHECKPOINT [--apply]
--share-project shares a read-only snapshot. --allow-edit shares one file and prompts before each change.
--allow-shell [--sandbox] runs one foreground command per turn in DIR after a six-digit confirmation (100..60000 ms timeout, 32 KiB per stream, 4 MiB combined output cap; exceeding it terminates the process tree). Without --sandbox there is no OS sandbox; --sandbox uses a Windows Job Object (512 MiB job memory, 32 processes, kill-on-close) plus Low integrity (writes outside DIR denied; TEMP/TMP redirected to DIR\\.rcc-sandbox-tmp; msys/Cygwin programs and HKCU writes do not work) or Linux Landlock (writes restricted to DIR; TMPDIR redirected to DIR\\.rcc-sandbox-tmp). Captured stdout/stderr that is not UTF-8 is decoded with the console output code page (the one cmd.exe and native tools print in), then with the OEM and ANSI ones when they are double-byte; text decoded with a single-byte code page is followed by a line saying so, because that decode is a guess.
Local edit/write/restore preview only unless --apply is given.";
fn print_safe(text: &str) {
    let safe: String = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    println!("{safe}");
}
fn main() -> ExitCode {
    let Ok(args): Result<Vec<_>, _> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<Result<_, _>>()
    else {
        eprintln!("Invalid argument");
        return ExitCode::from(2);
    };
    if args.first().is_none_or(|cmd| {
        matches!(
            cmd.as_str(),
            "chat" | "--resume" | "sessions" | "--no-save" | "--plain"
        )
    }) {
        return match repl::start(&args) {
            Ok(code) => ExitCode::from(code),
            Err(msg) => {
                eprintln!("{msg}");
                ExitCode::from(2)
            }
        };
    }
    let result = match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => {
            println!(
                "{USAGE}\n\nRCC_PROVIDER=openai (default) or anthropic. Set OPENAI_MODEL + OPENAI_API_KEY or ANTHROPIC_MODEL + ANTHROPIC_API_KEY.\nEach --allow-read shares a UTF-8 file (max 64 KiB) with the configured model.\n最多授权 8 个文件，文件名和内容可能发送给模型。请勿授权含密钥的文件。"
            );
            return ExitCode::SUCCESS;
        }
        [flag] if flag == "--version" => {
            println!("rcc {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        [cmd] if cmd == "demo" => demo(),
        [cmd, rest @ ..] if cmd == "mcp" => {
            return match mcp::cli(rest) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(e.code())
                }
            };
        }
        [cmd, rest @ ..] if matches!(cmd.as_str(), "skills" | "skill") => {
            match skills::cli(rest, cmd == "skill").and_then(|prompt| {
                prompt
                    .map(|s| online(&s, &["--no-skill-discovery".to_string()]))
                    .transpose()
            }) {
                Ok(None) => return ExitCode::SUCCESS,
                Ok(Some(run)) => run,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
            }
        }
        [cmd] if cmd == "models" => {
            config::list();
            return ExitCode::SUCCESS;
        }
        [cmd] if cmd == "doctor" => {
            return if config::doctor(
                config::Selection::default_env().as_ref().map_err(|e| *e),
                permissions::rcc_state(&[]),
            ) {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            };
        }
        [cmd, ..] if matches!(cmd.as_str(), "edit" | "write" | "restore") => {
            return match edit::local(&args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(msg) => {
                    eprintln!("{msg}");
                    ExitCode::from(2)
                }
            };
        }
        [cmd, pattern, flag, root]
            if matches!(cmd.as_str(), "glob" | "grep") && flag == "--root" =>
        {
            match files::project(root.as_ref())
                .map_err(String::from)
                .and_then(|files| search::search(&files, cmd == "glob", pattern))
            {
                Ok(text) => {
                    print_safe(&text);
                    return ExitCode::SUCCESS;
                }
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::from(2);
                }
            }
        }
        [flag, prompt, options @ ..] if flag == "-p" && !prompt.trim().is_empty() => {
            match online(prompt, options) {
                Ok(run) => run,
                Err(msg) => {
                    eprintln!("{msg}");
                    return ExitCode::from(2);
                }
            }
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match (result.status, result.history.last()) {
        (Status::Complete, Some(Message::Answer(text))) => {
            print_safe(text);
            ExitCode::SUCCESS
        }
        (Status::Blocked, Some(Message::Meta(reason))) => {
            eprintln!("{reason}");
            ExitCode::from(2)
        }
        (status, _) => {
            eprintln!("{status}");
            ExitCode::from(status.exit_code())
        }
    }
}
