use std::io::Write;
use std::io::{self, IsTerminal};
use unicode_width::UnicodeWidthStr;

fn color() -> bool {
    std::env::var_os("NO_COLOR").is_none() && std::env::var("TERM").as_deref() != Ok("dumb")
}

pub fn status(session: &crate::session::Session, options: &[String], budget: usize, model: &str) {
    let model: String = model.chars().filter(|c| !c.is_control()).take(36).collect();
    let mode = if options.iter().any(|v| v == "--allow-edit") {
        "edit:confirm"
    } else if options.iter().any(|v| v == "--allow-shell") {
        if options.iter().any(|v| v == "--sandbox") {
            "shell:sandbox"
        } else {
            "shell:confirm"
        }
    } else if options.iter().any(|v| v == "--share-project") {
        "project:read"
    } else if options.iter().any(|v| v == "--allow-read") {
        "files:read"
    } else {
        "chat"
    };
    let total = session
        .pairs
        .iter()
        .fold(0u64, |n, p| n.saturating_add(p.usage.tokens));
    let last = session.pairs.last().map_or(0, |p| p.usage.last.input);
    let window = crate::context::window().unwrap_or(crate::context::DEFAULT_WINDOW);
    let line = format!(
        "rcc | {mode} | {model} | history {}/{} | last ~{last}/{window} | reported {total} tokens | /help",
        session.context(budget).len(),
        session.pairs.len()
    );
    let width = crossterm::terminal::size().map_or(80, |s| s.0 as usize);
    if line.width() < width {
        eprintln!("{}", paint(&line, "2", color()));
    } else {
        eprintln!("rcc | {mode} | /help");
    }
}

fn paint(s: &str, style: &str, enabled: bool) -> String {
    if enabled && !style.is_empty() {
        format!("\x1b[{style}m{s}\x1b[0m")
    } else {
        s.into()
    }
}
pub fn diff(text: &str) -> String {
    if !io::stderr().is_terminal() || !color() {
        return text.to_string();
    }
    text.split('\n')
        .map(|line| {
            paint(
                line,
                match line.as_bytes().first() {
                    Some(b'+') => "32",
                    Some(b'-') => "31",
                    Some(b'@') => "36",
                    _ => "",
                },
                true,
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// Keep only incomplete Markdown markers or a code identifier across SSE events.
#[derive(Default)]
pub struct Live {
    code: bool,
    started: bool,
    line_started: bool,
    style: &'static str,
    pending: String,
    word: String,
    had_newline: bool,
}
impl Live {
    fn flush_word(&mut self, out: &mut String, colors: bool) {
        let style = match self.word.as_str() {
            "fn" | "let" | "pub" | "enum" | "struct" | "impl" | "use" | "async" | "await"
            | "if" | "else" | "return" | "def" | "class" | "const" | "function" | "import"
            | "for" | "match" => "1;35",
            _ => "36",
        };
        if !self.word.is_empty() {
            out.push_str(&paint(&self.word, style, colors));
            self.word.clear();
        }
    }
    fn format(&mut self, delta: &str, colors: bool) -> String {
        let mut out = String::new();
        for c in delta
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        {
            self.started = true;
            self.had_newline = c == '\n';
            if c == '\n' {
                self.flush_word(&mut out, colors);
                out.push_str(&std::mem::take(&mut self.pending));
                out.push_str("\r\n");
                self.line_started = false;
                self.style = "";
                continue;
            }
            if !self.line_started {
                if c == '`' && self.pending.chars().all(|p| p == '`') {
                    self.pending.push(c);
                    if self.pending.len() < 3 {
                        continue;
                    }
                    self.code = !self.code;
                    self.style = "2";
                } else if !self.code
                    && c == '#'
                    && self.pending.len() < 6
                    && self.pending.chars().all(|p| p == '#')
                {
                    self.pending.push(c);
                    continue;
                } else if self.pending.starts_with('#') && c == ' ' {
                    self.style = "1;34";
                }
                self.line_started = true;
                if !self.pending.is_empty() {
                    out.push_str(&paint(&self.pending, self.style, colors));
                    self.pending.clear();
                    if self.style == "2" {
                        continue;
                    }
                }
            }
            if self.code && self.style.is_empty() {
                if c.is_ascii_alphanumeric() || c == '_' {
                    self.word.push(c);
                    if self.word.len() >= 32 {
                        self.flush_word(&mut out, colors);
                    }
                    continue;
                }
                self.flush_word(&mut out, colors);
            }
            if self.style.is_empty() || !colors {
                out.push(c);
            } else {
                out.push_str(&paint(&c.to_string(), self.style, true));
            }
        }
        out
    }
    pub fn push(&mut self, s: &str) {
        let text = self.format(s, color());
        let mut stdout = io::stdout().lock();
        let _ = stdout.write_all(text.as_bytes());
        let _ = stdout.flush();
    }
    pub fn finish(&mut self, failed: bool) {
        if !self.started {
            return;
        }
        let mut tail = String::new();
        self.flush_word(&mut tail, color());
        tail.push_str(&self.pending);
        if !self.had_newline {
            println!("{tail}");
        }
        if failed {
            eprintln!("[incomplete preview]");
        }
    }
}

pub fn answer(text: &str) {
    if !io::stdout().is_terminal() || !color() {
        return crate::print_safe(text);
    }
    println!("{}", render(text));
}

fn render(text: &str) -> String {
    let mut code = false;
    let mut lines = vec![];
    for raw in text.split('\n') {
        let line: String = raw
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        let trimmed = line.trim_start();
        let style = if trimmed.starts_with("```") {
            code = !code;
            "2"
        } else if code {
            "36"
        } else if trimmed.starts_with('#') && trimmed.trim_start_matches('#').starts_with(' ') {
            "1;34"
        } else {
            ""
        };
        lines.push(if style.is_empty() {
            line
        } else {
            format!("\x1b[{style}m{line}\x1b[0m")
        });
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn split_markers_and_unicode() {
        let mut live = super::Live::default();
        let text = "# 中文\n```rust\nfn main() {}\n```\n结尾\x1b";
        let rendered: String = text
            .chars()
            .map(|c| live.format(&c.to_string(), false))
            .collect();
        assert_eq!(
            rendered,
            text.trim_end_matches('\x1b').replace('\n', "\r\n")
        );
        let mut live = super::Live::default();
        assert!(live.format(text, true).contains("\x1b[1;35mfn"));
    }
    #[test]
    fn headings_and_code() {
        let text = super::render("## 说明\n```rust\nlet x = 1;\n```\nplain\x1b");
        assert!(text.starts_with("\x1b[1;34m"));
        assert!(text.contains("\x1b[36mlet"));
        assert!(text.ends_with("plain"));
    }
}
