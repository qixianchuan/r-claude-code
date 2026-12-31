use crate::{
    Engine, USAGE, ask,
    permissions::DenialTracker,
    print_safe,
    session::{self, Session, Usage},
    tools::Tool,
};
use rcc::{Message, Outcome, Status};
use std::io::{self, IsTerminal, Write};

type Result<T> = std::result::Result<T, &'static str>;
const HELP: &str = "/help  /history  /usage  /sessions  /resume [ID]  /save  /clear  /exit\n/mcp [status | list | schema openai|anthropic | call demo.echo TEXT]  In-memory demo\n/save  Retry writing a session that fell back to memory after a save failure\nEnd a line with \\ to continue. /clear starts a new session and drops file access.";

fn sessions() -> Result<()> {
    let entries = session::list()?;
    if entries.is_empty() {
        println!("No sessions");
    }
    for (_, id, count, summary) in entries {
        print_safe(&format!("{id}\t{count}\t{summary}"));
    }
    Ok(())
}

fn input() -> Result<Option<String>> {
    let mut text = String::new();
    loop {
        if io::stdin().is_terminal() {
            eprint!("{}", if text.is_empty() { "> " } else { "... " });
            io::stderr().flush().map_err(|_| "Cannot prompt")?;
        }
        use std::io::{BufRead, Read};
        let mut line = Vec::new();
        let mut stdin = io::stdin().lock();
        if (&mut stdin)
            .take(65539)
            .read_until(b'\n', &mut line)
            .map_err(|_| "Input error")?
            == 0
        {
            return Ok(None);
        }
        if line.len() == 65539 && !line.ends_with(b"\n") {
            stdin.skip_until(b'\n').map_err(|_| "Input error")?;
        }
        let line = std::str::from_utf8(&line)
            .map_err(|_| "Expected UTF-8 input")?
            .trim_end_matches(['\r', '\n']);
        if text.len() + line.len() > 65536 {
            return Err("Input exceeds 64 KiB; task not sent");
        }
        if let Some(part) = line.strip_suffix('\\') {
            text.push_str(part);
            text.push('\n');
        } else {
            text.push_str(line);
            return Ok(Some(text));
        }
    }
}

fn candidate(id: Option<&str>, selected: &crate::config::Selection) -> Result<Session> {
    let next = Session::resume(id)?;
    let url = crate::config::Config::service_url(selected)?;
    next.verify((url.as_str(), &selected.model))?;
    Ok(next)
}

#[derive(Default)]
struct Scope {
    compact: bool,
    options: Vec<String>,
}

pub fn start(args: &[String]) -> Result<u8> {
    if args == ["sessions"] {
        return sessions().map(|_| 0);
    }
    let mut last_exit = 0;
    let mut args = args.iter().peekable();
    if args.peek().is_some_and(|s| s.as_str() == "chat") {
        args.next();
    }
    let mut save = true;
    let mut selected = crate::config::Selection::default_env()?;
    let mut engine: Option<Engine> = None;
    let mut live = crate::editor::supported();
    let mut plain = false;
    let mut resume = None;
    let mut budget = 8192;
    let mut options = vec![];
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--no-save" => save = false,
            "--trust-skills" if !options.iter().any(|s| s == "--trust-skills") => {
                let path = std::path::Path::new(args.next().ok_or(USAGE)?);
                if !path.is_dir() {
                    return Err("Invalid project skills directory");
                }
                options.push("--trust-skills".into());
                options.push(path.to_string_lossy().into_owned());
            }
            "--plain" => {
                live = false;
                plain = true;
            }
            "--resume" if resume.is_none() => {
                resume = Some(args.next_if(|id| !id.starts_with('-')).map(String::as_str))
            }
            "--history-budget" => budget = args.next().ok_or(USAGE)?.parse().map_err(|_| USAGE)?,
            "--root" | "--allow-read" | "--allow-edit" => {
                options.push(flag.clone());
                options.push(args.next().ok_or(USAGE)?.clone());
            }
            "--mcp-config" if !options.iter().any(|s| s == "--mcp-config") => {
                options.push(flag.clone());
                options.push(args.next().ok_or(USAGE)?.clone());
            }
            "--rules" if !options.iter().any(|s| s == "--rules") => {
                let path = std::path::Path::new(args.next().ok_or(USAGE)?);
                crate::permissions::Rules::load(path)?;
                options.push("--rules".into());
                options.push(path.to_string_lossy().into_owned());
            }
            "--trust-rules" if !options.iter().any(|s| s == "--trust-rules") => {
                let path = std::path::Path::new(args.next().ok_or(USAGE)?);
                crate::permissions::Rules::load_project(path)?;
                options.push("--trust-rules".into());
                options.push(path.to_string_lossy().into_owned());
            }
            "--rules-audit" if !options.iter().any(|s| s == "--rules-audit") => {
                let path = std::path::Path::new(args.next().ok_or(USAGE)?);
                crate::permissions::check_audit_path(path)?;
                options.push("--rules-audit".into());
                options.push(path.to_string_lossy().into_owned());
            }
            "--trust-hooks" if !options.iter().any(|s| s == "--trust-hooks") => {
                let path = std::path::Path::new(args.next().ok_or(USAGE)?);
                if !path.is_dir() {
                    return Err("Invalid hooks directory");
                }
                crate::hooks::Hooks::load(path)?;
                options.push("--trust-hooks".into());
                options.push(path.to_string_lossy().into_owned());
            }
            "--trace-tools" | "--share-project" | "--trust-rcc" | "--allow-shell"
            | "--allow-subagent" => options.push(flag.clone()),
            _ => return Err(USAGE),
        }
    }
    crate::permissions::Rules::load_user()?;
    let mut current = if let Some(id) = resume {
        if !save || !options.is_empty() {
            return Err("Resume without file flags or --no-save");
        }
        candidate(id, &selected)?
    } else {
        Session::default()
    };
    if save {
        eprintln!("Chat saved locally as plaintext. Use --no-save for memory only.");
    }
    if resume.is_some() {
        eprintln!("Resumed: {} (no file access)", current.id());
    }
    if io::stdin().is_terminal() {
        eprintln!("rcc · /help");
    }
    let mut scope = Scope {
        compact: false,
        options,
    };
    let mut denials = DenialTracker::default();
    loop {
        let Scope { compact, options } = &mut scope;
        let line = if live {
            crate::terminal::status(&current, options, budget, &selected.label());
            match crate::editor::input(&current.pairs) {
                Ok(line) => line,
                Err(_) => {
                    live = false;
                    eprintln!("Enhanced terminal unavailable; plain mode");
                    input()?
                }
            }
        } else {
            input()?
        };
        let Some(question) = line else { break };
        let trimmed = question.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut expanded = None;
        if trimmed.starts_with('/') {
            let words = trimmed.split_whitespace().collect::<Vec<_>>();
            match words.as_slice() {
                ["/exit"] => break,
                ["/mcp", ..] => {
                    let rest = trimmed[4..].trim();
                    let args = if let Some(tail) = rest.strip_prefix("call ") {
                        let (tool, text) = tail
                            .trim_start()
                            .split_once(char::is_whitespace)
                            .unwrap_or((tail, ""));
                        vec!["call".to_string(), tool.to_string(), text.to_string()]
                    } else {
                        rest.split_whitespace().map(str::to_owned).collect()
                    };
                    if let Err(e) = crate::mcp::cli(&args) {
                        eprintln!("{e}");
                        if !io::stdin().is_terminal() {
                            last_exit = e.code();
                        }
                    } else if !io::stdin().is_terminal() {
                        last_exit = 0;
                    }
                }
                ["/skills"] | ["/skills", _] => {
                    let skill_root = crate::skills::trusted_root(options);
                    if let Err(e) = crate::skills::show(skill_root, words.get(1).copied()) {
                        eprintln!("{e}");
                    }
                }
                ["/skill", ..] => {
                    let skill_root = crate::skills::trusted_root(options);
                    match crate::skills::expand(skill_root, &trimmed["/skill".len()..], options) {
                        Ok(text) => expanded = Some(text),
                        Err(e) => eprintln!("{e}"),
                    }
                }
                ["/help"] => println!(
                    "{HELP}\n/skills [NAME]  List or preview offline; /skill NAME [--ref NAME.md] [task]  Send skill and task\n/doctor  Check local configuration without contacting the model\n/models  Local configurations; /model [openai|anthropic][:id]  Switch with fresh history and no file access\n/context  Show estimated budget; /compact [off]  Local history excerpts\nInteractive: Up/Down history, Tab completion, F2 toggles multiline paste, Esc clears or cancels a request, Ctrl+D exits."
                ),
                ["/models"] => crate::config::list(),
                ["/model"] => println!("{}", selected.label()),
                ["/model", alias] => {
                    let next = crate::config::Selection::parse(alias).and_then(|s| {
                        crate::config::Config::load(&s)?;
                        Ok(s)
                    });
                    match next {
                        Err(msg) => eprintln!("{msg}; model unchanged"),
                        Ok(s) if s == selected => println!("{} (unchanged)", selected.label()),
                        Ok(s) => {
                            selected = s;
                            engine = None;
                            current = Session::default();
                            scope = Scope::default();
                            denials = DenialTracker::default();
                            println!("{} (new session; no file access)", selected.label());
                        }
                    }
                }
                ["/context"] | ["/compact"] | ["/compact", "off"] => {
                    if words[0] == "/compact" {
                        *compact = words.len() == 1;
                    }
                    let window = crate::context::window()?;
                    let preview = crate::context::History {
                        pairs: &current.pairs,
                        budget,
                        compact: *compact,
                    }
                    .preview(window);
                    let last = current.pairs.last().map_or(0, |p| p.usage.last.input);
                    let limit = crate::context::capacity(window);
                    let basis = if last > 0 { last } else { preview.input };
                    let percent = crate::context::budget_percent(basis, limit);
                    let hint = crate::context::budget_hint(percent);
                    let rcc_loaded = matches!(
                        crate::permissions::rcc_state(options),
                        crate::permissions::RccStatus::Loaded { .. }
                    );
                    println!(
                        "window={window} input_limit={limit} history_budget={budget} mode={} history_estimate={} complete_pairs={} excerpts={} last_request_estimate={last} context_percent={percent}% context_hint={hint} trust_rcc={rcc_loaded}",
                        if *compact { "compact" } else { "auto" },
                        preview.input,
                        preview.kept,
                        preview.excerpts,
                    );
                }
                ["/doctor"] => {
                    crate::config::doctor(Ok(&selected), crate::permissions::rcc_state(options));
                }
                ["/history"] => {
                    for (i, p) in current.pairs.iter().enumerate() {
                        print_safe(&format!("{}: {}", i + 1, p.question));
                    }
                }
                ["/usage"] => {
                    let mut tokens = 0u64;
                    let mut missing = 0u64;
                    for p in &current.pairs {
                        tokens = tokens.saturating_add(p.usage.tokens);
                        missing = missing.saturating_add(p.usage.missing);
                    }
                    println!(
                        "reported_tokens={tokens} missing_requests={missing} history_pairs={}/{} estimated_budget={budget}",
                        current.context(budget).len(),
                        current.pairs.len()
                    );
                }
                ["/clear"] => {
                    scope = Scope::default();
                    denials = DenialTracker::default();
                    current = Session::default();
                    eprintln!("Cleared; no file access");
                }
                ["/sessions"] => sessions()?,
                ["/resume"] | ["/resume", _] if save => {
                    let latest = if words.len() == 1 {
                        Session::latest().ok()
                    } else {
                        None
                    };
                    let id = words.get(1).copied().or(latest.as_deref());
                    if id == Some(current.id()) {
                        scope = Scope::default();
                        denials = DenialTracker::default();
                        eprintln!("Current session; no file access");
                        continue;
                    }
                    match candidate(id, &selected) {
                        Ok(next) => {
                            scope = Scope::default();
                            denials = DenialTracker::default();
                            current = next;
                            eprintln!("Resumed: {} (no file access)", current.id());
                        }
                        Err(e) => eprintln!("{e}"),
                    }
                }
                ["/save"] => {
                    if !save {
                        eprintln!("Saving is disabled by --no-save");
                    } else if !current.degraded() {
                        eprintln!("Session is already being saved");
                    } else if let Some(client) = &engine {
                        // `retry_save` prints the outcome; interactive commands keep the exit code.
                        let _ = current.retry_save(client.provider.identity());
                    }
                }
                _ => eprintln!("Unknown or unavailable command; use /help"),
            }
            if expanded.is_none() {
                continue;
            }
        }
        if current.full() {
            if io::stdin().is_terminal() {
                eprintln!("Session at 100000 pairs; use /clear");
                continue;
            }
            return Err("Session at 100000 pairs; start a new session");
        }
        let client = match &engine {
            Some(c) => c,
            None => engine.insert(Engine::new(&selected)?),
        };
        current.verify(client.provider.identity())?;
        let mut usage = Usage::default();
        let past = crate::context::History {
            pairs: &current.pairs,
            budget,
            compact: scope.compact,
        };
        let run = ask(
            expanded.as_deref().unwrap_or(&question),
            &scope.options,
            client,
            past,
            Some(&mut usage),
            live,
            &mut denials,
        )?;
        if !io::stdin().is_terminal() {
            last_exit = run.status.exit_code();
        }
        let mut tools = Vec::new();
        let mut outcomes = Vec::new();
        for message in &run.history {
            let (Message::Batch(items) | Message::AnnotatedBatch(_, items)) = message else {
                continue;
            };
            for (call, outcome) in items {
                let name = call.kind().name();
                if !tools.iter().any(|t: &String| t.as_str() == name) {
                    tools.push(name.to_string());
                }
                let status = match outcome {
                    Outcome::Content(_) => "ok",
                    Outcome::Failed(_) => "failed",
                    Outcome::Cancelled => "cancelled",
                    Outcome::InvalidStop => "invalid_stop",
                    Outcome::BudgetExhausted => "budget_exhausted",
                };
                if outcomes.len() < 16 {
                    outcomes.push(format!("{name}:{status}"));
                }
            }
        }
        let meta = session::PairMeta {
            tools,
            result_summary: (!outcomes.is_empty()).then(|| outcomes.join(", ")),
            compressed: usage.last.excerpts > 0,
        };
        match (run.status, run.history.into_iter().last()) {
            (Status::Complete, Some(Message::Answer(answer))) => {
                if plain {
                    print_safe(&answer);
                } else if !live {
                    crate::terminal::answer(&answer);
                }
                current.remember_with_meta(
                    question,
                    answer,
                    usage,
                    save,
                    client.provider.identity(),
                    meta,
                )?;
            }
            (status, _) => eprintln!("{status}; turn not saved"),
        }
    }
    Ok(last_exit)
}
