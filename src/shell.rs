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
        text.push_str(&String::from_utf8_lossy(&self.stdout));
        if self.stdout_total > self.stdout.len() as u64 {
            text.push_str(&format!(
                "\n[truncated: {}/{} bytes]",
                self.stdout.len(),
                self.stdout_total
            ));
        }
        text.push_str("\nstderr:\n");
        text.push_str(&String::from_utf8_lossy(&self.stderr));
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

fn kill_tree(child: &mut Child) {
    let pid = child.id();
    #[cfg(windows)]
    {
        let pid = pid.to_string();
        let _ = Command::new("taskkill")
            .args(["/PID", pid.as_str(), "/T", "/F"])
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
    let _ = child.kill();
}

fn build_command(command_text: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("cmd");
        command.args(["/D", "/S", "/C"]);
        command.raw_arg(format!("\"{command_text}\""));
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(command_text);
        command
    }
}

fn stop(tree: &mut Child, sandbox: Option<&Sandbox>) {
    if let Some(sandbox) = sandbox {
        sandbox.terminate();
    }
    kill_tree(tree);
    let _ = tree.wait();
}

pub fn run(
    root: &Path,
    command_text: &str,
    timeout_ms: u64,
    stop_flag: &AtomicBool,
) -> Result<Output, Error> {
    run_with_env(root, command_text, timeout_ms, stop_flag, &[])
}

/// Same bounded foreground execution under the OS sandbox (SH-01).
pub fn run_sandboxed(
    root: &Path,
    command_text: &str,
    timeout_ms: u64,
    stop_flag: &AtomicBool,
) -> Result<Output, Error> {
    run_inner(root, command_text, timeout_ms, stop_flag, &[], None, true)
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
    let mut command = build_command(command_text);
    if let Some(sandbox) = &sandbox {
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
    if let Some(sandbox) = &sandbox {
        sandbox
            .attach(&mut child)
            .map_err(|_| Error::SandboxFailed)?;
    }
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        stop(&mut child, sandbox.as_ref());
        return Err(Error::Spawn);
    };
    let stdout = drain(stdout, MAX_STREAM_BYTES);
    let stderr = drain(stderr, MAX_STREAM_BYTES);
    let writer = stdin_text.map(|text| {
        let mut stdin = child.stdin.take();
        let bytes = text.as_bytes().to_vec();
        thread::spawn(move || {
            use std::io::Write;
            if let Some(mut stdin) = stdin.take() {
                let _ = stdin.write_all(&bytes);
            }
        })
    });
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let status = loop {
        if stop_flag.load(Ordering::Relaxed) {
            stop(&mut child, sandbox.as_ref());
            break Err(Error::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(_) => {
                stop(&mut child, sandbox.as_ref());
                break Err(Error::Wait);
            }
        }
        if Instant::now() >= deadline {
            stop(&mut child, sandbox.as_ref());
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

    #[cfg(windows)]
    #[test]
    fn sandbox_job_object_runs_and_reports() {
        let output = run_sandboxed(
            &std::env::temp_dir(),
            "echo sandboxed",
            5_000,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(output.code, Some(0));
        let text = output.format();
        assert!(text.starts_with("sandbox: job-object\n"), "{text}");
        assert!(text.contains("sandboxed"), "{text}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sandbox_landlock_blocks_writes_outside_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        std::fs::create_dir(&root).unwrap();
        let output = run_sandboxed(
            &root,
            "echo ok > inside.txt; if echo bad > ../outside.txt 2>/dev/null; then echo wrote; else echo blocked; fi",
            5_000,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(output.code, Some(0));
        let text = output.format();
        assert!(text.starts_with("sandbox: landlock\n"), "{text}");
        assert!(text.contains("blocked"), "{text}");
        assert!(root.join("inside.txt").exists());
        assert!(!temp.path().join("outside.txt").exists());
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    #[test]
    fn sandbox_is_unsupported_elsewhere() {
        let result = run_sandboxed(
            &std::env::temp_dir(),
            "echo x",
            1_000,
            &AtomicBool::new(false),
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
