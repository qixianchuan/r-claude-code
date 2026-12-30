# 24 · 上下文预警与结构化压缩模板（L3）

日期：2026-12-30 · 版本：`0.2.3`（后续 `0.2.4` 会话元数据改动后 `repl.rs` 等行号可能后移，以符号名为准） · 平台：Windows x86_64 MSVC

对应 [21 · Harness 五轮学习](21-harness-5-rounds.md) 第 3 轮的 L3：`/context` 增加预算百分比与 60% / 80% 提示，本地压缩摘录改为固定结构模板。**不新增模型调用、不自动触发压缩、不改磁盘日志**；保留“Edit 可用时不截断 tool 输出”与“默认离线”两条红线。

## `/context` 百分比与提示（D3.1）

- 新增 `context::budget_percent(used, limit)`：`ceil(used * 100 / limit)`（`limit == 0` 返回 0），避免少量占用显示为 0%。
- 新增 `context::budget_hint(percent)`：
  - `< 60` → `ok`
  - `60..=79` → `>=60%: consider /compact`
  - `>= 80` → `>=80%: compact or reduce inputs before the next request`
- `/context` 输出行新增 `context_percent={percent}% context_hint={hint}`（`src/repl.rs:239-244`）。`used` 取上一次成功问答末次请求估算 `last_request_estimate`；尚无成功请求时回退到当前历史选择估算 `history_estimate`。分页字段 `window`、`input_limit`、`history_budget`、`mode`、`history_estimate`、`complete_pairs`、`excerpts`、`last_request_estimate`、`trust_rcc` 保持原名和含义。
- 只显示提示，不自动压缩、不清空历史、不改变请求行为。阈值测试在 `context.rs` 的 `budget_hint_thresholds` 单测覆盖 0/1/59/60/79/80/120 等边界。

## 结构化压缩模板（D3.2）

`History::select` 生成的本地摘录（请求中 `Original question` 之前的部分）由旧的 `Earlier conversation excerpts...` 改为固定结构模板（`src/context.rs:63-99`）：

```text
History summary (local excerpts only; incomplete; no model call):
Objective: <最早被摘录问题的开头>
Details:
- Q: <摘录问题开头>
  A: <摘录答案开头>
...
Completed: not inferred; <N> earlier pairs excerpted
Active: <最近一问的开头>
Blocked: not inferred
Next Move: continue the latest full turn
Relevant Files: not tracked locally
```

字段与本地数据的映射：

| 字段 | 来源 | 说明 |
|---|---|---|
| `Objective` | 被摘录旧问答中最早一条的 `question` 开头 | 不是模型总结；只截取 |
| `Details` | 被选中的旧问答逐条 `Q/A` 开头 | 时间顺序；最多 16 对旧问答 |
| `Completed` | 真实写出 `not inferred` 与摘录对数 | 本地不做语义推断 |
| `Active` | 当前会话最近一问 `question` 开头 | 最近一问通常保留在完整上下文中，模板只做提示 |
| `Blocked` | 固定 `not inferred` | 本地无阻塞分类信号 |
| `Next Move` | 固定提示从最新完整上下文继续 | 不生成建议内容 |
| `Relevant Files` | 固定 `not tracked locally` | 本地摘录不记录工具/路径 |

- 仍沿用原有选择框架：保留最近两对完整问答；剩余预算 `room` 上限 1024 token；被摘录旧问答最多 16 对；摘录后按 `SEPARATOR` 拼到首个保留问题前；磁盘原文不变。
- 模板本身有固定开销，因此每段截取上限按可用 `room` 自适应尝试 `32 → 16 → 8 → 4` token：优先让更多旧问答进入模板；同样数量时保留较大的截取上限。`room < 48` 或一条旧问答都放不下时按原逻辑回退到完整最近问答（不改既有回退条件：`count + 2 < 完整后缀对数` 或成本不划算时退回）。
- 模板字段的成本计入 `History::select` 预算，`fit` 中 `Edit` 可用时的 `ContextFull` 保护逻辑未改；`/compact` 仍只切换模式，无任何额外模型请求。

## 源码位置（当前行号）

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/context.rs` | 百分比/提示阈值、结构化模板渲染、摘录选择 | `budget_percent`(21)、`budget_hint`(27)、`render_compact`(63)、`History::select`(116)、`fit`(195) |
| `src/repl.rs` | `/context` 输出新增百分比与提示 | 百分比计算(239-243)、输出格式(244) |
| `tests/session.py` | 模板字段与 80% 提示端到端断言 | `test_compact_is_local_and_reversible`(236)、`test_context_percent_warning_at_80`(256)、`test_overflow_extracts_old_history`(264) |

## 测试与验收

- Rust 单测新增 1 项：`context.rs::budget_hint_thresholds`（百分比 ceil 与 60/80 阈值）。Rust 合计 49 单测 + 11 离线集成 = 60。
- Python：`tests/session.py` 更新压缩视图断言（检查 `Objective` / `Details` / `Completed` / `Active` / `Blocked` / `Next Move` / `Relevant Files` 七字段及新的 `History summary` 头），新增 `test_context_percent_warning_at_80`（`RCC_CONTEXT_TOKENS=1024`、长问题后 `/context` 输出 `context_percent>=80%` 与 80% 提示）。Python 合计 150。
- 合计 210 项测试；`scripts/verify.py`（fmt、严格 Clippy、Rust 60、Debug 150、Release 150）通过；LLVM 行覆盖 4195/4612 = **90.96%**（`context.rs` 267/272 = 98.16%）。release 0.2.3 体积 9.15 MB。

## 已知边界（CTX-01）

- 结构化模板是固定格式的**本地摘录**，不是语义摘要：`Completed` / `Blocked` 明确标注 `not inferred`，`Relevant Files` 标注 `not tracked locally`；不会生成任务步骤、文件列表或结论。
- `/context` 的百分比是本地估算（基于上次请求或历史选择估算）对 `input_limit` 的比例，不是供应商 tokenizer 计费值；60%/80% 只提示，不自动执行 `/compact`。
- 未实现旧工具输出 prune、模型摘要或压缩摘要的增量合并；这些按 [21](21-harness-5-rounds.md) 后置，需 opt-in 且单独设计费用/失败回退。
- 非压缩模式下的自动摘录仍只在“历史放不下、最近两对之外有旧问答”时启用；`/compact` 可提前要求尝试。