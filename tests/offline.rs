use rcc::*;
use std::{cell::Cell, process::Command};

fn tools(ids: &[&str]) -> Turn {
    Turn {
        stop: Stop::Tools,
        calls: ids
            .iter()
            .map(|id| Call {
                input: ToolInput::Read("a.txt".into()),
                id: id.to_string(),
            })
            .collect(),
    }
}

fn done() -> Turn {
    Turn {
        stop: Stop::End("蓝色".into()),
        calls: vec![],
    }
}

fn batch(history: &[Message]) -> &[(Call, Outcome)] {
    let Some(Message::Batch(items)) = history.last() else {
        panic!("missing batch")
    };
    items
}

#[test]
fn a01_two_requests_and_one_read() {
    let mut reads = 0;
    let mut requests = 0;
    let result = run(
        "color?",
        2,
        |h| {
            requests += 1;
            if requests == 1 {
                return tools(&["c1"]);
            }
            assert_eq!(batch(h).len(), 1);
            assert_eq!(batch(h)[0].0.id, "c1");
            assert_eq!(batch(h)[0].1, Outcome::Content("蓝色".into()));
            done()
        },
        |c| {
            reads += 1;
            assert_eq!(c.input, ToolInput::Read("a.txt".into()));
            Ok("蓝色".into())
        },
        || false,
    );
    assert_eq!((requests, reads, result.status), (2, 1, Status::Complete));
    assert_eq!(result.history.last(), Some(&Message::Answer("蓝色".into())));
}

#[test]
fn a02_wrong_stop_pairs_without_dispatch() {
    let result = run(
        "",
        1,
        |_| Turn {
            stop: Stop::End(String::new()),
            ..tools(&["c1"])
        },
        |_| panic!(),
        || false,
    );
    assert_eq!(result.status, Status::ProtocolError);
    assert_eq!(batch(&result.history)[0].0.id, "c1");
    assert_eq!(batch(&result.history)[0].1, Outcome::InvalidStop);
}

#[test]
fn a03_cancel_between_calls() {
    let flag = Cell::new(false);
    let result = run(
        "",
        3,
        |h| {
            assert_eq!(h.len(), 1);
            tools(&["a", "b"])
        },
        |c| {
            assert_eq!(c.id, "a");
            flag.set(true);
            Ok("first".into())
        },
        || flag.get(),
    );
    assert_eq!(result.status, Status::Cancelled);
    let items = batch(&result.history);
    assert_eq!(items[0].1, Outcome::Content("first".into()));
    assert_eq!(items[1].0.id, "b");
    assert_eq!(items[1].1, Outcome::Cancelled);
}

#[test]
fn a04_budget() {
    for limit in [0, 3] {
        let mut count = 0;
        let result = run(
            "",
            limit,
            |_| {
                count += 1;
                assert!(count <= limit, "provider called past budget");
                tools(&["c"])
            },
            |_| Ok(String::new()),
            || false,
        );
        assert_eq!(result.status, Status::Limit);
        assert_eq!(count, limit);
        assert_eq!(result.history.len(), limit + 1);
    }
}

#[test]
fn final_text_must_be_visible() {
    for answer in ["", " ", "\r\n", "\u{0007}", "\t\u{001b}"] {
        let result = run(
            "q",
            1,
            |_| Turn {
                stop: Stop::End(answer.into()),
                calls: vec![],
            },
            |_| panic!(),
            || false,
        );
        assert_eq!(result.status, Status::ProtocolError);
        assert_eq!(result.history.len(), 1);
    }
}

#[test]
fn budget_allows_write_before_last_turn() {
    let mut dispatched = 0;
    let result = run(
        "create",
        2,
        |h| {
            if h.len() == 1 {
                Turn {
                    stop: Stop::ToolsWithText(vec![(0, "intent".into())]),
                    calls: vec![Call {
                        id: "a".into(),
                        input: ToolInput::Write(Create {
                            file_path: "a".into(),
                            content: "x".into(),
                        }),
                    }],
                }
            } else {
                done()
            }
        },
        |_| {
            dispatched += 1;
            Ok("ok".into())
        },
        || false,
    );
    assert_eq!(dispatched, 1);
    assert!(
        matches!(&result.history[1],Message::AnnotatedBatch(text,items) if text[0].1=="intent" && items.len()==1)
    );
    assert_eq!(result.status, Status::Complete);
}

#[test]
fn last_round_pairs_write_without_dispatch() {
    let result = run(
        "create",
        1,
        |_| Turn {
            stop: Stop::Tools,
            calls: vec![Call {
                id: "new".into(),
                input: ToolInput::Write(Create {
                    file_path: "draft".into(),
                    content: "text".into(),
                }),
            }],
        },
        |_| panic!("unexpected dispatch"),
        || false,
    );
    assert_eq!(result.status, Status::Limit);
    assert_eq!(batch(&result.history)[0].1, Outcome::BudgetExhausted);
}

#[test]
fn last_round_pairs_shell_without_dispatch() {
    let result = run(
        "run",
        1,
        |_| Turn {
            stop: Stop::Tools,
            calls: vec![Call {
                id: "shell".into(),
                input: ToolInput::Shell(rcc::Shell {
                    command: "echo hi".into(),
                    timeout_ms: None,
                    stdin: None,
                }),
            }],
        },
        |_| panic!("unexpected dispatch"),
        || false,
    );
    assert_eq!(result.status, Status::Limit);
    assert_eq!(batch(&result.history)[0].1, Outcome::BudgetExhausted);
}

#[test]
fn a05_reject_whole_batch() {
    for ids in [vec!["a", "a"], vec!["a", ""], vec![" "], vec![]] {
        let result = run("", 1, |_| tools(&ids), |_| panic!(), || false);
        assert_eq!(result.status, Status::ProtocolError);
        assert_eq!(result.history.len(), 1);
    }
}

#[test]
fn a12_failure_is_returned_to_model() {
    let result = run(
        "",
        2,
        |h| {
            if h.len() == 1 {
                return tools(&["a"]);
            }
            assert_eq!(batch(h)[0].0.id, "a");
            assert_eq!(batch(h)[0].1, Outcome::Failed("missing".into()));
            done()
        },
        |_| Err("missing".into()),
        || false,
    );
    assert_eq!(result.status, Status::Complete);
}

#[test]
fn cli_streams_and_exit_codes() {
    let demo = Command::new(env!("CARGO_BIN_EXE_rcc"))
        .arg("demo")
        .output()
        .unwrap();
    assert!(demo.status.success() && demo.stderr.is_empty());
    assert_eq!(demo.stdout, "蓝色\n".as_bytes());
    let bad = Command::new(env!("CARGO_BIN_EXE_rcc"))
        .arg("bad")
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    assert!(bad.stdout.is_empty() && !bad.stderr.is_empty());
}
