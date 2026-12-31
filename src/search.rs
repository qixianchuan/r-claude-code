use crate::files::Files;
use globset::GlobBuilder;
use regex::RegexBuilder;
use std::fmt::Write;

pub(crate) const GLOB_LIMIT: usize = 200;
pub(crate) const GREP_LIMIT: usize = 100;
pub(crate) const SNIPPET_CHARS: usize = 200;
pub(crate) const OUTPUT_LIMIT: usize = 32000;

pub fn search(files: &Files, glob: bool, pattern: &str) -> Result<String, String> {
    cancellable(
        files,
        glob,
        pattern,
        &std::sync::atomic::AtomicBool::new(false),
    )
}
pub fn cancellable(
    files: &Files,
    glob: bool,
    pattern: &str,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<String, String> {
    cancellable_filtered(files, glob, pattern, stop, &|_| true)
}
pub fn cancellable_filtered(
    files: &Files,
    glob: bool,
    pattern: &str,
    stop: &std::sync::atomic::AtomicBool,
    include: &dyn Fn(&str) -> bool,
) -> Result<String, String> {
    if pattern.is_empty() || pattern.len() > 512 {
        return Err("Expected a pattern of 1..512 bytes".into());
    }
    let mut output = String::new();
    let mut count = 0;
    let mut shown = 0;
    let mut emit = |row: &dyn Fn() -> String| {
        count += 1;
        if count > if glob { GLOB_LIMIT } else { GREP_LIMIT } || shown != count - 1 {
            return;
        }
        let row = row();
        if output.len() + row.len() < OUTPUT_LIMIT {
            shown += 1;
            let _ = writeln!(output, "{row}");
        }
    };
    if glob {
        let matcher = GlobBuilder::new(pattern)
            .literal_separator(true)
            .backslash_escape(true)
            .build()
            .map_err(|_| "Invalid glob")?
            .compile_matcher();
        for name in files.keys() {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            if include(name) && matcher.is_match(name) {
                emit(&|| name.clone());
            }
        }
    } else {
        let re = RegexBuilder::new(pattern)
            .size_limit(1024 * 1024)
            .dfa_size_limit(1024 * 1024)
            .build()
            .map_err(|_| "Invalid or complex regex")?;
        for (name, text) in files {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            if !include(name) {
                continue;
            }
            for (n, line) in text.lines().enumerate() {
                if n % 64 == 0 && stop.load(std::sync::atomic::Ordering::Relaxed) {
                    return Err("Cancelled".into());
                }
                if re.is_match(line) {
                    emit(&|| {
                        let mut chars = line.chars();
                        let mut snippet: String = chars.by_ref().take(SNIPPET_CHARS).collect();
                        if chars.next().is_some() {
                            snippet.push('…');
                        }
                        format!("{name}:{}:{snippet}", n + 1)
                    });
                }
            }
        }
    }
    if count == 0 {
        return Ok("No matches".into());
    }
    if shown < count {
        let _ = writeln!(output, "[truncated: {shown}/{count}]");
    }
    Ok(output.trim_end_matches('\n').to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn cancelled_search_does_not_return_partial_results() {
        let files = super::Files::from([("a".into(), "abc".into())]);
        for (glob, pattern) in [(false, "abc"), (true, "*")] {
            assert_eq!(
                super::cancellable(
                    &files,
                    glob,
                    pattern,
                    &std::sync::atomic::AtomicBool::new(true)
                ),
                Err("Cancelled".into())
            );
        }
    }
}
