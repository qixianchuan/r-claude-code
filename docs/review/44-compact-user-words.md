# 44 · 压缩摘录保真复核（CTX-01 第一批）

日期：2026-12-30 · 版本：`0.3.1` · 基线：`bf3b23f`（`0.3.0`） · 平台：Windows x86_64 MSVC

对应需求：[42 · 压缩摘录保真](../42-compact-user-words.md)、[OPEN-ITEMS · CTX-01](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：`render_compact` 的 `Q` 不再跟随选择器 `cap`，固定上限 256 估算 token；其余模板字段、选择器与预算逻辑不动。版本 `0.3.1`。
- **背景**：`0.2.3` 的选择器在 `cap ∈ {32,16,8,4}` 里选覆盖问答最多的方案，用保真度换覆盖数。`snippet` 的参数是估算 token 不是字符（`prefix` 内部 ×3 转字节），`cap=4` 对中文即 4 个汉字。用户原话是意图的唯一直接载体，被截得最狠。
- **风险 1：预算被长粘贴吃光**：决策：`USER_WORDS=256` 是上限不是"永不截断"；摘录总预算仍 ≤1024 token，一条超长 `Q` 最多占四分之一。`compact_still_bounds_a_paste` 断言截断点恰为 256。
- **风险 2：覆盖数下降导致更多问答被整体丢弃**：决策：选择器覆盖优先不变。`Q` 完整后每条成本上升，覆盖数可能减少，但"覆盖最多 = 意图覆盖最全"的语义不变；`A` 仍随 `cap` 缩。`selector_covers_every_compressible_pair_with_whole_words` 用六条 100/300 token 的问答验证 4096 预算下仍全部覆盖。
- **风险 3：破坏 `test_compact_is_local_and_reversible` 的 `assertNotIn(original)`**：该测试原文 480 token > 256，仍被截断，断言继续成立；实跑确认。
- **风险 4：加独立 "All user messages" 段**：否决。Details 本就是摘录，`Q` 完整即逐字；再加一段只是重复。
- **风险 5（实跑暴露）：极小历史预算下摘录完全放不下**：首轮全量 `scripts/verify.py` 在 `test_overflow_extracts_old_history` 失败——`--history-budget 150` 时旧问答 1500 字符（约 500 token），固定 256 token 的 `Q` + 固定文案超过剩余 `room`，选择器返回 fallback，页面不再出现 `History summary`。决策：**只在 verbatim 模式没有任何候选放得下时**，回退旧版 `Q` 跟随 `cap` 的摘录重试；正常预算仍永远优先逐字，回退时不加 `user words verbatim` 文案。新增 Rust 单元测试与既有 overflow 用例共同锁定。
- **测试设计教训**：首个 Python 用例让第一问答只有 `蓝色`（2 token），结果 `content` 里只有原问题、没有摘录——选择器判定"摘录（Objective + Q ≈ 69 token 用户原话 + 固定文案）比三对短问答本身还大"而回退。这是**正确**行为：短问答不需要压缩。改为第一问答 400 token 让压缩划算后才测到摘录路径。这个失败同时暴露了 `Objective` 与 `Q` 的冗余（见非阻塞观察 1）。

## 改后复核

- `src/context.rs`：
  - `USER_WORDS: usize = 256`（65）带文档注释说明"用户原话不换覆盖数"。
  - `render_compact`（67–69）是 verbatim 入口（`q_limit=USER_WORDS`）；`render_compact_with_q`（71）接收 `q_limit`，`objective`/`active` 仍用 `cap`，`q` 用 `q_limit`，`a` 仍 `cap`，说明行在 `q_limit >= USER_WORDS` 时才追加 `; user words verbatim`。
  - 选择器 `select`（`find` 158–191）：先用 `find(true)` 跑完整的 256 上限 `Q` 与 `cap ∈ {32,16,8,4}`；仅当返回 `None` 时 `or_else(|| find(false))` 回退旧 `Q=cap`；覆盖数优先、总预算与 1024 摘录上限均未改。
- **验证**：`cargo fmt`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/verify.py` Debug/Release 各 192 项 Python 通过（含 `test_overflow_extracts_old_history`、`test_compact_is_local_and_reversible`、`test_compact_small_budget_fallback`、`test_compact_keeps_user_words_verbatim`）；`python scripts/coverage.py` 门限通过（**6926/7495 = 92.41%**）；Release `rcc 0.3.1` 10,284,544 字节（9.81 MB）。
- **测试**：Rust 单测 86（外部初始 +3，复核补 +1 回退用例）+ 离线集成 11 = 97；Python 192（新增 1）；合计 289。

## 非阻塞观察

1. **`Objective` 在本地摘录里没有独立信息量**。它等于第一个 `Q` 的前 32 token；`Q` ≤32 token 时与 `Q` 完全相同。Claude Code 的同名段是模型摘要所以有增量，rcc 用截断代替摘要后它退化为前缀。短问答场景下这份冗余会让选择器拒绝压缩（正确，但说明预算被浪费）。L12 做级联时应统一决定：要么 `Objective` 改为指向 Details，要么在 `Q` 完整时省略。
2. `USER_WORDS=256` 是按"摘录预算 ≤1024、最多 16 条"定的经验值；中文 1 字 ≈ 1 token 时 16 条满额 `Q` 会超预算，实际覆盖会少于 16——符合"意图优先、数量其次"的意图，但没有实测真实会话里 `Q` 的长度分布。
3. 极小预算回退是折中：回退后 `Q` 仍可能只有 `cap` 个 token，因此"逐字"不是绝对保证；当前通过 `q_limit < USER_WORDS` 时不写 `user words verbatim` 来避免误导，并把该边界写入 [42](../42-compact-user-words.md) 与 OPEN-ITEMS。
4. 本批只动了模板与选择器回退；五层级联（prune 旧工具输出 → 模板摘录 → 模型摘要）、外部记忆、草稿纸都仍在 CTX-01，排在 [41](../41-roadmap.md) 的 L12。

## 结论

**通过，可提交。** 正常预算下 `/compact` 不再把用户意图截成 4 个汉字；极小预算保留旧 `cap` 回退，避免丢失 overflow 压缩能力并让既有测试重新通过。预算上限、覆盖优先语义与全部验证指标已收口，`Objective` 冗余转 L12。
