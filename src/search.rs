use crate::files::Files;
use globset::GlobBuilder;
use regex::RegexBuilder;
use std::fmt::Write;

pub fn search(files: &Files, glob: bool, pattern: &str) -> Result<String, String> {
    if pattern.is_empty() || pattern.len() > 512 {
        return Err("Expected a pattern of 1..512 bytes".into());
    }
    let mut output = String::new();
    let mut count = 0;
    let mut shown = 0;
    let mut emit = |row: &dyn Fn() -> String| {
        count += 1;
        if count > if glob { 200 } else { 100 } || shown != count - 1 {
            return;
        }
        let row = row();
        if output.len() + row.len() < 32000 {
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
        for name in files.keys().filter(|name| matcher.is_match(name)) {
            emit(&|| name.clone());
        }
    } else {
        let re = RegexBuilder::new(pattern)
            .size_limit(1024 * 1024)
            .dfa_size_limit(1024 * 1024)
            .build()
            .map_err(|_| "Invalid or complex regex")?;
        for (name, text) in files {
            for (n, line) in text.lines().enumerate() {
                if re.is_match(line) {
                    emit(&|| {
                        let mut chars = line.chars();
                        let mut snippet: String = chars.by_ref().take(200).collect();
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
