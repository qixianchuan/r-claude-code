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
const HELP: &str = "/help  /history  /usage  /sessions  /resume [ID|PATH]  /save [PATH]  /export PATH  /clear  /exit\n/mcp [status | list | schema openai|anthropic | call demo.echo TEXT]  In-memory demo\n/save  Retry writing a session that fell back to memory after a save failure\n/save PATH  Save the current transcript as a new session file (resume with --resume PATH)\n/export PATH  Write the current transcript as Markdown to a new file\n/sessions prune KEEP [--dry-run] [--older-than DAYS]  Delete old sessions for this directory (current session always kept; sidecar locks go with them)\nEnd a line with \\ to continue. /clear starts a new session and drops file access.";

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

struct PruneArgs {
    keep: usize,
    dry_run: bool,
    older_than: Option<u64>,
}

fn parse_prune<'a>(args: impl Iterator<Item = &'a str>) -> Option<PruneArgs> {
    let mut args = args;
    let keep = args
        .next()?
        .parse::<usize>()
        .ok()
        .filter(|k| *k <= 100_000)?;
    let mut dry_run = false;
    let mut older_than = None;
    while let Some(arg) = args.next() {
        match arg {
            "--dry-run" if !dry_run => dry_run = true,
            "--older-than" if older_than.is_none() => {
                let days = args.next()?.parse::<u64>().ok()?;
                if !(1..=36_500).contains(&days) {
                    return None;
                }
                older_than = Some(days);
            }
            _ => return None,
        }
    }
    Some(PruneArgs {
        keep,
        dry_run,
        older_than,
    })
}

fn print_prune(
    keep: usize,
    dry_run: bool,
    older_than: Option<u64>,
    current: Option<&str>,
) -> Result<()> {
    let result = match older_than {
        Some(days) => session::prune_older(keep, current, days, dry_run),
        None if dry_run => session::prune_dry_run(keep, current),
        None => session::prune(keep, current),
    };
    match result {
        Ok((removed, kept, skipped)) => {
            let verb = if dry_run { "Would remove" } else { "Removed" };
            print_safe(&format!(
                "{verb} {removed} sessions (kept {kept}, skipped {skipped} busy)"
            ));
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn prune_cli(keep: &str, flags: &[String]) -> Result<u8> {
    let Some(parsed) = parse_prune(std::iter::once(keep).chain(flags.iter().map(String::as_str)))
    else {
        return Err(USAGE);
    };
    print_prune(parsed.keep, parsed.dry_run, parsed.older_than, None)?;
    Ok(0)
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

fn same_file(arg: &str, path: &std::path::Path) -> bool {
    match (std::fs::canonicalize(arg), std::fs::canonicalize(path)) {
        (Ok(arg), Ok(path)) => arg == path,
        _ => false,
    }
}

fn candidate(id: Option<&str>, selected: &crate::config::Selection) -> Result<Session> {
    let next = Session::resume(id)?;
    let url = crate::config::Config::service_url(selected)?;
    next.verify((url.as_str(), &selected.model))?;
    Ok(next)
}

#[derive(Default)]
struct SummaryState {
    upto: usize,
    excerpt: String,
}

#[derive(Default)]
struct Scope {
    compact: bool,
    summary: Option<SummaryState>,
    pending_usage: Usage,
    options: Vec<String>,
}

fn show_context(
    current: &Session,
    budget: usize,
    compact: bool,
    summary: Option<&SummaryState>,
    options: &[String],
) -> Result<()> {
    let window = crate::context::window()?;
    let summary_ref = summary.map(|s| crate::context::SummaryRef {
        text: &s.excerpt,
        upto: s.upto,
    });
    let preview = crate::context::History {
        pairs: &current.pairs,
        budget,
        compact,
        summary: summary_ref,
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
    let mode = if !compact {
        "auto"
    } else if summary.is_some() {
        "compact+model"
    } else {
        "compact"
    };
    let summary_fields = summary
        .map(|s| {
            format!(
                " summary_pairs={} summary_tokens={} summary_used={}",
                s.upto,
                crate::context::estimate(&s.excerpt),
                preview.summary
            )
        })
        .unwrap_or_default();
    println!(
        "window={window} input_limit={limit} history_budget={budget} mode={mode} history_estimate={} complete_pairs={} excerpts={} last_request_estimate={last} context_percent={percent}% context_hint={hint} trust_rcc={rcc_loaded}{summary_fields}",
        preview.input, preview.kept, preview.excerpts,
    );
    Ok(())
}

fn summarize(
    engine: &mut Option<Engine>,
    selected: &crate::config::Selection,
    prompt: &str,
) -> std::result::Result<(String, Option<u64>), String> {
    let client = match engine {
        Some(client) => client,
        None => {
            let client = Engine::new(selected).map_err(str::to_string)?;
            engine.insert(client)
        }
    };
    let provider = &client.provider;
    let runtime = &client.runtime;
    runtime
        .block_on(async move {
            tokio::select! {
                biased;
                signal = tokio::signal::ctrl_c() => match signal {
                    Ok(()) => Err(Status::Cancelled),
                    Err(_) => Err(Status::RequestFailed),
                },
                result = provider.summarize(prompt) => result,
            }
        })
        .map_err(|status| status.to_string())
}

fn fresh_summary(
    engine: &mut Option<Engine>,
    selected: &crate::config::Selection,
    pairs: &[session::Pair],
    budget: usize,
) -> std::result::Result<(String, Option<u64>, usize), String> {
    let old_count = pairs.len().saturating_sub(2);
    let prompt = crate::context::summary_prompt(pairs, budget)
        .ok_or_else(|| "prompt does not fit".to_string())?;
    let (text, tokens) = summarize(engine, selected, &prompt)?;
    Ok((text, tokens, old_count))
}

pub fn start(args: &[String]) -> Result<u8> {
    if args.first().is_some_and(|s| s == "sessions") {
        return match args {
            [cmd] if cmd == "sessions" => sessions().map(|_| 0),
            [cmd, sub, keep, flags @ ..] if cmd == "sessions" && sub == "prune" => {
                prune_cli(keep, flags)
            }
            _ => Err(USAGE),
        };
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
            "--trace-tools" | "--share-project" | "--trust-rcc" | "--allow-shell" | "--sandbox"
            | "--allow-subagent" => options.push(flag.clone()),
            _ => return Err(USAGE),
        }
    }
    crate::permissions::Rules::load_user()?;
    if !options.iter().any(|s| s == "--trust-rules") {
        let root = options
            .windows(2)
            .find(|pair| pair[0] == "--root")
            .map(|pair| std::path::PathBuf::from(&pair[1]));
        crate::permissions::Rules::load_project_auto(root.as_deref())?;
    }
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
        options,
        ..Scope::default()
    };
    let mut denials = DenialTracker::default();
    loop {
        let Scope {
            compact,
            summary,
            pending_usage,
            options,
        } = &mut scope;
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
                    "{HELP}\n/skills [NAME]  List or preview offline; /skill NAME [--ref NAME.md] [task]  Send skill and task\n/doctor  Check local configuration without contacting the model\n/models  Local configurations; /model [openai|anthropic][:id]  Switch with fresh history and no file access\n/context  Show estimated budget; /compact [off|model [refresh]]  Local excerpts or opt-in model summary/merge/refresh\nInteractive: Up/Down history, Tab completion, F2 toggles multiline paste, Esc clears or cancels a request, Ctrl+D exits."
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
                ["/compact", "model"] => {
                    *compact = true;
                    let old_count = current.pairs.len().saturating_sub(2);
                    if old_count == 0 {
                        *summary = None;
                        eprintln!("No older pairs to summarize; using local excerpts");
                    } else {
                        let window = crate::context::window()?;
                        let prompt_budget = crate::context::summary_budget(window);
                        let previous = summary.as_ref().map(|s| {
                            (
                                s.upto,
                                crate::context::model_summary_body(&s.excerpt).map(str::to_owned),
                            )
                        });
                        match previous {
                            Some((upto, _)) if old_count <= upto => {
                                println!("Model summary already covers all older pairs");
                            }
                            Some((upto, Some(body))) => {
                                let newer = &current.pairs[upto..old_count];
                                match crate::context::merge_prompt(&body, newer, prompt_budget) {
                                    Some(prompt) => {
                                        match summarize(&mut engine, &selected, &prompt) {
                                            Ok((text, tokens)) => {
                                                pending_usage.record(tokens);
                                                match crate::context::model_excerpt(&text) {
                                                    Some(excerpt) => {
                                                        *summary = Some(SummaryState {
                                                            upto: old_count,
                                                            excerpt,
                                                        });
                                                        println!(
                                                            "Model summary updated: {} newer pairs merged ({old_count} older pairs summarized)",
                                                            old_count - upto
                                                        );
                                                    }
                                                    None => eprintln!(
                                                        "Model summary update failed: empty or invalid summary; keeping previous model summary"
                                                    ),
                                                }
                                            }
                                            Err(error) => eprintln!(
                                                "Model summary update failed: {error}; keeping previous model summary"
                                            ),
                                        }
                                    }
                                    None => eprintln!(
                                        "Model summary update failed: prompt does not fit; keeping previous model summary"
                                    ),
                                }
                            }
                            _ => {
                                *summary = None;
                                match fresh_summary(
                                    &mut engine,
                                    &selected,
                                    &current.pairs,
                                    prompt_budget,
                                ) {
                                    Ok((text, tokens, old_count)) => {
                                        pending_usage.record(tokens);
                                        match crate::context::model_excerpt(&text) {
                                            Some(excerpt) => {
                                                *summary = Some(SummaryState {
                                                    upto: old_count,
                                                    excerpt,
                                                });
                                                println!(
                                                    "Model summary ready: {old_count} older pairs summarized"
                                                );
                                            }
                                            None => eprintln!(
                                                "Model summary failed: empty or invalid summary; using local excerpts"
                                            ),
                                        }
                                    }
                                    Err(error) => eprintln!(
                                        "Model summary failed: {error}; using local excerpts"
                                    ),
                                }
                            }
                        }
                    }
                    show_context(&current, budget, *compact, summary.as_ref(), options)?;
                }
                ["/compact", "model", "refresh"] => {
                    *compact = true;
                    let old_count = current.pairs.len().saturating_sub(2);
                    let had_previous = summary.is_some();
                    if old_count == 0 {
                        *summary = None;
                        eprintln!("No older pairs to summarize; using local excerpts");
                    } else {
                        let window = crate::context::window()?;
                        let prompt_budget = crate::context::summary_budget(window);
                        match fresh_summary(&mut engine, &selected, &current.pairs, prompt_budget) {
                            Ok((text, tokens, old_count)) => {
                                pending_usage.record(tokens);
                                match crate::context::model_excerpt(&text) {
                                    Some(excerpt) => {
                                        *summary = Some(SummaryState {
                                            upto: old_count,
                                            excerpt,
                                        });
                                        println!(
                                            "Model summary refreshed: {old_count} older pairs summarized"
                                        );
                                    }
                                    None if had_previous => eprintln!(
                                        "Model summary refresh failed: empty or invalid summary; keeping previous model summary"
                                    ),
                                    None => {
                                        *summary = None;
                                        eprintln!(
                                            "Model summary failed: empty or invalid summary; using local excerpts"
                                        );
                                    }
                                }
                            }
                            Err(error) if had_previous => eprintln!(
                                "Model summary refresh failed: {error}; keeping previous model summary"
                            ),
                            Err(error) => {
                                *summary = None;
                                eprintln!("Model summary failed: {error}; using local excerpts");
                            }
                        }
                    }
                    show_context(&current, budget, *compact, summary.as_ref(), options)?;
                }
                ["/context"] | ["/compact"] | ["/compact", "off"] => {
                    if words[0] == "/compact" {
                        *compact = words.len() == 1;
                        *summary = None;
                    }
                    show_context(&current, budget, *compact, summary.as_ref(), options)?;
                }
                ["/doctor"] => {
                    crate::config::doctor(Ok(&selected), crate::permissions::rcc_state(options));
                }
                ["/history"] => {
                    for (i, p) in current.pairs.iter().enumerate() {
                        print_safe(&format!("{}: {}", i + 1, p.question));
                    }
                }
                ["/export", ..] => {
                    let path = trimmed["/export".len()..].trim();
                    if path.is_empty() {
                        eprintln!("Usage: /export PATH");
                    } else {
                        match session::export(path, current.id(), &current.pairs) {
                            Ok(()) => print_safe(&format!(
                                "Exported {} pairs to {path}",
                                current.pairs.len()
                            )),
                            Err(e) => eprintln!("{e}"),
                        }
                    }
                }
                ["/usage"] => {
                    let mut tokens = pending_usage.tokens;
                    let mut missing = pending_usage.missing;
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
                ["/sessions", "prune", rest @ ..] => match parse_prune(rest.iter().copied()) {
                    None => eprintln!(
                        "Usage: /sessions prune KEEP (0..=100000) [--dry-run] [--older-than DAYS (1..=36500)]"
                    ),
                    Some(parsed) => {
                        let id = current.id();
                        let protect = (id != "(new)").then_some(id);
                        if let Err(e) =
                            print_prune(parsed.keep, parsed.dry_run, parsed.older_than, protect)
                        {
                            eprintln!("{e}");
                        }
                    }
                },
                ["/sessions"] => sessions()?,
                ["/resume", ..] if save => {
                    let arg = trimmed["/resume".len()..].trim();
                    let latest;
                    let id = if arg.is_empty() {
                        latest = Session::latest().ok();
                        latest.as_deref()
                    } else {
                        Some(arg)
                    };
                    let same = id
                        .is_some_and(|arg| current.path().is_some_and(|path| same_file(arg, path)));
                    if id == Some(current.id()) || same {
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
                ["/save", ..] => {
                    if !save {
                        eprintln!("Saving is disabled by --no-save");
                    } else {
                        let path = trimmed["/save".len()..].trim();
                        if path.is_empty() {
                            eprintln!("Usage: /save [PATH]");
                        } else if current.pairs.is_empty() {
                            eprintln!("No pairs to save");
                        } else {
                            let identity = current.saved_identity().or_else(|| {
                                engine.as_ref().map(|client| client.provider.identity())
                            });
                            match identity {
                                Some(identity) => {
                                    match session::save_as(path, identity, &current.pairs) {
                                        Ok(id) => print_safe(&format!(
                                            "Saved {} pairs to {path} (session {id}); resume with: rcc --resume {path}",
                                            current.pairs.len()
                                        )),
                                        Err(e) => eprintln!("{e}"),
                                    }
                                }
                                None => eprintln!("Save failed"),
                            }
                        }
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
        let mut usage = std::mem::take(&mut scope.pending_usage);
        let summary_ref = scope.summary.as_ref().map(|s| crate::context::SummaryRef {
            text: &s.excerpt,
            upto: s.upto,
        });
        let past = crate::context::History {
            pairs: &current.pairs,
            budget,
            compact: scope.compact,
            summary: summary_ref,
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
            (Status::Blocked, Some(Message::Meta(reason))) => {
                eprintln!("{reason}; turn not saved");
            }
            (status, _) => eprintln!("{status}; turn not saved"),
        }
    }
    Ok(last_exit)
}
