# 51 · 模型摘要刷新与覆盖可见性复核（CTX-01 续）

日期：2026-12-31 · 版本：`0.3.8` · 基线：`cfae0e3`（`0.3.7`） · 平台：Windows x86_64 MSVC

对应需求：[48 · 模型摘要增量合并](../48-model-summary-merge.md) 的后续、[50 · 模型摘要增量合并复核](50-model-summary-merge.md) 非阻塞观察 2（无新 pair 时不做强制刷新）与 CTX-01 剩余边界“无新 pair 时强制刷新入口 / 摘要覆盖可见性”。

## 改前评审

- **问题**：
  1. `0.3.7` 的 `/compact model` 在已有摘要覆盖全部旧前缀时直接提示 `Model summary already covers all older pairs`，如果用户对上一份摘要质量不满意且没有新问答，只能先 `/compact` 清掉再 `/compact model`，缺少显式的强制刷新入口。
  2. `/context` 的 `mode=compact+model` 只说明摘要缓存存在，不展示摘要覆盖到第几个旧 pair、估算 token 数，也不说明当前预览是否真的选中了模型摘要（摘要可能因预算放不下而退到本地模板）；排障与验收只能看请求正文。
- **范围**：`src/context.rs`（`Stats.summary`、`Selection.model`、`History::select`/`preview`/`fit` 标记模型摘要是否实际选中）、`src/repl.rs`（`/compact model refresh` 分支、`show_context` 追加摘要覆盖字段、帮助文案）、`tests/session.py`、`scripts/accept_real.py`、版本 `0.3.7` → `0.3.8`、文档。
- **决策 1：强制刷新入口用显式 `/compact model refresh`**。与 `/compact model` 区分：`/compact model` 保持“无新 pair 不重复调用”的省费用行为；`/compact model refresh` 显式要求忽略旧缓存，用 `summary_prompt(&pairs, summary_budget(window))` 从当前旧前缀重新生成一次摘要（输出/输入边界、无工具、`Stop::End` 校验与首次相同）。
- **决策 2：刷新仍按 opt-in 计费且失败保留旧摘要**。`refresh` 成功替换摘要并打印 `Model summary refreshed: N older pairs summarized`，`upto=old_count`；tokens 记入 `pending_usage`（口径与首次/合并一致）。刷新失败（HTTP/超时/无 key/空或无效输出/协议错误/Ctrl+C/prompt 放不下）时，若旧摘要存在则保留旧摘要并打印 `Model summary refresh failed: ...; keeping previous model summary`；旧摘要不存在时退回 `summary=None` + 本地模板并打印 `Model summary failed: ...; using local excerpts`。`old_count == 0` 时不调用模型，打印 `No older pairs to summarize; using local excerpts`。
- **决策 3：刷新与普通 `model` 不混淆状态机**。
  - `/compact model`：维持 0.3.7 四种路径（首次生成 / 已覆盖不调用 / 增量合并 / 合并失败保留旧摘要）。
  - `/compact model refresh`：解析到显式刷新分支，先记录 `previous` 是否存在，再走 fresh prompt；成功后覆盖摘要；失败保留 previous（若有）。
  - 其他未知子命令（如 `/compact model foo`）继续落到未知命令提示，不当作刷新。
- **决策 4：`/context` 增加摘要可观测字段且默认输出不变**。`History::select` 的 `Selection` 增加 `model: bool`（模型摘要分支为 true，其余 false）；`Stats` 增加 `summary: bool`（`preview`/`fit` 从 `Selection.model` 填入）；`show_context` 仅在 `Scope.summary` 存在时追加 `summary_pairs={upto} summary_tokens={estimate(excerpt)} summary_used={preview.summary}`，无摘要时输出与 0.3.7 完全一致。这样 `mode=compact+model` 但 `summary_used=false` 可明确显示摘要缓存存在但本次因预算/过期未选中。
- **决策 5：不改变摘要选择逻辑与默认路径**。`History::select` 的预算/优先级/回退规则、`/compact`/`/compact off`/`/clear`/`/model`/`/resume` 清理规则、`pending_usage` 记账、OpenAI/Anthropic 传输路径都保持 0.3.7 语义；新增仅是可观测标记与显式刷新入口。
- **风险 1：`Stats` 新增字段破坏既有结构字面量/测试**。决策：`Stats` 继续 `Default + Copy`，`summary` 默认 false；更新所有结构字面量（`session.rs` 测试用 `..Default::default()` 或补字段），`cargo test`/clippy 全量回归。
- **风险 2：refresh 误覆盖旧摘要或失败清掉旧摘要**。决策：先保存 `previous` 状态；只在 `model_excerpt` 校验通过后才替换 `summary`；失败分支不写 `summary`；`upto` 只在成功推进。测试覆盖刷新成功替换与刷新 HTTP 500 保留旧摘要。
- **风险 3：`/context` 输出字段顺序/默认行为回归**。决策：无摘要时输出字符串逐字不变；有摘要时追加新字段，既有 `mode=compact+model`、`excerpts` 等断言保持；测试验证摘要成功路径 `summary_pairs=N summary_used=true` 且默认 `/context` 不含 `summary_` 字段。
- **风险 4：refresh prompt 预算/协议回归**。决策：沿用 `summary_prompt` 与 `summary_budget`，不新增 prompt 构造分支；`Provider::summarize(prompt)` 不变；新增 Python 回环验证 refresh 请求含 `Earlier conversation:`、无 `Previous summary:`、无 `tools`，下一请求使用刷新后的摘要文本。
- **验收口径**：Rust 单测覆盖 `Selection.model` / `Stats.summary`（摘要生效 true、auto/无摘要/过大回退 false），既有全部测试保持；Python 回环覆盖 `refresh` 成功替换旧摘要、`refresh` HTTP 500 保留旧摘要、`/context` 摘要覆盖字段与默认字段不变、无旧 pair 的 refresh 不调模型；`accept_real.py` 新增 `R11_compact_model_summary_refresh`（本机无 key 未实跑）；`verify.py` Debug/Release、`coverage.py`、版本/体积/指标按实际输出回填；feat + docs 两个英文提交并 push。

## 改后复核

- `src/context.rs`：
  - `Stats`（220）新增 `pub summary: bool`（`Default=false`）；`Selection`（242）新增 `model: bool`；模型摘要分支（293 附近）填 `model: true`，fallback/本地模板分支填 `model: false`；`preview`（356）与 `fit` 把 `selection.model` 写入 `Stats.summary`。
  - 既有单测 `model_summary_is_used_only_when_compact_and_it_fits` 增加 `s.model` 与 `history.preview(8192).summary` 为 true、auto 模式为 false；`oversized_model_summary_falls_back_to_local_template` 增加 `!selected.model`；其余选择/预算/轮换逻辑未改。
- `src/repl.rs`：
  - `show_context`（118 附近）在 `Scope.summary` 存在时追加 `summary_pairs={upto} summary_tokens={estimate(excerpt)} summary_used={preview.summary}` 字段；无摘要时 `summary_fields` 为空串，默认 `/context` 输出与 0.3.7 逐字一致。
  - `fresh_summary`（163）抽出首次/刷新共用的摘要调用：`old_count = pairs.len()-2`，`summary_prompt(pairs, budget)` 失败映射为 `prompt does not fit`，成功返回 `(text, tokens, old_count)`；`summarize`/`Provider::summarize(prompt)`/无 `tools`/`Stop::End` 校验不变。
  - `/compact model` 首次分支改为调用 `fresh_summary`，行为与 0.3.7 一致；`/compact model refresh`（447）成功覆盖摘要并打印 `Model summary refreshed: N older pairs summarized`、记录 tokens；`old_count==0` 清摘要打印 `No older pairs to summarize; using local excerpts`；失败时 `had_previous` 为 true 保留旧摘要并打印 `Model summary refresh failed: ...; keeping previous model summary`，否则清摘要并打印 `Model summary failed: ...; using local excerpts`；`/compact model` 已覆盖/合并/合并失败分支未改。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **107 单测 + 11 离线集成 = 118**，Python 各 **205（+2）**，合计 **323**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **8007/8648 = 92.59%**（`0.3.7` 为 7953/8587 = 92.62%，门限 85%）；Release `rcc 0.3.8` **10,628,096 字节（10.14 MB）**，较 `0.3.7` 10,642,944 字节 -14,848 字节（-0.14%）。
- **回环验证明细**：
  - `test_compact_model_refresh_regenerates_summary`（`tests/session.py`）：三问 → `/compact model`（首次摘要 `Objective: initial pass`，请求含 `Earlier conversation:`）→ `/compact model refresh`（请求无 `tools`、含 `Earlier conversation:` 与 `- Q: first`、不含 `Previous summary:`）→ `fourth` → `/context`；输出含 `Model summary ready: 1 older pairs summarized`、`Model summary refreshed: 1 older pairs summarized`、`mode=compact+model`、`summary_pairs=1`、`summary_used=true`；下一请求首条含刷新摘要 `Objective: refreshed pass`、保留 `second`/`third`、不含 `first`；请求总数 6。
  - `test_compact_model_refresh_failure_keeps_previous_summary`：刷新请求 HTTP 500，stderr 含 `Model summary refresh failed` 与 `keeping previous model summary`；下一请求仍使用 `Objective: initial pass` 与 `second`、不含 `first`；`/context` 保持 `mode=compact+model`、`summary_pairs=1`、`summary_used=true`；请求总数 6。
  - `test_context_no_model` 追加 `/compact model refresh`：无 key、无旧 pair 时零请求且输出不含 `summary_pairs=`/`summary_used=`；既有合并测试追加 `summary_pairs=2`、`summary_used=true`、`summary_tokens=` 断言。
- **验收对照**：强制刷新入口 `/compact model refresh` 显式、无新 pair 的 `/compact model` 仍不调用模型；刷新成功替换旧摘要、失败保留旧摘要/首次失败回退本地模板；`/context` 摘要字段仅在摘要存在时出现，默认输出不变；`accept_real.py` 新增 R11（本机无 key 未实跑），R9/R10 保持未实跑；版本 `0.3.8` 纯数字递增。

## 非阻塞观察

1. **刷新是“重做”而非“改进旧摘要”**：`/compact model refresh` 丢弃旧摘要，只用 `summary_prompt` 的当前旧前缀采样重新生成；如果旧前缀超过 4096 token 预算，更早细节会丢失，旧摘要里的极老信息无法保留。需要保留旧摘要时应使用 `/compact model` 增量合并；文档已写明选择建议。
2. **刷新失败保留旧摘要不会自动回退本地模板**：若旧摘要已过期/过大，下一次请求由 `History::select` 自动回退本地模板，`/context` 的 `summary_used=false` 会显示；不会因为 refresh 失败清空旧缓存。
3. **`summary_tokens` 包含标题行且为本地估算**：`estimate(&excerpt)` 与请求预算估算器一致，不是供应商真实计费；`summary_used` 只表示 `History::select` 选中模型摘要，不代表摘要请求本身成功与否。
4. **真实模型未重跑**：本机无可用 key；`0.3.8` 仅离线回环与单测验收，最近真实模型记录仍为 `0.3.2` 的 8/8；R9/R10/R11 需有 key 时补跑。
5. **覆盖率略降与体积减少**：行覆盖率从 92.62% 降到 92.59%（新增界面/分支多于测试行增量），仍高于 85% 门限；Release 体积减少 14,848 字节（-0.14%），未逐项归因。

## 结论

**通过，可提交。** `0.3.8` 为 `/compact model` 补上显式 `/compact model refresh`（无新 pair 时可强制重生成，失败保留旧摘要/首次失败回退本地模板），并让 `/context` 展示摘要覆盖 pair 数、估算 token 数与本次是否实际选中模型摘要；默认 `/context` 与 `/compact model` 行为不变。Rust 107 单测 + 11 离线集成与 Python 205 项测试全绿，LLVM 行覆盖 92.59%，版本 `0.3.8` 纯数字递增；`accept_real.py` 新增 R11（本机无 key 未实跑）。真实模型质量、刷新语义边界与覆盖率变化列为非阻塞观察。

