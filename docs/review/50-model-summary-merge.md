# 50 · 模型摘要增量合并复核（CTX-01 续）

日期：2026-12-31 · 版本：`0.3.7` · 基线：`010b3ef`（`0.3.6`） · 平台：Windows x86_64 MSVC

对应需求：[47 · 级联压缩](../47-cascade-compaction.md) 的后续、[49 · 级联压缩复核](49-cascade-compaction.md) 非阻塞观察 2（摘要输入是受限采样）与 [OPEN-ITEMS · CTX-01](../OPEN-ITEMS.md) 中“摘要只缓存一次，不做增量合并”的剩余边界。

## 改前评审

- **问题**：`0.3.6` 的 `/compact model` 每次从 `pairs[..len-2]` 重新构造有界 transcript；旧对很多时只带最新可容纳的若干对并注明省略，上一轮模型摘要中已经压缩好的更早事实会被丢掉。再次 `/compact model` 无法把已有摘要当作既有状态继续增量更新。
- **范围**：`src/context.rs`（摘要预算 helper、`summary_prompt` 复用、`merge_prompt`、从 excerpt 取摘要正文）、`src/provider.rs`（`Provider::summarize` 改为接收已构造好的 prompt，仍无 `tools`、只接受 `Stop::End`）、`src/repl.rs`（`/compact model` 区分首次生成与已有摘要合并、失败保留旧摘要、无新 pair 时不调用模型）、`tests/session.py`、`scripts/accept_real.py`、版本 `0.3.6` → `0.3.7`。
- **决策 1：已有摘要时做增量更新，不重新概括全部旧对话**。`Scope.summary` 记录 `upto` 与 `excerpt`；再次 `/compact model` 且 `old_count = pairs.len() - 2 > upto` 时，只把 `pairs[upto..old_count]` 作为“新的旧 pair”（简称 newer pairs）与上一份摘要正文一起交给模型，要求模型合并：保留仍有效的旧事实、吸收新 pair、更新被替代的内容，仍输出七字段纯文本。
- **决策 2：合并 prompt 有界**。总预算沿用 `summary_budget(window) = (capacity(window)-256).clamp(128, 4096)`，与首次一致；`Previous summary:` 保留上一份摘要正文并最多截到 `min(1024, budget/3)` 估算 token（正常情况下上一份正文已 ≤1024）；`Newer conversation to merge:` 按最新 `newer` pair 倒序装入，每对 `Q/A` 各 256 估算 token，省略时在正文前注明 `(showing the latest X of Y newer pairs; other newer pairs omitted)`；至少装得下一对才构造 prompt，否则按合并失败处理。
- **决策 3：合并失败保留旧摘要，不退回本地模式**。首次 `/compact model` 失败仍按 `0.3.6` 回退本地模板（`summary=None`、`compact=true`）；已有摘要的合并失败（HTTP/超时/无 key/空或无效输出/协议错误/prompt 放不下）则保持 `summary` 原值不变，打印 `Model summary update failed: ...; keeping previous model summary`，下一次请求继续用上一份摘要（若过期/过大再由 `History::select` 回退本地模板）。“回退上一级”在合并场景等价于保留上一份有效摘要；不会因为一次刷新失败丢失已付费的摘要。
- **决策 4：没有新“旧 pair”时不重复花模型调用**。已有摘要已覆盖 `pairs[..old_count]`（`old_count <= upto`，例如连续两次 `/compact model` 中间没有新问答）时，不请求模型，打印 `Model summary already covers all older pairs` 并保留摘要；仍输出 `/context` 状态行。
- **决策 5：摘要用量口径不变**。首次生成与增量合并的模型调用 tokens 都记入 `Scope.pending_usage`（缺失计 missing），在下一次 `ask` 并入该 Pair 的 `Usage`；无效响应但 HTTP 成功解析到 `Stop::End` 仍记录 tokens，HTTP/协议错误无 usage 记 missing；合并失败保留旧摘要。`/compact`、`/compact off`、`/clear`、`/model`、`/resume` 仍清空摘要与待记用量。
- **决策 6：`Provider::summarize` 接受 prompt 字符串**。把 prompt 构造留在 `context`（纯函数可单测），`Provider` 只负责无工具请求与 `Stop::End` 校验；首次和合并 prompt 都经同一 `roundtrip`/`Anthropic encode` 路径。这样新增 `merge_prompt` 单测不依赖 HTTP，`Provider` 的职责更窄。
- **风险 1：合并 prompt 超预算导致模型截断/失败**。决策：固定 instruction、上一摘要、省略说明与至少一对的预算都用 `estimate` 逐项扣除，最后用 `estimate(&prompt) <= budget` 复核；放不下返回 `None`，REPL 保留旧摘要并提示，不发起模型请求、不破坏旧缓存。
- **风险 2：修改 `Provider::summarize` 签名回归首次路径与双协议**。决策：首次 `/compact model` 仍在 REPL 用 `summary_prompt(&pairs, budget)` 构造同一格式的 prompt，`Provider::summarize(prompt)` 仅替换 body 的 user 内容；既有 OpenAI/Anthropic `/compact model` 测试必须保持通过，新增合并成功/失败回环用例。
- **风险 3：合并失败把旧摘要清掉或误用新输出**。决策：合并分支只在 `model_excerpt` 校验通过后才替换 `SummaryState`；失败分支不写 `summary`，只打印错误并保留旧摘要；`upto` 只在成功后推进到 `old_count`。`model_summary_body` 只剥离固定的模型摘要标题，找不到标题或正文为空时合并 prompt 返回 `None` 并走失败保留路径。
- **风险 4：无新 pair 时仍发模型请求浪费费用**。决策：`old_count <= summary.upto` 短路径直接打印已覆盖，不调用 `Provider::summarize`，无待记用量。
- **风险 5：摘要正文被伪造/损坏**。决策：`model_summary_body` 只接受以固定 `History summary (model-generated; older pairs summarized; one model call):\n` 开头且正文非空的 excerpt；`model_excerpt` 继续拒绝空/NUL 输入并将正文截到 1024 token；`Scope.summary` 仅由已验证的 `model_excerpt` 生成。
- **验收口径**：Rust 单测覆盖 `merge_prompt` 包含上一摘要与 newer pairs、排除已覆盖前缀、省略说明与预算上限、过小预算返回 `None`、`model_summary_body` 正反例；Python 回环覆盖首次摘要 → 新问答 → 第二次 `/compact model` 发送 `Previous summary:` + newer pair、不包含最近两对、下一请求使用新摘要并保留最近完整对、再次 `/compact model` 无新 pair 不发请求、合并 HTTP 500 保留旧摘要；既有 `0.3.6` 全部测试与 `accept_real.py` R9 保持；`verify.py` Debug/Release、`coverage.py`、版本/体积/指标按实际输出回填文档；feat + docs 两个英文提交并 push。

## 改后复核

- `src/context.rs`：
  - `summary_budget`（77）：`(capacity(window)-256).clamp(128, 4096)`，首次与合并共用；`model_summary_body`（84）只剥离固定模型摘要标题并要求正文非空；`bounded_transcript`（90）按最新 pair 倒序装入 `snippet(Q,256)/snippet(A,256)` 并返回省略数；`assemble_prompt`（114）固定预留 32 token 说明余量、拼接 instruction/preamble/省略说明/行文本，并用 `estimate <= budget` 复核。
  - `summary_prompt`（142）保持原格式（`SUMMARY_INSTRUCTION` + 可选 `(showing the latest X of Y older pairs; other older pairs omitted)` + 旧对行），既有 0.3.6 行为与单测不变；`merge_prompt`（152）校验 previous 非空/无 NUL、newer 非空，previous 截到 `min(1024, budget/3).max(1)`，拼成 `Previous summary:\n...\n\nNewer conversation to merge:\n` + `MERGE_INSTRUCTION` 并复用 `assemble_prompt`。
  - 单测新增 `merge_prompt_carries_previous_summary_and_newer_pairs`（589）：含上一摘要与 newer pair、`model_summary_body` 正反例、空 previous/空 newer/预算 1 返回 `None`、万字符 previous 截断后仍满足 2048 预算；既有 `summary_prompt_*`/`model_excerpt_*`/级联/Objective 测试保持通过。
- `src/provider.rs`：
  - `Provider::summarize(&self, prompt: &str)`（81）：移除内部 `summary_prompt` 与预算计算，body 直接使用传入 prompt 作为单条 user 消息；保持无 `tools`、OpenAI `stream_options.include_usage`（开关开启时）、`roundtrip(body, &[], emit)` 与 `Stop::End(text)` 校验；OpenAI/Anthropic 鉴权/编码/错误映射未改。
- `src/repl.rs`：
  - `summarize(engine, selected, prompt)`（125）改为接收 prompt 字符串，其余 Engine 懒创建、`tokio::select!` Ctrl+C 取消逻辑不变。
  - `/compact model`（338）：
    - `old_count == 0`：清 `summary`，打印 `No older pairs to summarize; using local excerpts`，不请求模型（与 0.3.6 相同）。
    - 已有摘要且 `old_count <= upto`：打印 `Model summary already covers all older pairs`，不发请求、不记用量、保留摘要。
    - 已有摘要且 `old_count > upto`：取 `newer = &current.pairs[upto..old_count]`，`merge_prompt` 构造 prompt 后调 `summarize`；成功记录 tokens 并 `model_excerpt` 校验通过才替换 `summary { upto: old_count, excerpt }`，打印 `Model summary updated: N newer pairs merged (M older pairs summarized)`；prompt 放不下/请求错误/空无效输出均打印 `Model summary update failed: ...; keeping previous model summary`，不修改 `summary`。
    - 无摘要或摘要正文解析失败：清旧摘要，`summary_prompt(&pairs, prompt_budget)` 构造首次 prompt；成功/失败消息、`summary=None` 回退本地模板、`pending_usage` 记账与 0.3.6 一致；prompt 放不下打印 `Model summary failed: prompt does not fit; using local excerpts`。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **107 单测（+1）+ 11 离线集成 = 118**，Python 各 **203（+2）**，合计 **321**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **7953/8587 = 92.62%**（`0.3.6` 为 7877/8505 = 92.62%，门限 85%）；Release `rcc 0.3.7` **10,642,944 字节（10.15 MB）**，较 `0.3.6` 10,614,784 字节 +28,160 字节（+0.27%）。
- **回环验证明细**：
  - `test_compact_model_merge_updates_summary`（`tests/session.py`）：首次 `/compact model` 请求无 `tools`、无 `Previous summary:`、含 `Earlier conversation:` 与 `- Q: first`；`fourth` 后再次 `/compact model` 的合并请求含 `Previous summary:`、`Objective: initial pass`、`Newer conversation to merge:`、`- Q: second`，不含 `- Q: third`/`- Q: fourth` 且无 `tools`；连续第三次 `/compact model` 输出 `Model summary already covers all older pairs` 且总请求数仍为 7；`fifth` 请求首条以模型摘要头开头、含 `Objective: merged pass`，保留 `third`/`fourth`、不含 `second`；`excerpts=2`、`mode=compact+model`、`missing_requests=7`；第 5 条日志 `compressed=true`。
  - `test_compact_model_merge_failure_keeps_previous_summary`：合并请求返回 HTTP 500，stderr 含 `Model summary update failed` 与 `keeping previous model summary`；下一请求仍以模型摘要头开头并含旧摘要 `Objective: initial pass` 与保留的 `second`，不含已被摘要的 `first`；`/context` 保持 `mode=compact+model`；请求总数 7。
- **验收对照**：首次生成/失败回退/无 key/Anthropic 路径与 0.3.6 测试全过；增量合并成功、无新 pair 不调用、合并失败保留旧摘要均有单测或回环断言；`accept_real.py` 新增 `R10_compact_model_summary_merge`（本机无 key 未实跑），R9 保持未实跑；版本 `0.3.7` 纯数字递增。

## 非阻塞观察

1. **合并保真上限取决于上一份摘要**：`upto` 之前的历史只保留在上一份摘要正文中，上一份摘要漏掉的细节无法通过后续合并找回；合并输入仍受 `summary_budget(window)` 与每对 `Q/A` 256 token 限制，新进入旧前缀的 pair 太多时只带最新可容纳的若干对并注明 `(showing the latest X of Y newer pairs; other newer pairs omitted)`。真实长会话的累积质量与费用需有 key 时验证。
2. **无新 pair 时不做强制刷新**：若上一份摘要已经覆盖 `old_count` 但质量不满意，再次 `/compact model` 会提示已覆盖且不调用模型；需要重做当前用户可先 `/compact`（清摘要、切本地模式）再 `/compact model`，或 `/clear` 重开会话；文档已写明，不新增额外命令。
3. **合并失败保留旧摘要而非本地模板**：这是对 `0.3.6` “失败回退上一级”的细化；如果旧摘要已经过期或加上最近完整对后放不下，下一次请求仍由 `History::select` 自动回退本地模板（单测 `oversized_model_summary_falls_back_to_local_template` 覆盖），不会硬塞过期摘要。
4. **合并输入无效但 HTTP 成功时仍记 tokens**：`Stop::End` 返回后先 `pending_usage.record(tokens)` 再校验 `model_excerpt`，空/含 NUL/超长截断结果无效时旧摘要保持不变但费用如实并入下一 Pair；HTTP 失败无 usage 计 missing；与 0.3.6 一致。
5. **Provider 方法签名变化仅限内部**：`Provider` 位于 binary crate 的 `provider` 模块，不对外暴露库 API；`ChatProvider` trait 未改，`Provider::request` 与 `roundtrip` 行为未改，既有 providers/network/session 全部通过。
6. **真实模型未重跑**：本机无可用 key；`0.3.7` 只做离线回环与单测验收，最近真实模型记录仍为 `0.3.2` 的 8/8；R9/R10 需有 key 时补跑。
7. **覆盖率与体积**：行覆盖率仍为 92.62%（分子分母同步增加 76/82 行），Release 体积 +28,160 字节（+0.27%），未逐项归因。

## 结论

**通过，可提交。** `0.3.7` 把 `/compact model` 从一次性摘要推进为可增量合并的会话内摘要状态：已有摘要只合并 `upto..old_count` 的新旧 pair，合并 prompt 有界并保留上一摘要；无新 pair 不调用模型；合并失败保留旧摘要，首次失败仍回退本地模板；`Provider::summarize` 职责收窄、OpenAI/Anthropic 共用路径未改。Rust 107 单测 + 11 离线集成与 Python 203 项测试全绿，LLVM 行覆盖 92.62%，版本 `0.3.7` 纯数字递增；`accept_real.py` 新增 R10（本机无 key 未实跑）。真实长会话保真度、强制刷新入口与体积变化列为非阻塞观察。

