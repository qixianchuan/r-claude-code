# 42 · 压缩摘录保真：用户原话逐字（CTX-01 第一批）

日期：2026-12-30 · 版本：`0.3.1` · 平台：Windows x86_64 MSVC（实测）

对应 [24 · 上下文预警与模板](24-context-hints-template.md) 的后续。`0.2.3` 把 `/compact` 定为七字段本地模板 + 截断摘录，选择器在 `cap ∈ {32, 16, 8, 4}` 个估算 token 里选**覆盖问答数最多**的方案——预算一紧就自动降到 4。对中文用户，4 个 token 是 **4 个汉字**：一句真实指令压缩后只剩 `帮我把…`。本批只改一件事：**Details 段的用户原话不再跟随 `cap`**；极小预算下保留旧 `cap` 回退。

## 行为

- `Details` 段每条 `Q:` 固定上限 `USER_WORDS = 256` 估算 token，与选择器的 `cap` 无关；`A:` 仍跟随 `cap`。
- `Objective`（第一问）与 `Active`（最后一问）保持原来的短 `cap`——它们是概要，Details 已有原文，重复 256 token 只会浪费预算。
- 说明行加 `user words verbatim`，让模型知道 `Q:` 可直接引用；回退旧 `cap` 时不加这段文案，避免误称逐字。
- **极小预算回退**：选择器先用 256 上限的 `Q` 找摘录；若连一条都放不进剩余 `room`（例如 `--history-budget 150` 且旧问题很长），才用旧版跟随 `cap` 的 `Q` 重试，避免彻底放弃压缩、保留 `test_overflow_extracts_old_history` 的 overflow 行为。只要有一条 verbatim 摘录放得下，就优先 verbatim，不会为了增加覆盖数而主动缩 `Q`。
- 选择器**仍按覆盖问答数最多选择**；`Q` 完整后，"覆盖最多"恰好等于"用户意图覆盖最全"；代价是 `A` 可能缩到 4 token，这是有意的——模型输出可压缩，用户意图不可。
- 超过 256 token 的粘贴仍被截断并带 `…`，一个长粘贴吃不掉整个摘录预算（≤1024 token）。

## 为什么不是别的做法

- **不加独立的 "All user messages" 段**：Claude Code 的九段模板有这一段，是因为其余段是模型摘要、可能改写。rcc 的 Details 本来就是摘录，`Q` 完整即逐字；再加一段只会让同一条 `Q` 出现两次。
- **不改选择器为"保真优先"**：预算紧时"覆盖 6 条完整 Q + 4 token A"优于"覆盖 2 条完整 Q + 32 token A"——每条 `Q` 是一个独立意图，`A` 的细节可以丢。
- **不碰 `Objective`**：它和第一个 `Q` 重复是 `0.2.3` 就有的设计，见已知边界。
- **回退只触发于 verbatim 完全放不下**：正常预算下始终逐字；极小预算下不因 256 token 固定上限而丢失旧版压缩能力。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/context.rs` | `USER_WORDS` 常量与注释；`render_compact` 用 `USER_WORDS`，`render_compact_with_q` 支持回退 `q_limit`，说明行按是否逐字决定是否加 `user words verbatim` | 65、67、71 |
| `src/context.rs` | 选择器 `find(verbatim)` 先跑 256 上限 Q，无候选才 `find(false)` 回退旧 `cap`；覆盖优先选择不变 | 158–191 |

## 测试与验收

- Rust 新增 4 项（`context::tests`）：
  - `compact_keeps_user_words_whole`：一条 37 token 的指令在 `cap=4` 下 `Q` 完整出现、`A` 仍截断、`Objective` 仍是短概要；
  - `compact_still_bounds_a_paste`：`2×USER_WORDS` 的粘贴截到恰好 `USER_WORDS` 并带 `…`；
  - `selector_covers_every_compressible_pair_with_whole_words`：六条可压缩问答在 4096 预算下全部被摘录且每条 `Q` 完整，覆盖数不变；
  - `selector_falls_back_to_legacy_excerpt_only_when_whole_words_do_not_fit`：3 对问答、150 预算下 verbatim 摘录放不下，回退旧 `cap` 摘录仍生效，`Q` 被截短且不含 `user words verbatim`。
- Python 新增 `tests/session.py::test_compact_keeps_user_words_verbatim`：第一问答 400 token 使压缩划算，`/compact` 后首个请求的 `content` 含 `- Q: <原话>\n` 且不含完整答案。既有 `test_compact_is_local_and_reversible`（480 token 原文仍被截断）、`test_compact_small_budget_fallback` 与 `test_overflow_extracts_old_history` 均继续通过。
- 全量：Rust **97**（86 单测 + 11 离线集成）+ Python **192** = **289**；`scripts/verify.py` Debug/Release 各 192 项 Python 通过；LLVM 行覆盖 **6926/7495 = 92.41%**；Release `rcc 0.3.1` 10,284,544 字节（9.81 MB）。

## 已知边界（CTX-01 剩余）

- **极小预算回退时不再逐字**：剩余 `room` 连一条 256 token `Q` 的摘录都放不下时回退旧 `cap` 摘录，`Q` 会随 `cap` 缩短；这是保留 overflow 压缩能力与既有测试的折中，文案同步不宣称逐字。
- **`Objective` 与第一个 `Q` 重复**：`Q` 完整后，一条 ≤32 token 的短问题会让 `Objective` 与 `Q` 完全相同。短问答场景下选择器因"摘录比原文大"拒绝压缩——这是正确行为（不需要压缩），但说明 `Objective` 在本地摘录里没有独立信息量（Claude Code 的同名段是模型摘要）。留给 [41](41-roadmap.md) 的 L12 级联设计统一处理模板。
- 仍是本地摘录：`Completed` / `Blocked` / `Relevant Files` 仍是 `not inferred` 占位；没有 prune 旧工具输出、模型摘要、外部记忆或草稿纸。
- `USER_WORDS` 是估算 token，不是真实 tokenizer；中文按 1 字 ≈ 1 token 偏保守。
