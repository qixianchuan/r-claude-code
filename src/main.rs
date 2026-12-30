mod anthropic;
mod config;
mod context;
mod edit;
mod editor;
mod events;
mod files;
mod permissions;
mod provider;
mod repl;
mod search;
mod session;
mod skills;
mod stream;
mod terminal;
mod tools;
use rcc::{Call, Kind, Message, Outcome, Run, Status, Stop, Turn, run, try_run};
use std::process::ExitCode;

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
            tool: Kind::Read,
            id: "c1".into(),
            argument: "a.txt".into(),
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
            files
                .get(call.argument.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| "找不到文件".into())
        },
        || false,
    )
}

fn online(prompt: &str, options: &[String]) -> Result<Run, &'static str> {
    let engine = Engine::new(&config::Selection::default_env()?)?;
    ask(
        prompt,
        options,
        &engine,
        context::History::default(),
        None,
        false,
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

fn ask(
    prompt: &str,
    options: &[String],
    engine: &Engine<impl provider::ChatProvider>,
    past: context::History<'_>,
    mut usage: Option<&mut session::Usage>,
    live: bool,
) -> Result<Run, &'static str> {
    let registry = std::cell::RefCell::new(permissions::registry(options)?);
    let Engine {
        runtime,
        provider,
        diagnostics,
    } = engine;
    let events = events::Sink::new(*diagnostics, live, registry.borrow().trace);
    let mut interrupt = Box::pin(tokio::signal::ctrl_c());
    Ok(try_run(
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
            let results = registry.borrow_mut().batch(calls);
            for (call, result) in calls.iter().zip(&results) {
                events.tool(call, Some(result));
            }
            results
        },
        || false,
    ))
}

const USAGE: &str = "Usage: rcc demo | rcc glob PATTERN --root DIR | rcc grep REGEX --root DIR
       rcc [chat] [--plain] [--resume [ID] | --no-save] [--history-budget N] [file options]
       rcc sessions | rcc --resume [ID] | rcc doctor | rcc models
       rcc skills [--trust-skills DIR] [NAME]    (offline list or preview)
       rcc skill [--trust-skills DIR] NAME [--ref NAME.md] [TASK]
       rcc chat [--trust-skills DIR]    (enable project skills for this chat)
       rcc -p PROMPT [--trace-tools] [--root DIR [--trust-rcc] [--allow-read FILE ... | --share-project | --allow-edit FILE]]
--trust-rcc sends the root RCC.md as project preferences for this session.
       rcc edit FILE --root DIR OLD NEW [--all] [--apply]
       rcc write FILE --root DIR CONTENT [--apply]
       rcc restore FILE --root DIR CHECKPOINT [--apply]
--share-project shares a read-only snapshot. --allow-edit shares one file and prompts before each change.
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
            Ok(()) => ExitCode::SUCCESS,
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
        [cmd, rest @ ..] if matches!(cmd.as_str(), "skills" | "skill") => {
            match skills::cli(rest, cmd == "skill")
                .and_then(|prompt| prompt.map(|s| online(&s, &[])).transpose())
            {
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
            return if config::doctor(config::Selection::default_env().as_ref().map_err(|e| *e)) {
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
        (status, _) => {
            eprintln!("{status}");
            ExitCode::from(status.exit_code())
        }
    }
}
