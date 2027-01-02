#[cfg(not(windows))]
use crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
use crossterm::{
    cursor::MoveToColumn,
    event::{self, Event, KeyCode as Key, KeyEventKind, KeyModifiers as Mods},
    execute,
    terminal::{self, Clear, ClearType},
};
use std::{
    io::{self, IsTerminal, Write},
    time::Duration,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub const COMMANDS: &[&str] = &[
    "/help",
    "/history",
    "/usage",
    "/sessions",
    "/resume",
    "/clear",
    "/exit",
    "/doctor",
    "/context",
    "/compact",
    "/model",
    "/mcp",
    "/models",
    "/skills",
    "/skill",
];

pub fn supported() -> bool {
    io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && io::stderr().is_terminal()
        && std::env::var("TERM").as_deref() != Ok("dumb")
        && terminal::size().is_ok_and(|(w, h)| w >= 12 && h >= 3)
}

pub struct Raw;
impl Raw {
    pub fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let guard = Self;
        #[cfg(not(windows))]
        execute!(io::stderr(), EnableBracketedPaste)?;
        Ok(guard)
    }
}
impl Drop for Raw {
    fn drop(&mut self) {
        #[cfg(not(windows))]
        let _ = execute!(io::stderr(), DisableBracketedPaste);
        let _ = terminal::disable_raw_mode();
    }
}

pub async fn cancel() {
    loop {
        tokio::time::sleep(Duration::from_millis(30)).await;
        for _ in 0..64 {
            if !event::poll(Duration::ZERO).unwrap_or(false) {
                break;
            }
            match event::read() {
                Ok(Event::Key(k))
                    if k.kind != KeyEventKind::Release
                        && (k.code == Key::Esc
                            || (k.code == Key::Char('c')
                                && k.modifiers.contains(Mods::CONTROL))) =>
                {
                    return;
                }
                Err(_) => return,
                _ => (),
            }
        }
    }
}

fn confirmation_answer(answer: &str, invalid: bool, token: &str) -> crate::approval::Answer {
    if invalid {
        crate::approval::Answer::Declined
    } else if answer == token {
        crate::approval::Answer::Once
    } else if answer.strip_suffix('!') == Some(token) {
        crate::approval::Answer::Always
    } else {
        crate::approval::Answer::Declined
    }
}

pub fn confirm(token: &str) -> io::Result<crate::approval::Answer> {
    let _raw = Raw::enter()?;
    let mut answer = String::new();
    let mut invalid = false;
    let mut err = io::stderr();
    write!(
        err,
        "Confirm {token} (type the number, add ! to allow for this question, Esc cancels): "
    )?;
    let result = loop {
        let event = event::read()?;
        if matches!(event, Event::Paste(_)) {
            invalid = true;
            continue;
        }
        let Event::Key(k) = event else { continue };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        match k.code {
            Key::Esc => break crate::approval::Answer::Cancelled,
            Key::Char('c') if k.modifiers.contains(Mods::CONTROL) => {
                break crate::approval::Answer::Cancelled;
            }
            Key::Enter => break confirmation_answer(&answer, invalid, token),
            Key::Backspace if !answer.is_empty() => {
                answer.pop();
                write!(err, "\x08 \x08")?;
            }
            Key::Char(c) if c.is_ascii_digit() && answer.len() < 6 => {
                answer.push(c);
                write!(err, "{c}")?;
            }
            Key::Char('!') if answer.len() == token.len() => {
                answer.push('!');
                write!(err, "!")?;
            }
            _ => invalid = true,
        }
    };
    write!(err, "\r\n")?;
    Ok(result)
}

#[derive(Default)]
struct Buffer {
    overflow: bool,
    paste: bool,
    paste_base: Option<String>,
    text: String,
    pos: usize,
    history: usize,
    draft: String,
}
enum Action {
    Continue,
    Submit,
    Exit,
}
impl Buffer {
    fn replace(&mut self, s: String) {
        self.pos = s.len();
        self.text = s;
    }
    fn insert(&mut self, s: &str) {
        if self.overflow {
            return;
        }
        if self.text.len() + s.len() > 65536 {
            self.overflow = true;
            // F2 marks a paste transaction. Overflow discards every key typed
            // in that mode, so a truncated prefix can never be submitted.
            if self.paste
                && let Some(base) = &self.paste_base
            {
                self.text = base.clone();
                self.pos = self.text.len();
            }
            return;
        }
        self.text.insert_str(self.pos, s);
        self.pos += s.len();
        if self.pos == self.text.len() {
            return;
        }
        // Insertion inside a sequence may merge adjacent graphemes.
        self.pos = self
            .text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i >= self.pos)
            .unwrap_or(self.text.len());
    }
    fn left(&self) -> usize {
        self.text[..self.pos]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }
    fn right(&self) -> usize {
        self.pos
            + self.text[self.pos..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }
    fn handle(&mut self, event: Event, history: &[crate::session::Pair]) -> Action {
        match event {
            Event::Paste(s) => self.insert(&clean(&s.replace("\r\n", "\n").replace('\r', "\n"))),
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                let ctrl = k.modifiers.contains(Mods::CONTROL);
                match k.code {
                    Key::Char('d') if ctrl && self.text.is_empty() => return Action::Exit,
                    Key::Char('c') if ctrl => *self = Self::default(),
                    Key::Esc => *self = Self::default(),
                    Key::F(2) => {
                        self.paste = !self.paste;
                        self.paste_base = self.paste.then(|| self.text.clone());
                    }
                    Key::Enter if self.overflow => self.overflow = false,
                    Key::Enter if self.paste => self.insert("\n"),
                    Key::Tab if self.paste => self.insert("    "),
                    Key::Enter if k.modifiers.intersects(Mods::SHIFT | Mods::ALT) => {
                        self.insert("\n")
                    }
                    Key::Enter if self.text.ends_with('\\') => {
                        self.text.pop();
                        self.pos = self.text.len();
                        self.insert("\n");
                    }
                    Key::Enter => return Action::Submit,
                    Key::Char(c) if !ctrl && !c.is_control() => self.insert(&c.to_string()),
                    Key::Left => self.pos = self.left(),
                    Key::Right => self.pos = self.right(),
                    Key::Home => self.pos = 0,
                    Key::End => self.pos = self.text.len(),
                    Key::Backspace => {
                        let from = self.left();
                        self.text.drain(from..self.pos);
                        self.pos = from;
                    }
                    Key::Delete => {
                        self.text.drain(self.pos..self.right());
                    }
                    Key::Up if self.history < history.len() => {
                        if self.history == 0 {
                            self.draft = self.text.clone();
                        }
                        self.history += 1;
                        self.replace(clean(&history[history.len() - self.history].question));
                    }
                    Key::Down if self.history > 0 => {
                        self.history -= 1;
                        if self.history == 0 {
                            self.replace(self.draft.clone());
                        } else {
                            self.replace(clean(&history[history.len() - self.history].question));
                        }
                    }
                    Key::Tab if self.text.starts_with('/') => {
                        let matches: Vec<_> = COMMANDS
                            .iter()
                            .filter(|s| s.starts_with(&self.text))
                            .collect();
                        if matches.len() == 1 {
                            self.replace(matches[0].to_string());
                        } else if !matches.is_empty() {
                            eprintln!(
                                "\r\n{}\r",
                                matches.into_iter().copied().collect::<Vec<_>>().join("  ")
                            );
                        }
                    }
                    _ => (),
                }
            }
            _ => (),
        }
        Action::Continue
    }
    fn view(&self, width: usize) -> (String, u16) {
        let left = self.text[..self.pos].replace('\n', "↵");
        let mut start = left.len();
        let mut cols = 0;
        for (i, g) in left.grapheme_indices(true).rev() {
            let n = g.width();
            if cols + n > width {
                break;
            }
            cols += n;
            start = i;
        }
        let mut out = left[start..].to_owned();
        let mut used = cols;
        for g in self.text[self.pos..].graphemes(true) {
            let g = if g == "\n" { "↵" } else { g };
            used += g.width();
            if used > width {
                break;
            }
            out.push_str(g);
        }
        (out, cols as u16)
    }
}

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .map(|c| if c == '\t' { ' ' } else { c })
        .collect()
}

pub fn input(history: &[crate::session::Pair]) -> io::Result<Option<String>> {
    let _raw = Raw::enter()?;
    let mut buf = Buffer::default();
    let mut err = io::stderr();
    loop {
        let columns = terminal::size()?.0;
        let prefix = if buf.overflow && columns < 52 {
            "64K!> "
        } else if buf.overflow {
            "[64 KiB limit: input skipped; Enter to review] "
        } else if buf.paste {
            "paste> "
        } else {
            "> "
        };
        let width = columns.saturating_sub(prefix.len() as u16 + 1) as usize;
        let (text, col) = buf.view(width);
        execute!(
            err,
            MoveToColumn(0),
            Clear(ClearType::CurrentLine),
            crossterm::style::Print(format!("{prefix}{text}")),
            MoveToColumn(col + prefix.len() as u16)
        )?;
        match buf.handle(event::read()?, history) {
            Action::Exit => {
                write!(err, "\r\n")?;
                return Ok(None);
            }
            Action::Submit => {
                write!(err, "\r\n")?;
                return Ok(Some(buf.text));
            }
            Action::Continue => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(k: Key) -> Event {
        Event::Key(event::KeyEvent::new(k, Mods::NONE))
    }
    #[test]
    fn oversized_paste_keeps_draft() {
        let mut b = Buffer::default();
        b.insert("draft");
        b.handle(Event::Paste("蓝".repeat(22000)), &[]);
        assert!(b.overflow);
        assert_eq!(b.text, "draft");
        assert!(matches!(b.handle(key(Key::Enter), &[]), Action::Continue));
        assert!(!b.overflow);
    }
    #[test]
    fn unicode_edit() {
        let mut b = Buffer::default();
        b.insert("中e\u{301}👩‍💻");
        b.handle(key(Key::Left), &[]);
        b.handle(key(Key::Backspace), &[]);
        assert_eq!(b.text, "中👩‍💻");
        b.handle(key(Key::Delete), &[]);
        assert_eq!(b.text, "中");
        assert_eq!(b.view(2), ("中".to_owned(), 2));
    }
    #[test]
    fn narrow_view() {
        let mut b = Buffer::default();
        b.insert("a你好👩‍💻b");
        for _ in 0..6 {
            for n in 0..12 {
                let (line, pos) = b.view(n);
                assert!(line.width() <= n);
                assert!(pos as usize <= n);
            }
            b.handle(key(Key::Left), &[]);
        }
    }
    #[test]
    fn release_ignored() {
        let mut b = Buffer::default();
        b.insert("draft");
        let event = Event::Key(event::KeyEvent::new_with_kind(
            Key::Enter,
            Mods::NONE,
            KeyEventKind::Release,
        ));
        assert!(matches!(b.handle(event, &[]), Action::Continue));
        assert_eq!(b.text, "draft");
    }
    #[test]
    fn history_restores_draft() {
        let mut s = crate::session::Session::default();
        s.remember(
            "old".into(),
            "ok".into(),
            Default::default(),
            false,
            ("", ""),
        )
        .unwrap();
        let mut b = Buffer::default();
        b.insert("new");
        b.handle(key(Key::Up), &s.pairs);
        assert_eq!(b.text, "old");
        b.handle(key(Key::Down), &s.pairs);
        assert_eq!(b.text, "new");
    }
    #[test]
    fn paste_is_data() {
        let mut b = Buffer::default();
        assert!(matches!(
            b.handle(Event::Paste("中\r\n/exit\x1b".into()), &[]),
            Action::Continue
        ));
        assert_eq!(b.text, "中\n/exit");
        b.handle(key(Key::F(2)), &[]);
        assert!(matches!(b.handle(key(Key::Enter), &[]), Action::Continue));
        assert!(b.text.ends_with('\n'));
        b.handle(key(Key::F(2)), &[]);
        assert!(matches!(b.handle(key(Key::Enter), &[]), Action::Submit));
    }
    #[test]
    fn paste_mode_overflow_restores_pre_paste_text() {
        let mut b = Buffer::default();
        b.insert("draft");
        b.handle(key(Key::F(2)), &[]);
        for _ in 0..22000 {
            b.handle(key(Key::Char('蓝')), &[]);
        }
        assert!(b.overflow);
        assert!(b.paste);
        assert_eq!(b.text, "draft");
        assert!(matches!(b.handle(key(Key::Enter), &[]), Action::Continue));
        assert!(!b.overflow);
        b.handle(key(Key::F(2)), &[]);
        assert!(!b.paste);
        assert!(matches!(b.handle(key(Key::Enter), &[]), Action::Submit));
        assert_eq!(b.text, "draft");
    }
    #[test]
    fn paste_mode_overflow_discards_edits_and_atomic_paste_alike() {
        let mut b = Buffer::default();
        b.insert("draft");
        b.handle(key(Key::F(2)), &[]);
        b.insert("typed");
        assert_eq!(b.text, "drafttyped");
        b.handle(Event::Paste("蓝".repeat(22000)), &[]);
        assert!(b.overflow);
        assert_eq!(b.text, "draft");
        assert!(b.paste);
    }
    #[test]
    fn completion_and_cancel() {
        let mut b = Buffer::default();
        b.insert("/doc");
        b.handle(key(Key::Tab), &[]);
        assert_eq!(b.text, "/doctor");
        b.handle(key(Key::Esc), &[]);
        assert_eq!(b.text, "");
    }
    #[test]
    fn confirmation_distinguishes_once_always_and_invalid() {
        use crate::approval::Answer;
        assert_eq!(confirmation_answer("123456", false, "123456"), Answer::Once);
        assert_eq!(
            confirmation_answer("123456!", false, "123456"),
            Answer::Always
        );
        assert_eq!(
            confirmation_answer("123456", true, "123456"),
            Answer::Declined
        );
        assert_eq!(
            confirmation_answer("123456", false, "654321"),
            Answer::Declined
        );
        assert_eq!(confirmation_answer("!", false, "123456"), Answer::Declined);
    }
}
