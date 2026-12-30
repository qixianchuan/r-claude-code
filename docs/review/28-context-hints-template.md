# 28 · 上下文预警与结构化压缩模板复核（L3）

日期：2026-12-30 · 基线：`1eb4f31`（`0.2.2`）→ 目标版本：`0.2.3`

范围：`src/context.rs`、`src/repl.rs`、`tests/session.py`。按 [21 · Harness 五轮学习](../21-harness-5-rounds.md) 第 3 轮 D3.1–D3.3 实现；不改会话日志、不改协议、不新增模型请求。

## 改前 Review（设计与风险清单）

| # | 级别 | 风险点 | 处理 |
|---|---|---|---|
| 1 | 高 | 结构模板固定字段会增加 token 开销；`--history-budget 150` 等小预算下可能挤掉全部旧问答，破坏“自动摘录旧历史”的既有行为 | 每段截取上限按 `room` 自适应尝试 `32→16→8→4` token；保留原 `room < 48`、收益比较与回退到最近完整问答的条件；新增/更新 session 端到端用例覆盖 150 预算和 11 小预算回退 |
| 2 | 高 | 模板字段必须有真实来源，不能伪造语义摘要（用户强约束：文档/输出可信，不编造） | 本地无信号字段明确写 `not inferred` / `not tracked locally`；字段只从本地问答截断与固定文案产生，不调用模型、不推测 |
| 3 | 中 | 旧测试断言 `Earlier conversation excerpts`；文案替换需同步测试与文档，同时保持 `second` 出现在首个保留问题前等既有断言 | 更新 `tests/session.py` 两处头断言并增加七字段断言；`History summary (local excerpts only...` 保持在 `Original question:` 之前；文档 24 记录模板 |
| 4 | 中 | `/context` 百分比基准不明确（历史估算 vs 上次请求估算）会误导 60/80 提示 | 明确基准：优先上一次成功请求的 `last_request_estimate`，没有成功请求时回退 `history_estimate`；文档与测试固定口径；只提示不自动动作 |
| 5 | 中 | 保留“Edit 可用时不截断 tool 输出”“不自动压缩/不调用模型”两条红线 | 未改 `fit` 的 Edit 分支与 provider 调用路径；`/compact` 只切换本地 `compact` 标志；新增测试 `test_context_percent_warning_at_80` 只观察 `/context` 输出且模型请求数不变 |
| 6 | 低 | 百分比整除会把少量占用显示 0%，阈值边界（59/60/79/80）易错 | 使用 `ceil`（`div_ceil`）计算百分比；Rust 单测精确覆盖 0/1/59/60/79/80/120 与文本 |
| 7 | 低 | 模板字段顺序与决策 D3.2 一致（Objective / Details / Completed / Active / Blocked / Next Move / Relevant Files） | `render_compact` 按固定顺序拼接；session 测试逐字段检查顺序无关的包含关系，文档列出字段顺序 |

## 改后 Review（实现检查与修复记录）

1. **模板 builder 初版参数错误（已修）**：初版 `render_compact` 接收 `&[&Pair]` 并尝试取“最近一问”，但传入的只是被摘录子集，无法表达 Active 的最近一问；改为接收全部 `pairs` + 选中的 `indices`，Objective 取 `indices[0]`、Active 取 `pairs.last()`、Details 按 `indices` 顺序。
2. **自适应截断策略（已确认）**：每个 cap 下从最新旧问答向更旧尝试，超出 `room` 停止；跨 cap 选择摘录对数最多者，数量相同保留较大 cap；这样默认预算尽量利用 16 对上限，小预算 150 仍至少容纳一条摘要（由 `test_overflow_extracts_old_history` 验证）。
3. **`/context` 字段兼容（已确认）**：原有字段名与顺序保持不变，仅在 `last_request_estimate` 与 `trust_rcc` 之间追加 `context_percent` / `context_hint`；既有 `last_request_estimate=[1-9]` 与 `mode=compact` / `excerpts=1` 断言继续通过。
4. **测试更新（已确认）**：`tests/session.py` 更新模板头断言并检查 7 个字段；新增 `test_context_percent_warning_at_80` 覆盖 1024 窗口下长问题后 `/context` 输出 >=80% 提示；无新增模型请求。
5. **未发现阻塞问题**：`fit` 的 Edit 不截断逻辑、默认离线行为、日志格式与 `/compact off` 回退均未改变；`cargo fmt/clippy` 通过。

## 验证记录

| 项目 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --offline --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --offline --locked` | 49 单测（含 `budget_hint_thresholds`）+ 11 离线集成 = 60 通过 |
| `python scripts/coverage.py` | 全量 Python（debug）150 项通过；LLVM 行覆盖 4195/4612 = **90.96%**（`context.rs` 267/272 = 98.16%） |
| `python scripts/verify.py` | 格式、严格 Clippy、Rust 60、Debug 150、Release 150 全部通过 |
| Release 构建 | `rcc --version` = `0.2.3`；体积 9.15 MB |

## 结论

L3 完成：`/context` 提供百分比与 60%/80% 提示（仅提示）；本地压缩摘录改为固定结构模板并保留既有选择/回退/离线保护。边界记录在 [24 · 上下文预警与结构化压缩模板](../24-context-hints-template.md) 与 `OPEN-ITEMS` 的 CTX-01。后续 L4–L7 尚未开始。