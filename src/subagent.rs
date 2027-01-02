//! Synchronous read-only subagent (L6): fresh context, same read-only snapshot and
//! the same `RCC.md` project preferences, bounded inner `try_run` budget, summary
//! capped at 8 KiB.
use crate::provider::ChatProvider;
use crate::{context, editor, tools::Registry};
use rcc::{Call, Message, Outcome, Status, ToolInput, try_run};
use std::sync::atomic::{AtomicBool, Ordering};

pub const BUDGET: usize = 4;
pub const SUMMARY_LIMIT: usize = 8 * 1024;
const TRUNCATED_NOTICE: &str = "\n[subagent summary truncated to 8 KiB]";

pub fn summary(text: &str) -> String {
    if text.len() <= SUMMARY_LIMIT {
        return text.to_string();
    }
    let budget = SUMMARY_LIMIT - TRUNCATED_NOTICE.len();
    let mut end = budget;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = String::with_capacity(end + TRUNCATED_NOTICE.len());
    out.push_str(&text[..end]);
    out.push_str(TRUNCATED_NOTICE);
    out
}

/// Run one `Subagent` call synchronously with its own `try_run` loop.
/// `child` must be the read-only child registry created from the parent.
pub fn run<P: ChatProvider>(
    call: &Call,
    runtime: &tokio::runtime::Runtime,
    provider: &P,
    child: Registry,
    live: bool,
    stop: &AtomicBool,
    usage: Option<&mut crate::session::Usage>,
) -> Outcome {
    let ToolInput::Subagent { prompt, .. } = &call.input else {
        return Outcome::Failed("Requires approval".into());
    };
    let child = std::cell::RefCell::new(child);
    let mut child_usage = crate::session::Usage::default();
    let mut interrupt = Box::pin(tokio::signal::ctrl_c());
    let run = try_run(
        prompt,
        BUDGET,
        |history| {
            let raw = live
                .then(editor::Raw::enter)
                .transpose()
                .map_err(|_| Status::RequestFailed)?;
            let registry = child.borrow();
            let mut sink = |_: &str| {};
            let result = runtime.block_on(async {
                tokio::select! {
                    biased;
                    _=editor::cancel(),if raw.is_some()=>Err(Status::Cancelled),
                    signal = &mut interrupt => match signal {
                        Ok(()) => Err(Status::Cancelled),
                        Err(_) => Err(Status::RequestFailed),
                    },
                    result = provider.request(history, &registry, context::History::default(), Some(&mut child_usage), &mut sink) => result,
                }
            });
            drop(raw);
            if matches!(result, Err(Status::Cancelled)) {
                stop.store(true, Ordering::Relaxed);
            }
            result
        },
        |calls| {
            if stop.load(Ordering::Relaxed) {
                return calls.iter().map(|_| Outcome::Cancelled).collect();
            }
            child.borrow_mut().batch(calls, stop)
        },
        |_| Ok(()),
        || stop.load(Ordering::Relaxed),
    );
    let outcome = match (run.status, run.history.into_iter().last()) {
        (Status::Complete, Some(Message::Answer(text))) => Outcome::Content(summary(&text)),
        (Status::Complete, _) => Outcome::Failed("Subagent failed: missing summary".into()),
        (Status::Cancelled, _) => Outcome::Cancelled,
        (status, _) => Outcome::Failed(format!("Subagent failed: {status}")),
    };
    if let Some(parent) = usage {
        parent.merge(&child_usage);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_summary_is_unchanged() {
        assert_eq!(summary("ok"), "ok");
        let exact = "a".repeat(SUMMARY_LIMIT);
        assert_eq!(summary(&exact), exact);
    }

    #[test]
    fn long_summary_is_capped_in_bytes_with_notice() {
        let long = "a".repeat(SUMMARY_LIMIT + 100);
        let out = summary(&long);
        assert_eq!(out.len(), SUMMARY_LIMIT);
        assert!(out.ends_with(TRUNCATED_NOTICE), "{out:?}");
        assert!(out.starts_with("aaa"));
    }

    #[test]
    fn multibyte_summary_stays_valid_utf8() {
        let long = "蓝".repeat(5000);
        let out = summary(&long);
        assert!(out.len() <= SUMMARY_LIMIT);
        assert!(out.is_char_boundary(out.len()));
        assert!(out.is_char_boundary(out.len() - TRUNCATED_NOTICE.len()));
        assert!(out.ends_with(TRUNCATED_NOTICE));
        assert!(out.starts_with('蓝'));
    }
}
