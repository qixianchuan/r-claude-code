use std::hash::BuildHasher;
use std::io::{self, BufRead, Read};

pub const CANCELLED: &str = "Approval cancelled";

pub fn confirm(label: &str) -> Result<(), &'static str> {
    let code = std::collections::hash_map::RandomState::new();
    let token = format!("{:06}", code.hash_one(label) % 1_000_000);
    let approved = if crate::editor::supported() {
        crate::editor::confirm(&token)
            .map_err(|_| "Approval unavailable")?
            .ok_or(CANCELLED)?
    } else {
        eprintln!("Confirm {token} (type the number to apply; anything else declines):");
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
            false
        } else {
            let digits = answer
                .strip_suffix(b"\r\n")
                .unwrap_or(&answer[..answer.len() - 1]);
            digits == token.as_bytes()
        }
    };
    if approved { Ok(()) } else { Err("Declined") }
}
