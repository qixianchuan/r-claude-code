use std::hash::BuildHasher;
use std::io::{self, BufRead, Read};

pub const CANCELLED: &str = "Approval cancelled";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Once,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Once,
    Always,
    Declined,
    Cancelled,
}

fn parse_line(answer: &[u8], token: &str) -> Answer {
    let Some(line) = answer.strip_suffix(b"\n") else {
        return Answer::Declined;
    };
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    if line == token.as_bytes() {
        Answer::Once
    } else if line
        .strip_suffix(b"!")
        .is_some_and(|digits| digits == token.as_bytes())
    {
        Answer::Always
    } else {
        Answer::Declined
    }
}

pub fn confirm(label: &str) -> Result<Choice, &'static str> {
    let code = std::collections::hash_map::RandomState::new();
    let token = format!("{:06}", code.hash_one(label) % 1_000_000);
    let answer = if crate::editor::supported() {
        crate::editor::confirm(&token).map_err(|_| "Approval unavailable")?
    } else {
        eprintln!(
            "Confirm {token} (type the number to apply, add ! to allow this exact call for this question; anything else declines):"
        );
        let mut answer = Vec::new();
        let mut input = io::stdin().lock();
        (&mut input)
            .take(32)
            .read_until(b'\n', &mut answer)
            .map_err(|_| "Approval unavailable")?;
        if !answer.ends_with(b"\n") {
            input
                .skip_until(b'\n')
                .map_err(|_| "Approval unavailable")?;
            Answer::Declined
        } else {
            parse_line(&answer, &token)
        }
    };
    match answer {
        Answer::Once => Ok(Choice::Once),
        Answer::Always => Ok(Choice::Always),
        Answer::Declined => Err("Declined"),
        Answer::Cancelled => Err(CANCELLED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_lines_distinguish_once_always_and_declines() {
        assert_eq!(parse_line(b"123456\n", "123456"), Answer::Once);
        assert_eq!(parse_line(b"123456\r\n", "123456"), Answer::Once);
        assert_eq!(parse_line(b"123456!\n", "123456"), Answer::Always);
        assert_eq!(parse_line(b"123456!\r\n", "123456"), Answer::Always);
        for bad in [
            &b"123456"[..],
            &b"123456\r"[..],
            &b"12345!\n"[..],
            &b"123456!!\n"[..],
            &b"123456 \n"[..],
            &b"!123456\n"[..],
            &b"654321\n"[..],
            &b"\n"[..],
        ] {
            assert_eq!(parse_line(bad, "123456"), Answer::Declined);
        }
    }
}
