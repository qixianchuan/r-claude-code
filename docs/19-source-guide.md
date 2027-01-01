# 19 · 源码导读：从一次问答读 r-claude-code

> **状态：历史快照（已从权威层降级）**。本文的模块计数、行号与结论都以 `0.2.0-dev.9`（`c49f2ca`）为基线，与当前 `src/` 的偏差已经很大（文件数、`tools.rs` 行数与工具数、Python 套件数、各 `file:line` 引用均过期）。**按图索骥请看 [19b-module-map.md](19b-module-map.md)**（模块 → 一句话职责 → 关键符号，不写行号）；本文只作为"当时怎样读这份代码"的学习材料保留，正文不再跟随版本维护。

> 快照说明：本文行号与模块计数以 `c49f2ca`（`0.2.0-dev.9`）为基线。`0.2.1` 的 Shell v0、`0.2.2` 的权限判定内核、`0.2.3` 的上下文模板、`0.2.4` 的会话元数据、`0.2.5` 的 Hooks v0、`0.2.6` 的只读同步子代理、`0.2.7` 的 MCP stdio、`0.2.8` 的权限规则文件、`0.2.9` 的搜索路径过滤、`0.2.10` 的项目规则来源、`0.2.11` 的 Hooks stdin/超时、`0.2.12` 的用户级规则、`0.2.13` 的会话保存降级、`0.2.14` 的权限审计日志、`0.2.15` 的输入改写、`0.2.16` 的子代理用量、`0.2.17` 的 hooks 链总预算、`0.2.18` 的会话保存重试、`0.3.1` 的压缩摘录保真、`0.3.2` 的工具描述能力化、`0.3.3` 的 `RCC.md` 默认注入、`0.3.4` 的 Skills 模型可发现、`0.3.5` 的搜索并行化、`0.3.6` 的级联压缩、`0.3.7` 的摘要增量合并、`0.3.8` 的摘要刷新/可见性、`0.3.9` 的检查点原子发布、`0.3.10` 的 `/export` 会话导出、`0.3.11` 的 `/sessions prune` 手动清理、`0.3.12` 的 MCP stderr 有界采集与 `0.3.13` 的非交互 `rcc sessions prune` 与 `0.3.14` 的 `RCC_NO_USER_RULES` 用户规则禁用开关与 `0.3.15` 的审批/执行结果审计与 `0.3.16` 的 `/export` 流式写出与 `0.3.17` 的规则命中来源审计与 `0.3.18` 的 `sessions prune --dry-run`、`0.3.19` 的交互 `/sessions prune --dry-run` 与 `0.3.20` 的审计侧车锁/轮转与 `0.3.21` 的审批方式细分与 `0.3.22` 的 MCP stderr 前尾保留与 `0.3.23` 的超时/取消诊断与 `0.3.24` 的 Hook payload 截断标记与 `0.3.25` 的 Read deny 过滤搜索先后改动 `src/` 并造成行号后移（`0.3.26` 仅新增 GitHub Actions 工作流与跨平台测试辅助函数，不改 `src/`，见 [67](67-github-actions-matrix.md)；`0.3.27` 为真实模型验收重跑，同样不改 `src/`，见 [68](68-real-acceptance-rerun.md)；`0.3.28` 新增 `src/sandbox.rs` 并在 Shell 执行流程接入 `--sandbox`，见 [69](69-shell-sandbox.md)；`0.3.29` 在 `sandbox.rs` 加入 `Label` 守卫与 Low 完整性启动、`shell.rs` 引入 `Tree` trait 并把 Windows 沙箱分支改走 `Sandbox::spawn`、`tools.rs` 的 `Registry` 新增 `label`，见 [70](70-low-integrity-sandbox.md)；`0.3.30` 把 `Label` 升为平台无关的 `Guard`（`tools.rs` 的 `Registry.guard`）并在 `run_sandboxed` 加 `TMPDIR`，见 [71](71-linux-sandbox-tmpdir.md)）；读旧章节时按符号名定位，当前入口及行号见 [22](22-shell-v0.md)、[23](23-permission-kernel.md)、[24](24-context-hints-template.md)、[25](25-session-metadata.md)、[26](26-hooks-v0.md)、[27](27-subagent-v0.md)、[28](28-mcp-stdio.md)、[29](29-permission-rules.md)、[30](30-permission-path-filter.md)、[31](31-project-rules.md)、[32](32-hooks-stdin-timeout.md)、[33](33-user-rules.md)、[34](34-session-save-fallback.md)、[35](35-rules-audit.md)、[36](36-hook-input-rewrite.md)、[37](37-subagent-usage.md)、[38](38-hook-total-timeout.md)、[39](39-session-save-retry.md)、[42](42-compact-user-words.md)、[43](43-tool-descriptions.md)、[44](44-rcc-md-default.md)、[45](45-skills-discoverable.md)、[46](46-search-parallel.md)、[47](47-cascade-compaction.md)、[48](48-model-summary-merge.md)、[49](49-model-summary-refresh.md)、[50](50-state-checkpoint-durability.md)、[51](51-session-export.md)、[52](52-session-prune.md)、[53](53-mcp-stderr.md)、[54](54-sessions-prune-cli.md)、[55](55-user-rules-disable.md)、[56](56-permission-result-audit.md)、[57](57-export-streaming.md)、[58](58-rule-source-audit.md)、[59](59-sessions-prune-dry-run.md)、[60](60-interactive-prune-dry-run.md)、[61](61-audit-rotation.md)、[62](62-approval-audit.md)、[63](63-mcp-stderr-head-tail.md)、[64](64-mcp-stderr-timeout.md)、[65](65-hooks-truncation-marker.md)、[66](66-read-deny-filter-search.md)。

基线：`0.2.0-dev.9`（`c49f2ca`）。本文是一份**读源码用的学习地图**，不是新的行为规格：行号随代码移动，引用前先核对；当前用法以 [README](../README.md) 为准，未结边界见 [OPEN-ITEMS](OPEN-ITEMS.md)。

建议读法：先看 [01-learning.md](01-learning.md) 手推一轮对话，再按本文第 2、3 节对着源码走一遍调用链，最后用第 4 节的 Rust 语言点表和第 7 节的练习自查。

## 1. 仓库地图

`src/` 共 21 个 `.rs` 文件（约 5,400 行），单包（`lib rcc` + `bin rcc`）。按职责分四层：

| 层 | 文件 | 行数 | 一句话职责 | 先看什么 |
|---|---|---:|---|---|
| 内核 | `src/lib.rs` | 250 | 与协议无关的 Agent 循环、消息与状态类型、退出码 | `Message`(65)、`Status`(85)、`try_run`(173) |
| 入口 | `src/main.rs` | 374 | 命令路由、一次问答的编排、取消、`Engine` | `main`(257)、`ask`(128)、`interruptible`(97) |
| 入口 | `src/repl.rs` | 339 | 交互 `chat` 循环与斜杠命令 | `start`(73) |
| 模型 | `src/config.rs` | 263 | 环境变量、协议选择、端点校验、`doctor` | `Selection`(31)、`Config::load`(139)、`endpoint`(97) |
| 模型 | `src/provider.rs` | 157 | `ChatProvider` trait 与 reqwest 实现 | `request`(47) |
| 模型 | `src/stream.rs` | 301 | OpenAI SSE 分帧、按 index 合并 tool_calls | `push`(62)、`merge`(124)、`complete`(184) |
| 模型 | `src/anthropic.rs` | 245 | Anthropic Messages 编码与事件解码 | `encode`(5)、`Decoder::event`(96) |
| 上下文 | `src/context.rs` | 289 | token 估算、窗口预算、本地摘录、工具输出截短 | `fit`(151)、`History::select`(77) |
| 工具 | `src/tools.rs` | 305 | 五种工具的 schema、解析、注册表与批次分发 | `parse`(47)、`Registry`(97)、`batch`(190) |
| 工具 | `src/permissions.rs` | 66 | CLI 选项 → `Registry` 的权限装配 | `registry`(4) |
| 工具 | `src/files.rs` | 219 | 项目快照扫描与 `--allow-read` 快照 | `project_until`(52)、`snapshot`(182) |
| 工具 | `src/search.rs` | 102 | glob/grep 与可取消检查 | `cancellable`(14) |
| 工具 | `src/edit.rs` | 456 | Edit/Write 计划、确认、提交、检查点、`restore` | `Plan::edit`(130)、`apply`(222)、`restore`(330) |
| 状态 | `src/session.rs` | 502 | JSONL 会话、锁、恢复、usage | `Session`(64)、`load`(226)、`remember`(375) |
| 扩展 | `src/skills.rs` | 350 | 内置/用户/项目技能发现、解析、展开 | `discover`(145)、`expand`(236) |
| 终端 | `src/editor.rs` | 403 | crossterm 内联编辑：字素移动、历史、补全、F2 粘贴 | `input`(272)、`Buffer`(119) |
| 终端 | `src/terminal.rs` | 233 | 状态行、Diff/Markdown 着色、流式预览 | `Live`(69)、`status`(9) |
| 观测 | `src/events.rs` | 56 | 日志级别与 `Sink` | `Level`(6)、`Sink`(21) |
| 审批 | `src/approval.rs` | 34 | 六位数字确认码 | `confirm`(6) |
| MCP | `src/mcp/mod.rs` | 404 | 内存 MCP 客户端、schema 转换与 CLI（`rmcp`） | `perform`(153)、`cli`(253) |
| MCP | `src/mcp/mock.rs` | 176 | 进程内 JSON-RPC 模拟服务端 | `transport`(6)、`Peer::receive`(33) |

测试与工具：`tests/offline.rs`（238 行，库级离线用例，直接构造 `Turn`/`Call` 调用 `run`）；`tests/*.py` 七个 Python 端到端套件（network / providers / skills / search / edit / session / mcp）；`scripts/verify.py` 统一入口；`scripts/coverage.py`、`package.py`、`pty_smoke.py`、`soak.py`、`bench_windows.py`、`review_mutants.py`。注意源码里既有生产代码，也有 13 个模块文件尾部的 `#[cfg(test)] mod tests` 单测（其余 8 个文件的库级测试在 `tests/offline.rs`）。

## 2. 一条主线：`rcc -p "..."` 的执行路径

1. **入口**：`main()`（`src/main.rs:257`）把 `argv` 解析成命令；`-p` 分支在 `:350` 调用 `online()`（`:61`），后者 `Engine::new()`（`:79`）构造 `Provider` 与 `current_thread` Tokio runtime，再交给 `ask()`（`:128`）。
2. **装配权限**：`ask()` 调 `permissions::registry()`（`src/permissions.rs:4`），把 `--root`、`--allow-read`、`--share-project`、`--allow-edit`、`--trust-rcc`、`--trace-tools` 组合成 `Registry`。`--share-project` 的扫描包在 `interruptible()`（`src/main.rs:97`）里，期间可被 Ctrl+C / ESC 打断。
3. **进入循环**：`try_run()`（`src/lib.rs:173`）接收 `budget`（`ask` 传 8）和三个闭包：`model(&history) -> Result<Turn, Status>`、`execute(&[Call]) -> Vec<Outcome>`、`cancelled() -> bool`。每轮先查取消，再扣预算，调用 `model(&history)`。
4. **整批校验**：`try_run` 先检查每个 call 的 `id` 非空且不重复（`src/lib.rs:194-201`）；`calls` 为空时要求 `Stop::End(answer)` 且答案含非空白字符；`Stop::End` 却带调用时把全部结果填成 `Outcome::InvalidStop` 并在批次落历史后返回 `ProtocolError`；最后一轮还剩 0 且含 `Edit`/`Write` 时全部填 `BudgetExhausted`（`:219-231`）。
5. **模型闭包**（`src/main.rs:166-195`）：`tokio::select!{ biased; ... }` 先等 `editor::cancel()`（若在原始终端）或 `ctrl_c()`，最后才是 `provider.request(...)`。`Provider::request`（`src/provider.rs:47`）先把 `Message` 编成 OpenAI 风格 `messages`（`:56-94`），调 `context::fit()`（`src/context.rs:151`）做预算裁剪，然后 `Stream::push()`（`src/stream.rs:62`）逐块解析 SSE 并回调 `emit` 做预览文本，完整后返回 `Turn`。Anthropic 协议在发请求前额外 `anthropic::encode()`（`src/anthropic.rs:5`），并用 `anthropic::Decoder`（`:96`）解事件。
6. **工具闭包**（`src/main.rs:196-215`）：只读批次在 `interruptible()` 里跑 `Registry::batch()`（`src/tools.rs:190`）；含 `Edit`/`Write` 的批次不放进可取消的作用域线程（提交开始后不抢占），直接走 `batch()` 的单调用约束与 `modify()`（`:173`）。
7. **收尾**：`main` 看 `result.status` 与最后一条消息：`Complete` 打印最后的 `Answer` 并返回 0；其它状态按 `Status::exit_code()`（`src/lib.rs:104`）返回（协议错误 3，预算/上下文/输出上限 4，HTTP/超时/请求失败/流错误 5，取消 130）。

交互式 `rcc chat` 走 `repl::start()`（`src/repl.rs:73`）：同样的 `ask()`，外加斜杠命令分发（`/mcp`、`/skills`、`/skill`、`/model`、`/context`、`/compact`、`/resume`…）、`Session` 记录（成功后 `remember()`，`src/session.rs:375`），以及 `/model` 切换时重建 `Engine`、清空会话与 `Scope`（`src/repl.rs:204-219`）。

## 3. 各模块值得停下来看一眼的地方

### 内核 `lib.rs`

- 数据类型：`Call`（5）、`ToolInput`（27）、`Outcome`（56）、`Message`（65，含 `AnnotatedBatch` 用于携带工具轮里的文本块）、`Stop`（72）、`Turn`（79）、`Status`（85）。
- `try_run` 的核心不变量：**副作用前先验证整批**；每个 call 必须有同 ID 的结果（`Cancelled` / `InvalidStop` / `BudgetExhausted` 也是结果）；取消优先于预算耗尽；历史只由 `try_run` 自己追加。
- `run()`（144）是 `try_run` 的薄封装，给 `demo` 和离线测试用。

### 入口 `main.rs` / `repl.rs`

- `interruptible<T: Send>`（97-126）：`std::thread::scope` 起 worker 把结果发给 `oneshot`；`runtime.block_on` 里 `tokio::select!` 等 `ctrl_c`、`editor::cancel` 或结果；取消时 `stop.store(true, Relaxed)` 后 `rx.await`，离开 `block_on` 再 `worker.join()`。这样 worker 可以借用本轮的快照和 `AtomicBool`，不需要 `Arc`。
- `ask()` 里的 `let mut interrupt = Box::pin(tokio::signal::ctrl_c())`（162）只构造一次，之后每轮 `select!` 用 `&mut interrupt` 复用；为什么需要 `Box::pin`：`ctrl_c()` 的 future 不满足 `Unpin`，要在多次循环里按引用轮询。
- 结尾若状态非 `Complete` 且历史中有已成功应用的 Edit/Write，会向 stderr 打 `Partial completion`（218-232）提醒先看检查点。
- `repl::start` 的 `Scope`（67-71）把 `compact`、`skill_root`、`options` 放一起，`/clear`、成功 `/model`、`/resume` 都会重置它——和 Java 版 CR-010 的“会话作用域统一重置”对应。`0.3.6` 起 `Scope` 另有 `summary: Option<SummaryState { upto, excerpt }>` 与 `pending_usage: Usage`：`/compact model` 调一次无工具摘要并缓存，`/compact`/`/compact off`/`/clear`/`/model`/`/resume` 清缓存；`show_context` 在摘要生效时输出 `mode=compact+model`；`0.3.7` 起已有摘要且 `old_count > upto` 时只把 `pairs[upto..old_count]` 与上一摘要正文合并，无新 pair 不调用模型、合并失败保留旧摘要；`0.3.8` 起 `/compact model refresh` 显式重做摘要（失败保留旧摘要/首次失败回退本地模板），`show_context` 在 `Scope.summary` 存在时追加 `summary_pairs/summary_tokens/summary_used`（当前行号按符号名定位）。

### 协议 `provider.rs` / `stream.rs` / `anthropic.rs`

- 请求体构造：`messages` 中 `Batch`/`AnnotatedBatch` 变成 `assistant.tool_calls` + 若干 `role: tool`；`Outcome::Content`/`Failed` 回填其文本，其余状态回填 `"Read denied"`（`provider.rs:81-84`）；OpenAI 在 `usage.is_some()` 且 `include_usage` 时加 `stream_options`（96-98）。
- `0.3.6` 起 `Provider` 抽出私有 `roundtrip(body, history, emit)` 统一鉴权、Anthropic `encode`、HTTP 状态检查和 SSE 解析并返回 `(Turn, Option<u64>)`；`Provider::summarize(prompt)` 用它发无 `tools` 的摘要/合并请求，只接受 `Stop::End(text)`，`0.3.7` 起 prompt 由 `context` 构造并由 REPL 传入，`request` 仍保留原 body 构造、`context::fit`、`usage.last` 和诊断顺序（[47](47-cascade-compaction.md)、[48](48-model-summary-merge.md)）。
- `context::fit` 之后再 `anthropic::encode`：后者把 `system` 消息提升到顶层 `system`，把 `tool_calls` 与 `tool` 消息转成 `tool_use` / `tool_result` 内容块，`max_tokens = ceil(window/8).min(4096)`（`anthropic.rs:11`）。
- `Stream::push`（62-122）逐字节扫描：`after_cr` 把 CRLF 当作一个换行；只对首行去 UTF-8 BOM；把多行 `data:` 拼接（去一个前导空格）后在空行派发；4 MiB 字节上限。`[DONE]` 进入 `complete()`。
- `merge`（124-182）：按 `index` 合并 `tool_calls` 碎片（最多 16 个、同一 index 不得重复给 id/name、type 必须是 `function`）；`refusal` 与 tool_calls 互斥；`usage.total_tokens` 记到 `self.tokens`。`complete()`（184-211）把 `finish_reason` 映射为 `Stop::End`/`Stop::Tools`/`Stop::ToolsWithText`，`length` → `OutputLimit`，其余 → `ProtocolError`；每个调用的参数在此经 `tools::parse` 严格解析。
- Anthropic `Decoder::event`（96-211）是显式状态机：`message_start` → `content_block_start`/`content_block_delta`/`content_block_stop` → `message_delta` → `message_stop`；未知块、错序、缺完成事件都拒绝；`tokens()` 仅当 input 和 output 都有值才返回。

### 预算 `context.rs`

- `estimate`（28-30）：按 UTF-8 字节数近似（1 字节→1、2–3 字节→3、4 字节→6，再除以 3 向上取整）；`capacity(window) = window - ceil(window/8)`（18-20），`window` 默认 65536，可设 1024..2_000_000（8-17）。
- `fit`（151-224）：只改临时请求体，不动会话。先算框架+工具 schema+instructions 的固定成本；超限时**从最旧一条 `role: tool` 消息开始**截短并追加 `[tool output truncated]`；但如果请求里带 `Edit` 工具（`editing` 见 159-162），宁可返回 `Status::ContextFull` 也不截断（188-191）——防止半截 `Read` 被 `read_first` 当作完整授权去改文件。
- `History::select`（77-138）：按 `--history-budget` 与窗口余量，从最近完整问答向旧取；可选把更早问答的开头做成摘录（最多 16 对，每段约 32 token，总预算最多 1024）；保留最近两对完整问答，摘录没收益就回退原选择。
- `0.3.6` 起 `History` 新增 `summary: Option<SummaryRef { text, upto }>`：在 `compact` 且 `upto > 0 && upto + 2 <= pairs.len()`、摘要成本 + 近期完整对 ≤ 预算时优先用模型摘要（`start=upto`），否则回退本地模板与最近完整对。`summary_prompt` 构造有界旧前缀 prompt（4096 上限、Q/A 各 256、旧对省略注明），`model_excerpt` 校验并截断模型输出（1024 上限）；本地模板在第一条 `Q` 完整时省略 `Objective`，`Q` 被截断时保留短 `Objective`（[47](47-cascade-compaction.md)）。`0.3.7` 起 `summary_budget` 统一首次/合并预算，`model_summary_body` 提取摘要正文，`merge_prompt` 把 `Previous summary`（≤min(1024,budget/3) token）与新增旧 pair 合成为有界 `Newer conversation to merge` prompt，供 REPL 增量合并（[48](48-model-summary-merge.md)）。`0.3.8` 起 `Selection`/`Stats` 带 `model`/`summary` 标记本次是否实际选中模型摘要，供 `/context` 的 `summary_used` 使用（[49](49-model-summary-refresh.md)）。

### 工具 `tools.rs` / `permissions.rs` / `files.rs` / `search.rs`

- `parse`（47-95）：用 `serde_json` 的 `deny_unknown_fields` 反序列化各工具参数；`Read`/`Edit`/`Write` 的路径长度 ≤4096 且无控制字符；文本 ≤64 KiB 且无 NUL；`Glob`/`Grep` 模式 1..512 字节且无 NUL。
- `Registry` 的 `allowed`（106-118）：`Edit` 只在 target 在 `files` 中（授权时已存在的文件）时允许；`Write` 只在 target 不在 `files` 中（新文件）时允许；`modify` 对 `Edit` 还额外要求 `read_first`（本轮有过成功的 Read）。其它只读工具要求 `project` 模式或 `files` 非空。`schemas`（119-149）只暴露被允许的工具；在单文件编辑模式下 `file_path` 是只有该文件名的 `enum`。
- 并发：`read_batch`（217-242）每 4 个只读调用为一组，`std::thread::scope` 各组内并行 spawn、按原顺序 `join`；`batch`（190-216）若含 `Edit`/`Write` 则要求 `calls.len()==1`，否则全部 `Failed("Submit a single modification alone")`；`modify` 要求 `read_first` 才能 `Plan::edit`，成功后替换 `files` 中的内容并清 `read_first`。
- `permissions::registry`（4-66）是唯一的选项→权限映射：`--allow-read` 用 `files::snapshot`（最多 8 个文件）；`--share-project` 用 `files::project_until`；`--allow-edit` 构造 `Target`（已有文件则先读入快照）；`--trust-rcc` 只读 root 的 `RCC.md`（1..16384 字节）且不允许与 `--allow-edit` 同用（以上为 `0.2.0-dev.9` 快照；`0.3.3` 起改为 `--root` 自动加载 `RCC.md` 且可与 `--allow-edit` 同用，见 [44](44-rcc-md-default.md)）。
- `files::Scan::visit`（72-179）：每层目录先验证 `.gitignore` 本身不是链接再加载（`ignore::gitignore`）；跳过点开头项、控制字符、反斜杠、符号链接、Windows 重解析点（`file_attributes() & 0x400`）、隐藏属性（`& 0x2`）、常见构建目录、`.pem/.key/id_rsa/...`；单文件 ≤64 KiB；总计上限 50,000 遍历项 / 10,000 文件 / 16 MiB 解码文本；超限返回 `FULL` 而不是静默截断尾部。
- `decode`（22-43）：UTF-16 LE/BE BOM 走 `char::decode_utf16`（长度必须为偶数）；UTF-8 去 BOM；含 `\0` 拒绝。
- `search::cancellable`（14-83）：glob 用 `globset` 且 `literal_separator(true)`；grep 用 `regex` 并设 `size_limit`/`dfa_size_limit` 各 1 MiB；每 64 行检查一次 `stop`；glob 最多 200 行、grep 最多 100 行、输出约 32 KB 封顶；截断时输出 `[truncated: shown/total]`；取消时不返回部分结果。

### 编辑 `edit.rs` / `approval.rs`

- `Target::new`（49-67）：拒绝含 `:`/`\`、控制字符、空段、点开头、首尾空格或点的路径；`path()`（68-90）逐段 `symlink_metadata` 检查不得是链接且类型匹配，并验证父目录 canonicalize 后仍在 root 内。
- `Plan::edit`（130-183）：保留原有 BOM 与统一 CRLF/LF（混合换行直接拒绝）；要求唯一命中，`replace_all` 才允许多次；**先算出替换后的长度上限 ≤64 KiB** 再分配结果；`old == new` 拒绝。
- `Plan::apply`（222-288）的顺序：`preview()`（`similar::TextDiff` 300ms 超时 + `visible()` 转义控制/双向控制符）→ `approval::confirm()` → 打开 `%LOCALAPPDATA%\.rcc\commit.lock` 并 `try_lock()` → 再 `check()` 一次 → 写同目录临时文件 `sync_all` → 未 restore 时写检查点 → `persist`（替换）/`persist_noclobber`（新建）/`remove_file`（恢复新建时删除）；失败则删掉本次未用的检查点。
- `Plan::restore`（330-366）：校验检查点 id（`rcc-` + 16 位字母数字 = 长度 20）、文件 ≤1 MiB、root 与 name 相同、`operation` 与 `before` 是否为空一致、`before != after`。
- `approval::confirm`（6-34）：`token = format!("{:06}", RandomState::new().hash_one(label) % 1_000_000)`；有终端用 `editor::confirm`（Esc / Ctrl+C 取消，粘贴被视作无效），无终端时 stdin 必须精确给 token 后跟一个换行（多余空格拒绝）。

### 会话 `session.rs`

- 路径：`%LOCALAPPDATA%\.rcc\sessions`（非 Windows 是 `$HOME/.rcc/sessions`），按 `cwd()` canonicalize 隔离；`valid(id)` 要求 `s-` + 16 位字母数字（`session.rs:95-97`）。
- 日志格式：第一行 `Meta`（version/id/cwd/endpoint/model/created），之后每行 `Pair`（question/answer/usage/at）。
- `Log::record`（117-152）：打开文件先比对长度与 mtime，外部改动就拒绝；若上一次留下了不完整尾行（`committed < observed`），复制有效前缀到临时文件、追加新记录、再核对一次长度/mtime 后 `persist` 替换并打印 `Repaired incomplete session tail`；正常情况直接 `append`（`sync_data` 失败则 `set_len` 回滚）。
- 上限：单日志 16 MiB（`append` 98-114 检查）、每会话 100,000 对（`remember` 383-385）；`--no-save` 的内存模式按 `question.len()+answer.len()+size_of::<Pair>()` 也限制到 16 MiB（400-405）。
- 锁：同 ID 的 `.lock` 文件 `try_lock()`（153-163）——Windows 下 JSONL 文件本身被独占打开时不能同时列目录，所以锁单独用一个文件。
- `load`（226-275）读 meta、校验 id/version/cwd、逐行解析、遇到不以 `\n` 结尾就停（截断尾行不算损坏）；`summary`（278-314）与 `list`（315-336）逐行读每个文件，只保留首问摘要（去控制字符、取前 48 字）、计数和最近时间。
- `export`（399 起）：`/export PATH` 用 `create_new` 只建新文件，输出固定 Markdown（`# rcc session export`、`Session: <id>`、`Pairs: <n>`、`## Question N` / `### Answer N`）；拒绝空/控制字符路径，目标已存在返回 `Export destination already exists`，写/同步失败删除新建文件并返回 `Export failed`；不触碰状态目录（[51](51-session-export.md)）。
- `prune`（374 起）：`/sessions prune KEEP` / `rcc sessions prune KEEP` 复用 `list()` 的当前目录有效会话（最近优先），保留前 `keep` 个并始终跳过当前会话（CLI 传 `None`）；其余逐个 `Log::lock`（`try_lock`）后删除 `{id}.jsonl`，`Session busy` 跳过计数；不删 `.lock`/检查点/其它目录/损坏文件（[52](52-session-prune.md)、[54](54-sessions-prune-cli.md)）；CLI 分派在 `repl::start` 开头（177 起）。

### 技能 `skills.rs`

- 三个来源：内置 2 个（`include_str!` 编译进 EXE，15-24）、`user`（`%LOCALAPPDATA%\.rcc\skills`）、`project`（`<DIR>/.rcc/skills`，需 `--trust-skills DIR`）。
- `parse_header`（39-75）：只解析 YAML 头的 `name`/`description`；目录名与 `name` 必须一致（1–64 位小写字母数字与 `-`，首尾不是 `-`、不含 `--`）；描述 ≤1024 字符且无控制字符；SKILL.md ≤32 KiB、头 ≤8 KiB；每来源最多扫描 256 个目录项，坏条目打印 `Skipped invalid skill` 并跳过。
- `expand`（236-264）：拼出“Explicit skill: <label> …” 提示词；支持一个 `--ref NAME.md`（只取同技能的 `references/<name>.md`，≤8 KiB）；`--allow-edit` 时拒绝技能。`Skill` 的 `label()` 固定为 `来源:名字`，重名需带来源消歧（`resolve` 207-217）。

### 终端 `editor.rs` / `terminal.rs` / `events.rs`

- `editor::supported()`（34-40）：stdin/stdout/stderr 都是终端、`TERM != dumb`、尺寸 ≥12×3 才启用内联模式。`Raw` 的 `Drop`（52-58）负责恢复 raw mode（非 Windows 还关 bracketed paste）。
- `editor::input`（272-308）：每轮重绘一行；`Buffer`（119-263）以 UTF-8 字节下标 + `grapheme_indices` 做左右/Home/End/Backspace/Delete 的按字素移动；`view()` 按 `unicode-width` 的列宽裁剪左右两侧；↑/↓ 从已完成问答的 `question` 取历史；Tab 补全 `/` 命令；Windows 用 F2 切到 `paste>` 多行模式；行尾 `\` + Enter 续行；输入总长 64 KiB 上限（超限提示后第一次 Enter 只清除提示供复核，再按一次 Enter 才提交）。
- `terminal::Live`（69-172）是 SSE 流式输出的 Markdown 状态机：只在行首识别 ``` 围栏与 `#` 标题，对代码内关键字着色，其余文本按原样输出；颜色受 `NO_COLOR`/`TERM=dumb` 控制。`answer()`（174-179）对完整答案做静态渲染；非终端走 `print_safe`，原样输出。
- `events::Sink`（21-56）：`Level` 来自 `RCC_LOG`（quiet/normal/trace）；`tool()` 对开始/成功/失败只打事件名与结果，不打印参数和正文（`RCC_LOG=trace` 可见 `model.request round=N` 与 `tool.start/tool.end`）。

### MCP `mcp/mod.rs` / `mcp/mock.rs`

- `Config::parse`（`mcp/mod.rs:86-105`）：≤16 KiB，1–8 个 server，`mode` 为 `discover` 或 `initialize`，`transport` 只允许 `"memory"`，名字 1–24 位小写字母数字与 `-` 且不重复，`timeout_ms` 10..30000，`delay_ms` ≤30000；`deny_unknown_fields`。
- `perform`（153-240）：按 mode 选 `ClientLifecycleMode::Discover`/`Initialize` 与对应的协议版本；`serve_with_lifecycle` 后校验 `peer_info` 的 `protocol_version` 与 `capabilities.tools`；`list_all_tools_with_max_pages(8)` 收集后要求 ≤64 个、名字合法唯一、`input_schema.type == "object"`；`Action::Call` 前先 `approve(preview)` → `approval::confirm`；最后 `client.close()`。每个等待都被 `request()`（141-151）包了 `tokio::select!{ biased; ctrl_c; timeout }`。
- `mock::transport`（6-13）：`tokio::io::duplex(8192)` + `tokio::spawn(run(...))`，返回客户端一半给 rmcp。`Peer::receive`（33-105）实现两条握手：旧式 `initialize` → 等无 id 的 `notifications/initialized`；新式只认 `server/discover` 且要求每请求 `_meta` 带 `protocolVersion`/`clientInfo`/`clientCapabilities`；`tools/list` 故意分页（`nextCursor: "second"`）来测分页合并。

## 4. Rust 语言点地图

| 语言点 | 源码位置 | 看点 |
|---|---|---|
| 枚举 + 穷尽 `match` 表达状态 | `lib.rs:55-96`（`Outcome` / `Stop` / `Status`） | 没有异常；`Status::exit_code` 把每个变体映射到退出码 |
| 所有权边界：只读历史 / 拥有轮次 | `lib.rs:173-249`、`main.rs:166-195` | `model` 只拿到 `&[Message]`，返回拥有的 `Turn`；只有 `try_run` 能向 `history` push |
| 闭包注入 + `FnMut` | `lib.rs:144-179`（`run`/`try_run` 的参数） | 测试里用闭包里的计数器与 `Cell<bool>` 做取消（`tests/offline.rs:77-90`） |
| `impl Trait` 泛型 | `main.rs:97`（`interruptible<T: Send>`）、`main.rs:131` | 编译期单态化；`Engine<impl ChatProvider>` 允许测试用假 provider |
| trait 里的 `async fn` | `provider.rs:10-19` | `ChatProvider::request` 是 Rust 1.75+ 支持的 async fn in trait |
| 结构体借用与生命周期 | `context.rs:63-67`（`History<'a>`） | `pairs: &'a [Pair]` 不拷贝历史；`fit` 只操作临时请求体 |
| `Result<T, &'static str>` + `?` | `edit.rs:12`、`session.rs:10`、`skills.rs:10` | 模块内用静态文案错误；CLI 层多映射到退出码 2（MCP 有自己的错误码） |
| `let ... else` 与 let chains | `main.rs:258`、`tools.rs:208-214` | 提前解构失败分支；`if let Some(t) = &self.target && ...` |
| `std::mem::take` | `stream.rs:187-191`、`anthropic.rs:125`、`terminal.rs:101` | 从 `&mut self` 里拿走值，留下 `Default` |
| `std::thread::scope` | `main.rs:108-125`、`tools.rs:228-239` | 作用域线程借用局部变量（快照、`AtomicBool`），无需 `Arc` |
| `tokio::select!` + `biased` + `Box::pin` | `main.rs:113-122`、`179-189` | 先响应取消；`Box::pin(ctrl_c())` 让非 `Unpin` 的 future 能跨迭代复用 |
| `AtomicBool` + `Ordering::Relaxed` | `main.rs:141,208`、`tools.rs:151` | 取消旗标的松弛顺序足够；检查点放在循环/批次边界 |
| 字节级 SSE 分帧 | `stream.rs:62-122` | 不依赖 `response.chunk()` 的边界；`after_cr` 处理 CRLF |
| serde 严格反序列化 | `lib.rs:10-24`、`tools.rs:49-58`、`mcp/mod.rs:27-40` | `#[serde(deny_unknown_fields)]` 让未知字段直接拒绝 |
| 条件编译 `#[cfg(windows)]` | `files.rs:11-20,116-122`、`editor.rs:1-2` | Windows reparse point；bracketed paste 仅在非 Windows 启用 |
| `Drop` 守卫 | `editor.rs:42-58`（`Raw`） | 离开作用域自动关 raw mode |
| 迭代器组合 | `tools.rs:219`、`tools.rs:209`、`mcp/mod.rs:188`、`context.rs:81-88` | `chunks(4)`、`zip`、`windows(2)`、`rev()` |
| `include_str!` 编译期内嵌 | `skills.rs:15-24` | 内置技能编进二进制，不依赖磁盘 |
| `#[cfg(test)] mod tests` | 13 个有测试的模块文件（anthropic/config/context/edit/editor/search/session/skills/stream/terminal/tools/mcp/{mock,mod}） | 单测就近；库级集成在 `tests/offline.rs` |

## 5. 读代码时对照的几条不变量

1. **整批校验后才有副作用**：ID 空白/重复、停因与调用矛盾、结果数量不匹配都在派发工具前或落历史前拒绝（`lib.rs:194-247`）。
2. **call 与 outcome 永远一一配对**：工具失败、取消、预算耗尽都生成同 ID 的结果；只读批次取消时 `Registry::batch` 会补齐长度（`tools.rs:217-242` 与单测 `cancellation_fills_every_slot`）。
3. **取消不是中断写入**：`ask` 的写操作批次不进作用域线程（`main.rs:201-210`），提交开始后不抢占；已应用的修改以 `Partial completion` 提示（`main.rs:218-232`）。
4. **编辑的授权链**：`--allow-edit` 只授权一个文件（`file_path` enum 单值）→ 必须先 `Read` 成功（`read_first`）→ `Edit` 必须是单调用轮 → `apply` 里再核对、六位码确认、提交锁、临时文件替换；`0.3.9` 起检查点先写 `.rcc-stage-*` staging 再 `persist_noclobber` 发布为 `rcc-<16位>`，并在 `commit.lock` 内清理遗留 staging（[50](50-state-checkpoint-durability.md)）。
5. **预算不悄悄截断关键内容**：`context::fit` 在 `Edit` 可用时遇到需要截断直接 `ContextFull`；普通情况下从最旧的 tool 输出开始截短并留可见标记（`context.rs:181-203`）。
6. **扫描/读取都有上限且失败即拒绝**：`files::Scan`（50,000 项 / 10,000 文件 / 16 MiB / 单文件 64 KiB）与 `snapshot` 的逐段链接检查；`session` 的 16 MiB / 100,000 对；`mcp` 的 64 个工具 / 16 KiB 配置。

## 6. 与 Java 版对照的落点

功能与缺口表见 [17-reliability.md](17-reliability.md) 的“Java 与 Rust 功能差异”。这里只记读代码时最容易混淆的三点：

- **同一语义、不同实现**：`try_run` 对应 Java 的 `AgentLoop`；`context::fit` 对应 `AutoCompactor`/`TokenEstimator`；`Session` 的 JSONL 对应 Java `Session`（但**格式不互通**，见 `11-session.md` 边界）。
- **Rust 版有意没做的（快照基线视角）**：Shell/Bash（M4 未开始）、真实 MCP stdio/HTTP、Hooks、子代理、HTTP 服务、全屏 TUI、语义摘要与运行中插话。后续版本已陆续落地 Shell、MCP stdio、Hooks、子代理与 `0.3.6` 的显式 opt-in 模型摘要（`/compact model`，默认仍不自动调用模型，见 [47](47-cascade-compaction.md)）；HTTP 服务、全屏 TUI 与运行中插话仍未做。
- **Rust 版额外简化的**：模型轮数固定 8（`main.rs:165`）、`max_tokens` 由窗口推算、文本用本地估算而非分词器、只支持普通文本与客户端工具块。

## 7. 读码练习（附核对位置）

1. `try_run` 里当 `stop` 是 `Stop::End(_)` 但 `calls` 非空时，为什么还要往历史里放 `InvalidStop` 结果后才返回协议错误？——因为下一次模型请求里每个 `tool_call` 都必须有同 ID 的结果，历史不能留悬空调用；见 `lib.rs:219-247` 与 `tests/offline.rs` 的 `a02_wrong_stop_pairs_without_dispatch`。
2. `Stream::push` 的 `after_cr` 解决什么问题？——SSE 允许 CR、LF、CRLF 三种行结束；它记住上一字节是 CR，让紧随的 LF 被跳过，避免把 CRLF 拆成两个换行、破坏空行派发事件。见 `stream.rs:73-81`。
3. 在 `context::fit` 里，为什么工具表里只要出现 `Edit`，就需要截断 `tool` 消息时不是截短而是 `Err(Status::ContextFull)`？——防止被截断的 `Read` 结果仍被 `read_first` 当作完整阅读，进而允许模型改一个它没完整看过的文件。见 `context.rs:159-162,188-191` 与 `tools.rs:208-215`。
4. `Plan::apply` 的 `commit.lock` 为什么不在 `approval::confirm()` 之前一直持有？——审批等待可能任意久；注释写明只在 commit 阶段串行化协作写入者（`edit.rs:225-236`）。
5. `Registry::read_batch` 为什么是 `chunks(4)` 加 `thread::scope`？——只读工具每组最多 4 个并行、按输入顺序回填（`tools.rs:217-242`）；作用域线程直接借 `&self` 与 `&AtomicBool`，不需要 `Arc`。
6. 为什么 `finish_reason: "length"` 返回 `Status::OutputLimit` 而不是 `ProtocolError`？——截断是明确的输出上限状态，退出码为 4；协议错误是 3（`stream.rs:186-193`、`lib.rs:104-112`）。

## 8. 继续阅读

- 文档分层导航：[README.md](README.md)。阶段记录：[01-learning](01-learning.md)、[07-m2](07-m2.md)、[08-rounds](08-rounds.md)、[09-search](09-search.md) … [18-mcp](18-mcp.md)；外部 harness 研读：[20-harness-study](20-harness-study.md)、[21-harness-5-rounds](21-harness-5-rounds.md)；代码审查与文档轮见 [review/00-index](review/00-index.md)。
- 当前边界：[OPEN-ITEMS](OPEN-ITEMS.md)；质量约定：[QUALITY](QUALITY.md)。
- 外部资料：Rust Book 的 [Ownership](https://doc.rust-lang.org/book/ch04-00-understanding-ownership.html) 与 [Traits](https://doc.rust-lang.org/book/ch10-02-traits.html)；[Tokio select!](https://docs.rs/tokio/latest/tokio/macro.select.html)；[WHATWG SSE](https://html.spec.whatwg.org/multipage/server-sent-events.html#event-stream-interpretation)；[serde](https://serde.rs/)。
