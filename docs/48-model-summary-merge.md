# 48 · 模型摘要增量合并（CTX-01 续）

日期：2026-12-31 · 版本：`0.3.7` · 平台：Windows x86_64 MSVC（实测）

对应 [47 · 级联压缩](47-cascade-compaction.md) 与 [49 · 级联压缩复核](review/49-cascade-compaction.md) 非阻塞观察 2。`0.3.6` 的 `/compact model` 每次从 `pairs[..len-2]` 重新采样有界 transcript；旧对多时 prompt 只装最新若干对并注明省略，上一轮摘要里已压缩好的更早事实会在下一次 `/compact model` 丢失。本批让已有摘要成为可继续更新的状态：再次 `/compact model` 时把**上一份摘要正文 + 新增的旧 pair**交给模型合并，成功后推进覆盖范围 `upto`；失败保留旧摘要，不退回本地模式。

## 行为

### `/compact model` 状态机

- **首次生成**（当前 `Scope.summary` 为 `None`，或旧摘要正文无法解析）：沿用 `0.3.6` 行为——`old_count = pairs.len().saturating_sub(2)`，`summary_prompt(&pairs, summary_budget(window))` 构造有界 prompt 调用一次模型；成功缓存 `SummaryState { upto: old_count, excerpt }` 并打印 `Model summary ready: N older pairs summarized`；失败/空响应/无 key/HTTP 错误/超时/Ctrl+C/prompt 放不下时 `summary=None`、`compact=true`，打印 `Model summary failed: ...; using local excerpts`，回退本地模板。
- **没有新“旧 pair”**（已有摘要且 `old_count <= summary.upto`，例如连续两次 `/compact model` 之间没有新问答）：不发起模型请求，打印 `Model summary already covers all older pairs`，保留原摘要与 `upto`；仍打印 `/context` 状态行。
- **增量合并**（已有摘要且 `old_count > summary.upto`）：
  - 从 `summary.excerpt` 用 `model_summary_body` 去掉固定标题，取摘要正文；`newer = &pairs[summary.upto..old_count]` 是自上次摘要后新进入“旧前缀”的 pair。
  - 用 `merge_prompt(previous_body, newer, summary_budget(window))` 构造 prompt；模型调用仍是一次无 `tools` 请求，只接受 `Stop::End(text)`。
  - 成功且 `model_excerpt` 校验通过：替换 `SummaryState { upto: old_count, excerpt: 新摘要 }`，打印 `Model summary updated: {old_count - upto} newer pairs merged ({old_count} older pairs summarized)`；下一次请求按新的 `upto` 摘要旧前缀并保留最近两对完整 pair。
  - 合并失败（HTTP/超时/无 key/空或无效输出/协议错误/Ctrl+C/prompt 放不下）：**保留上一份摘要与 `upto` 不变**，打印 `Model summary update failed: ...; keeping previous model summary`；下一次请求继续按上一份摘要工作（若过期或放不下，`History::select` 仍会退到本地模板），不会因刷新失败丢掉已经付费的摘要。
- **清理规则不变**：`/compact`（本地模式）、`/compact off`、`/clear`、`/model` 成功切换、`/resume` 都清空 `summary` 与 `pending_usage`。
- **用量口径不变**：首次生成和合并成功/响应解析失败（`Stop::End` 已返回但输出无效）均把 tokens 记入 `Scope.pending_usage`，在下一次 `ask` 并入该 Pair 的 `Usage`；HTTP/协议/流错误无 usage 时计 `missing`；无新 pair 的短路径不记录任何用量。

### 合并 prompt 与边界

- 共享预算函数 `summary_budget(window) = (capacity(window) - 256).clamp(128, 4096)`，首次生成与合并使用同一上限；build helper 固定预留 32 token 给省略说明，最后用 `estimate(&prompt) <= budget` 复核。
- 合并 prompt 结构：
  - 固定 instruction：要求基于 `Previous summary` 与 `Newer conversation to merge` 更新摘要，不编造事实/决策，保留仍有效的旧事实、更新被替代内容，并按 `Objective / Details / Completed / Active / Blocked / Next Move / Relevant Files` 七段纯文本输出，不要 markdown 围栏。
  - `Previous summary:\n<正文>\n\nNewer conversation to merge:\n`：上一份摘要正文 `trim` 后不能为空且不含 NUL；最多截到 `min(SUMMARY_OUTPUT_TOKENS=1024, budget / 3)`（下限 1）估算 token，防止旧摘要占用全部预算。
  - newer pairs 按最新倒序装入，每对 `Q/A` 各用 `snippet(..., SUMMARY_PAIR_TOKENS=256)`；装不下更多时在正文前插入 `(showing the latest X of Y newer pairs; other newer pairs omitted)`；至少装得下一对才构造 prompt，否则返回 `None` 触发“保留旧摘要”失败路径。
- `model_summary_body(excerpt)` 只剥离固定标题 `History summary (model-generated; older pairs summarized; one model call):\n`，正文为空时返回 `None`；`model_excerpt(summary)` 继续负责 `trim`、拒绝空/含 NUL、截到 1024 token 并加标题。
- `Provider::summarize(&self, prompt: &str)` 只接收已经构造好的 prompt；首次与合并 prompt 都经同一 `Provider::roundtrip`（OpenAI Bearer / Anthropic `x-api-key` + `anthropic-version`、`anthropic::encode`、禁止重定向、4 MiB 流上限、超时与 Ctrl+C 由 REPL `tokio::select!` 取消）。

## 为什么不是别的做法

- **不从零重摘全部旧前缀**：旧对超过 prompt 预算时必然丢失最旧内容；增量合并把上一份摘要作为既成事实输入，只需消化 `upto..old_count` 之间的新 pair，越用越完整。
- **合并失败不清空旧摘要**：`0.3.6` 首次失败可以退回本地模板，因为还没有模型摘要；已有摘要已经是可用的一层，刷新失败时保留它比整体降级更稳，也符合“回退到上一级有效状态”。
- **没有新 pair 不重复调用模型**：连续 `/compact model` 或只隔了很短对话时避免无收益的第二次模型费用；用户需要重摘要可等新问答进入旧前缀或 `/clear` 后重来。
- **prompt 构造留在 `context`、`Provider` 只收 prompt**：合并规则与预算全是纯函数，可用 Rust 单测直接覆盖；Provider 继续只负责无工具 HTTP 往返和 `Stop::End` 校验，首次与合并共用同一传输路径。
- **不把合并结果写回 JSONL**：模型摘要仍只缓存于当前 REPL `Scope`；`/history`、原会话日志与 `--resume` 原文不变；恢复后需重新 `/compact model`。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/context.rs` | `summary_budget`、`model_summary_body`、`bounded_transcript`、`assemble_prompt` 复用；`summary_prompt` 与 `merge_prompt`；`MERGE_INSTRUCTION`、`Previous summary`/`Newer conversation to merge` 段落 | `summary_budget`、`summary_prompt`、`merge_prompt`、`model_summary_body` |
| `src/provider.rs` | `Provider::summarize(prompt: &str)` 改为接收调用方构造的 prompt，仍无 `tools`、`Stop::End` 校验、共用 `roundtrip` | `Provider::summarize` |
| `src/repl.rs` | `/compact model` 区分首次生成、已覆盖短路径、增量合并、合并失败保留旧摘要；`summarize` 接收 prompt；`pending_usage` 记账不变 | `summarize`、`/compact model` 分支 |
| `tests/session.py` | OpenAI 回环：合并成功与合并 HTTP 500 保留旧摘要；首次路径与失败回退本地保持 | `test_compact_model_merge_*` |
| `scripts/accept_real.py` | 新增 `R10_compact_model_summary_merge` 真实合并用例（本机无 key，未实跑） | `R10_compact_model_summary_merge` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.6` → `0.3.7`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Rust 单测新增 1 项（`context::tests`）：`merge_prompt_carries_previous_summary_and_newer_pairs` 覆盖上一摘要段落、newer pair 注入、`model_summary_body` 正反例、空 previous/空 newer/过小预算返回 `None`、超长 previous 被截断且 prompt 受 2048 预算约束；既有 `summary_prompt_*` / `model_excerpt_*` / 级联选择测试保持通过。
- Python 新增 2 项（`tests/session.py`）：
  - `test_compact_model_merge_updates_summary`：三问 → `/compact model`（首次无 `Previous summary:`，含 `Earlier conversation:`、旧问 `first`）→ `fourth` → `/compact model`（合并请求含 `Previous summary:`/`Objective: initial pass`/`Newer conversation to merge:`/`- Q: second`，不含 `- Q: third`/`- Q: fourth`，无 `tools`）→ 再 `/compact model`（输出 `Model summary already covers all older pairs` 且不增加请求）→ `fifth` → `/context`；断言下一次请求首条含新摘要 `Objective: merged pass`、保留 `third`/`fourth`、不含 `second`；`excerpts=2`、`mode=compact+model`、`missing_requests=7`、日志第 5 对 `compressed=true`。
  - `test_compact_model_merge_failure_keeps_previous_summary`：合并请求 HTTP 500 后 stderr 含 `Model summary update failed`/`keeping previous model summary`；下一请求仍使用旧摘要 `Objective: initial pass` 与保留的 `second`，不再包含已被摘要的 `first`；`/context` 保持 `mode=compact+model`。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **107 单测 + 11 离线集成 = 118**，Python 各 **203**，合计 **321**；Python inventory：`edit29 hooks12 mcp9 mcp_stdio9 network40 providers16 rules9 search6 session39 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**7953/8587 = 92.62%**（`0.3.6` 为 7877/8505 = 92.62%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.7`，`rcc.exe` **10,642,944 字节（10.15 MB）**（`0.3.6` 10,614,784 字节，+28,160 / +0.27%）。
- 真实模型：本机无可用 key，`0.3.7` 未运行 `accept_real.py`（含 R9/R10）；最近真实记录仍为 `0.3.2` 的 8/8；R10 只是脚本用例，不写成已通过。

## 已知边界

- **合并只处理上次摘要之后新进入旧前缀的 pair**：`upto` 之前的历史以摘要正文为唯一载体；如果上一份摘要已经遗漏或压缩掉某细节，后续合并无法恢复它（只能靠 `/clear` 后重新开始摘要或原始日志）。
- **模型质量依赖真实模型遵循合并 prompt**：本地仅校验 `Stop::End`、非空、无 NUL、长度 ≤1024 估算 token；不解析七字段结构或核对事实；合并失败保留旧摘要，不重试/不回滚已发生的摘要调用费用。
- **无新 pair 时不做自动强制刷新**（`0.3.8` 已补显式入口）：若模型上次输出有误但覆盖范围已到 `old_count`，再次 `/compact model` 会直接提示已覆盖而不重调模型；`0.3.8` 起用显式 `/compact model refresh` 丢弃旧摘要并按当前旧前缀重新生成（失败保留旧摘要/首次失败回退本地模板），见 [49 · 模型摘要刷新与可见性](49-model-summary-refresh.md)。
- **上一摘要正文超过预算/3 时会被截断**：极端小窗口下 previous summary 先被截到 `min(1024, budget/3)`，再装入 newer pairs；若仍放不下 newer pair 则合并失败并保留旧摘要，不改用本地模板（直到下一次 `History::select` 因放不下而回退本地模板）。
- **尚未有真实长会话数据验证合并质量与收益**：R10 与所有合并逻辑仅通过回环模拟验收；真实模型摘要质量、增量合并保真度与费用需有 key 时验证。
