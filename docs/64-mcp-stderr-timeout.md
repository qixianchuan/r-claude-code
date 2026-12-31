# 64 · MCP stderr 覆盖超时与取消（MCP-02 第三批）

日期：2026-12-31 · 版本：`0.3.23` · 平台：Windows x86_64 MSVC

`0.3.12`/`0.3.22` 的 `MCP stderr:` 有界诊断只在 `Error::Protocol`（list/status 等）与 `CallFailure::Failed`（call）时输出；MCP 调用超时被杀或取消时，服务端 stderr 中的原因仍然丢失。本批把输出条件扩展到 `Timeout`/`Cancelled`，沿用前 1 KiB + 后 1 KiB 捕获与 ≤512 字符净化摘要。

## 触发条件

| 路径 | 输出 `MCP stderr:` 的条件 |
|---|---|
| `list_stdio` / `perform_stdio`（`rcc mcp status/list/schema`） | `Error::Protocol`、`Error::Timeout`、`Error::Cancelled`（`0.3.23` 扩展后两者）；`Declined`/`Usage`/`Config` 等仍不打印 |
| `call_stdio`（`rcc mcp call` / agent `mcp__` 工具） | `CallFailure::Failed(_)`、`CallFailure::Timeout`、`CallFailure::Cancelled`（`0.3.23` 扩展后两者）；成功/拒绝仍不打印 |

- 捕获与输出：`StderrCapture` 保留前 1024 + 后 1024 字节（总 2048）；输出清理控制字符/空白后 ≤512 字符，截断时前 256 + ` ... ` + 后 253；前缀 `MCP stderr: ` 不变。
- 错误语义不变：调用结果文本（如 `MCP request timed out`）、退出码、`notifications/cancelled`、进程清理（200 ms 等待退出，超时 taskkill/kill；stderr 最多 300 ms 收集）均不变。
- `Declined`（用户拒绝审批）仍不输出 stderr，避免拒绝时刷诊断。

## 边界

- 用户主动取消（ESC/Ctrl+C）时若服务端已写 stderr，终端会多一行 `MCP stderr:` 诊断；这是预期行为，仅发生在取消/超时/失败路径。
- 超时/取消后进程被杀，stderr 尾部可能尚未 flush；沿用 200 ms 退出等待 + 300 ms 收集上限，以实际捕获为准。
- 仅 Windows 实测；Unix/macOS 归 REL-01。

## 测试与实测

- `tests/mcp_stdio.py`：`FAKE` 脚本 `noisy` 分支兼容 `noisy_slow`（输出 `noisy warning` 后正常服务）；`test_agent_mcp_timeout_delivers_cancel_notification` 改用 `script_mode='noisy_slow'`、`timeout=250`，断言超时路径 stderr 含 `MCP stderr:` 与 `noisy warning`，同时既有 `MCP request timed out` 结果与 `cancel:` 通知断言不变。
- 既有 `fail_stdio` 前后 marker、`noisy` 正常路径不输出、`decline` 不触发调用等 MCP stdio 测试全部回归通过。
- 全量 `python scripts/verify.py`（Debug/Release）通过：Rust **119（108 单测 + 11 离线集成）+ Python 219 = 338**（总数不变）。
- `python scripts/coverage.py`：LLVM 行覆盖 **8409/9086 = 92.55%**（门槛 85% 通过）。
- Release `rcc.exe` **10,648,064 字节（10.15 MB）**，`rcc --version` = `0.3.23`。
- 真实模型未重跑（Moonshot 余额 0，Anthropic `R2` 返回 HTTP 429；最近真实通过仍为 `0.3.2` 8/8）。
