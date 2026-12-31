# 53 · MCP stdio 子进程 stderr 有界采集（MCP-02 第一批）

日期：2026-12-31 · 版本：`0.3.12` · 平台：Windows x86_64 MSVC（实测）

对应 [OPEN-ITEMS](OPEN-ITEMS.md) 的 **MCP-02** 剩余项“子进程 stderr 采集”。此前 `spawn_stdio` 把子进程 stderr 接到 `Stdio::null()`，服务器启动/握手失败时只返回静态 `MCP protocol or capability mismatch`（退出码 3），排障看不到服务端输出。本批把 stderr 改为后台有界采集，失败时打印净化摘要。

> 后续变更（`0.3.22`）：捕获由“仅 2 KiB 尾部”改为“前 1 KiB + 后 1 KiB”；输出超长时保留前 256 + ` ... ` + 后 253 字符（总长仍 ≤512），见 [63 · MCP stderr 前尾保留](63-mcp-stderr-head-tail.md)。
>
> 后续变更（`0.3.23`）：输出条件扩展 `Timeout`/`Cancelled`（list/perform 的 `Error::{Timeout,Cancelled}` 与 call 的 `CallFailure::{Timeout,Cancelled}`），`Declined`/成功仍不打印，见 [64 · MCP stderr 覆盖超时与取消](64-mcp-stderr-timeout.md)。

## 行为

- **spawn**：`stderr` 改为 `Stdio::piped()`，取出 `ChildStderr`；子进程启动后立即用后台 tokio 任务持续异步读取 stderr 到 EOF（防止管道写满阻塞服务端），在内存中用 `VecDeque<u8>` 保留最多 **2048 字节尾部**。
- **收尾**：`finish_child`（等待退出最多 200 ms，超时则 taskkill/kill）之后等待 stderr 任务结束，最多 **300 ms**；超时 abort 任务并返回空，不阻塞 CLI。
- **失败诊断**：`list_stdio`/`perform_stdio` 仅在 `Error::Protocol` 时、`call_stdio` 仅在 `CallFailure::Failed(_)` 时，若采集到的 stderr 非空，向 stderr 打印一行：
  `MCP stderr: <摘要>`
  摘要处理：UTF-8 lossy → 所有控制字符/空白折叠为单个空格 → 取尾部最多 **512 字符** 并去掉起始空白；空内容不打印。
- **成功路径**：不转发 stderr 到用户终端；不改变 stdout 协议、退出码、`Error` 枚举、`CallFailure` 映射、工具结果文本、审批与取消流程。

## 为什么不是别的做法

- **不继承 stderr**：服务端 banner/日志会污染 CLI 输出、审批提示解析和测试断言；也容易刷屏。只在失败时输出有界摘要更可控。
- **不只在子进程退出前读一次**：stderr 是管道，服务端日志超过管道缓冲会阻塞；必须并发 drain。后台任务持续读、只留尾部，内存有界。
- **不保留完整 stderr**：限制 2 KiB 尾部避免大日志占内存；输出再限制 512 字符并净化控制字符，避免终端转义注入/刷屏。
- **不改错误枚举**：`Error::Protocol` 的退出码 3 与静态主错误文案保持稳定，诊断作为额外 stderr 行输出，不破坏既有 CLI 契约与测试。
- **不写入会话/模型**：stderr 只用于本地终端诊断，不进入会话日志或模型请求，避免意外外发服务端日志。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/mcp/mod.rs` | 常量、`spawn_stdio` 四元组 + piped stderr、后台 `capture_stderr`（2 KiB 尾缓冲）、`collect_stderr`（300 ms 超时 abort）、`stderr_text`（折叠空白 + 尾部 512 字符）、`report_stderr`、`finish_stdio`；三处调用点按协议/调用失败条件输出 | `MAX_STDERR_BYTES`(23)、`MAX_STDERR_TEXT`(24)、`spawn_stdio`(344)、`capture_stderr`(369)、`collect_stderr`(388)、`stderr_text`(398)、`report_stderr`(425)、`finish_stdio`(432) |
| `tests/mcp_stdio.py` | 假服务器增加 `fail_stdio`（写 5000 个 x + 尾标后退出）与 `noisy`（写 warning 后正常工作）模式；新增 stderr 采集、截断与成功路径不污染测试 | `test_stdio_stderr_is_captured_and_bounded` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.11` → `0.3.12`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Python 新增 1 项（`tests/mcp_stdio.py`，共 10 项）：
  - `test_stdio_stderr_is_captured_and_bounded`：`fail_stdio` 配置下 `rcc mcp --config ... status` 退出码 3、stdout 为空、stderr 含 `MCP stderr:` 与 `server-tail-marker`，不含 `x*600`；`noisy` 配置下 `list` 退出码 0、stdout 含 `demo.echo`、stderr 不含 `MCP stderr` 与 `noisy warning`。
  - 既有 9 项 mcp_stdio 测试（list/schema/status、审批调用、动态工具、规则 allow/deny、拒绝不发送、结果预算/错误、超时取消通知、参数校验与默认关闭、无效 schema）全部通过。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **108 单测 + 11 离线集成 = 119**，Python 各 **213**，合计 **332**；Python inventory：`edit32 hooks12 mcp9 mcp_stdio10 network40 providers16 rules9 search6 session45 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**8196/8849 = 92.62%**（`0.3.11` 为 8127/8778 = 92.58%；`mcp/mod.rs` 780 行/65 未覆盖 = 91.67%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.12`，`rcc.exe` **10,695,168 字节（10.20 MB）**（`0.3.11` 10,700,288 字节，-5,120 / -0.05%）。
- 真实模型：本机无可用 key，未运行 `accept_real.py`；最近真实记录仍为 `0.3.2` 的 8/8。

## 已知边界（MCP-02 残留）

- 仅保留 stderr 最后 2 KiB 尾部；若错误原因在大量后续日志之前会被挤出（`0.3.22` 起改为前 1 KiB + 后 1 KiB 并在 512 字符诊断中同时保留前尾）。输出摘要再取尾部 512 字符并折叠空白。
- 子进程被杀后若孙进程继续持有 stderr 管道，300 ms 收集超时后 abort 并放弃诊断（不阻塞 CLI）。
- 仅在 `Error::Protocol` / `CallFailure::Failed(_)` 时输出 `MCP stderr:` 一行；`Timeout`/`Cancelled`/`Declined` 不输出；`call_stdio` 的工具 `isError` 文本若伴随 stderr 也会输出摘要，但不改工具结果。
- 本地 MCP 服务端 stderr 可能含敏感信息，仅在失败时打印到 stderr，不写会话日志/模型请求；需确认服务端可信。
- MCP-02 其余项（HTTP/SSE、持久连接/连接池、resources/prompts/sampling/tasks、OAuth/HTTP 头、握手阶段 ESC、超大响应截断前整包读入、Subagent 内 MCP、Unix/macOS 实测）仍未实现或未测。
