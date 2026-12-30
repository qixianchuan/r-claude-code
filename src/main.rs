mod files;
mod provider;
mod stream;
use rcc::{Message, Outcome, Read, Run, Status, Stop, Turn, run, try_run};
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
        calls: vec![Read {
            id: "c1".into(),
            path: "a.txt".into(),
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
                .get(call.path.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| "找不到文件".into())
        },
        || false,
    )
}

fn online(prompt: &str, options: &[String]) -> Result<Run, &'static str> {
    let mut root = None;
    let mut names = Vec::new();
    for pair in options.chunks(2) {
        let [flag, value] = pair else {
            return Err(USAGE);
        };
        match flag.as_str() {
            "--root" if root.is_none() => root = Some(std::path::Path::new(value)),
            "--allow-read" => names.push(value.clone()),
            _ => return Err(USAGE),
        }
    }
    let files = match root {
        Some(dir) => files::snapshot(dir, names).ok_or("Read authorization rejected")?,
        None if names.is_empty() => files::Files::new(),
        None => return Err(USAGE),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Runtime unavailable")?;
    let provider = provider::Provider::from_env()
        .ok_or("Check OPENAI_MODEL, OPENAI_API_KEY and OPENAI_BASE_URL")?;
    Ok(try_run(
        prompt,
        8,
        |history| {
            runtime.block_on(async {
                tokio::select! {
                    biased;
                    _ = tokio::signal::ctrl_c() => Err(Status::Cancelled),
                    result = provider.request(history,&files) => result,
                }
            })
        },
        |call| {
            files
                .get(&call.path)
                .cloned()
                .ok_or_else(|| "Read denied".into())
        },
        || false,
    ))
}

const USAGE: &str = "Usage: rcc demo | rcc -p PROMPT [--root DIR --allow-read FILE ...]";
fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<Result<_, _>>()
        .unwrap_or_default();
    let result = match args.as_slice() {
        [cmd] if cmd == "demo" => demo(),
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
            println!("{text}");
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
