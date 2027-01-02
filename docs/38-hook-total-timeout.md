# 38 · Hooks 链总时长预算（HOOK-02）

日期：2026-12-30 · 版本：`0.2.17` · 平台：Windows x86_64 MSVC（实测）

对应 [32 · Hooks stdin/超时](32-hooks-stdin-timeout.md)、[36 · PreToolUse 输入改写](36-hook-input-rewrite.md) 的后续：在每条 hook 独立 `timeout_ms` 之上，`.rcc/hooks.json` 支持可选的顶层 `total_timeout_ms`，限制 hook 累计耗时，避免多条慢 hook 叠加拖住任务。

> 后续变更（`0.3.51`）：`total_timeout_ms` 改为**同一用户问题内的全部 hook 事件（Pre/Post/Stop）与同批多调用共享**，且只按 hook 进程实际运行时长扣减；`0.2.17` 的每链新建绝对 deadline 语义已被取代，详见 [92 · 同一问题内共享 hook 总预算](92-shared-hook-budget.md)。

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

- 预算在创建 `Hooks` 实例时初始化一次（每个用户问题创建一个 `Hooks`，见 `permissions::registry`），由该问题内所有 PreToolUse / PostToolUse / Stop 链与同批多调用共享（`0.3.51` 起；`0.2.17` 原先每链新建预算）：
  - 只按 hook 进程实际运行时长扣减（`Instant::now()` 包住 `shell::run_with_env_input`，结束后 `consume(elapsed)`）；模型请求、工具执行与事件间空闲时间不计入，因此慢模型或长工具不会误耗 hook 预算；
  - 每个匹配 hook 实际使用的超时为 `min(该 hook 的 timeout_ms 或默认值, 剩余预算)`；
  - 若进入下一条 hook 前剩余预算已耗尽，直接返回 `hook chain total timeout exceeded`，不再启动后续 hook；
  - 若某条 hook 因预算上限被判超时，也归一为 `hook chain total timeout exceeded`；hook 返回后再次检查剩余预算，为 0 同样按该原因处理（fail-closed 边界）。
- 各事件处理：
  - **PreToolUse**：预算不足返回错误并阻断调用，主流程显示 `Hook blocked: hook chain total timeout exceeded`，同批其它调用为 `Hook blocked: batch skipped ...`，整批不执行、不进入权限/审计/审批；不计入连续拒绝计数。
  - **Stop**：预算不足返回阻断原因，沿用 Stop 阻断路径（保留答案、追加 `Meta` 提示、在同一 8 轮预算内继续请求；预算耗尽则 Limit 且不保存该轮）。
  - **PostToolUse**：预算不足只产生一条 `Hook warning: PostToolUse hook for <tool>: hook chain total timeout exceeded`，并停止该 tool 剩余 Post hook；不影响工具结果，后续工具/回合继续。
  - 若链内某 hook 先正常返回 `block`/非法输出，则按原有单 hook 规则立即返回该原因，不继续消耗预算。
- 作用域说明：预算覆盖同一用户问题内的全部 hook 事件（Pre/Post/Stop）与同批多调用，不覆盖跨用户问题/跨批任务；一次 `-p` 只有一个问题，REPL 每次提问重新创建 `Hooks`（重新读取配置并重置预算）。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/hooks.rs` | `Config.total_timeout_ms` 可选字段与范围校验（`Invalid hook total timeout`） | 49、150 |
| `src/hooks.rs` | `ChainBudget` 以 `Option<Arc<Mutex<Duration>>>` 保存共享剩余预算；`timeout()` 截短、`consume()` 扣减实际耗时、`check()` 做耗尽边界检查 | `ChainBudget` |
| `src/hooks.rs` | `Hooks` 新增 `budget` 字段；`Hooks::load` 创建一个共享预算；`pre_tool_use_with_timeout` / `post_tool_use` / `stop` 传入 `&self.budget`；`run_entry` 仅累计 hook 运行时长 | `Hooks::load`、`run_entry` |
| `src/main.rs` | `--trust-hooks` 帮助文案补充 `total_timeout_ms` 的问题内共享语义 | USAGE |
| `tests/hooks.py` | 端到端校验同批多调用共享与 Pre/Post 跨事件共享 | `test_total_timeout_is_shared_across_batch_calls`、`test_total_timeout_is_shared_across_pre_and_post` |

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

- 预算覆盖同一用户问题内全部 hook 事件与同批多调用，但不覆盖跨用户问题/跨批任务；每次提问重新创建 `Hooks` 并重置预算。
- 仍不支持异步 hooks、额外事件（会话开始/结束等）、UI 开关或每 hook 并发；Pre/Post 同步执行，Ctrl+C 仍需等当前 hook 或链预算结束。
- 不使用 `total_timeout_ms` 时行为与旧版完全一致（仅每 hook `timeout_ms`）；预算只扣 hook 命令的实际运行时长（含进程启动开销），不含模型请求、工具执行或事件间等待；最小预算 100 ms，极短预算下 Windows 进程启动开销可能直接触发链超时，属于**预期 fail-closed** 行为。
- Unix 分支未实测（REL-01）。
