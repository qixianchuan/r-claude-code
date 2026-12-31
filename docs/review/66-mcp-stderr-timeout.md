# 66 · MCP stderr 覆盖超时与取消（MCP-02 第三批）

日期：2026-12-31 · 版本：`0.3.23` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **MCP-02** 剩余项“`Timeout`/`Cancelled` 不输出 stderr”。`0.3.12`/`0.3.22` 的 `MCP stderr:` 诊断只在 `Error::Protocol`（list/status 等）与 `CallFailure::Failed`（call）时输出；子进程因超时被杀或调用被取消时，服务端 stderr 里的原因仍然丢失。本批把输出条件扩展到 `Timeout`/`Cancelled`，仍保持有界捕获与净化摘要。

## 改前评审

### 范围

- `src/mcp/mod.rs`：
  - `list_stdio` / `perform_stdio`：`report_stderr` 条件由 `Err(Error::Protocol)` 扩展为 `Err(Error::Protocol | Error::Timeout | Error::Cancelled)`；`Declined`/`Usage`/`Config` 等用户/配置错误仍不打印。
  - `call_stdio`：`report_stderr` 条件由 `Err(CallFailure::Failed(_))` 扩展为 `Err(CallFailure::Failed(_) | CallFailure::Timeout | CallFailure::Cancelled)`。
  - 捕获（前 1 KiB + 后 1 KiB，总 2 KiB）与输出（≤512 字符，`MCP stderr:` 前缀）逻辑不变。
- `tests/mcp_stdio.py`：
  - `FAKE` 脚本的 `noisy` 分支兼容 `noisy_slow` 模式（写 `noisy warning` 后继续正常服务）。
  - `test_agent_mcp_timeout_delivers_cancel_notification` 改用 `script_mode='noisy_slow'`，断言超时路径 stderr 含 `MCP stderr:` 与 `noisy warning`，同时既有 `MCP request timed out`、`cancel:` 通知断言不变。
- `Cargo.toml` / `Cargo.lock`：`0.3.22` → `0.3.23`。
- 文档：新增设计/复核，同步 README、`docs/53-mcp-stderr.md`、`docs/63-mcp-stderr-head-tail.md`、OPEN-ITEMS、路线图、验收与源码导读。

### 决策

1. **超时/取消与失败同级输出诊断**：超时被杀或取消后服务端往往已写出原因（如资源不足、内部异常、拒绝原因），统一输出有界 `MCP stderr:` 行，便于排障；成功/拒绝/用法错误仍不输出。
2. **不改错误语义**：调用结果文本（如 `MCP request timed out`）、退出码、取消通知、进程清理均不变；诊断仍是额外的 stderr 行。
3. **沿用净化与有界**：不新增字段/配置；超时/取消路径复用 `finish_stdio` 收集的 `StderrCapture`，同样前尾保留、≤512 字符、控制字符折叠。

### 风险

1. **正常取消时可能多一行 stderr**：用户主动取消（ESC/Ctrl+C）若服务端此前打过日志，会看到 `MCP stderr:` 诊断；行为可预期且仅失败/取消路径。
2. **超时/取消后进程刚被杀，stderr 尾部可能尚未 flush**：沿用 200 ms 等待退出 + 300 ms 收集上限，捕获到的内容以实际为准。
3. **`list`/`perform` 取消来源区分有限**：`Error::Cancelled` 可能来自审批取消或协议取消；`Declined` 仍静默，避免用户拒绝时刷诊断。

### 验收口径

- `cargo fmt --check`、`scripts/verify.py`（Debug/Release）通过；MCP stdio 既有测试更新后全部通过（Python 总数仍 219；Rust 119 + Python 219 = 338）。
- `coverage.py`、Release 体积与版本 `0.3.23` 实际回填；feat + docs 两个英文提交并 push。

## 改后复核

日期：2026-12-31 · 基线 `8f18858a`（`0.3.22`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| `perform_stdio` / `list_stdio` 条件 | 两处均由 `matches!(&outcome, Err(Error::Protocol))` 扩展为 `Err(Error::Protocol | Error::Timeout | Error::Cancelled)`；`Declined`/`Usage`/`Config`/`Tool` 等仍不打印 |
| `call_stdio` 条件 | 由 `Err(CallFailure::Failed(_))` 扩展为 `Err(CallFailure::Failed(_) | CallFailure::Timeout | CallFailure::Cancelled)`；成功/拒绝不打印 |
| 捕获/输出不变 | `StderrCapture` 前 1 KiB + 后 1 KiB、2048 上限、300 ms 收集、`stderr_text` ≤512（截断时 256 + ` ... ` + 253）、`MCP stderr:` 前缀均未改 |
| 错误语义 | 调用结果文本、退出码、`notifications/cancelled`、200 ms 退出等待与 taskkill/kill 清理未改；仅增加诊断 stderr 行 |
| 测试覆盖 | `FAKE` 脚本 `noisy` 分支兼容 `noisy_slow`（写 `noisy warning` 后正常服务）；超时测试改用 `script_mode='noisy_slow'`、`timeout=250`，断言 `MCP stderr:` 与 `noisy warning` 出现，并保留 `MCP request timed out` 与 `cancel:` 断言；其余 MCP stdio 测试（含 fail_stdio 前尾 marker、noisy 正常静默、decline）全部通过。Rust 119 + Python 219 = **338**（Debug/Release 各 `Ran 219 tests ... OK`） |
| 格式与编译 | `cargo fmt` 已执行；`verify.py` 含 `cargo fmt --check`、clippy `-D warnings`、Debug/Release 全量通过；无新依赖 |
| 覆盖率 | LLVM 行覆盖 **8409/9086 = 92.55%**（`0.3.22` 8406/9083 = 92.55%；+3 行覆盖、未覆盖保持 677；门槛 85% 通过） |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` 均为 `0.3.23`；`rcc.exe` **10,648,064 字节（10.15 MB）**（与 `0.3.22` 相同） |
| 文档同步 | 新增 `docs/64-mcp-stderr-timeout.md`；同步 `docs/53-mcp-stderr.md`、`docs/63-mcp-stderr-head-tail.md`、`docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md` |

### 结论

无阻塞问题，可提交推送。非阻塞观察：用户主动取消时若服务端有 stderr 会多一行诊断；超时/取消后 stderr 尾部可能未 flush；`Cancelled` 分支与 `Timeout` 共用同一条件表达式，未单独加取消路径用例；Unix/macOS 未实测（REL-01）。

### 实测输出

- `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 219 tests ... OK`（Debug 与 Release 两轮）。
- `coverage.py`：`Coverage gate passed: 8409/9086 lines; required 85.0%`；`TOTAL ... 9086 677 92.55%`。
- `rcc.exe --version`：`rcc 0.3.23`；`Length 10648064`。
