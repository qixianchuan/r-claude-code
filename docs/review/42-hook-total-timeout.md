# 42 · Hooks 链总时长预算复核（HOOK-02）

日期：2026-12-30 · 版本：`0.2.17` · 基线：`1b152be`（`0.2.16`） · 平台：Windows x86_64 MSVC

对应需求：[38 · Hooks 链总时长预算](../38-hook-total-timeout.md)、[OPEN-ITEMS · HOOK-02](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：为 `.rcc/hooks.json` 增加顶层可选 `total_timeout_ms`（100..=300000），限制单次 PreToolUse/PostToolUse/Stop hook 链内所有匹配 hook 的累计耗时；版本 `0.2.17`。
- **背景**：每条 hook 最多 30 s，单事件最多 16 条，最坏可串行等待 480 s；只有单 hook 超时会拖住整个工具批/停止流程。
- **风险 1：改变无配置用户的时延**：决策：`total_timeout_ms` 为 `Option<u64>`，缺省为 `None`，`ChainBudget` 无 deadline 时 `timeout()` 直接返回原 per-hook 超时，旧配置行为完全不变。
- **风险 2：超时后仍继续执行后续 hook**：决策：每个 hook 执行前检查 deadline，耗尽直接返回 `hook chain total timeout exceeded`；实际超时取 `min(per-hook timeout, remaining)`；若被链预算截短导致超时，归一为链预算错误；执行后再次 `budget.check()`，确保时钟边界也 fail-closed。Post 遇到链预算错误只保留一条 warning 并 `break`，不再重复告警。
- **风险 3：破坏 Pre/Stop fail-closed 或 Post 只告警语义**：决策：Pre/Stop 继续通过 `?` / warning-free 路径传播错误；Pre 在 `main` 转为 `Hook blocked: hook chain total timeout exceeded` 并整批跳过；Stop 走原有阻断重试路径；Post 仅把 `run_entry` 的 Err 转为 `PostToolUse hook for <tool>: ...` warning，工具结果不受影响。
- **风险 4：配置宽松/兼容**：决策：`total_timeout_ms` 仅接受 100..=300000 整数，越界在 `Hooks::load` 返回 `Invalid hook total timeout`，未知字段仍由 serde `deny_unknown_fields` 拒绝；不新增 CLI flag，沿用 `--trust-hooks` 加载信任模型。
- **风险 5：`run_entry` 参数增多触发 Clippy**：决策：用 `Invocation { root, entry, event, tool, payloads }` 结构收拢参数，`run_entry` 保持 4 个参数且不引入 `#[allow(clippy::...)]`。
- **测试时钟敏感**：测试用慢脚本（`ping -n 3` / `sleep 3`）与 150 ms 预算，慢脚本必然超过预算；即使进程启动较慢，也只会因超时按链预算错误返回，行为稳定。

## 改后复核

- `src/hooks.rs`：
  - 常量 `MIN_TOTAL_HOOK_TIMEOUT_MS=100`、`MAX_TOTAL_HOOK_TIMEOUT_MS=300_000`、`CHAIN_BUDGET_EXCEEDED="hook chain total timeout exceeded"`；`Config` 新增 `#[serde(default)] total_timeout_ms: Option<u64>`；`load` 校验范围。
  - `ChainBudget(Option<Instant>)`：`new` 以当前时间 + 总预算生成 deadline；`timeout(requested)` 在无预算时原样返回，有预算时先判 deadline，再取剩余毫秒（最小 1）与 requested 的较小值并标记是否被截短；`check` 在 `now >= deadline` 时返回错误。
  - `pre_tool_use_with_timeout`、`post_tool_use`、`stop` 各自在链循环前创建新 budget（一次链调用一个预算，不跨调用/事件共享）；`run_entry` 通过 `Invocation` 接收参数，先取 per-hook 超时再被 budget 截短；`shell::Error::Timeout` 在 `capped_by_chain` 时映射为链预算错误；执行后 `budget.check()?`。
  - Post 的 `Err` 分支在 reason 等于 `CHAIN_BUDGET_EXCEEDED` 时 `break`，只生成一条 warning。
- `src/main.rs`：`--trust-hooks` 帮助文案同步 `total_timeout_ms 100..300000 caps one hook chain`；无逻辑改动。
- `src/lib.rs`/`session.rs`/`subagent.rs`：本轮未改。
- **验证**：`cargo fmt`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/verify.py` Debug/Release 各 188 项 Python 通过；`python scripts/coverage.py` 门限通过（6668/7242 = 92.07%）；Release `rcc 0.2.17` 10,348,032 字节（9.87 MB）。
- **测试**：Rust 单测 81（新增 `load_rejects_invalid_total_timeout`、`pre_total_timeout_is_fail_closed`、`post_total_timeout_is_warning_only_and_stops_chain`、`stop_total_timeout_is_fail_closed`）+ 离线集成 11 = 92；Python 188（新增 `test_total_timeout_fails_closed_and_blocks_chain`）。

## 非阻塞观察

1. 预算按单次 hook 链计时，不跨同批多个工具调用共享；若同一批 4 个调用各跑 Pre 链，理论上可用 4×预算。这是为避免在当前 `Hooks` 无状态接口上引入共享可变状态而保留的边界，已在 OPEN-ITEMS 注明。
2. `Shell::run_with_env_input` 的超时计时包含子进程创建/结束回收开销；在 100 ms 极小预算下 Windows 可能因启动开销直接判超时，符合 fail-closed，但不建议把预算设得接近单 hook 最小开销。
3. 预算超时消息统一为 `hook chain total timeout exceeded`，不区分是“执行前剩余为 0”还是“执行中被截短超时”，便于上层稳定匹配；具体剩余时间不暴露，避免泄露内部时钟。
4. 若未来支持跨整批/整轮总预算，需要把 budget 从每次链调用提升到 `Registry`/回合级并增加重置边界，本轮不混入该扩展。

## 结论

**通过，可提交。** 可选链总时长预算在保持旧行为兼容的前提下限制了慢 hook 串联的最坏时延；Pre/Stop 失败闭合、Post 只告警一条且停止后续 hook，校验与文档同步完成；跨批/跨事件共享预算等继续挂 HOOK-02。
