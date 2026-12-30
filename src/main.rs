mod edit;
mod files;
mod provider;
mod repl;
mod search;
mod session;
mod stream;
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
    let provider = provider::Provider::from_env()
        .ok_or("Check OPENAI_MODEL, OPENAI_API_KEY and OPENAI_BASE_URL")?;
    ask(prompt, options, &provider, &[], None)
}

fn ask(
    prompt: &str,
    options: &[String],
    provider: &provider::Provider,
    past: &[session::Pair],
    mut usage: Option<&mut session::Usage>,
) -> Result<Run, &'static str> {
    let mut root = None;
    let mut editable = None;
    let mut names = Vec::new();
    let (mut project, mut trace) = (false, false);
    let mut args = options.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--root" if root.is_none() => {
                root = Some(std::path::Path::new(args.next().ok_or(USAGE)?))
            }
            "--allow-read" => names.push(args.next().ok_or(USAGE)?.clone()),
            "--allow-edit" if editable.is_none() => editable = Some(args.next().ok_or(USAGE)?),
            "--share-project" if !project => project = true,
            "--trace-tools" => trace = true,
            _ => return Err(USAGE),
        }
    }
    let target = if let Some(name) = editable {
        if project || !names.is_empty() {
            return Err(USAGE);
        }
        Some(edit::Target::new(root.ok_or(USAGE)?, name)?)
    } else {
        None
    };
    let files = match (root, project) {
        _ if target.is_some() => {
            let t = target.as_ref().unwrap();
            let mut files = files::Files::new();
            if let Some(text) = t.read()? {
                files.insert(t.name.clone(), text);
            }
            files
        }
        (Some(dir), true) if names.is_empty() => files::project(dir)?,
        (Some(dir), false) => files::snapshot(dir, names).ok_or("Read authorization rejected")?,
        (None, false) if names.is_empty() => files::Files::new(),
        _ => return Err(USAGE),
    };
    let registry = std::cell::RefCell::new(tools::Registry {
        files,
        project,
        trace,
        target,
        read_first: false,
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Runtime unavailable")?;
    let mut interrupt = Box::pin(tokio::signal::ctrl_c());
    Ok(try_run(
        prompt,
        8,
        |history| {
            let registry = registry.borrow();
            runtime.block_on(async {
                tokio::select! {
                    biased;
                    signal = &mut interrupt => match signal {
                        Ok(()) => Err(Status::Cancelled),
                        Err(_) => Err(Status::RequestFailed),
                    },
                    result = provider.request(history,&registry,past,usage.as_deref_mut()) => result,
                }
            })
        },
        |calls| registry.borrow_mut().batch(calls),
        || false,
    ))
}

const USAGE: &str = "Usage: rcc demo | rcc glob PATTERN --root DIR | rcc grep REGEX --root DIR
       rcc [chat] [--resume [ID] | --no-save] [--history-budget N] [file options]
       rcc sessions | rcc --resume [ID]
       rcc -p PROMPT [--trace-tools] [--root DIR (--allow-read FILE ... | --share-project | --allow-edit FILE)]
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
    if args
        .first()
        .is_none_or(|cmd| matches!(cmd.as_str(), "chat" | "--resume" | "sessions" | "--no-save"))
    {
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
                "{USAGE}\n\nOPENAI_MODEL and OPENAI_API_KEY are required for -p. Optional: OPENAI_BASE_URL.\nEach --allow-read shares a UTF-8 file (max 64 KiB) with the configured model.\n最多授权 8 个文件，文件名和内容可能发送给模型。请勿授权含密钥的文件。"
            );
            return ExitCode::SUCCESS;
        }
        [flag] if flag == "--version" => {
            println!("rcc {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        [cmd] if cmd == "demo" => demo(),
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
            eprintln!("{status:?}");
            ExitCode::from(match status {
                Status::Limit => 4,
                Status::Cancelled => 130,
                Status::RequestFailed => 5,
                _ => 3,
            })
        }
    }
}
