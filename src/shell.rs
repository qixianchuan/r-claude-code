//! One foreground shell command with bounded time, output and process-tree cleanup.
use crate::sandbox::Sandbox;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;
pub const MIN_TIMEOUT_MS: u64 = 100;
pub const MAX_TIMEOUT_MS: u64 = 60_000;
pub const MAX_STREAM_BYTES: usize = 32 * 1024;
/// Largest `stdin` text the Shell tool accepts (SH-01, 0.3.59).
pub const MAX_STDIN_BYTES: usize = 16 * 1024;
/// Combined stdout and stderr bytes one command (or hook) may produce before rcc stops it.
pub const MAX_TOTAL_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;
/// Windows creation flag for every background child (shell command, process-tree cleanup,
/// MCP server). A console child created without it allocates a console of its own whenever
/// rcc itself has none — one visible console window per command. `rcc` is a console
/// application on purpose (the interactive UI needs a console); its children never are.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Spawn,
    Wait,
    Timeout(u64),
    Cancelled,
    OutputLimit,
    SandboxUnavailable,
    SandboxFailed,
}

pub struct Output {
    pub sandbox: Option<&'static str>,
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stdout_total: u64,
    pub stderr: Vec<u8>,
    pub stderr_total: u64,
}

impl Output {
    pub fn format(&self) -> String {
        let mut text = String::new();
        if let Some(name) = self.sandbox {
            text.push_str(&format!("sandbox: {name}\n"));
        }
        match self.code {
            Some(code) => text.push_str(&format!("exit_code: {code}\n")),
            None => text.push_str("exit_code: none\n"),
        }
        text.push_str("stdout:\n");
        push_stream(&mut text, &self.stdout);
        if self.stdout_total > self.stdout.len() as u64 {
            text.push_str(&format!(
                "\n[truncated: {}/{} bytes]",
                self.stdout.len(),
                self.stdout_total
            ));
        }
        text.push_str("\nstderr:\n");
        push_stream(&mut text, &self.stderr);
        if self.stderr_total > self.stderr.len() as u64 {
            text.push_str(&format!(
                "\n[truncated: {}/{} bytes]",
                self.stderr.len(),
                self.stderr_total
            ));
        }
        text
    }
}

/// One captured stream as text, and what rcc had to assume to read it.
struct Decoded {
    content: String,
    /// The single-byte code page the content was decoded with. Such a code page maps every
    /// byte, so decoding with it proves nothing: the reader is told that the text is a guess.
    guess: Option<u32>,
}

/// Captured bytes as text. rcc and most modern tools print UTF-8. On Windows, `cmd.exe`,
/// PowerShell and the native tools write in the console output code page instead (936 on a
/// Chinese system, 437 on an English one) and `python` in the ANSI one, so a stream that is
/// not UTF-8 is tried against the system code pages. Elsewhere there are only two paths,
/// UTF-8 and lossy: the encoding of a Unix pipe is whatever each program chose, and rcc does
/// not guess it.
fn decode(bytes: &[u8]) -> Decoded {
    let content = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        // A character cut in half at the very end — the 32 KiB limit, or a process stopped
        // while writing — is still UTF-8. It is no evidence of another encoding.
        Err(error) if error.error_len().is_none() => String::from_utf8_lossy(bytes).into_owned(),
        Err(_) => return decode_code_pages(bytes),
    };
    Decoded {
        content,
        guess: None,
    }
}

#[cfg(windows)]
fn decode_code_pages(bytes: &[u8]) -> Decoded {
    decode_first(bytes, &code_pages())
}

#[cfg(not(windows))]
fn decode_code_pages(bytes: &[u8]) -> Decoded {
    Decoded {
        content: String::from_utf8_lossy(bytes).into_owned(),
        guess: None,
    }
}

/// One stream's text and, when rcc guessed its encoding, the line that says so.
fn push_stream(text: &mut String, bytes: &[u8]) {
    push_decoded(text, &decode(bytes));
}

fn push_decoded(text: &mut String, decoded: &Decoded) {
    text.push_str(&decoded.content);
    let Some(code_page) = decoded.guess else {
        return;
    };
    if !decoded.content.is_empty() && !decoded.content.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!(
        "[not UTF-8: decoded as Windows code page {code_page}; non-ASCII text may be wrong]\n"
    ));
}

/// Decode with the first code page that maps every byte; lossy UTF-8 when none does.
/// Kept code-page agnostic so the cascade can be tested without changing the console.
#[cfg(windows)]
fn decode_first(bytes: &[u8], code_pages: &[u32]) -> Decoded {
    for &code_page in code_pages {
        if let Some(content) = decode_with(bytes, code_page) {
            return Decoded {
                content,
                guess: guess_of(code_page),
            };
        }
    }
    // A stream that stops in the middle of a character keeps everything before it; the cut
    // character becomes U+FFFD. Only the last byte is excused, so a wrong byte anywhere
    // else still leaves the whole stream undecodable.
    if bytes.len() > 1 {
        for &code_page in code_pages {
            if let Some(mut content) = decode_with(&bytes[..bytes.len() - 1], code_page) {
                content.push('\u{fffd}');
                return Decoded {
                    content,
                    guess: guess_of(code_page),
                };
            }
        }
    }
    Decoded {
        content: String::from_utf8_lossy(bytes).into_owned(),
        guess: None,
    }
}

#[cfg(windows)]
fn code_pages() -> Vec<u32> {
    let (console, oem, ansi) = unsafe { (GetConsoleOutputCP(), GetOEMCP(), GetACP()) };
    candidates(console, oem, ansi)
}

/// The code pages a stream that is not UTF-8 is tried against, most trusted first.
#[cfg(windows)]
fn candidates(console: u32, oem: u32, ansi: u32) -> Vec<u32> {
    // `cmd.exe`, PowerShell and the native tools write in the console output code page they
    // started with. Without a console (0) that is the OEM code page, the one a new console
    // starts with.
    let written = if console != 0 { console } else { oem };
    let mut pages = Vec::new();
    for page in [written, oem, ansi] {
        if page != 0 && !pages.contains(&page) && (page == written || is_double_byte(page)) {
            pages.push(page);
        }
    }
    pages
}

/// Windows code pages whose strict decoding rejects some byte pairs: Japanese 932,
/// Simplified Chinese 936, Korean 949 and Traditional Chinese 950. Unlike a single-byte
/// code page, they can tell whether they are the right one.
#[cfg(windows)]
fn is_double_byte(code_page: u32) -> bool {
    matches!(code_page, 932 | 936 | 949 | 950)
}

/// The code page to report as a guess: a single-byte one. UTF-8 (65001) and the double-byte
/// code pages reject bytes that are not theirs.
#[cfg(windows)]
fn guess_of(code_page: u32) -> Option<u32> {
    (code_page != 65001 && !is_double_byte(code_page)).then_some(code_page)
}

/// `None` when the code page cannot map the bytes (strict, no replacement characters).
#[cfg(windows)]
fn decode_with(bytes: &[u8], code_page: u32) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    const MB_ERR_INVALID_CHARS: u32 = 0x0000_0008;
    let len = i32::try_from(bytes.len()).ok()?;
    let needed = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            len,
            std::ptr::null_mut(),
            0,
        )
    };
    if needed <= 0 {
        return None;
    }
    let mut wide = vec![0u16; needed as usize];
    let written = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            len,
            wide.as_mut_ptr(),
            needed,
        )
    };
    if written <= 0 {
        return None;
    }
    wide.truncate(written as usize);
    Some(String::from_utf16_lossy(&wide))
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn MultiByteToWideChar(
        code_page: u32,
        flags: u32,
        bytes: *const u8,
        len: i32,
        wide: *mut u16,
        wide_len: i32,
    ) -> i32;
    fn GetConsoleOutputCP() -> u32;
    fn GetOEMCP() -> u32;
    fn GetACP() -> u32;
}

/// Bytes read across one command's stdout and stderr. Both drain threads charge the same
/// counter; once it passes `MAX_TOTAL_OUTPUT_BYTES` they stop reading and the runner kills the
/// process tree, so an unbounded producer cannot keep the command alive until its timeout.
struct OutputBudget {
    used: AtomicU64,
    exceeded: AtomicBool,
}

impl OutputBudget {
    fn new() -> Self {
        Self {
            used: AtomicU64::new(0),
            exceeded: AtomicBool::new(false),
        }
    }

    /// Returns true while this chunk still fits within the shared total.
    fn charge(&self, bytes: u64) -> bool {
        let after = self
            .used
            .fetch_add(bytes, Ordering::AcqRel)
            .saturating_add(bytes);
        if after > MAX_TOTAL_OUTPUT_BYTES {
            self.exceeded.store(true, Ordering::Release);
            false
        } else {
            true
        }
    }

    fn exceeded(&self) -> bool {
        self.exceeded.load(Ordering::Acquire)
    }
}

fn drain<R: Read + Send + 'static>(
    mut reader: R,
    limit: usize,
    budget: &Arc<OutputBudget>,
) -> JoinHandle<(Vec<u8>, u64)> {
    let budget = Arc::clone(budget);
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buf = [0u8; 8192];
        let mut total = 0u64;
        loop {
            if budget.exceeded() {
                break;
            }
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    total = total.saturating_add(n as u64);
                    if !budget.charge(n as u64) {
                        break;
                    }
                    if kept.len() < limit {
                        let take = (limit - kept.len()).min(n);
                        kept.extend_from_slice(&buf[..take]);
                    }
                }
            }
        }
        (kept, total)
    })
}

/// What the runner needs from a launched command: `std::process::Child` for the plain
/// path, the sandbox's own `Process` for the Windows Low-integrity launcher.
trait Tree {
    fn id(&self) -> u32;
    fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>>;
    fn kill(&mut self) -> std::io::Result<()>;
    fn wait(&mut self) -> std::io::Result<std::process::ExitStatus>;
}

impl Tree for Child {
    fn id(&self) -> u32 {
        Child::id(self)
    }
    fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        Child::try_wait(self)
    }
    fn kill(&mut self) -> std::io::Result<()> {
        Child::kill(self)
    }
    fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        Child::wait(self)
    }
}

#[cfg(windows)]
impl Tree for crate::sandbox::Process {
    fn id(&self) -> u32 {
        crate::sandbox::Process::id(self)
    }
    fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        crate::sandbox::Process::try_wait(self)
    }
    fn kill(&mut self) -> std::io::Result<()> {
        crate::sandbox::Process::kill(self)
    }
    fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        crate::sandbox::Process::wait(self)
    }
}

type Reader = Box<dyn Read + Send>;

fn kill_tree(tree: &mut dyn Tree) {
    let pid = tree.id();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let pid = pid.to_string();
        let _ = Command::new("taskkill")
            .args(["/PID", pid.as_str(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        let group = format!("-{pid}");
        let _ = Command::new("kill")
            .args(["-KILL", group.as_str()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = tree.kill();
}

fn build_command(command_text: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("cmd");
        command.args(["/D", "/S", "/C"]);
        command.raw_arg(format!("\"{command_text}\""));
        command.creation_flags(CREATE_NO_WINDOW);
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(command_text);
        command
    }
}

/// The command line `build_command` produces on Windows, for the sandbox's own launcher.
#[cfg(windows)]
fn windows_command_line(command_text: &str) -> String {
    format!("cmd /D /S /C \"{command_text}\"")
}

fn stop(tree: &mut dyn Tree, sandbox: Option<&Sandbox>) {
    if let Some(sandbox) = sandbox {
        sandbox.terminate();
    }
    kill_tree(tree);
    let _ = tree.wait();
}

/// A launched command: the process, its captured stdout / stderr, and its stdin when
/// the caller asked to write one.
type Launched = (
    Box<dyn Tree>,
    Reader,
    Reader,
    Option<std::process::ChildStdin>,
);

/// The plain launcher: std's `Command`, with the Landlock hooks applied before exec. The
/// Windows sandbox never comes here; its commands go through `Sandbox::spawn`.
fn spawn_std(
    command_text: &str,
    root: &Path,
    envs: &[(&str, &str)],
    stdin_text: Option<&str>,
    sandbox: Option<&Sandbox>,
) -> Result<Launched, Error> {
    let mut command = build_command(command_text);
    if let Some(sandbox) = sandbox {
        sandbox.configure_command(&mut command);
    }
    for (key, value) in envs {
        command.env(key, value);
    }
    command
        .current_dir(root)
        .stdin(if stdin_text.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|_| Error::Spawn)?;
    // Windows never passes a sandbox here: its sandboxed path goes through `Sandbox::spawn`.
    #[cfg(not(windows))]
    if let Some(sandbox) = sandbox {
        sandbox
            .attach(&mut child)
            .map_err(|_| Error::SandboxFailed)?;
    }
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        stop(&mut child, sandbox);
        return Err(Error::Spawn);
    };
    let stdin = child.stdin.take();
    Ok((Box::new(child), Box::new(stdout), Box::new(stderr), stdin))
}

pub fn run(
    root: &Path,
    command_text: &str,
    timeout_ms: u64,
    stop_flag: &AtomicBool,
) -> Result<Output, Error> {
    run_with_env(root, command_text, timeout_ms, stop_flag, &[])
}

/// Same bounded foreground execution under the OS sandbox (SH-01). `temp_dir` is a
/// writable directory inside the root that becomes the command's temp directory:
/// `TEMP` / `TMP` / `TMPDIR`, so the Unix and the Windows conventions both find it.
pub fn run_sandboxed(
    root: &Path,
    command_text: &str,
    timeout_ms: u64,
    stop_flag: &AtomicBool,
    temp_dir: Option<&Path>,
) -> Result<Output, Error> {
    let envs: Vec<(&str, &str)> = match temp_dir.and_then(Path::to_str) {
        Some(temp) => vec![("TEMP", temp), ("TMP", temp), ("TMPDIR", temp)],
        None => Vec::new(),
    };
    run_inner(root, command_text, timeout_ms, stop_flag, &envs, None, true)
}

/// Same bounded foreground execution with extra per-child environment variables.
pub fn run_with_env(
    root: &Path,
    command_text: &str,
    timeout_ms: u64,
    stop_flag: &AtomicBool,
    envs: &[(&str, &str)],
) -> Result<Output, Error> {
    run_inner(root, command_text, timeout_ms, stop_flag, envs, None, false)
}

/// Same bounded foreground execution with optional bounded stdin text (hooks use this for JSON events).
pub fn run_with_env_input(
    root: &Path,
    command_text: &str,
    timeout_ms: u64,
    stop_flag: &AtomicBool,
    envs: &[(&str, &str)],
    stdin_text: Option<&str>,
) -> Result<Output, Error> {
    run_inner(
        root,
        command_text,
        timeout_ms,
        stop_flag,
        envs,
        stdin_text,
        false,
    )
}

fn run_inner(
    root: &Path,
    command_text: &str,
    timeout_ms: u64,
    stop_flag: &AtomicBool,
    envs: &[(&str, &str)],
    stdin_text: Option<&str>,
    sandboxed: bool,
) -> Result<Output, Error> {
    if stop_flag.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    let sandbox = if sandboxed {
        Some(Sandbox::prepare(root).map_err(|e| match e {
            crate::sandbox::Error::Unavailable => Error::SandboxUnavailable,
            crate::sandbox::Error::Failed => Error::SandboxFailed,
        })?)
    } else {
        None
    };
    // Windows runs sandboxed commands at Low integrity through the sandbox's own launcher;
    // everywhere else the Job / Landlock hooks attach to a std::process::Command.
    #[cfg(windows)]
    let launched = if let Some(sandbox) = sandbox.as_ref() {
        let line = windows_command_line(command_text);
        let spawned = sandbox
            .spawn(&line, root, envs)
            .map_err(|_| Error::SandboxFailed)?;
        (
            Box::new(spawned.child) as Box<dyn Tree>,
            spawned.stdout,
            spawned.stderr,
            None,
        )
    } else {
        spawn_std(command_text, root, envs, stdin_text, sandbox.as_ref())?
    };
    #[cfg(not(windows))]
    let launched = spawn_std(command_text, root, envs, stdin_text, sandbox.as_ref())?;
    let (mut child, stdout, stderr, stdin) = launched;
    let budget = Arc::new(OutputBudget::new());
    let stdout = drain(stdout, MAX_STREAM_BYTES, &budget);
    let stderr = drain(stderr, MAX_STREAM_BYTES, &budget);
    let writer = stdin_text.map(|text| {
        let bytes = text.as_bytes().to_vec();
        thread::spawn(move || {
            use std::io::Write;
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(&bytes);
            }
        })
    });
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let status = loop {
        if stop_flag.load(Ordering::Relaxed) {
            stop(child.as_mut(), sandbox.as_ref());
            break Err(Error::Cancelled);
        }
        if budget.exceeded() {
            stop(child.as_mut(), sandbox.as_ref());
            break Err(Error::OutputLimit);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(_) => {
                stop(child.as_mut(), sandbox.as_ref());
                break Err(Error::Wait);
            }
        }
        if Instant::now() >= deadline {
            stop(child.as_mut(), sandbox.as_ref());
            break Err(Error::Timeout(timeout_ms));
        }
        thread::sleep(Duration::from_millis(10));
    };
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    let (stdout, stdout_total) = stdout.join().unwrap_or((Vec::new(), 0));
    let (stderr, stderr_total) = stderr.join().unwrap_or((Vec::new(), 0));
    // A command that writes past the total and exits before the next poll still fails.
    let status = match status {
        Ok(_) if budget.exceeded() => Err(Error::OutputLimit),
        other => other,
    };
    status.map(|status| Output {
        sandbox: sandbox.as_ref().map(|_| Sandbox::name()),
        code: status.code(),
        stdout,
        stdout_total,
        stderr,
        stderr_total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn blocking_command() -> &'static str {
        if cfg!(windows) {
            "ping -n 20 127.0.0.1 >nul"
        } else {
            "sleep 20"
        }
    }

    #[test]
    fn captures_stdout_and_exit_code() {
        let root = std::env::temp_dir();
        let output = run(&root, "echo hello", 5_000, &AtomicBool::new(false)).unwrap();
        assert_eq!(output.code, Some(0));
        let text = output.format();
        assert!(text.contains("exit_code: 0"), "{text}");
        assert!(text.contains("hello"), "{text}");
    }

    #[test]
    fn drain_keeps_limit_and_still_counts_all() {
        let budget = Arc::new(OutputBudget::new());
        let (kept, total) = drain(std::io::repeat(b'x').take(70_000), 32_768, &budget)
            .join()
            .unwrap();
        assert!(!budget.exceeded());
        assert_eq!(kept.len(), 32_768);
        assert_eq!(total, 70_000);
        let output = Output {
            sandbox: None,
            code: Some(0),
            stdout: kept,
            stdout_total: total,
            stderr: Vec::new(),
            stderr_total: 0,
        };
        assert!(output.format().contains("[truncated: 32768/70000 bytes]"));
    }

    #[test]
    fn drain_stops_at_the_combined_output_limit() {
        let exact = Arc::new(OutputBudget::new());
        let (kept, total) = drain(
            std::io::repeat(b'x').take(MAX_TOTAL_OUTPUT_BYTES),
            MAX_STREAM_BYTES,
            &exact,
        )
        .join()
        .unwrap();
        assert_eq!(kept.len(), MAX_STREAM_BYTES);
        assert_eq!(total, MAX_TOTAL_OUTPUT_BYTES);
        assert!(!exact.exceeded());

        let over = Arc::new(OutputBudget::new());
        let (kept, total) = drain(
            std::io::repeat(b'x').take(MAX_TOTAL_OUTPUT_BYTES + 1),
            MAX_STREAM_BYTES,
            &over,
        )
        .join()
        .unwrap();
        assert!(over.exceeded());
        assert!(total > MAX_TOTAL_OUTPUT_BYTES);
        assert!(kept.len() <= MAX_STREAM_BYTES);
    }

    #[test]
    fn drains_share_the_combined_output_limit() {
        let half = MAX_TOTAL_OUTPUT_BYTES / 2;
        let exact = Arc::new(OutputBudget::new());
        let stdout = drain(std::io::repeat(b'x').take(half), MAX_STREAM_BYTES, &exact);
        let stderr = drain(std::io::repeat(b'y').take(half), MAX_STREAM_BYTES, &exact);
        let (stdout, stdout_total) = stdout.join().unwrap();
        let (stderr, stderr_total) = stderr.join().unwrap();
        assert!(!exact.exceeded());
        assert_eq!(stdout_total + stderr_total, MAX_TOTAL_OUTPUT_BYTES);
        assert_eq!(stdout.len(), MAX_STREAM_BYTES);
        assert_eq!(stderr.len(), MAX_STREAM_BYTES);

        let over = Arc::new(OutputBudget::new());
        let stdout = drain(std::io::repeat(b'x').take(half), MAX_STREAM_BYTES, &over);
        let stderr = drain(
            std::io::repeat(b'y').take(half + 1),
            MAX_STREAM_BYTES,
            &over,
        );
        let (stdout, stdout_total) = stdout.join().unwrap();
        let (stderr, stderr_total) = stderr.join().unwrap();
        assert!(over.exceeded());
        assert_eq!(stdout_total + stderr_total, MAX_TOTAL_OUTPUT_BYTES + 1);
        assert!(stdout.len() <= MAX_STREAM_BYTES);
        assert!(stderr.len() <= MAX_STREAM_BYTES);
    }

    #[test]
    fn timeout_stops_blocking_command() {
        let started = Instant::now();
        let result = run(
            &std::env::temp_dir(),
            blocking_command(),
            300,
            &AtomicBool::new(false),
        );
        assert!(matches!(result, Err(Error::Timeout(300))));
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn decode_keeps_utf8_output() {
        assert_eq!(decode("中文 ok".as_bytes()).content, "中文 ok");
        assert_eq!(decode(b"").content, "");
    }

    #[test]
    fn truncated_utf8_tail_stays_utf8() {
        // The 32 KiB limit cuts this text inside a character. Whatever code pages this
        // system has, the text stays Chinese and only the cut character is lost.
        let whole = "中文输出\n".repeat(5000);
        let cut = &whole.as_bytes()[..MAX_STREAM_BYTES];
        let content = decode(cut).content;
        assert_eq!(content, String::from_utf8_lossy(cut));
        assert!(content.starts_with("中文输出\n中文输出\n"), "{content}");
        assert!(content.ends_with("中文\u{fffd}"), "{content}");
    }

    #[cfg(windows)]
    #[test]
    fn single_byte_code_page_maps_every_byte() {
        // What single-byte code pages make of GBK bytes for 拒绝访问, and of the byte python
        // writes for é on a Western system: text that looks real and has no replacement
        // character. Decoding with them succeeds always, so it proves nothing.
        let gbk = [190u8, 220, 190, 248, 183, 195, 206, 202];
        assert_eq!(decode_with(&gbk, 437).as_deref(), Some("╛▄╛°╖├╬╩"));
        assert_eq!(decode_with(&gbk, 850).as_deref(), Some("¥▄¥°À├╬╩"));
        assert_eq!(decode_with(&gbk, 1252).as_deref(), Some("¾Ü¾ø·ÃÎÊ"));
        assert_eq!(decode_with(&[0xE9], 437).as_deref(), Some("Θ"));
    }

    #[cfg(windows)]
    #[test]
    fn decode_falls_back_through_code_pages() {
        // GBK bytes of 拒绝访问 — what cmd's own refusal message is on a 936 system.
        let gbk = [190u8, 220, 190, 248, 183, 195, 206, 202];
        assert_eq!(decode_with(&gbk, 936).as_deref(), Some("拒绝访问"));
        assert_eq!(decode_with(&gbk, 65001), None);
        assert_eq!(decode_first(&gbk, &[65001, 936]).content, "拒绝访问");
        assert_eq!(decode_first(b"plain", &[65001]).content, "plain");
        assert!(decode_first(&gbk, &[]).content.contains('\u{fffd}'));
        assert!(!code_pages().is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn code_pages_keep_what_cmd_writes_and_double_byte_fallbacks() {
        // Japanese, Chinese, Korean and Traditional Chinese systems, with a system or a
        // UTF-8 console code page: unchanged.
        for page in [932u32, 936, 949, 950] {
            assert_eq!(candidates(page, page, page), [page]);
            assert_eq!(candidates(65001, page, page), [65001, page]);
            assert_eq!(candidates(0, page, page), [page]);
        }
        // A single-byte console code page is what cmd.exe writes in, so it stays. The
        // single-byte OEM and ANSI ones behind it cannot tell right from wrong.
        assert_eq!(candidates(437, 437, 1252), [437]);
        assert_eq!(candidates(65001, 437, 1252), [65001]);
        assert_eq!(candidates(0, 437, 1252), [437]);
        assert!(candidates(0, 0, 0).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn guessed_code_page_is_reported() {
        let gbk = [190u8, 220, 190, 248, 183, 195, 206, 202];
        let guess = decode_first(&gbk, &[437]);
        assert_eq!(
            (guess.content.as_str(), guess.guess),
            ("╛▄╛°╖├╬╩", Some(437))
        );
        assert_eq!(decode_first(&gbk, &[65001, 936]).guess, None);
        assert_eq!(decode_first(&gbk, &[]).guess, None);
        // The note follows the text on a line of its own; text that needed no guess has none.
        let mut text = String::new();
        push_decoded(&mut text, &guess);
        assert_eq!(
            text,
            "╛▄╛°╖├╬╩\n[not UTF-8: decoded as Windows code page 437; non-ASCII text may be wrong]\n"
        );
        let mut text = String::new();
        push_decoded(&mut text, &decode_first(b"caf\xe9\r\n", &[437]));
        assert_eq!(
            text,
            "cafΘ\r\n[not UTF-8: decoded as Windows code page 437; non-ASCII text may be wrong]\n"
        );
        let mut text = String::new();
        push_decoded(&mut text, &decode_first(&gbk, &[65001, 936]));
        assert_eq!(text, "拒绝访问");
    }

    #[cfg(windows)]
    #[test]
    fn cut_double_byte_tail_keeps_the_text() {
        // GBK bytes of 拒绝访问 followed by the first half of the next character.
        let gbk = [190u8, 220, 190, 248, 183, 195, 206, 202];
        let mut cut = gbk.to_vec();
        cut.push(0xBE);
        let decoded = decode_first(&cut, &[936]);
        assert_eq!(
            (decoded.content.as_str(), decoded.guess),
            ("拒绝访问\u{fffd}", None)
        );
        // A wrong byte anywhere else still leaves the whole stream undecodable.
        let mut broken = Vec::new();
        broken.extend_from_slice(&gbk[..1]);
        broken.push(b' ');
        broken.extend_from_slice(&gbk[1..]);
        broken.push(0xBE);
        let decoded = decode_first(&broken, &[936]);
        assert!(decoded.content.contains('\u{fffd}'), "{}", decoded.content);
        assert!(!decoded.content.contains('拒'));
        assert_eq!(decoded.guess, None);
    }

    #[cfg(windows)]
    #[test]
    fn sandbox_job_object_runs_and_reports() {
        // Never label the shared temp directory itself: the root is a fresh subdirectory.
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        std::fs::create_dir(&root).unwrap();
        let guard = crate::sandbox::Guard::acquire(&root).unwrap();
        let output = run_sandboxed(
            &root,
            "echo sandboxed",
            5_000,
            &AtomicBool::new(false),
            Some(guard.temp_dir()),
        )
        .unwrap();
        assert_eq!(output.code, Some(0));
        let text = output.format();
        assert!(
            text.starts_with("sandbox: job-object+low-integrity\n"),
            "{text}"
        );
        assert!(text.contains("sandboxed"), "{text}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sandbox_landlock_blocks_writes_outside_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        std::fs::create_dir(&root).unwrap();
        let guard = crate::sandbox::Guard::acquire(&root).unwrap();
        // The system temp directory is denied like any other path outside the root; the
        // guard's temp directory is writable and is what TMPDIR points at.
        let output = run_sandboxed(
            &root,
            "echo ok > inside.txt; if echo bad > ../outside.txt 2>/dev/null; then echo wrote; else echo blocked; fi; \
             if mktemp >/dev/null 2>&1; then echo tmp_writable; else echo tmp_denied; fi; \
             echo t > \"$TMPDIR/t.txt\" && echo guard_tmp_ok",
            5_000,
            &AtomicBool::new(false),
            Some(guard.temp_dir()),
        )
        .unwrap();
        assert_eq!(output.code, Some(0));
        let text = output.format();
        assert!(text.starts_with("sandbox: landlock\n"), "{text}");
        assert!(text.contains("blocked"), "{text}");
        assert!(text.contains("tmp_denied"), "{text}");
        assert!(text.contains("guard_tmp_ok"), "{text}");
        assert!(root.join("inside.txt").exists());
        assert!(!temp.path().join("outside.txt").exists());
        assert!(guard.temp_dir().join("t.txt").is_file());
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    #[test]
    fn sandbox_is_unsupported_elsewhere() {
        let result = run_sandboxed(
            &std::env::temp_dir(),
            "echo x",
            1_000,
            &AtomicBool::new(false),
            None,
        );
        assert!(matches!(result, Err(Error::SandboxUnavailable)));
    }

    #[test]
    fn cancel_stops_blocking_command() {
        let flag = Arc::new(AtomicBool::new(false));
        let trigger = Arc::clone(&flag);
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            trigger.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let result = run(&std::env::temp_dir(), blocking_command(), 10_000, &flag);
        handle.join().unwrap();
        assert!(matches!(result, Err(Error::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(4));
    }
}
