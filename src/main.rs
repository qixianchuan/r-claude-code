use rcc::{Message, Outcome, Read, Status, Stop, Turn, run};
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

fn main() -> ExitCode {
    if !std::env::args_os().skip(1).eq(["demo"]) {
        eprintln!("Usage: rcc demo");
        return ExitCode::from(2);
    }
    let files = std::collections::HashMap::from([("a.txt", "蓝色")]);
    let result = run(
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
    );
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
                _ => 3,
            })
        }
    }
}
