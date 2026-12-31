# 49 · 级联压缩复核（L12）

日期：2026-12-31 · 版本：`0.3.6` · 基线：`47cc6f7`（`0.3.5`） · 平台：Windows x86_64 MSVC

对应需求：[41 · 路线图](../41-roadmap.md) L12、[47 · 级联压缩](../47-cascade-compaction.md)、[42 · 压缩摘录保真](../42-compact-user-words.md)、[44 · 压缩观察](44-compact-user-words.md) 观察 1、[21 · harness 五轮](../21-harness-5-rounds.md) 第 3 轮。

## 改前评审

- **范围**：`src/context.rs`（级联选择、`Objective` 去留、模型摘要 prompt/输出边界）、`src/provider.rs`（抽取公共流式往返，新增摘要请求）、`src/repl.rs`（`/compact model`、`Scope` 缓存与待记用量、`show_context`、帮助文案）、`tests/session.py`、`tests/providers.py`、`scripts/accept_real.py`、测试与文档、版本 `0.3.5` → `0.3.6`。不改默认 `/compact` 模式（仅按决策 5 去重本地 `Objective`）、工具 schema、协议、权限规则和会话落盘格式。
- **目标拆解**：
  1. 每级单独可测：旧工具输出裁剪（现有 `fit` 第一段）→ 本地模板摘录（现有 `render_compact`）→ opt-in 模型摘要（新增，默认关闭）。
  2. 关闭模型摘要时行为与 `0.3.5` 一致（除观察 1 拍板的本地模板 `Objective` 去重，见下）。
  3. 模型摘要失败回退到上一级（本地模板摘录；本地模板也放不下则最近完整 pair 回退），不改变退出码，交互继续。
  4. `scripts/accept_real.py` 增加一例真实摘要用例（本机无 key，不宣称实跑）。
- **决策 1：opt-in 入口用显式命令 `/compact model`，不做隐式触发**。默认 `/compact` 仍只是本地模板、不额外调用模型；只有用户输入 `/compact model` 才发生一次模型请求。理由：符合 [21](../21-harness-5-rounds.md) “必须 opt-in：明确命令 + 明确费用/失败回退，不能悄悄来”，也保证无 API key 的 `/context`、`/compact`、`/compact off` 路径仍零网络请求。
- **决策 2：摘要缓存到 REPL 的 `Scope`，覆盖 `pairs[..len-2]`**。命令成功时记录 `upto = pairs.len() - 2`（保留最后两对完整 pair 不被摘要代表）与渲染后的摘要文本；后续新增 pair 仍完整加入，不自动重摘。若摘要 + 新完整对放不下，当前请求自动按级联退回本地模板（再从本地模板回退最近完整对），不强制使用过期摘要。`/compact`、`/compact off`、`/clear`、`/model`、`/resume` 清掉摘要缓存；再次 `/compact model` 重新摘要当前旧前缀。
- **决策 3：模型摘要输入/输出有界且不发明事实**。prompt 由 `context::summary_prompt(pairs, budget)` 构造：预算为 `capacity(window).saturating_sub(256).clamp(128, 4096)`（`SUMMARY_INPUT_TOKENS=4096`），按最新旧对倒序装入，每条 `Q`/`A` 各截到 256 估算 token，至少装入一对才发起；装不下更多旧对时在正文前注明 `(showing the latest X of Y older pairs; other older pairs omitted)`。指令要求按 `Objective / Details / Completed / Active / Blocked / Next Move / Relevant Files` 输出纯文本摘要并禁止编造。输出必须是 `finish_reason=stop` 的纯文本，空文本/含 NUL/工具调用按失败处理；截到 `SUMMARY_OUTPUT_TOKENS = 1024`，加 `History summary (model-generated; older pairs summarized; one model call):` 头，避免与本地模板的 `local excerpts only; no model call` 混淆。摘要请求不带 `tools`，OpenAI/Anthropic 共用同一条流式往返路径，遵守现有鉴权/重定向/大小/超时边界。
- **决策 4：显式 opt-in 的模型摘要在预算内优先，放不下退回上一级**。`History::select` 先算“最近完整对”fallback；`compact` 且摘要存在、`upto > 0`、`upto + 2 <= pairs.len()`、摘要 + 保留的近期完整对成本不超 `limit` 时用摘要（`start=upto`）；否则执行原有本地模板选择；本地模板也失败则 fallback 最近完整对。初稿曾要求“覆盖更多或成本低于 fallback”才使用摘要，实现时放宽为“预算内且覆盖范围满足即用”：`/compact model` 已显式消耗一次模型调用，短历史下摘要可能比原文多十几 token 但仍在预算内，若因成本比较被忽略会让命令看起来无效；仅当摘要过期/过大放不下时才回退本地模板。
- **决策 5：`Objective` 去留——本地模板在第一条 `Q` 完整时省略，`Q` 被截断时保留短 `Objective`**。观察 1 指出 `Objective` 与第一个 `Q` 重复；本地摘录中 `Q`（`USER_WORDS=256`）完整时它没有独立信息量，省略可省预算；长粘贴导致 `Q` 被截断时，保留 `snippet(q, cap)` 的短 `Objective` 仍有摘要价值。模型摘要的 `Objective` 由模型生成、不是本地复读，prompt 仍要求输出。同步更新 `compact_keeps_user_words_whole` 单测并新增长问保留 `Objective` 单测。
- **决策 6：摘要用量进入下一次 Pair 的 `Usage`**。`Scope.pending_usage` 暂存摘要请求上报的 token（缺失则计 missing），在下一次 `ask` 合并进该 pair 的 `Usage` 并由 `/usage` 汇总；失败/取消不伪造用量。待记用量在 `/clear`、`/model`、`/resume` 重置时丢弃。
- **风险 1：模型摘要请求失败/超时/无 key 导致 `/compact model` 退出或崩溃**。决策：`Engine::new` 失败和 `Provider::summarize` 失败均被捕获；打印 `Model summary failed: ...; using local excerpts`，把 `compact=true`、`summary=None` 置为本地模板模式，继续 REPL；Ctrl+C 通过 `tokio::select!` 取消并同样回退。
- **风险 2：摘要响应为工具调用、空文本、finish=length 或协议错误**。决策：`Provider::summarize` 只接受 `Stop::End(text)`；空/仅空白由 `context::model_excerpt` 判失败；超长截断；失败回退本地模板。摘要请求不带 `tools`，正常模型无工具可调。
- **风险 3：摘要过期或覆盖范围与新 pair 错位**。决策：`SummaryRef { text, upto }` 显式记录覆盖前缀；`upto == 0`、`upto + 2 > pairs.len()` 或放不下时忽略摘要并走本地模板；`/compact`（本地）清除摘要；新增 pair 不改写 `upto`。
- **风险 4：抽取公共 HTTP 往返改变现有 OpenAI/Anthropic 流式行为**。决策：把 `Provider::request` 的发送/鉴权/Anthropic encode/状态码检查/SSE 解析原样抽出为私有 `roundtrip`，`request` 只保留 body 构造、fit、usage 记账和诊断；保持 `Stream`/`Decoder` 与错误映射不变，用现有全部 providers/network/session 测试回归。
- **风险 5：摘要输入超过上下文窗口或成本无界**。决策：`summary_prompt` 总预算取 `capacity(window).saturating_sub(256).min(4096).max(128)`，并在构造后用 `estimate` 再校验；单对 `Q/A` 各 256，输出 1024；`/context` 预览按同一预算估算摘要成本。
- **风险 6：`History` 新增字段破坏现有字面量与测试**。决策：新增 `summary: Option<SummaryRef<'a>>` 均实现 `Default`；更新 `context.rs` / `repl.rs` 的结构字面量并保留 `History::default()` 行为（`summary=None`）；单测参数化验证关闭摘要时选择结果与原逻辑一致。
- **风险 7：`/context` 输出格式影响既有断言**。决策：默认（无摘要）仍为 `mode=auto|compact`；仅摘要生效时显示 `mode=compact+model`，其余字段名/顺序不变；`/compact model` 成功和失败都打印同一状态行便于核对。
- **风险 8：真实摘要用例无法在本机验证**。决策：`accept_real.py` 新增 R9（opt-in 摘要、请求成功且结果被使用、摘要失败回退本地）；本机无 key，只能在文档明确标注“已加入未实跑”，不把未跑写成通过。
- **验收口径**：Rust 单测覆盖摘要 prompt 边界、输出校验、摘要选择胜出/过期/过大回退、`Objective` 去留、旧工具输出裁剪后不触发摘录；Python 回环覆盖 `/compact model` 成功（请求无 tools、摘要头进入下一请求、旧 pair 被替换、`/context` mode）、模型 HTTP 失败回退本地、无 key 不崩溃；默认 `/compact`、overflow、小预算、恢复等既有测试不变；`verify.py` Debug/Release、`coverage.py`、版本/体积/指标按实际输出回填文档；两个英文提交（feat + docs）并 push。

## 改后复核

- `src/context.rs`：
  - `SUMMARY_INPUT_TOKENS = 4096`（69）、`SUMMARY_OUTPUT_TOKENS = 1024`、`SUMMARY_PAIR_TOKENS = 256`、模型摘要头与七段固定 instruction。
  - `summary_prompt`（79）：只取 `pairs[..len-2]`；预算先扣 instruction 与 32 token 省略说明余量，再按最新旧对倒序装入，每对 `Q/A` 各用 `snippet(..., 256)`；装不下更多旧对时在正文前插入 `(showing the latest X of Y older pairs; other older pairs omitted)`；最后用 `estimate(&prompt) <= budget` 复核，至少一对否则 `None`。
  - `model_excerpt`（120）：`trim` 后拒绝空/含 NUL，截到 1024 估算 token 并加 `History summary (model-generated; older pairs summarized; one model call):\n` 头。
  - `render_compact_with_q`（135）：仅当 `prefix(&first.question, q_limit).len() < first.question.len()` 时输出 `Objective: ...`，完整 Q 时省略；其余模板字段、`USER_WORDS=256` 逐字 Q、旧 `cap` 回退不变。
  - `SummaryRef { text, upto }` 与 `History.summary: Option<SummaryRef>`（184、190）；`History::select`（205）先算 fallback，再在 `compact` 且 `summary.upto > 0 && summary.upto + 2 <= pairs.len()` 时计算 `recent + separator + estimate(summary.text) <= limit`，满足则以 `start=summary.upto`、`excerpt=summary.text`、`count=summary.upto` 返回；否则继续原本地模板选择与 fallback。
  - 单测更新 `compact_keeps_user_words_whole`（完整 Q 不再重复 `Objective`）；新增 7 项：`local_objective_stays_only_for_a_truncated_question`（511）、`summary_prompt_is_bounded_and_skips_latest_two_pairs`、`summary_prompt_notes_omitted_older_pairs`（536）、`model_excerpt_rejects_empty_and_bounds_long_output`、`model_summary_is_used_only_when_compact_and_it_fits`（556）、`oversized_model_summary_falls_back_to_local_template`（586）、`cascade_level1_prunes_tool_output_before_history_selection`（604）。
- `src/provider.rs`：
  - 私有 `roundtrip(body, history, emit)`（45）：统一 POST、OpenAI Bearer / Anthropic `x-api-key` + `anthropic-version`、Anthropic `encode`、禁止重定向后的成功判定、`Stream`/`Decoder` 解析，返回 `(Turn, Option<u64>)`；`request` 改为调用它并按返回 tokens 记 `Usage::record`，原有消息构造、`context::fit`、诊断与 `usage.last = stats` 顺序不变。
  - `Provider::summarize`（80）：预算 `(capacity(window)-256).clamp(128, 4096)` 调 `summary_prompt`，body 仅一条 user 消息、`stream=true`、无 `tools`；OpenAI 且 `RCC_INCLUDE_USAGE` 开启时带 `stream_options.include_usage`；调用 `roundtrip(body, &[], emit)`；只接受 `Stop::End(text)` 返回原文与 tokens，其余 `Status::ProtocolError`。
- `src/repl.rs`：
  - `SummaryState { upto, excerpt }`（70）、`Scope { compact, summary, pending_usage, options }`（76）；`show_context`（83）复用 `/context` 输出格式，默认 `mode=auto|compact`，摘要缓存存在时 `mode=compact+model`；`summarize`（125）在 `Option<Engine>` 缺失时尝试 `Engine::new`，失败映射为用户可见错误字符串，`runtime.block_on` 内 `tokio::select!` 同时等待 `ctrl_c` 与 `provider.summarize(pairs)`。
  - `/compact model` 分支（338）：置 `compact=true`、清空旧摘要；`old_count = pairs.len().saturating_sub(2)` 为 0 时警告并直接本地模式；否则调用一次摘要，成功时 `pending_usage.record(tokens)` 且 `model_excerpt` 有效才缓存摘要并打印 `Model summary ready: N older pairs summarized`；空/无效或请求失败打印 `Model summary failed: ...; using local excerpts` 并保持本地 compact；随后调用 `show_context`。
  - `Scope` 在 `/compact`、`/compact off`、`/clear`、`/model` 成功切换、`/resume` 重置；下一问 `std::mem::take(&mut scope.pending_usage)` 作为 `Usage` 传入 `ask`，并构造带 `SummaryRef` 的 `History`；`/usage` 把尚未合并的 `pending_usage.tokens/missing` 计入输出；`/help` 更新为 `/compact [off|model]`。
- **兼容与边界验证**：
  - 默认 `/compact`、overflow、`--history-budget 11` 小预算回退、长历史 `--resume`、`/context` 无 key 零请求与既有 `test_compact_is_local_and_reversible` / `test_compact_small_budget_fallback` / `test_overflow_extracts_old_history` 全部保持通过；本地模板仅按决策 5 去掉完整 Q 时重复的 `Objective`，Python 断言同步验证。
  - `tests/session.py` 新增 2 项：成功路径验证摘要请求 `messages` 仅 1 条、无 `tools`、包含旧对与 `Earlier conversation:`、不包含最近两对；下一请求首条内容以 `History summary (model-generated; older pairs summarized; one model call):` 开头、含摘要与保留 pair、不再含已被摘要的旧问；`/context` 显示 `mode=compact+model`/`excerpts=1`；`missing_requests=5` 证明摘要用量待记并并入下一 pair。失败路径验证 HTTP 500 后 stderr 提示 `Model summary failed` / `using local excerpts`，下一请求回到 `History summary (local excerpts only` 且含原问与长答案被截断。
  - `tests/providers.py` 新增 `test_anthropic_compact_model_summary`：验证摘要请求走 `/v1/messages`、无 `tools`、`x-api-key` 与 `anthropic-version` 头、摘要进入下一请求首条 user 内容。
- `scripts/accept_real.py` 新增 `R9_compact_model_summary`：真实模型下输入三问后 `/compact model`，断言 `Model summary ready: 1 older pairs summarized` 与 `mode=compact+model`。本机无 key，`accept_real.py` 未执行；不把 R9 记作已通过。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **106 单测（+7）+ 11 离线集成 = 117**，Python 各 **201（+3）**，合计 **318**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **7877/8505 = 92.62%**（`0.3.5` 为 7606/8226 = 92.46%，门限 85%）；Release `rcc 0.3.6` **10,614,784 字节（10.12 MB）**，较 `0.3.5` 10,632,192 字节减少 17,408 字节（-0.16%）。
- **验收对照**：级别 1/2/3 各有独立单测（`cascade_level1_*`、既有 `selector_*`/`compact_*`、`model_summary_*` 与 Python `/compact model` 成功用例）；模型摘要在无 key、HTTP 500、空/无效输出、协议错误/工具调用分支均回退本地模板并继续交互；默认 `/compact` / `model` 关闭时除 `Objective` 去重外行为不变；`accept_real.py` 已加入真实摘要用例（未实跑）。

## 非阻塞观察

1. **摘要只缓存一次，不做增量合并**：`upto = pairs.len() - 2` 固定；后续新增 pair 完整保留，摘要与近期完整对放不下时回退本地模板。长会话多轮后用户需再次 `/compact model` 刷新；增量合并留待有真实长会话数据再评估。
2. **摘要输入是受限采样而非全量旧历史**：prompt 预算 4096 且每对 Q/A 各 ≤256，旧对过多时只带最新可容纳的若干对并在 prompt 正文前显式注明省略数量；模型摘要仍代表整个旧前缀（`upto`），因此极老细节可能丢失，与本地模板最多摘录 16 对同属有界窗口边界。
3. **摘要质量依赖真实模型遵循 prompt**：本地只校验 `Stop::End`、非空、无 NUL、长度 ≤1024 估算 token，不解析七字段结构或事实正确性；字段缺失/歪曲需靠真实模型验收（R9）和人工观察，失败时回退本地模板。
4. **摘要请求错误路径的用量口径**：HTTP/协议/流错误拿不到 usage 时按一次 missing 处理（HTTP 失败不记 tokens）；HTTP 成功且 `Stop::End` 但文本无效时 tokens 仍记入待记用量并回退本地模板，避免隐藏已发生的调用成本；已在 [47](../47-cascade-compaction.md) 写明。
5. **`fit` 级别 1 的既有优先级未改**：本轮工具输出与历史争抢预算时仍优先保留当前工具输出（必要时截短），旧历史回退到更少完整 pair；这是 `0.3.5` 已有行为，`cascade_level1_prunes_tool_output_before_history_selection` 只钉住“工具输出裁剪后不触发历史摘录”，未改变 fit 的优先级策略。
6. **Release 体积反而减少**：10,632,192 → 10,614,784 字节（-17,408，-0.16%），新增代码量与优化/对齐变化未逐项归因，只记录实际产物大小，不据此下“更小代码”结论。
7. **真实模型未重跑**：本机无可用 key；`0.3.6` 只做离线回环与单测验收，最近真实模型记录仍为 `0.3.2` 的 8/8；新增 `R9_compact_model_summary` 需有 key 时补跑。
8. **`/compact model` 用量展示**：摘要 tokens 先暂存在 `Scope.pending_usage`，下一次 `ask` 才进入 Pair 的 `Usage`；期间 `/usage` 会额外算入待记值，但 `last_request_estimate` / `/context` 仍只反映已保存 Pair 的 `usage.last`，与原设计一致。

## 结论

**通过，可提交。** 三级级联边界清晰：级别 1 旧工具输出裁剪与级别 2 本地模板保持既有行为（仅按观察 1 在完整 Q 时省略重复 `Objective`），级别 3 为显式 `/compact model` 的一次无工具模型摘要，带输入/输出边界、REPL 缓存、用量待记、Ctrl+C 取消与失败回退本地模板；默认路径不额外调用模型。Rust 106 单测 + 11 离线集成与 Python 201 项测试全绿，LLVM 行覆盖 92.62%，版本 `0.3.6` 纯数字递增；`accept_real.py` 已加 R9（本机无 key 未实跑）。真实模型摘要质量、增量合并、摘要输入采样与级别 1 既有优先级列为非阻塞观察。

