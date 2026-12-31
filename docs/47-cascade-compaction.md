# 47 · 级联压缩（L12）

日期：2026-12-31 · 版本：`0.3.6` · 平台：Windows x86_64 MSVC（实测）

对应 [41 · 路线图](41-roadmap.md) 的 L12，承接 [42 · 压缩摘录保真](42-compact-user-words.md)（CTX-01 第一批）与 [44 · 压缩观察](review/44-compact-user-words.md) 观察 1。`0.3.5` 的 `/compact` 只有本地模板摘录；本批把上下文压缩收成三级级联：**旧工具输出裁剪 → 本地模板摘录 → opt-in 模型摘要**，默认仍不额外调用模型，模型摘要只在显式 `/compact model` 后使用，失败自动回退到上一级。

## 行为

### 三级级联与选择顺序

1. **级别 1：旧工具输出裁剪（保持现有）**。`context::fit` 先计算本轮 system / 技能索引 / RCC 偏好 / 工具 schema / 当前消息成本；超过 `capacity(window) = window - ceil(window/8)` 时，从最旧 `role: tool` 消息开始按缺口截短并追加 `[tool output truncated]`（`Stats.shortened` 计数）。工具表含 `Edit` 时走原红线：宁可 `Status::ContextFull` 也不截断任何 tool 输出，避免半截 Read 授权编辑。此级行为与 `0.3.5` 一致。
2. **级别 2：本地模板摘录（保持现有，含 `0.3.1` 逐字 Q）**。`History::select` 先算只保留最近完整 pair 的 fallback；需要压缩（`/compact` 或 auto overflow）且旧 pair 可压缩时，保留最近两对完整 pair，从最多 16 对更早 pair 里按 `cap ∈ {32,16,8,4}` 选覆盖最多的一版本地七字段模板；Details 的 `Q` 固定上限 `USER_WORDS=256` 估算 token（极小预算放不下才退回旧 `cap` 摘录且不宣称逐字），`A` 仍跟随 `cap`；`Completed` / `Blocked` / `Relevant Files` 如实标 `not inferred` / `not tracked locally`。
3. **级别 3：opt-in 模型摘要（新增）**。用户在 REPL 输入 `/compact model` 时，用当前 provider 对“最近两对之前的旧前缀”调用一次模型，生成结构化纯文本摘要并缓存；后续请求在 `compact` 模式且摘要能放进 `history_budget` 与剩余窗口时优先使用它，否则自动退回级别 2 本地模板，再不行退回最近完整 pair。默认 `/compact`、`/compact off`、`/context` 和自动 overflow 不会调用模型。

### `Objective` 段去留（观察 1 决策）

- **本地模板：第一条 `Q` 完整时省略 `Objective`**。本地 `Objective` 只是 `snippet(第一问, cap)`；当 `Q` 以逐字完整形式出现（`prefix(q, q_limit)` 未被截断）时它只是重复前缀，没有独立信息量，省略可省预算。现有 `test_compact_is_local_and_reversible` 的 480 token 长首问仍被截断，因此仍保留 `Objective:`，既有断言继续成立。
- **本地模板：第一条 `Q` 被截断时保留短 `Objective`**。长粘贴（>256 估算 token）或极小预算旧 `cap` 回退把 `Q` 截短时，`Objective` 重新提供短摘要，仍有价值。
- **模型摘要：保留 `Objective`**。prompt 要求模型输出 `Objective / Details / Completed / Active / Blocked / Next Move / Relevant Files` 七段纯文本，由模型生成而非本地复读，标题为 `History summary (model-generated; older pairs summarized; one model call):`，与本地模板的 `local excerpts only; incomplete; no model call` 明确区分。

### `/compact model` 命令与缓存

- 入口为显式命令 `/compact model`（无隐式触发、无额外环境变量）；`/help` 同步说明 `/compact [off|model]`。
- 命令把 `compact` 置为 `true` 并清除旧摘要缓存，然后计算 `old_count = pairs.len().saturating_sub(2)`：
  - `old_count == 0`：不请求模型，提示 `No older pairs to summarize; using local excerpts`，按本地模板模式继续。
  - 有旧 pair：调用一次 `Provider::summarize`，成功后记录 `SummaryState { upto: old_count, excerpt: model_excerpt(响应) }`；`/context` 的 `mode` 变为 `compact+model`，并打印状态行。下一次请求把摘要放在第一个保留的完整 pair 前：`<摘要>\n\nOriginal question:\n<保留的第一条问题>`，最近两对完整 pair 不被摘要代表；之后新增的 pair 仍完整加入，`upto` 不变。
  - 摘要输出必须是非空、`finish_reason=stop` 的纯文本；空/仅空白、含 NUL、工具调用、协议错误、HTTP 错误、超时、无 key、Ctrl+C 都按失败处理：打印 `Model summary failed: ...; using local excerpts`（空响应为 `empty or invalid summary`），`compact=true`、`summary=None`，回到本地模板模式，REPL 继续且不改变退出码。
- 摘要请求不携带 `tools`；OpenAI 与 Anthropic 共用抽出的 `Provider::roundtrip` 发送/鉴权/流式解析路径（Anthropic 经 `anthropic::encode`）。OpenAI 在 `RCC_INCLUDE_USAGE` 开启时保留 `stream_options.include_usage` 以捕获用量。
- 摘要请求的 token 记入 `Scope.pending_usage`，在下一次 `ask` 合并进该 pair 的 `Usage`（缺失计 `missing`），`/usage` 在合并前也会把待记用量算入。
- 清理规则：`/compact`（本地模式）、`/compact off`、`/clear`、`/model` 成功切换、`/resume` 均清掉摘要缓存与待记用量；再次 `/compact model` 重新摘要当前旧前缀。

### 摘要输入/输出边界

- `Provider::summarize` 的 prompt 由 `context::summary_prompt(pairs, budget)` 构造；`budget = (capacity(window) - 256).clamp(128, 4096)`（`SUMMARY_INPUT_TOKENS=4096`）。
- 只取旧前缀 `pairs[..len-2]`，从最新旧对倒序装入；每对 `Q`/`A` 各截到 `SUMMARY_PAIR_TOKENS=256` 估算 token；装不下更多旧对时在正文前注明 `(showing the latest X of Y older pairs; other older pairs omitted)`；固定 instruction 之外至少能装一对才构造 prompt，否则返回 `None` 并按摘要失败回退。
- 固定 instruction 要求模型不编造事实/决策，保留用户目标、约束、已完成工作、当前状态、阻塞、下一步与相关文件，按七个固定标签输出纯文本且不要 markdown 围栏。
- 返回文本 `trim` 后做空/含 NUL 校验，再用 `snippet(..., SUMMARY_OUTPUT_TOKENS=1024)` 截断并加模型摘要标题；`model_excerpt` 返回 `Option<String>`。
- 摘要选择在 `History::select` 内：`compact && summary.upto > 0 && summary.upto + 2 <= pairs.len()` 且 `摘要成本 + 保留的近期完整对成本 + 分隔符 <= limit` 时使用摘要（`start=upto`、`excerpt=摘要`、`count=upto`）；否则继续执行级别 2 本地模板选择；摘要输出过长/过期不会被硬塞。

## 为什么不是别的做法

- **不做隐式自动模型摘要**：保留无数 key 时 `/context`、`/compact`、`/compact off` 零网络请求；符合 [21](21-harness-5-rounds.md) 的“必须 opt-in：明确命令 + 明确费用/失败回退”。显式 `opt-in` 后只要摘要能放进预算就优先使用摘要，避免短历史下 `/compact model` 花了 token 却因本地 fallback 更便宜而看起来无效；放不下再退回级别 2。
- **不做摘要增量合并**：`0.3.6` 只缓存一次模型摘要；新增 pair 完整保留，摘要过期或放不下时自动回退本地模板，降低状态复杂度。后续有真实长会话再评估增量合并。
- **不把本地 `Objective` 改成“指向 Details”**：省略比保留一个指向性占位更省预算；短 `Q` 完整时本来就没有额外信息；长 `Q` 截断时保留短摘要兼顾可读性。
- **不把摘要结果写回 JSONL**：只缓存于当前 REPL `Scope`；`/history`、原日志和 `--resume` 后的会话原文不变，恢复后不影响磁盘数据。
- **不为摘要另建 HTTP 栈**：复用 `Provider::roundtrip`，保持 OpenAI/Anthropic 的鉴权、禁止重定向、无代理、超时、4 MiB 流上限等既有边界与测试。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/context.rs` | 模型摘要 prompt 与输出边界、`SummaryRef`、`History.summary` 字段、`History::select` 摘要级与本地模板回退、`Objective` 去留 | `SUMMARY_INPUT_TOKENS`、`summary_prompt`、`model_excerpt`、`render_compact_with_q`、`History::select` |
| `src/provider.rs` | 抽取统一 `roundtrip`（鉴权/Anthropic encode/状态码/SSE 解析/取消后用量返回）；新增无工具的 `Provider::summarize` | `Provider::roundtrip`、`Provider::summarize` |
| `src/repl.rs` | `/compact model` 命令、`SummaryState`/`Scope` 缓存、`pending_usage`、`summarize`（支持 Ctrl+C 取消）、`show_context` 与 `mode=compact+model`、帮助文案 | `Scope`、`show_context`、`summarize`、`/compact model` 分支 |
| `src/context.rs` / `src/provider.rs` / `src/repl.rs` 单测 | 摘要 prompt 边界/省略说明/输出校验、摘要选择与过大回退、`Objective` 去留、级别 1 裁剪 | `#[cfg(test)] mod tests` |
| `tests/session.py` | OpenAI 回环：`/compact model` 成功（摘要请求无 tools、下一请求用摘要、旧 pair 被替换、`/context` mode、用量待记）、HTTP 500 回退本地、无 key 不崩溃 | `Session.test_compact_model_*` |
| `tests/providers.py` | Anthropic 回环 `/compact model` 摘要（`/v1/messages`、无 tools、鉴权头、摘要进入下一请求） | `Providers.test_anthropic_compact_model_summary` |
| `scripts/accept_real.py` | 新增 `R9_compact_model_summary` 真实摘要用例（本机无 key，未实跑） | `R9_compact_model_summary` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.5` → `0.3.6`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Rust 单测新增 7 项（`context::tests`）：`summary_prompt_is_bounded_and_skips_latest_two_pairs`、`summary_prompt_notes_omitted_older_pairs`、`model_excerpt_rejects_empty_and_bounds_long_output`、`model_summary_is_used_only_when_compact_and_it_fits`、`oversized_model_summary_falls_back_to_local_template`、`local_objective_stays_only_for_a_truncated_question`、`cascade_level1_prunes_tool_output_before_history_selection`；`compact_keeps_user_words_whole` 更新为断言完整 `Q` 时不再重复 `Objective`。
- Python 新增 3 项：`tests/session.py::test_compact_model_summary_opt_in_and_usage`（OpenAI 成功路径、摘要请求无 `tools`、`mode=compact+model`、摘要进入下一请求且旧 pair 被替换、`missing_requests=5` 含待记摘要用量）、`test_compact_model_failure_falls_back_to_local_excerpts`（HTTP 500 回退本地模板并持续对话）、`tests/providers.py::test_anthropic_compact_model_summary`（Anthropic 成功路径与鉴权）；`test_context_no_model` 增加无 key `/compact model` 零请求断言。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **106 单测 + 11 离线集成 = 117**，Python 各 **201**，合计 **318**；Python inventory：`edit29 hooks12 mcp9 mcp_stdio9 network40 providers16 rules9 search6 session37 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**7877/8505 = 92.62%**（`0.3.5` 为 7606/8226 = 92.46%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.6`，`rcc.exe` **10,614,784 字节（10.12 MB）**（`0.3.5` 10,632,192 字节，-17,408 / -0.16%）。
- 真实模型：本机无可用 key，`0.3.6` 未运行 `accept_real.py`（含新增 R9）；最近真实记录仍为 `0.3.2` 的 8/8。R9 只是脚本用例，不写成已通过。

## 已知边界

- **模型摘要只覆盖最近两对之前的旧前缀**；prompt 输入受 4096 token 预算约束，旧对很多时只带最近能装下的若干旧对并显式注明省略数量，不保证逐条覆盖所有旧对。
- **摘要只缓存一次，不做自动重生成**（`0.3.7` 起已由 [48 · 模型摘要增量合并](48-model-summary-merge.md) 补齐增量合并，`0.3.8` 起可由 [49 · 模型摘要刷新与可见性](49-model-summary-refresh.md) 的显式 `/compact model refresh` 重做）：`0.3.6` 中摘要过期/过大时回退本地模板（级别 2），不自动重新请求模型；`0.3.7` 改为再次 `/compact model` 时对新增旧 pair 做增量合并，失败保留旧摘要；`0.3.8` 增加显式刷新与 `/context` 的 `summary_pairs/summary_tokens/summary_used`，默认路径仍不自动调模型。
- **摘要质量依赖模型遵循七字段 prompt**；客户端只做非空/大小/停止原因校验，不校验字段完整性或事实正确性；失败回退本地模板，原日志始终保留。
- **摘要请求失败但已产生部分/无效响应时**：若 HTTP 成功且解析到 `Stop::End`，tokens 会记入待记用量；HTTP/协议错误无返回用量则只计 `missing`，不伪造数字。
- **`/compact model` 是 REPL 命令**，不改变非交互 `-p` 或子代理路径；`--resume` 后首次需重新 `/compact model`。
- **模型摘要没有真实 key 实测**；OpenAI/Anthropic 仅回环模拟验证，真实供应商的摘要质量、费用与限流表现待有 key 时用 `R9` 验证。
- **`context::fit` 级别 1 的既有取舍未改**：当前工具输出优先于历史占满窗口时，旧历史会被 fallback 到更少完整 pair；本批保持该行为以遵守“关闭模型摘要时行为与现在一致”。
