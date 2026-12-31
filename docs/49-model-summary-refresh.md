# 49 · 模型摘要刷新与覆盖可见性（CTX-01 续）

日期：2026-12-31 · 版本：`0.3.8` · 平台：Windows x86_64 MSVC（实测）

对应 [48 · 模型摘要增量合并](48-model-summary-merge.md) 与 [50 · 复核](review/50-model-summary-merge.md) 非阻塞观察 2。`0.3.7` 的 `/compact model` 已有摘要覆盖全部旧前缀时不再调用模型；如果用户对上一份摘要质量不满意又没有新问答，缺少显式刷新入口。同时 `/context` 的 `mode=compact+model` 只表明缓存存在，看不到摘要覆盖多少旧 pair、摘要估算 token，也看不出当前预览是否真的选中了模型摘要（摘要可能因过期/过大退回本地模板）。本批补上显式 `/compact model refresh` 与摘要覆盖可观测字段。

## 行为

### `/compact model refresh`

- 入口为显式命令 `/compact model refresh`；`/help` 同步更新为 `/compact [off|model [refresh]]`。
- `old_count = pairs.len().saturating_sub(2)`：
  - `old_count == 0`：清空 `summary`，打印 `No older pairs to summarize; using local excerpts`，不调用模型（与无旧 pair 的 `/compact model` 相同）。
  - `old_count > 0`：记录 `had_previous = summary.is_some()`，用 `summary_prompt(&pairs, summary_budget(window))` 从当前旧前缀重新生成摘要（不携带 `Previous summary`，与首次生成同一 prompt 与预算；无 `tools`、只接受 `Stop::End`）。
  - **成功**且 `model_excerpt` 校验通过：覆盖为 `SummaryState { upto: old_count, excerpt }`，打印 `Model summary refreshed: N older pairs summarized`；tokens 记入 `pending_usage`。
  - **失败**（HTTP/超时/无 key/空或无效响应/协议错误/Ctrl+C/prompt 放不下）：若 `had_previous` 为 true，**保留上一份摘要与 `upto` 不变**，打印 `Model summary refresh failed: ...; keeping previous model summary`；若之前没有摘要，则置 `summary=None` 并打印 `Model summary failed: ...; using local excerpts`，回退本地模板。
- `/compact model` 本身行为保持 `0.3.7`：首次生成、已覆盖不调用、增量合并、合并失败保留旧摘要；未知子命令（如 `/compact model foo`）不当作刷新。
- 清理规则与用量口径不变：`/compact`、`/compact off`、`/clear`、`/model` 成功切换、`/resume` 清空 `summary` 与 `pending_usage`；刷新 tokens 在下一次 `ask` 并入 Pair `Usage`，HTTP/协议错误无 usage 计 missing；无效响应但 HTTP 成功解析到 `Stop::End` 仍先记录 tokens 再回退/保留。

### `/context` 摘要覆盖字段

- `Selection` 新增 `model: bool`：模型摘要分支返回 true；fallback 与本地模板摘录返回 false。
- `Stats` 新增 `summary: bool`（`Default=false`）：`History::preview` 与 `context::fit` 均从 `Selection.model` 填入，表示本次选择实际是否使用了模型摘要。
- `show_context` 仅在 `Scope.summary` 存在时追加：
  - `summary_pairs={upto}`：摘要覆盖到第几个旧 pair；
  - `summary_tokens={estimate(excerpt)}`：缓存摘要（含标题行）的估算 token；
  - `summary_used={preview.summary}`：本次预览是否真正选中模型摘要（`false` 表示缓存存在但因过期/预算不足已回退本地模板或最近完整 pair）。
- 无摘要时 `/context` 输出与 `0.3.7` 完全一致（不出现 `summary_` 字段）；默认 `mode=auto|compact` 不变。

## 为什么不是别的做法

- **不把 `/compact model` 改成强制刷新**：保留“无新 pair 不重复调用”的省费用默认；强制刷新必须显式输入 `/compact model refresh`，符合 opt-in 与成本可见纪律。
- **刷新使用新 prompt 而非 `Previous summary`**：刷新语义是“丢弃旧摘要、按当前旧前缀重做”；继续带 `Previous summary` 会被旧摘要锚定，无法修正质量差的旧内容，也与增量合并职责混淆。
- **刷新失败保留旧摘要（若存在）**：与 `0.3.7` 合并失败策略一致；旧摘要仍可用，下一次请求由 `History::select` 决定使用或回退本地模板，不因为一次刷新失败丢失已有上下文。
- **`summary_used` 用 `Stats` 布尔标记而不是在 REPL 重算**：`Selection.model` 是选择器的唯一事实来源，`preview`/`fit` 同源，避免 `/context` 与真实请求使用不同判断；无摘要路径保持逐字输出兼容。
- **不做自动刷新/自动模型调用**：继续遵守 opt-in 边界；观察字段只做展示，不触发网络请求。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/context.rs` | `Stats.summary`、`Selection.model`、`History::select` 标记模型摘要分支、`preview`/`fit` 填入、单测断言 | `Stats`、`Selection`、`History::select`、`History::preview`、`fit` |
| `src/repl.rs` | `fresh_summary` 复用首次摘要 prompt+调用；`/compact model refresh` 分支（成功刷新/失败保留旧摘要/无旧 pair 不调用）；`show_context` 追加 `summary_pairs/summary_tokens/summary_used`；帮助文案 | `fresh_summary`、`/compact model refresh`、`show_context` |
| `tests/session.py` | refresh 成功替换与下一请求使用新摘要、refresh HTTP 500 保留旧摘要、`/context` 摘要字段与默认无字段断言 | `test_compact_model_refresh_*`、`test_context_no_model` |
| `scripts/accept_real.py` | 新增 `R11_compact_model_summary_refresh` 真实刷新用例（本机无 key，未实跑） | `R11_compact_model_summary_refresh` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.7` → `0.3.8`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Rust 单测：在既有 `model_summary_is_used_only_when_compact_and_it_fits` 增加 `s.model` / `preview.summary` 为 true、auto 模式为 false 断言；`oversized_model_summary_falls_back_to_local_template` 增加 `!selected.model` 断言；其余 0.3.7 测试全部保持。
- Python 新增 2 项（`tests/session.py`）：
  - `test_compact_model_refresh_regenerates_summary`：三问 → `/compact model`（摘要 1）→ `/compact model refresh`（refresh 请求无 `tools`、含 `Earlier conversation:` 与 `- Q: first`、不含 `Previous summary:`）→ `fourth` → `/context`；断言输出 `Model summary ready: 1 older pairs summarized`、`Model summary refreshed: 1 older pairs summarized`、`mode=compact+model`、`summary_pairs=1`、`summary_used=true`；下一请求首条含刷新摘要 `Objective: refreshed pass`、保留 `second`/`third`、不含已被摘要的 `first`；请求总数 6。
  - `test_compact_model_refresh_failure_keeps_previous_summary`：刷新请求 HTTP 500，stderr 含 `Model summary refresh failed`/`keeping previous model summary`；下一请求仍用旧摘要 `Objective: initial pass` 与 `second`，不含 `first`；`/context` 保持 `mode=compact+model`、`summary_pairs=1`、`summary_used=true`；请求总数 6。
  - `test_context_no_model` 追加 `/compact model refresh` 且无 key/无旧 pair 时零请求、无 `summary_pairs=`/`summary_used=` 字段；既有摘要成功/合并测试追加 `summary_pairs=2`、`summary_used=true`、`summary_tokens=` 断言。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **107 单测 + 11 离线集成 = 118**，Python 各 **205**，合计 **323**；Python inventory：`edit29 hooks12 mcp9 mcp_stdio9 network40 providers16 rules9 search6 session41 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**8007/8648 = 92.59%**（`0.3.7` 为 7953/8587 = 92.62%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.8`，`rcc.exe` **10,628,096 字节（10.14 MB）**（`0.3.7` 10,642,944 字节，-14,848 / -0.14%）。
- 真实模型：本机无可用 key，`0.3.8` 未运行 `accept_real.py`（含 R9/R10/R11）；最近真实记录仍为 `0.3.2` 的 8/8；R11 只是脚本用例，不写成已通过。

## 已知边界

- **刷新会丢弃旧摘要重做**：`/compact model refresh` 不使用上一份摘要，只读取当前旧前缀能装入 4096 token 预算的最近若干旧 pair；更早历史不在 prompt 中，刷新后可能失去旧摘要里保留的极老细节。需要保留旧摘要时使用 `/compact model` 增量合并而非 `refresh`。
- **刷新失败保留旧摘要的理由**：失败时旧摘要仍可用于下一次请求；若旧摘要过期或放不下，`History::select` 自动回退本地模板，`/context` 的 `summary_used=false` 会如实显示。
- **摘要质量与真实模型未验证**：本地只校验 `Stop::End`、非空、无 NUL、长度 ≤1024 token；不解析七字段结构或核对事实；R9/R10/R11 均需有 key 时实测。
- **`summary_tokens` 是本地估算**：包含模型摘要标题行，采用与请求预算一致的估算器；不是供应商精确计费值。
- **`Stats.summary` 仅表示本次 `History::select` 是否选中模型摘要**：不代表摘要请求是否成功或是否发生过模型调用；未选中的原因（过期/过大）需要结合 `summary_pairs` 与 `complete_pairs` 判断。
