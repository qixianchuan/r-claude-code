<p align="center">
  <img src="assets/banner.svg" alt="rClaudeCode" width="100%" />
</p>

<div align="center">

### 🦀 rClaudeCode (`rcc`) — a terminal AI coding assistant written in pure Rust

> Independently implemented in Rust, using [j-claude-code](https://gitee.com/qixianchuan/j-claude-code) behavior and regression cases as a reference: run the **"model → tools → results"** loop inside a local repository — read code, search, edit one file precisely, or run one foreground command after confirmation, with request budgets, approvals and checkpoints.

![Rust](https://img.shields.io/badge/Rust-2024%20edition-de6b2e?style=flat-square&logo=rust&logoColor=white)
![Cargo](https://img.shields.io/badge/Cargo-1.101-f59e0b?style=flat-square&logo=rust&logoColor=white)
![Tests](https://img.shields.io/badge/Tests-440%20green-10B981?style=flat-square&logo=rust&logoColor=white)
![Coverage](https://img.shields.io/badge/LLVM%20line-93.60%25-10B981?style=flat-square)
![Version](https://img.shields.io/badge/Version-0.3.61-f59e0b?style=flat-square)
![Platform](https://img.shields.io/badge/Platform-Windows%20x64%20%7C%20Linux%2FmacOS%20CI-0078D4?style=flat-square)
![License](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue?style=flat-square)

[简体中文](README.md) · [Quick Start](#-quick-start) · [Features](#-features) · [Tools](#tools) · [Hooks](#hooks) · [MCP](#mcp) · [Numbers](#-numbers) · [Docs](#-documentation) · [License](#-license)

</div>

## ⚡ Quick Start

Prerequisites: **Rust stable** (2024 edition; `rustfmt` and `clippy` for checks) and **Python 3.12+** only if you want to run the regression/packaging scripts. The first build needs network access for the dependencies pinned in `Cargo.lock`.

```bash
# 1. Build and run the offline demo (no API key required; it prints the Chinese word for blue, 蓝色)
cargo build --locked --release
./target/release/rcc demo                 # Windows: .\target\release\rcc.exe demo

# 2. Configure a provider key (OpenAI or Anthropic)
export OPENAI_API_KEY=sk-xxx
export OPENAI_MODEL=gpt-4o-mini
export RCC_PROVIDER=openai                # or anthropic

# 3. Start an interactive session
./target/release/rcc chat
```

### Common commands

```bash
# Offline demo and local search (no network, no API key)
./target/release/rcc demo
./target/release/rcc glob '**/*.rs' --root .
./target/release/rcc grep '^pub trait Tool' --root src

# One-shot prompt
./target/release/rcc -p "Explain Rust ownership"
./target/release/rcc -p "Read Cargo.toml and list its dependencies" --root . --allow-read Cargo.toml

# Interactive chat with a read-only project snapshot
./target/release/rcc chat --root src --share-project --history-budget 4096

# Shell: confirm with a six-digit code, then run one foreground command in root (default: no sandbox;
# --sandbox adds OS-level limits, see "Security model" below)
./target/release/rcc -p "Run the tests and summarize failures" --root . --allow-shell
./target/release/rcc -p "Run the tests and summarize failures" --root . --allow-shell --sandbox

# Sessions: list, resume, or prune old sessions for the current directory (--dry-run only reports counts; --older-than DAYS filters by age)
./target/release/rcc sessions
./target/release/rcc sessions prune 5 --dry-run
./target/release/rcc sessions prune 5 --older-than 30 --dry-run
./target/release/rcc --resume

# Opt-in extras (each needs its explicit flag; hooks, MCP and tool arguments are described below)
./target/release/rcc skills                              # list built-in and user skills, offline
./target/release/rcc chat --trust-skills .               # add project skills from ./.rcc/skills
./target/release/rcc -p "Summarize a.txt" --root . --allow-read a.txt --allow-subagent

# MCP offline demo (in-process server; calls ask for the confirmation code shown on screen)
./target/release/rcc mcp status
./target/release/rcc mcp list
./target/release/rcc mcp call demo.echo 'hello'
```

> Inside a session, 17 slash commands are available — see [Slash commands](#slash-commands) below for what each one does.

### Keyboard shortcuts (inline editor)

`rcc chat` enables the inline editor when stdin, stdout and stderr are all terminals (it also falls back when the terminal is too narrow, output is redirected or `TERM=dumb`); `--plain` uses line-by-line input and full answers.

| Key | Action |
|---|---|
| ← →, Home, End, Backspace, Delete | Move or delete by grapheme; long lines scroll horizontally and wrapped lines show ↵ |
| ↑ ↓ | Browse questions already answered in this session; going past the end restores the draft |
| Tab | Complete `/` commands; lists the candidates when several match |
| F2 | Toggle multi-line paste. **On Windows press F2 first**, wait for `paste>`, paste, press F2 again, check, then press Enter to submit |
| Esc / Ctrl+C | Clear the draft while typing; in an enhanced terminal it also cancels a model wait, a read-only batch, a Shell run or the confirmation prompt. A commit that already started is not interrupted |
| Ctrl+D | Exit when the input is empty |

### Slash commands

| Command | Behaviour |
|---|---|
| `/help`, `/exit` | Print help or leave; a trailing `\` continues the line, EOF exits |
| `/history` | List the user turns of the successful Q&A pairs in this session |
| `/usage` | Reported token total, requests with missing usage, and how many complete pairs fit in the history budget |
| `/sessions`, `/resume [ID|PATH]` | List the sessions of this directory or switch to one by ID or snapshot path; a successful switch clears file permissions |
| `/sessions prune KEEP [--dry-run] [--older-than DAYS]` | Keep the newest `KEEP` sessions of this directory (0..=100000) and always the current one; busy sessions are skipped. With `--older-than DAYS` (1..=36500), only candidates whose last recorded pair is strictly older than `DAYS × 24h` are deleted (last pair `at < now - DAYS×86_400_000` ms; equal or future timestamps stay), still after keeping the newest `KEEP` and the current session. `--dry-run` and `--older-than DAYS` may follow KEEP in any order; invalid, repeated, missing or extra arguments are rejected before anything is deleted (CLI exit 2). `--dry-run` only prints `Would remove N sessions (kept K, skipped S busy)`. The same story is available as `rcc sessions prune KEEP [--dry-run] [--older-than DAYS]` |
| `/clear` | Start from an empty conversation and drop file permissions **and `--root`** (so `RCC.md` is no longer injected); the log on disk is kept |
| `/save` | Retry writing a session that fell back to memory because storage failed; a normal session or `--no-save` only prints a notice. `/save PATH` writes the current Q&A pairs as a new JSONL snapshot: temp file in the same parent + `sync_all` + `persist_noclobber`, an existing target fails with `Save destination already exists`, parent directories are not created, an empty session fails with `No pairs to save`, and `--no-save` refuses; a degraded session can be rescued this way; the success line goes to stdout and prints `rcc --resume PATH`; snapshots are not listed under `/sessions` and are not removed by `prune` |
| `/export PATH` | Stream every in-memory pair into a **new** Markdown file (`create_new`, so an existing target fails with `Export destination already exists`); parent directories are not created |
| `/doctor` | Offline check of the local directory, environment variables and `RCC.md` state (`rcc_md=loaded source=... bytes=...` / `disabled` / `absent` / `invalid: ...`) |
| `/context` | Offline view of the window, input limit, history budget, complete pairs and excerpts, the last request estimate, `context_percent` and the 60%/80% hint; adds `summary_pairs`/`summary_tokens`/`summary_used` while a model summary is active |
| `/compact`, `/compact off` | Build the structured local summary early (no model call, log untouched) or return to the automatic policy |
| `/compact model` | Opt-in model summary of the old prefix (one request without tools); calling it again merges incrementally, `/compact model refresh` regenerates it, and on failure the previous summary is kept |
| `/model`, `/models` | Show the current model or the local defaults of both protocols; `/model protocol[:model-id]` switches |
| `/mcp [status \| list \| schema openai\|anthropic \| call SERVER.TOOL TEXT]` | In-process MCP demo; never sent to the model and never written to the session |
| `/skills [NAME]`, `/skill NAME [--ref NAME.md] [TASK]` | Offline list or preview, or send one skill body to the model |

A successful `/model` switch opens a new session and clears file permissions and `--root`; with `--no-save` the old conversation is dropped from memory.

### Local editing without a model call

`rcc edit`, `rcc write` and `rcc restore` change files directly, going through the same preview → six-digit code → checkpoint path the model uses.

```bash
# Preview only (unified diff on stderr): nothing is written without --apply
./target/release/rcc edit notes.txt --root . 'old heading' 'new heading'
./target/release/rcc edit notes.txt --root . 'old heading' 'new heading' --apply
./target/release/rcc write draft.txt --root . 'first version'

# A successful write prints "Checkpoint: rcc-..." on stderr; restore it from the same root and path
./target/release/rcc restore notes.txt --root . rcc-0123456789abcdef
./target/release/rcc restore notes.txt --root . rcc-0123456789abcdef --apply
```

- `Edit` needs one exact match; `--all` replaces every non-overlapping match from left to right. `Write` only creates a new file and never overwrites. Paths use `/`, the parent directory must exist, and dot-prefixed segments, links, binary files and files over 64 KiB are rejected.
- Restoring a checkpoint that created a file deletes that file; a restore never creates a checkpoint of its own. Command-line arguments may stay in your shell history, so avoid secrets.

### Build and verify from source

```bash
git clone https://github.com/qixianchuan/r-claude-code.git
cd r-claude-code
cargo build --locked --release   # output: target/release/rcc (rcc.exe on Windows)
cargo test --locked              # 163 Rust unit tests + 11 offline integration tests
```

`rcc --version` prints `rcc 0.3.61`; `rcc demo` prints the Chinese word for blue (蓝色).

To run the full regression gate:

```bash
python scripts/verify.py   # fmt + clippy + cargo test + debug/release builds + Python suites (262 tests)
python scripts/coverage.py # LLVM line coverage gate (85% required; current: 93.60%)
```

Since `0.3.26`, GitHub Actions runs the same `scripts/verify.py` on `ubuntu-latest` and `macos-latest`, with `scripts/coverage.py` on Ubuntu only; real models, PTY, soak, packaging and mutation scripts are not run in CI. See [67 · GitHub Actions cross-platform verification (Chinese)](docs/67-github-actions-matrix.md).

## 🧭 Features

| Area | What it does |
|---|---|
| 🤖 **Agent loop** | Up to 8 rounds of model → batch validation → tools → results; up to 4 read-only tools in parallel with results restored in order; cooperative cancellation via Ctrl+C / ESC; exit codes 0/2/3/4/5/130 |
| 🧩 **Tools & files** | 8 tools (`Read` / `Glob` / `Grep` / `Edit` / `Write` / `Shell`, plus optional `Subagent` and `Skill`) · `.gitignore`-aware snapshot with parallel scanning · edit preview → six-digit confirmation → checkpoint → `restore` · Shell runs one foreground command after confirmation (stdout+stderr over 4 MiB fails and terminates the process tree; since `0.3.59` an optional `stdin` text of up to 16384 bytes is piped to the command and refused under `--sandbox`) with timeout/cancellation process-tree cleanup, optionally under `--sandbox` (Windows Job Object + Low-integrity write isolation, Linux Landlock; the temp directory is redirected inside the root) |
| 🔌 **Dual protocol** | OpenAI Chat Completions and Anthropic Messages SSE · local `models` / `/model` switching (a successful switch opens a new session and resets permissions) |
| 💬 **Terminal UI** | Inline editing (grapheme movement, history, Tab completion, F2 multiline paste with whole-paste rollback on overflow), streaming preview, JSONL sessions, `/save PATH` snapshots and `--resume [ID|PATH]`, plus `--plain` fallback |
| 🧠 **Context budget** | `RCC_CONTEXT_TOKENS` (default 65536) and `--history-budget` (default 8192) · three-stage compaction: trim old tool output → structured local summary (no model call) → opt-in `/compact model` model summary (incremental merge and explicit refresh; failures fall back to the local summary) · `/context` shows budget percent and `summary_pairs`/`summary_tokens`/`summary_used` · project `RCC.md` loaded from `--root` (`RCC_NO_RCC=1` disables) |
| 🧰 **Skills & MCP** | Built-in / user / project `.rcc/skills` (name + description index in the system prompt; `Skill` loads the body on demand; project skills require `--trust-skills`) · `rmcp 3.17.1`: CLI `rcc mcp` supports `memory`/`stdio`; Agent `--mcp-config FILE` registers stdio tools as `mcp__server__tool` with six-digit approval per call, ≤16 KiB results and cancellation notifications on timeout/cancel; in the enhanced terminal ESC also cancels in-flight handshakes and tool lists (0.3.49) |
| 🪝 **Hooks** | `.rcc/hooks.json` via `--trust-hooks DIR` · `PreToolUse` can block, rewrite the tool input (`updated_input`), and fails closed; successive matching rewrites are validated and normalized before the next hook sees them (an intermediate invalid rewrite blocks immediately and later hooks do not run) · `PostToolUse` is advisory · `Stop` can inject meta to continue · `UserPromptSubmit` runs before the model request and fails closed (block/error rejects the prompt without a model request; `-p` exits 2, chat continues) · stdin event JSON, per-hook timeouts and a per-question shared budget (hook runtime only), bounded payloads; a 4 MiB combined stdout+stderr read cap fails the hook with `hook output exceeded 4 MiB` and terminates the process tree |
| 🕊️ **Read-only subagent** | `Subagent` via `--allow-subagent` on top of `--share-project`/`--allow-read` · separate context, 4 inner rounds, shared read-only snapshot and the parent's loaded `RCC.md` project preferences (the child request starts with the same `Project preferences from RCC.md` message; none when the parent loaded none or `RCC_NO_RCC=1`; no skill index), ≤8 KiB summary, no write/Shell/recursion; a matching `Subagent` `ask` rule prints an optional `description` label (when supplied) and a bounded prompt preview, then requires six-digit confirmation before the child starts (the flag alone stays a silent `Allow`; `Read`/`Glob`/`Grep`/`Skill` still reject `ask`) |
| 🔐 **Permissions & audit** | Default-deny file access; `--allow-read`, `--share-project`, `--allow-edit`, `--allow-shell`; six-digit confirmations (interactive approval accepts the token for one call or token + `!` to remember that exact call for the current question; first Always logs `confirm`, later identical calls log `remembered` and skip the prompt while still showing the preview; Once is not stored; memory resets on a new question or process, is not persisted and never overrides Deny, the CLI floor, repeated denials or audit failures); `--rules FILE` / `--trust-rules DIR` / `~/.rcc/rules.json` with allow/ask/deny merging and path filtering (`Read` deny rules also filter `Glob`/`Grep` candidates); `--root` runs auto-discover a deny-only `DIR/.rcc/rules.json` (allow/ask there require explicit `--trust-rules`; `RCC_NO_PROJECT_RULES=1` skips it); user-level rules can be skipped with `RCC_NO_USER_RULES=1`; `--rules-audit FILE` JSONL precheck + result records (precheck also carries `rule_matches`, listing every matching rule in load order user → cli → project with `source`/`decision`/`match`; `Glob`/`Grep` call-level empty) with sidecar lock, size-based rotation (`RCC_AUDIT_ROTATE_BYTES`) and configurable generations (`RCC_AUDIT_ROTATE_GENERATIONS=1..=16`, default 1; all backup slots validated before rotation, no compression); `ask` rules also cover `Subagent` (bounded prompt preview plus six-digit confirmation before the child starts; the flag alone stays a silent `Allow`) and, since `0.3.60`, `Read` (the escaped path is printed as `READ <path>` and six-digit confirmation is required before the file is read; declining returns `Declined` without reading; `Glob`/`Grep`/`Skill` still reject `ask`); result records carry `approval` as `auto`/`confirm`/`remembered`/`none`; since `0.3.54`, denied result records carry a closed `reason` (`base_deny`, `rule_deny`, `repeated_denial`, `audit_failed`, `read_unavailable`, `execution_deny`), while precheck and non-denied result records carry none |
| ✅ **Quality** | 440 tests (Rust 175 + Python 265) · 93.60% LLVM line coverage · GitHub Actions Linux/macOS CI · ConPTY smoke / 1000-round soak / targeted mutation / Windows packaging scripts |

## 📊 Numbers

| Version | Tests | Tools / Slash commands | Protocols | LLVM line coverage | Windows release exe |
|---|---|---|---|---|---|
| `0.3.61` | `440` (Rust 175 + Python 265) | `8` / `17` | `2` | `93.60%` (11824/12633) | `10.33 MiB` |

## 🔐 Security model (short version)

- The default mode grants **no file or command access**. Choose explicitly: `--allow-read`, `--share-project`, `--allow-edit`, or `--allow-shell` (some combinations are mutually exclusive).
- Edits and Shell commands require a **six-digit confirmation** unless an explicit `--rules` allow rule matches; destructive calls are never silently enabled by project/user rules beyond the CLI baseline. A matching `Subagent` `ask` rule prints an optional escaped `description` label (when supplied) and a bounded, escaped prompt preview, then requires the same six-digit confirmation before the child starts; the default `--allow-subagent` remains a silent `Allow`. Since `0.3.60` a matching `Read` `ask` rule prints the escaped `READ <path>` line and requires the same six-digit confirmation before the file is read (declining returns `Declined` without reading; `!` remembers the exact call for the current question and still prints the line); see [101](docs/101-read-ask-rules.md). Interactive approval accepts the six-digit token (once) or the token plus `!` (allow always for that exact call in the current question: tool and full arguments, call ID excluded); the first Always still shows the preview and logs `confirm`, later identical Ask calls are remembered and logged as `remembered` with the preview still shown; Once calls are not stored; Deny, the CLI floor, repeated-denial and audit-write failures are never bypassed; memory is per question/process and is not persisted.
- `--rules` / `--trust-rules` / `~/.rcc/rules.json` combine as **Deny > Ask > Allow**; CLI authorization is a hard floor. A `--root` run also auto-discovers `DIR/.rcc/rules.json` as deny-only (any allow/ask there fails startup unless `--trust-rules` is given; `RCC_NO_PROJECT_RULES=1` skips the discovery). `Ask` is supported for `Edit`/`Write`/`Shell`/`Mcp`/`Subagent`/`Read` (since `0.3.60` for `Read`); `Glob`/`Grep`/`Skill` still reject `ask`. Since `0.3.58` an `Mcp` rule may carry an optional `arguments` object (argument name → glob; strings only, 1..8 entries, names up to 64 bytes); strings match verbatim, numbers/booleans match their JSON text, `null`/arrays/objects never match, every listed argument must match while unlisted ones are ignored, and a rule only hits when both the tool name and all argument constraints match (implicit deny-only project rules may use it; the audit still records only the tool name). See [99](docs/99-mcp-argument-rules.md).
- `--rules-audit FILE` writes bounded precheck/result JSONL records; precheck write failures fail closed. Audit appends hold an exclusive `<FILE>.lock` sidecar; `RCC_AUDIT_ROTATE_BYTES` enables size-based rotation and `RCC_AUDIT_ROTATE_GENERATIONS=1..=16` (default 1) keeps `FILE.1..FILE.N` backups (all slots are validated before any delete or rename; invalid values are rejected before any model request; no compression). Since `0.3.44`, precheck records also carry `rule_matches`, enumerating every rule whose tool type and pattern match the call in load order (user → cli → project; empty for Glob/Grep call-level; independent of the base floor and repeated denials), while `rule_source`/`rule_match` still name only the winning rule; result records also carry `approval` as `auto`/`confirm`/`remembered`/`none` (first Always logs `confirm`, later remembered identical Ask calls log `remembered`); since `0.3.54`, denied result records carry a closed `reason` (`base_deny`, `rule_deny`, `repeated_denial`, `audit_failed`, `read_unavailable`, `execution_deny`), while other result records carry no `reason` and denied records still omit `message`.
- Shell v0 defaults to **no OS sandbox** and runs with your user account; `--allow-shell --sandbox` enables Windows Job Object resource/process limits plus Low-integrity write isolation (writes outside the root are denied by the kernel; `TEMP`/`TMP` point into `<root>\.rcc-sandbox-tmp`; msys/Cygwin programs cannot run) or Linux Landlock write restriction to the root (`TMPDIR`/`TMP`/`TEMP` redirected into `<root>/.rcc-sandbox-tmp`; no network/read isolation, no macOS sandbox). Hooks and MCP servers also execute with your user privileges. Only enable them for trusted inputs. See [69 · Shell sandbox (Chinese)](docs/69-shell-sandbox.md), [70 · Low-integrity write isolation (Chinese)](docs/70-low-integrity-sandbox.md) and [71 · Linux sandbox temp directory (Chinese)](docs/71-linux-sandbox-tmpdir.md).

<a name="tools"></a>
## 🧩 Tools and their arguments

The model only ever sees these 8 tools, and only the ones your flags expose.

| Tool | What it does | Arguments |
|---|---|---|
| `Read` | Read one file from the authorized snapshot | `file_path` (required) |
| `Glob` | Match relative paths (`/` separated; `*` stays inside one directory, `**` crosses directories) | `pattern` (required) |
| `Grep` | Rust regex per line (1-based line numbers, 200-character snippets) | `pattern` (required) |
| `Edit` | Exact replacement in a file that was `Read` first | `file_path`, `old_string`, `new_string`, `replace_all` (optional) |
| `Write` | Create an authorized file; never overwrites | `file_path`, `content` |
| `Shell` | Run one foreground command in `--root` (needs `--allow-shell`) | `command` (required, ≤4096 bytes, non-blank, no NUL), `timeout_ms` (optional, `100..60000`, default `10000`), `stdin` (optional, ≤16384 bytes, no NUL; not available under `--sandbox`) |
| `Subagent` | Read-only child agent in its own context (needs `--allow-subagent` plus `--share-project` or `--allow-read`) | `prompt` (required, ≤4096 bytes), `description` (optional, non-blank after trim, ≤120 Unicode characters, no control characters; shown only in the ask preview) |
| `Skill` | Load one indexed skill body by name | `name` (required, ≤128 bytes; `source:name` disambiguates) |

Constraints worth knowing before the first run:

- Only read-only tools and `Skill` can be batched (up to 4 in parallel, results restored in input order). A batch containing `Edit`, `Write`, `Shell` or `Subagent` must be a single call, otherwise the whole batch is rejected.
- `Edit` must be preceded by a `Read` of the target in its current state and needs a new `Read` after every applied change, otherwise it returns `Read the authorized file first`.
- `Write` never overwrites an existing file. `Edit`/`Write`/`Shell`/`Subagent` proposed in the last (8th) request are answered with `BudgetExhausted`.
- `Glob` returns at most 200 paths and `Grep` at most 100 lines (about 32 KB, marked `[truncated: shown/total]`); one `Skill` body is capped at 32 KiB.
- `Shell` keeps at most 32 KiB per stream and formats results as `exit_code: N`, then `stdout:` and `stderr:`; stdout and stderr share a 4 MiB combined read cap, and exceeding it terminates the process tree and fails with `Shell output exceeded 4 MiB; process tree terminated` instead of returning `exit_code` or retained fragments (exactly 4 MiB succeeds); a non-zero exit code is a result, not a tool failure. Under `--sandbox` the first line carries `sandbox: <name>`.

<a name="hooks"></a>
## 🪝 Hooks

`--trust-hooks DIR` loads `DIR/.rcc/hooks.json` (strict UTF-8 JSON, ≤16 KiB; `.rcc` and the file must be real, non-linked). Without the flag no project hooks are read at all:

```json
{
  "total_timeout_ms": 10000,
  "PreToolUse": [{"matcher": "Shell", "command": "python check.py", "timeout_ms": 1500}],
  "PostToolUse": [{"matcher": "*", "command": "python warn.py"}],
  "Stop": [{"command": "python stop-check.py"}],
  "UserPromptSubmit": [{"command": "python check-prompt.py"}]
}
```

- `PreToolUse` runs before a tool batch. A block, a non-zero exit, a timeout, a launch failure, truncated output or invalid JSON all fail closed and skip the **whole batch**; `allow` may return `updated_input` to rewrite the arguments of the same tool. Successive matching rewrites are chained: after each `allow` with `updated_input`, the value is parsed with `tools::parse` for the original tool (the full MCP name for MCP) and mapped back to `hook_input` before the next matching hook runs, so later hooks see the normalized result of the previous rewrite. An invalid intermediate rewrite fails closed immediately without running later hooks and blocks the call and its batch with the existing `Hook blocked: invalid updated_input` and batch-skip messages. The final rewrite is still reparsed and goes through permissions, audit and approval again; `PostToolUse`/`Stop` ignore `updated_input`, and `block` wins without rewriting.
- `PostToolUse` runs after the batch and only prints `Hook warning: ...`; it never changes a tool result.
- `Stop` runs after the final answer. A block keeps that answer and appends a meta message so the model continues inside the same 8-round budget.
- `UserPromptSubmit` runs once before any model request. Its event JSON is `{"event":"UserPromptSubmit","prompt":"..."}` (no `tool` field; stdin fields are bounded to 3800 characters and the env payload to 1024). Empty output or `{"decision":"allow"}` permits the prompt; `block`, a non-zero exit, timeout, malformed output or truncation fails closed and rejects the prompt without a model request or saving the turn (`-p` prints `Hook blocked: <reason>` and exits 2; `chat` prints the same reason plus `; turn not saved` and continues). It can only allow or block: `updated_input` is ignored and stdout is not appended as context. See [102](docs/102-user-prompt-submit-hook.md).
- Bounds: `matcher` may be omitted or `*`, or name one of `Read`/`Glob`/`Grep`/`Edit`/`Write`/`Shell`/`Subagent`/`Skill`/`Mcp` (`Stop` and `UserPromptSubmit` accept only omitted/`*`); at most 16 hooks per event and 32 in total; `command` is non-empty and ≤4096 bytes; `timeout_ms` is `100..=30000` (default `5000`); the optional top-level `total_timeout_ms` is `100..=300000` and is shared across every hook event (Pre/Post/Stop/UserPromptSubmit) and same-batch call within one question, counting only hook runtime; stdout and stderr keep 32 KiB each, a 4 MiB combined read cap fails the hook with `hook output exceeded 4 MiB` and terminates the process tree; the event JSON goes to the hook's stdin (fields ≤3800 characters, payload ≤16 KiB) while `RCC_HOOK_EVENT`/`RCC_HOOK_TOOL`/`RCC_HOOK_PAYLOAD` remain available with the payload clamped to 1024 characters. Multiple rewrites are applied in order with each step validated and normalized before the next hook; there is no conflict detection or merging, a later valid rewrite overrides an earlier one, and only `PreToolUse` rewrites the same tool.
- `UserPromptSubmit` is a fail-closed gate only (no prompt rewrite or extra context); unlike `PreToolUse`, it never grants permissions or contacts the model when it blocks.
- Hooks run with your user account and **no sandbox**. `--trust-hooks` is not persisted, is revoked by `/clear`, a successful `/model` switch or `/resume`, and cannot be combined with `--resume`.

<a name="mcp"></a>
## 🔌 MCP servers

`rcc mcp` ships an in-process `memory` demo and a `stdio` transport; `--config FILE` points at a JSON file (≤16 KiB, 1–8 servers):

```json
{"servers":[{"name":"demo","mode":"discover","transport":"stdio","command":"python","args":["server.py"]}],"timeout_ms":2000}
```

```bash
./target/release/rcc mcp --config ./stdio.json list
./target/release/rcc mcp --config ./stdio.json call demo.echo 'hello'
```

- In the agent, `--mcp-config FILE` registers the discovered tools as `mcp__server__tool`; every call needs its own six-digit confirmation and results are truncated to 16 KiB.
- `tools/list` is validated at start-up: at most 64 tools, unique legal names, `inputSchema.type == "object"`, one schema ≤16 KiB. A timed-out or cancelled `tools/call` sends `notifications/cancelled` and then cleans up the child process tree; cancelling a handshake or list drops the request and cleans up the tree without sending `notifications/cancelled`.
- In the enhanced terminal, ESC cancels an in-flight MCP handshake, tool list or call started by `Bridge::call` (0.3.49). Cancellation is opt-in to the raw-mode path: CLI, startup discovery, `-p` and non-TTY runs keep Ctrl+C + timeout. See [90](docs/90-mcp-handshake-esc.md).
- Only `stdio` servers are accepted for the agent. Each command runs with your user privileges and no sandbox, and there is no connection reuse: every `list`/`call` starts a fresh child process.

## ⚙️ Configuration

Key environment variables (the full table is in the Chinese README):

| Variable | Purpose | Default |
|---|---|---|
| `RCC_PROVIDER` | `openai`, `anthropic`, or `protocol:model-id` to override the model | `openai` |
| `OPENAI_API_KEY` / `OPENAI_MODEL` / `OPENAI_BASE_URL` | OpenAI-compatible protocol; custom base URLs must be HTTPS (or loopback HTTP); redirects and system proxies are never used | `https://api.openai.com/v1` |
| `ANTHROPIC_API_KEY` / `ANTHROPIC_MODEL` / `ANTHROPIC_BASE_URL` | Anthropic Messages protocol | `https://api.anthropic.com/v1` |
| `RCC_CONTEXT_TOKENS` | Context window estimate, 1024–2000000 | `65536` |
| `RCC_TIMEOUT_SECONDS` | Per model request, 1–600 | `90` |
| `RCC_LOG` | `quiet` / `normal` / `trace` diagnostics | `normal` |
| `RCC_NO_RCC` | `1` disables the automatic `RCC.md` injection under `--root` | unset (on) |
| `RCC_NO_USER_RULES` | `1` skips `~/.rcc/rules.json` without reading it | unset (on) |
| `RCC_NO_PROJECT_RULES` | `1` skips the implicit `--root` discovery of `DIR/.rcc/rules.json`; `0` or unset keeps it on; other values are rejected before any model request | unset (on) |
| `RCC_AUDIT_ROTATE_BYTES` | Rotate `--rules-audit FILE` to `FILE.1` before exceeding this size, `1024..=1073741824` | unset (off) |
| `RCC_AUDIT_ROTATE_GENERATIONS` | Number of numbered audit backups `FILE.1..FILE.N` to keep when rotating, `1..=16` (other values rejected before any model request) | `1` |

Exit codes: `0` success · `2` arguments / configuration / authorization (incl. `doctor`) · `3` protocol · `4` budget, context or output limit · `5` HTTP, timeout or request failure · `130` cancelled.

State lives in `%LOCALAPPDATA%\.rcc\` on Windows and `$HOME/.rcc/` elsewhere: `sessions/` (JSONL, plaintext), `checkpoints/`, `skills/`, `rules.json`, `commit.lock`. A `/save PATH` snapshot may be written to any path (plaintext JSONL with its own `<PATH>.lock` sidecar; not listed under `sessions/` and not touched by `prune`). Project-level files under `<DIR>/.rcc/` (`skills/`, `hooks.json`, `rules.json`) are only read through `--trust-skills` / `--trust-hooks` / `--trust-rules`; since `0.3.43` a `--root` run also auto-discovers `<DIR>/.rcc/rules.json` as deny-only (allow/ask require `--trust-rules`; `RCC_NO_PROJECT_RULES=1` skips the discovery).

## 📚 Documentation

The detailed design, acceptance and review documents are currently **Chinese-first**; this English README is the English entry point for the project. Key starting points:

- [docs/README.md](docs/README.md) — documentation map (authoritative layer, design docs, stage records, review index)
- [docs/OPEN-ITEMS.md](docs/OPEN-ITEMS.md) — open items and known boundaries
- [docs/41-roadmap.md](docs/41-roadmap.md) — roadmap and version strategy
- [docs/QUALITY.md](docs/QUALITY.md) — quality gates and release conventions
- [docs/19b-module-map.md](docs/19b-module-map.md) — module map (module → one-line duty → key symbols; no line numbers)
- [docs/review/00-index.md](docs/review/00-index.md) — review index
- [docs/03-acceptance.md](docs/03-acceptance.md) — acceptance cases
- [README.md](README.md) — full Chinese documentation

## 🧱 Known boundaries

- **Platform**: verified on Windows x86_64 MSVC locally; Linux/macOS pass GitHub Actions CI since `0.3.26` (`scripts/verify.py`; at `0.3.30` there were 229 tests, 6 Windows-only skips on Ubuntu and 7 on macOS — the extra one is the Shell sandbox rejection path — including the 2 console-window cases from [75](docs/75-windows-console-window.md); run `53061354542` Ubuntu coverage 8663/9378 = 92.38%). Gitee CI results are still unchecked. Two docs-only commits (`73e5cfd`, `e0ad340`; runs `53004100764` and `53062650117`) show a *cancelled* macOS job annotated `The job was not acquired by Runner of type hosted even after multiple attempts`: GitHub's hosted macOS arm64 runners were at capacity, the job never started and nothing was tested (their code is identical to the green runs `53003345666` and `53061354542`). Use **Re-run failed jobs** on such a run rather than reading it as a regression.
- **Shell**: foreground single-command execution only, no background sessions. Default has no OS sandbox; `--sandbox` covers Windows Job Object (512 MiB / 32 processes / kill-on-close) plus Low-integrity write isolation (`0.3.29`), and Linux Landlock write restriction to the root with `TMPDIR` redirected into the root (`0.3.30`); macOS is rejected. Network/read isolation, Linux seccomp, and macOS are still pending. An optional `stdin` text (`0.3.59`, ≤16384 bytes) is piped to the command outside the sandbox and refused under `--sandbox` on every platform.
- **Shell output and side effects**: each stream keeps at most 32 KiB, and stdout and stderr share a 4 MiB combined read cap: exceeding it terminates the process tree and fails with `Shell output exceeded 4 MiB; process tree terminated` (no `exit_code` or retained fragments), while exactly 4 MiB succeeds; stdin is closed unless an optional `stdin` text (`0.3.59`, ≤16384 bytes, shown as an escaped `stdin` line in the approval preview) is supplied, and stdin is refused under `--sandbox`; stdout/stderr that is not UTF-8 is decoded with the code page `cmd.exe` writes in (the console output code page), then with the OEM and ANSI ones when they are double-byte; text decoded with a single-byte code page is followed by a line saying so, because that decode is a guess, and only when no code page maps the bytes does it fall back to replacement characters (`0.3.31`, finalized in `0.3.37`). A character cut in half at the end of a stream is still UTF-8, and when only the last byte of a stream cannot be decoded the text before it is kept; Ctrl+C / ESC ends the whole process tree, but effects that already happened are not rolled back.
- **Plaintext storage**: session logs and edit checkpoints are unencrypted and never expire automatically; use `--no-save`, `/sessions prune KEEP --older-than DAYS` (filter by the last recorded pair timestamp without automatic expiry) or delete them by hand. Snapshots written by `/save PATH` live wherever PATH points, are plaintext JSONL and also never expire automatically; delete them by hand.
- **Session snapshots**: `/save PATH` writes a new JSONL snapshot of the current Q&A pairs to any path (the parent directory must already exist; an existing target fails with `Save destination already exists`; an empty session fails with `No pairs to save`; `--no-save` refuses; temp file in the same parent + `sync_all` + `persist_noclobber`; the success line goes to stdout and prints the resume command). `--resume PATH` / `/resume PATH` loads a snapshot as a regular non-symlink file with a valid 16-character `meta.id`, `version=1` and `meta.cwd` equal to the current directory, holding the sidecar lock `<PATH>.lock`; subsequent pairs are appended back to the snapshot and the original session log is unchanged. Snapshots are not listed by `/sessions` and are not removed by `prune`. See [91](docs/91-session-save-as.md).
- **`--root` sends `RCC.md`**: when `--root DIR` is given and `DIR/RCC.md` exists (UTF-8, ≤16 KiB), it is sent to the provider as project preferences; `RCC_NO_RCC=1` disables this.
- **No automatic retry**: non-2xx responses, timeouts and broken streams fail the request; errors show the status code only and never the response body.
- **Token figures are local estimates**: `/usage` and `/context` approximate tokens from UTF-8 bytes (about 3 bytes per token for ASCII, about 1 token per CJK character); they are not billing data.
- **Model verification**: offline loopback tests cover both protocols; a full real-model rerun at `0.3.27` passed **11/11** (R1–R11, including R9–R11 for the first time) on `gpt-6-astra` over the OpenAI-compatible protocol through a third-party relay (One-API compatible) (`0.3.2` previously recorded 8/8); `0.3.33` recorded the same 11/11 for the Anthropic protocol through a comparable relay. Real-model acceptance remains blocked by external conditions (HTTP 429/403); credentials and procurement details are not committed.
- **Permission rules v1**: a `Read` deny rule also filters `Glob`/`Grep` candidates; `Shell` does not parse shell syntax; `Mcp` rules match the tool name and, since `0.3.58`, may constrain scalar `arguments` (all listed must match; arguments are not audited); a rule `allow` skips the six-digit confirmation; implicit project rules are deny-only (`--root` auto-discovers `DIR/.rcc/rules.json`; allow/ask require `--trust-rules`); `ask` covers `Edit`/`Write`/`Shell`/`Mcp`/`Subagent` and, since `0.3.60`, `Read` (`Glob`/`Grep`/`Skill` still reject `ask`; a matching `Read` `ask` rule prints `READ <path>` and requires six-digit confirmation before the file is read, declining returns `Declined` without reading, and the confirmation is blocking and sequential in call order), and a matching `Subagent` `ask` rule prints an optional escaped `description` label (when supplied) and a bounded, escaped prompt preview (first 512 characters plus original byte count), then requires six-digit confirmation before the child starts, while `--allow-subagent` alone remains a silent `Allow`; precheck records keep the winning rule in `rule_source`/`rule_match` and since `0.3.44` also list every syntactic match in `rule_matches` (load order user → cli → project; empty for Glob/Grep call-level; base-deny and repeated-denial calls still list matches); audit rotation keeps up to 16 numbered backups (`RCC_AUDIT_ROTATE_GENERATIONS`, default 1) with no compression; interactive approval accepts the token (once) or token + `!` to remember that exact call for the current question (tool + full arguments; first Always logs `confirm`, later matches log `remembered` with the preview still shown; Once calls are not stored; a new question or process starts empty; memory is not persisted and never overrides Deny, the CLI floor, repeated denials or audit failures); no cross-session trust persistence; since `0.3.54` denied result records carry a closed `reason` (`base_deny`, `rule_deny`, `repeated_denial`, `audit_failed`, `read_unavailable`, `execution_deny`), while precheck and non-denied result records carry none. See [PERM-03](docs/OPEN-ITEMS.md).
- **Cancellation has boundaries**: once a write commit starts it is not preempted; a Ctrl+C arriving during synchronous steps (non-TTY approval blocking read, Edit apply) is latched and delivered at the next await (exit code 130); in enhanced terminals the approval prompt and read-only batches cancel immediately. See [82](docs/82-cancel-race-tests.md).
- **Enhanced input limit and F2 rollback**: input is capped at 64 KiB (UTF-8 bytes). Entering F2 starts a paste transaction by snapshotting the draft; if any insertion would push the buffer over the limit, the whole transaction is discarded back to that snapshot and further insertions are ignored until Enter clears the overflow notice (which does not add a newline on that press). Outside F2, an oversized bracketed paste is still rejected atomically while keeping the draft. IME candidates, narrow terminals and cross-terminal rendering remain unverified. See [89](docs/89-f2-paste-overflow.md).
- **MCP stdio v0**: every `list`/`call` starts a fresh child process with no connection reuse and only `stdio` transport; since `0.3.49` the enhanced terminal cancels an in-flight handshake, tool list or call with ESC, while CLI, startup discovery, `-p` and non-TTY paths keep Ctrl+C + timeout; handshake/list cancellation sends no `notifications/cancelled`; HTTP/SSE, resources/prompts/tasks and OAuth remain unsupported. See [MCP-02](docs/OPEN-ITEMS.md) and [90](docs/90-mcp-handshake-esc.md).
- **Release assets**: `0.3.34` ships [THIRD-PARTY.md](THIRD-PARTY.md) (generated by `scripts/third_party.py` from `Cargo.lock`; since `0.3.42` all 196 crates carry their full licence texts — the 3 crates whose published packages have no licence file are covered by the SHA-256-anchored `licenses/` sidecar, validated fail-closed with a `--check` mode) and the packaging script now includes both licences and checks every packaged Markdown link. Code signing and the official release attachments are still pending (tracked in [docs/OPEN-ITEMS.md](docs/OPEN-ITEMS.md)).

## 📄 License

Licensed under **MIT OR Apache-2.0**, at your option. You must retain the copyright and license notices.

- [LICENSE-MIT](LICENSE-MIT)
- [LICENSE-APACHE](LICENSE-APACHE)

Copyright (c) 2026 qixianchuan.
