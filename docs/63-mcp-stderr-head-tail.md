# 63 · MCP stderr 前尾保留（MCP-02 第二批）

日期：2026-12-31 · 版本：`0.3.22` · 平台：Windows x86_64 MSVC

`0.3.12` 的 MCP stderr 捕获只保留最后 2 KiB，输出时 `stderr_text` 又只取清理后最后 512 字符。子进程若先打印关键错误、随后持续刷日志，前部错误原因会被完全挤出。本批改为 **前 1 KiB + 后 1 KiB** 捕获，并在超长时于 512 字符诊断中同时保留前因（前 256 字符）与后果（后 253 字符），中间以 `...` 标示省略。

## 行为

### 捕获（仍限 2 KiB）

`src/mcp/mod.rs`：

```rust
const MAX_STDERR_BYTES: usize = 2048;
const MAX_STDERR_HEAD: usize = 1024;
const MAX_STDERR_TAIL: usize = MAX_STDERR_BYTES - MAX_STDERR_HEAD;
const MAX_STDERR_TEXT: usize = 512;

#[derive(Default)]
struct StderrCapture { head: Vec<u8>, tail: VecDeque<u8>, truncated: bool }
```

- 前 1024 字节存入 `head`；后续字节进入 `tail` 环形队列（容量 1024）；队列满时弹最旧字节并置 `truncated = true`。
- 总输出 ≤2048 字节：`truncated=false`，`bytes()` 返回全部原始字节，不插入标记。
- 总输出 >2048 字节：只保留前 1024 + 后 1024 字节，`truncated=true`。
- `capture_stderr` / `collect_stderr` / `finish_stdio` 返回 `StderrCapture`；子进程收尾后仍最多等 300 ms，超时 abort 返回默认空捕获。

### 输出（仍限 512 字符）

`stderr_text(capture)`：

- 未截断：与旧行为一致——清理控制字符/空白后取最后 ≤512 字符。
- 截断：分别清理 `head`（前 1024 字节）与 `tail`（后 1024 字节）；`head` 取前 256 字符、`tail` 取后 253 字符，以 ` ... ` 连接，总长度 ≤512 字符；任一侧清理后为空则只输出另一侧。
- `report_stderr` 仍输出前缀 `MCP stderr: {text}`；触发条件在本批不变：仅 `Error::Protocol`（list/status 等）与 `CallFailure::Failed`（call）输出；成功/超时/取消/拒绝不打印。`0.3.23` 起超时/取消也输出，见 [64](64-mcp-stderr-timeout.md)。

## 边界

- 截断按字节取前/后 1 KiB，可能切到多字节 UTF-8 中间；`from_utf8_lossy` 以替换符呈现，旧尾部实现也有相同边界。
- 输出布局变化：超长 stderr 以前只显示末尾，现在同时显示开头并带 `...`；前缀不变，依赖精确文本的外部脚本需适配。
- `...` 仅为可读分隔，不保证与真实内容中的 `...` 区分；不用于机器解析。
- 本批仍保持 `Timeout`/`Cancelled` 不输出 stderr（避免正常取消/超时噪声）；`0.3.23` 起改为输出，见 [64](64-mcp-stderr-timeout.md)。

## 测试与实测

- `tests/mcp_stdio.py`：`fail_stdio` 脚本 stderr 改为 `server-head-marker\n` + 5000 个 `x` + `\nserver-tail-marker\n`；`test_stdio_stderr_is_captured_and_bounded` 断言 `MCP stderr:`、`server-head-marker`、`server-tail-marker`、`...` 均出现且不出现 600 连 `x`；`noisy` 正常路径仍不输出 stderr。
- 全量 `python scripts/verify.py`（Debug/Release）通过：Rust **119（108 单测 + 11 离线集成）+ Python 219 = 338**（Python 总数不变，`mcp_stdio: 10`）。
- `python scripts/coverage.py`：LLVM 行覆盖 **8406/9083 = 92.55%**（门槛 85% 通过）。
- Release `rcc.exe` **10,648,064 字节（10.15 MB）**，`rcc --version` = `0.3.22`。
- 真实模型未重跑（Moonshot 余额 0，Anthropic `R2` 返回 HTTP 429；最近真实通过仍为 `0.3.2` 8/8）。
