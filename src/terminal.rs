use std::io::{self, IsTerminal};

pub fn answer(text: &str) {
    if !io::stdout().is_terminal() || std::env::var_os("NO_COLOR").is_some() {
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
    fn headings_and_code() {
        let text = super::render("## 说明\n```rust\nlet x = 1;\n```\nplain\x1b");
        assert!(text.starts_with("\x1b[1;34m"));
        assert!(text.contains("\x1b[36mlet"));
        assert!(text.ends_with("plain"));
    }
}
