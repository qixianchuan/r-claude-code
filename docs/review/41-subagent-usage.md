# 41 · 子代理 token 计入父用量复核（SUBAGENT-01）

日期：2026-12-30 · 版本：`0.2.16` · 基线：`4d578ef`（`0.2.15`） · 平台：Windows x86_64 MSVC

对应需求：[37 · 子代理 token 计入父用量](../37-subagent-usage.md)、[OPEN-ITEMS · SUBAGENT-01](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：把 `Subagent` 内部模型请求的 `usage` 汇入父轮次 `Usage`（`/usage` 与保存的 `Pair.usage`），保持其他子代理行为不变；版本 `0.2.16`。
- **问题**：`subagent::run` 调用 `provider.request(..., None, ...)`，子代理的 token 消耗完全丢失；父 `Usage` 只统计外层请求，多轮子代理任务被低估。
- **风险 1：借用冲突**：父 `ask` 的模型请求闭包已经可变借用 `usage`，`try_run` 的工具执行闭包无法同时再借用同一 `&mut Usage`。决策：在 `ask` 内用 `RefCell<Option<&mut Usage>>` 包装，模型闭包持有 `RefMut` 只覆盖单次 `runtime.block_on` 请求；工具执行闭包在模型请求返回后再 `borrow_mut()` 传给 `subagent::run`。运行时串行调用，不会同时持有两个可变借用。
- **风险 2：子请求失败/取消时丢失或重复计数**：决策：子代理每次模型请求都通过 `provider.request` 的 `Some(&mut child_usage)` 记录；`try_run` 返回后（无论 Complete/Failed/Cancelled/Limit）在返回结果前执行一次 `parent.merge(&child_usage)`，不会重复合并；子请求未开始即失败时 `child_usage` 为零，merge 无副作用。
- **风险 3：覆盖父上下文统计**：`Usage::last` 表示父模型上下文统计（`compressed` 依赖 `excerpts`），不能让子请求覆盖。决策：`merge` 只累加 `tokens`/`missing`，不触碰 `last`；使用饱和加法避免溢出回绕。
- **风险 4：无头/未启用子代理场景回归**：`-p` 的 `usage` 为 `None`，`subagent::run` 仅在 `Some` 时 merge；未调用 `Subagent` 时父用量行为完全不变。
- **风险 5：本地估算与真实上报混淆**：子用量只使用 provider 上报的 `total_tokens`/缺失计数，不引入估算；文档明确 `/usage` 仍是本地统计口径而非账单，且不拆分输入/输出 token。

## 改后复核

- `src/session.rs`：`Usage::merge(&mut self, other: &Usage)` 使用 `saturating_add` 累加 `tokens`/`missing`，不修改 `last`；单测 `usage_merge_saturates_and_preserves_parent_stats` 覆盖 `u64::MAX` 饱和与父 `last` 保留。
- `src/subagent.rs`：`run` 参数增加 `usage: Option<&mut crate::session::Usage>`；创建 `let mut child_usage = Usage::default()`；闭包中 `provider.request(..., Some(&mut child_usage), ...)`；计算 `outcome` 后 `if let Some(parent) = usage { parent.merge(&child_usage); }` 再返回 `outcome`。子代理内层 `History::default()` 与其他分支未改。
- `src/main.rs`：`ask` 参数去掉 `mut`，函数开头 `let usage = RefCell::new(usage)`；模型闭包在 `runtime.block_on` 前 `let mut usage = usage.borrow_mut()`，调用 `provider.request(..., usage.as_deref_mut(), ...)`；`Subagent` 分支 `let mut usage = usage.borrow_mut()` 后传入 `usage.as_deref_mut()`；未改变其他工具分支或错误路径。`--allow-subagent` 帮助文案已同步。
- **验证**：`cargo fmt`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/verify.py` Debug/Release 各 187 项 Python 通过并构建 release；`python scripts/coverage.py` 门限通过（6515/7088 = 91.92%）；Release `rcc 0.2.16` 10,344,960 字节（9.87 MB）。
- **测试**：Rust 单测 77 + 离线集成 11 = 88；Python 187（新增 `tests/subagent.py::test_subagent_usage_counts_toward_parent`，4 次请求中 3 次带 usage、1 次缺失，断言 `reported_tokens=70 missing_requests=1`）。

## 非阻塞观察

1. 子代理内部 `Usage::last` 只影响子代理自己的上下文压缩/统计，当前不外传；父 `last` 保持外层请求，符合 `/context` 仅看父上下文的设计。
2. 子请求的 token 只汇总总量，不区分 input/output/cache；若将来需要成本明细，可在 `Usage` 扩展字段并保持旧会话 JSON 兼容。
3. `RefCell` 在运行时若未来出现并行工具执行（当前 `try_run` 执行闭包串行一次一批），需要重新设计借用作用域或改成消息传递；当前无并发重叠，单测与集成测试均通过。
4. 子代理失败/取消前已经成功返回的请求仍计入父用量，未计费的失败请求（未收到流响应）不计数；这是与 provider 现有 `record` 时机一致的行为。

## 结论

**通过，可提交。** 子代理 token 与缺失请求数正确计入父 `/usage` 与持久化 Pair，且不污染父上下文统计；SUBAGENT-01 的成本计数缺口已收敛，其余异步/隔离/多模型等边界继续挂账。
