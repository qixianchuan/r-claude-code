//! One foreground shell command with bounded time, output and process-tree cleanup.
use crate::sandbox::Sandbox;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;
pub const MIN_TIMEOUT_MS: u64 = 100;
pub const MAX_TIMEOUT_MS: u64 = 60_000;
pub const MAX_STREAM_BYTES: usize = 32 * 1024;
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
        text.push_str(&decode(&self.stdout));
        if self.stdout_total > self.stdout.len() as u64 {
            text.push_str(&format!(
                "\n[truncated: {}/{} bytes]",
                self.stdout.len(),
                self.stdout_total
            ));
        }
        text.push_str("\nstderr:\n");
        text.push_str(&decode(&self.stderr));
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

/// Captured bytes as text. rcc and most modern tools print UTF-8, but Windows console
/// programs (`cmd.exe`'s own messages, `python`, native tools) write in the console output
/// code page — 936 on a Chinese system, 437 on an English one — so those bytes are not
/// UTF-8 and `from_utf8_lossy` alone would turn them into replacement characters.
fn decode(bytes: &[u8]) -> String {
    #[cfg(windows)]
    if std::str::from_utf8(bytes).is_err() {
        return decode_first(bytes, &code_pages());
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// Decode with the first code page that maps every byte; lossy UTF-8 when none does.
/// Kept code-page agnostic so the cascade can be tested without changing the console.
#[cfg(windows)]
fn decode_first(bytes: &[u8], code_pages: &[u32]) -> String {
    for &code_page in code_pages {
        if let Some(text) = decode_with(bytes, code_page) {
            return text;
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(windows)]
fn code_pages() -> Vec<u32> {
    // What cmd and console programs actually write with, then the OEM and ANSI ones as
    // fallbacks: a UTF-8 console code page says nothing about a child that kept the
    // system ANSI code page.
    let mut pages = Vec::new();
    for page in unsafe { [GetConsoleOutputCP(), GetOEMCP(), GetACP()] } {
        if page != 0 && !pages.contains(&page) {
            pages.push(page);
        }
    }
    pages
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

fn drain<R: Read + Send + 'static>(mut reader: R, limit: usize) -> JoinHandle<(Vec<u8>, u64)> {
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buf = [0u8; 8192];
        let mut total = 0u64;
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    total = total.saturating_add(n as u64);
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
    let stdout = drain(stdout, MAX_STREAM_BYTES);
    let stderr = drain(stderr, MAX_STREAM_BYTES);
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
        let (kept, total) = drain(std::io::repeat(b'x').take(70_000), 32_768)
            .join()
            .unwrap();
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
        assert_eq!(decode("中文 ok".as_bytes()), "中文 ok");
        assert_eq!(decode(b""), "");
    }

    #[cfg(windows)]
    #[test]
    fn decode_falls_back_through_code_pages() {
        // GBK bytes of 拒绝访问 — what cmd's own refusal message is on a 936 system.
        let gbk = [190u8, 220, 190, 248, 183, 195, 206, 202];
        assert_eq!(decode_with(&gbk, 936).as_deref(), Some("拒绝访问"));
        assert_eq!(decode_with(&gbk, 65001), None);
        assert_eq!(decode_first(&gbk, &[65001, 936]), "拒绝访问");
        assert_eq!(decode_first(b"plain", &[65001]), "plain");
        assert!(decode_first(&gbk, &[]).contains('\u{fffd}'));
        assert!(!code_pages().is_empty());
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
