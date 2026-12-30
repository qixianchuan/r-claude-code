# 38 · Hooks 链总时长预算（HOOK-02）

日期：2026-12-30 · 版本：`0.2.17` · 平台：Windows x86_64 MSVC（实测）

对应 [32 · Hooks stdin/超时](32-hooks-stdin-timeout.md)、[36 · PreToolUse 输入改写](36-hook-input-rewrite.md) 的后续：在每条 hook 独立 `timeout_ms` 之上，`.rcc/hooks.json` 支持可选的顶层 `total_timeout_ms`，限制**一次 hook 链（PreToolUse / PostToolUse / Stop 单次调用）**内所有匹配 hook 的累计耗时，避免多条慢 hook 叠加拖住任务。

## 配置与校验

```json
{
  "total_timeout_ms": 10000,
  "PreToolUse": [
    {"matcher": "Shell", "command": "python check.py", "timeout_ms": 4000},
    {"matcher": "Shell", "command": "python audit.py"}
  ]
}
```

- `total_timeout_ms` 可省略；省略时保持旧行为，仅按每条 hook 的 `timeout_ms`（默认 5000 ms）限制。
- 提供时必须是 `100..=300000` 的整数；越界、非整数或未知顶层字段使配置加载失败（CLI 退出码 2 / chat 启动报错 `Invalid hook total timeout` 或严格 JSON 错误），不会发出模型请求。
- 原有每条 hook 的 `timeout_ms`（`100..=30000`，默认 5000）与每条事件最多 16 条、总计最多 32 条限制不变。

## 预算语义

- 预算在每次进入 hook 链时开始计时（`ChainBudget::new(total_timeout_ms)`）：
  - 每个匹配 hook 实际使用的超时为 `min(该 hook 的 timeout_ms 或默认值, 剩余预算)`；
  - 若进入下一条 hook 前剩余预算已耗尽，直接返回 `hook chain total timeout exceeded`，不再启动后续 hook；
  - 若某条 hook 因预算上限被判超时，也归一为 `hook chain total timeout exceeded`；hook 返回后再次检查 deadline，超时同样按该原因处理（fail-closed 时钟边界）。
- 各事件处理：
  - **PreToolUse**：链超时返回错误并阻断调用，主流程显示 `Hook blocked: hook chain total timeout exceeded`，同批其它调用为 `Hook blocked: batch skipped ...`，整批不执行、不进入权限/审计/审批；不计入连续拒绝计数。
  - **Stop**：链超时返回阻断原因，沿用 Stop 阻断路径（保留答案、追加 `Meta` 提示、在同一 8 轮预算内继续请求；预算耗尽则 Limit 且不保存该轮）。
  - **PostToolUse**：链超时只产生一条 `Hook warning: PostToolUse hook for <tool>: hook chain total timeout exceeded`，并停止该 tool 剩余 Post hook；不影响工具结果，后续工具/回合继续。
  - 若链内某 hook 先正常返回 `block`/非法输出，则按原有单 hook 规则立即返回该原因，不继续消耗预算。
- 作用域说明：预算按**单次链调用**计时，不跨同一工具批内的多个调用共享（例如 Pre 对 4 个调用分别各有一条链预算），也不在 Pre/Post/Stop 之间共享；这是当前 v0.3 边界，跨批次总预算仍挂 HOOK-02。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/hooks.rs` | `Config.total_timeout_ms` 可选字段与范围校验（`Invalid hook total timeout`） | 49、150 |
| `src/hooks.rs` | `ChainBudget` 记录 deadline，`timeout()` 计算剩余预算、`check()` 做超时边界检查；`Invocation` 收拢 `run_entry` 参数避免过多参数 | 351–405 |
| `src/hooks.rs` | `pre_tool_use_with_timeout` / `post_tool_use` / `stop` 各自创建 `ChainBudget` 并传入 `run_entry`；Post 链超时只告警并停止后续 hook | 197、231、301 |
| `src/main.rs` | `--trust-hooks` 帮助文案补充 `total_timeout_ms` 与单链语义 | USAGE |
| `tests/hooks.py` | 端到端校验 Pre 链超时 fail-closed 与整批不执行 | `test_total_timeout_fails_closed_and_blocks_chain` |

## 测试与验收

- Rust 新增 4 项：
  - `load_rejects_invalid_total_timeout`：`0` / `99` / `300001` 拒绝为 `Invalid hook total timeout`，`100` / `300000` 接受；
  - `pre_total_timeout_is_fail_closed`：`total_timeout_ms=150`、两条慢 Pre hook，第一条因链预算超时返回 `hook chain total timeout exceeded`；
  - `post_total_timeout_is_warning_only_and_stops_chain`：两条慢 Post hook 仅产生 1 条含 `hook chain total timeout exceeded` 的 warning（第二条不再运行）；
  - `stop_total_timeout_is_fail_closed`：慢 Stop hook 返回链超时错误。
- Python 新增 `tests/hooks.py::test_total_timeout_fails_closed_and_blocks_chain`：Pre 慢 hook + `total_timeout_ms=150` 时工具不执行，结果 `Hook blocked: hook chain total timeout exceeded`，不泄露文件内容。
- 全量：Rust **92**（81 单测 + 11 离线集成）+ Python **188** = **280** 项测试；`python scripts/verify.py` Debug/Release 各 188 项 Python 通过。
- LLVM 行覆盖 **6668/7242 = 92.07%**（门限 85%）。
- Release `rcc 0.2.17`，10,348,032 字节（9.87 MB）。

## 已知边界（HOOK-02 剩余）

- 预算不跨同批其它调用或跨 Pre/Post/Stop 共享，也不覆盖跨轮整个任务；仅限制单次 hook 链。
- 仍不支持异步 hooks、额外事件（会话开始/结束等）、UI 开关或每 hook 并发；Pre/Post 同步执行，Ctrl+C 仍需等当前 hook 或链预算结束。
- 不使用 `total_timeout_ms` 时行为与旧版完全一致（仅每 hook `timeout_ms`）；最小预算 100 ms，极短预算下 Windows 进程启动开销可能直接触发链超时，属于**预期 fail-closed** 行为。
- Unix 分支未实测（REL-01）。
