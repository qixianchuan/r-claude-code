# 21 · Harness 五轮学习：对照源码后的 rcc 取舍

日期：2026-12-30 · 基线 `4b24326` · 只读学习轮，不改 `src/` 与 `tests/`

方法：每一轮先读 rcc 现有实现，再对照 harness 原文找语义偏差与可吸收点，收敛成决策；第 5 轮后汇总成学习文档。引用行号规则：`claurst NN:行` 是笔记内行号，`deep-dive:行` 是 PDF 提取文本行号，`v1/v2:行` 是 OpenCode 片段行号。

## 总览

| 轮 | 主题 | 最重要的发现 | 收敛的决策 |
|---|---|---|---|
| 1 | 查询循环与工具编排 | 成熟 harness 用“工具元数据 + 分批并发 + 串行写”；循环有 Stop hook 反馈与 token 预算 | 抽工具元数据；保留 8 轮确定性预算，不抄自动续跑 |
| 2 | 权限与审批 | 模式 + 规则优先级 + 拒绝追踪；yak 的 deny > ask > allow、无规则默认拒绝 | 抽 `Allow/Ask/Deny`；六位码仍作 Ask；加重复拒绝计数 |
| 3 | 上下文与压缩 | 分层压缩（截短 → prune → 摘要模板）；边界不切工具调用；Edit 不截断 | `/compact` 结构化模板 + `/context` 预警；保持不额外调模型 |
| 4 | 会话、恢复与 Hooks | transcript 带类型事件；yak “done 才提交、rollback 只恢复世界状态”；Hooks JSON 决策 | 保持 Pair + remember；Pair 可选扩展；Hooks 排在 Shell 之后 |
| 5 | 子代理、MCP 与技能 | 子代理隔离上下文只回摘要；MCP 统一命名/每次询问/结果配额；Skill 渐进披露 | 先只读同步子代理；MCP stdio 先行；技能保持显式 |

## 第 1 轮 · 查询循环与工具编排：并发来自元数据，不是中心 if

**来源**：`claurst 01:826-940`（query.ts）、`01:1110-1230`（Stop hooks、tokenBudget）、`claurst 03:77-148,274-283`（Tool 接口、buildTool 默认值、工具池排序）、`deep-dive:651-750`（工具并发模型、BashTool 流水线）、yak `integration/04-multi-step-coding-loop/coding-loop.ts`。

**事实**

- Claude Code 的 `queryLoop` 顺序：compact → systemPrompt → model → tools → stopHooks → continue 判定；恢复路径含 max_output_tokens 重试 3 次、prompt too long 的 reactive compact（claurst 01:884-921）。
- Stop hook 可以把 `blockingError` 变成 meta user 消息让模型继续，或 `preventContinuation` 强制停（claurst 01:1110-1167）。
- token budget：90% 阈值；连续两次增量 <500 tokens 且 continuationCount>=3 视为收益递减（claurst 01:1170-1230）。
- 并发：`partitionToolCalls()` 把 `isConcurrencySafe: true` 归成只读并发批（默认最大 10，`CLAUDE_CODE_MAX_TOOL_USE_CONCURRENCY`），遇到写操作另起串行批（deep-dive:651-750）。
- `buildTool()` 缺省 `isConcurrencySafe=false`、`isReadOnly=false`（claurst 03:135-148）；工具池按名排序保 prompt cache（claurst 03:274-283）。
- BashTool 管线：截尾累积器（EndTruncatingAccumulator）→ 图片检测 → 大输出外联存储（toolResultStorage）→ 只读校验/安全解析 → 权限匹配 → sandbox → spawn（deep-dive:690-770）。

**rcc 现状审计**

- `try_run` 固定 budget=8（`main.rs:165`），先整批校验 ID/停因，再派发；取消优先；call 与 outcome 必须 1:1（`lib.rs:173-247`）。
- 并发写在 `Registry::batch`：含 Edit/Write 的批次必须单调用，否则全部失败；只读走 `read_batch` 固定 `chunks(4)`（`tools.rs:190-242`）。
- 无 Stop hooks，无 token 级预算；退出码固定（`lib.rs:104-112`）。

**偏差/机会**

1. 并发/只读/破坏性目前是中心 `match` 的隐含规则；引入 Shell、MCP 动态工具或子代理前必须变成 `ToolSpec` 元数据，未知工具 fail-safe（串行 + 询问）。
2. 大输出外联存储可作为 Shell v0 的备选；我们优先“截断并显式标记”，不写文件。
3. Stop hooks 的“阻断反馈进下一轮”以后可抄；“自动续跑 token budget”不抄——rcc 的价值是可测的 8 轮上限与退出码。

**本轮决策**

- D1.1：新增工具前先落 `ToolSpec { read_only, concurrency_safe, destructive }`；`Registry::batch` 按元数据分批，缺省 `concurrency_safe=false`。
- D1.2：保持 `chunks(4)` 数值与“写必须单调用”的不变量，直到性能数据说服我们改。
- D1.3：预算仍是 8 轮；token 级观察只在 `/context` 展示，不做自动继续。
- 遗留：5 个现有工具与元数据的对账表；并发批等待期间取消（CR-008 的一部分）。

## 第 2 轮 · 权限与审批：从 flag 映射到可判定规则

**来源**：`deep-dive:1012-1115`（权限模式、规则来源、Denial Tracking）；`claurst 03:196-221`（PermissionDecision、alwaysAllow/Deny/Ask）；yak `policy-precedence.ts:173-209`、`permission-runtime.ts:21-42,112-140`；rcc `permissions.rs:4-66`、`approval.rs:6-34`、`edit.rs:222-288`。

**事实**

- 模式从头严到宽：`plan`（写都要批）→ `default`（危险要批）→ `acceptEdits`（编辑自动允许）→ `dontAsk`（非危险不问）→ `bypassPermissions` → `auto`（内部转录分类器）（deep-dive:1012-1030）。
- 规则来源优先级：`policySettings > cliArg > projectSettings > userSettings > session`（deep-dive:1069）；Denial Tracking 记录会话内被拒操作，用于防无限重试、拒绝原因摘要（deep-dive:1071-1090）。
- yak：`deny > ask > allow`，无规则命中默认 `deny`（`policy-precedence.ts:173-209`）；permission runtime 只做“找工具 → 解析 → 分类”，`ask` 返回 pending，`resume` 后才执行（`permission-runtime.ts:21-42,112-140`）。
- rcc：`--allow-read`（最多 8 文件快照）、`--allow-edit`（单文件，已有文件先读入快照）、`--share-project`、`--trust-rcc`（当时不能与 `--allow-edit` 同用；`0.3.3` 起改为 `--root` 自动加载 RCC 且解除互斥，见 [44](44-rcc-md-default.md)）→ `Registry`（`permissions.rs:4-66`）；写前 `Plan::edit` 校验长度/换行/唯一命中（`edit.rs:130-183`）；`apply`：preview → approval::confirm（六位码）→ commit.lock → 复查 → 临时文件 → 检查点 → persist（`edit.rs:222-288`）。

**偏差/机会**

1. rcc 目前“flag → Registry 字段”是隐式规则，没有统一的 `Allow/Ask/Deny` 判定，也没有拒绝记录；模型被拒后会继续试到轮数耗尽。
2. `Plan::apply` 的审批在写入前，且有锁/复查，这是强项：模式只决定“是否询问”，写路径不能弱化。
3. 六位确认码是 Ask 的强 UX；yak 的 `approve|reject` 太弱，不照搬。

**本轮决策**

- D2.1：抽 `Decision { Allow, Ask, Deny }`；规则匹配 `deny > ask > allow`，无规则默认拒绝自动执行（继续由现有 flag 映射产生 Allow 规则）。
- D2.2：现有 CLI flag 等价翻译：`--allow-read` / `--share-project` → 只读工具 Allow；`--allow-edit` → Read Allow + Edit/Write Ask；未授权 → Deny。
- D2.3：新增会话内拒绝计数（同工具同目标连续 3 次拒绝 → 后续同调用直接 Deny，文案告知模型）；只记内存，不落盘。D2 的显式规则文件与参数级 glob 子项已由 `0.2.8` 落地（见 [29 · 权限规则文件](29-permission-rules.md)），`Glob`/`Grep` 实际候选文件路径过滤已由 `0.2.9` 落地（见 [30](30-permission-path-filter.md)），显式信任项目规则来源 `--trust-rules DIR` 已由 `0.2.10` 落地（见 [31](31-project-rules.md)），用户级规则/隐式发现/审计等剩余面留 PERM-03。
- 不抄：auto 分类器、七级规则来源、policy 中心、权限持久化。
- 遗留：判定入口与 `Registry::allowed` 双轨期如何避免漏判，建议单入口 + 现有测试守护。

## 第 3 轮 · 上下文与压缩：先截短，再 prune，最后才摘要

**来源**：`claurst 01:1234-1308`（context providers）；`deep-dive:1595-1700,3741-3810`；`opencode v2_core_compaction.ts:12-55,137-243`；`v1_session_compaction.ts:28-33,118,271-315`；rcc `context.rs:77-138,151-204`、`repl.rs:221-236`。

**事实**

- Claude context：`getSystemContext()` 缓存 git status（`git status --short` 截到 2000 字符、分支/最近 5 条 commit）；`getUserContext()` 合 CLAUDE.md；两者 memoized（claurst 01:1234-1308）。
- Claude 压缩触发：窗口 60% / 80% 预警；超阈值 auto-compact；边界不切工具调用、保留最近 N 轮；摘要输出预留最多 20k tokens（deep-dive:1595-1700）。micro-compact 用边界消息，transcript 有 `content_replacement` / `context_collapse_snapshot` / `file_history_snapshot` 等类型（deep-dive:3730-3810）。
- OpenCode v2：`buffer=20_000`、`keep=8_000`；工具输出 >2000 字符截断；摘要模板含 Objective / Important Details / Work State(Completed/Active/Blocked) / Next Move / Relevant Files，二次压缩合并旧摘要；只在超预算时调模型（v2:12-55,137-243）。
- OpenCode v1：prune 旧工具输出（保留最近 40k tokens 工具输出，更早累计 >20k 才清，跳过最近两轮与 skill），压缩保留最近上下文预算按可用窗口 25% 取 2000..15000（v1:28-33,118,271-315）。
- rcc：`context::fit` 估算 + 从最旧 tool 消息截短、带 `[tool output truncated]` 标记；工具表含 Edit 时宁 `ContextFull` 不截（`context.rs:151-204`）；`History::select` 依 `--history-budget` 取最近完整问答 + 本地摘录（最多 16 对 / 1024 token）（`context.rs:77-138`）；`/compact [off]` 仅切换“本地历史摘录”开关（`repl.rs:221-236`）。

**偏差/机会**

1. rcc 不做模型摘要，离线可测；以后要做必须 opt-in（明确命令 + 明确费用/失败回退），不能悄悄来。
2. `fit` 已经把“请求内旧 tool 截短 + Edit 不截断”做对了；缺的是历史层的结构化模板和 `/context` 阈值提示。
3. `History::select` 的本地摘录（1024 token）可视为微型摘要模板；字段可扩成结构化形式，为未来的模型摘要预留同一渲染格式。

**本轮决策**

- D3.1：`/context` 增加预算百分比与 60% / 80% 提示（只提示，不自动动作）。
- D3.2：`/compact` 输出改为固定结构模板（Objective / Details / Completed / Active / Blocked / Next Move / Relevant Files），仍由本地摘录生成，不新增模型调用。
- D3.3：保留“Edit 模式不截断 tool 输出”和“默认离线”两条红线；prune 与模型摘要后置。
- 遗留：结构模板字段与现有 16 对 / 1024 token 算法的映射。

## 第 4 轮 · 会话、恢复与 Hooks：done 才提交，阻断要可见

**来源**：`claurst 01:1029-1035`；`deep-dive:1291-1416,3720-3775`；yak `continuity-agent.ts:215-247,328-338`、`recovery-runtime.ts:57-100`、`run-state.ts:3-27,75-94`；rcc `session.rs:34-45,117-163`、`repl.rs:333`、`edit.rs:330-366`。

**事实**

- Claude Code：user 消息在 API 调用前写 transcript，保证中途被杀仍能 `--resume`（claurst 01:1029-1035）；transcript 是带类型 JSONL 事件（message / content_replacement / context_collapse_snapshot / file_history_snapshot / attribution_snapshot）（deep-dive:3730-3750）；`--resume` 重建 messages、文件状态缓存并重载 MCP 工具（deep-dive:3738-3770）。
- yak：RunState `pending/running/success/failed`，步骤带 attempts/lastError（run-state.ts:3-27,75-94）；`resume()` 在 state 存在时继续，`rollback()` 只允许 failed 且只恢复世界状态（recovery-runtime.ts:57-100）；session 仅完整 done 才追加（continuity-agent.ts:215-247），rollback 后 session 停在上个完整边界（328-338）。
- Hooks：事件 `PreToolUse/PostToolUse/Stop/PreCompact/...`，matcher 按工具名；stdout 返回 `HookJSONOutput`（`sync` 含 decision block/allow、reason、修改 tool input；`async` 带 taskId）；串行执行、失败可中止链（deep-dive:1291-1416）。
- rcc：`Pair{question,answer,usage,at}`，成功后 `remember`（`repl.rs:333`）；日志带外部修改检测/不完整尾行修复/lock（`session.rs:117-163`）；文件回滚是独立的 `edit::restore`（`edit.rs:330-366`），与 session 分离；无 hooks。

**偏差/机会**

1. rcc 的“成功才记 Pair + 独立文件检查点”与 yak 的“done 才提交 + rollback 只恢复世界状态”同构，不需要事件流 transcript。
2. 要加审计/恢复能力，优先给 Pair 加可选字段（工具名/结果摘要/压缩标记），不换日志格式；归入 STORE-01。
3. Hooks 依赖子进程能力，必须排在 Shell 之后；v0 只做 PreToolUse / PostToolUse / Stop。

**本轮决策**

- D4.1：会话日志保持 `Pair`；未来扩展只用可选字段 + version 迁移；不重做 transcript。
- D4.2：Hooks v0：`.rcc/hooks.json`（需 `--trust-hooks` 类开关）；命令 5s 超时、32 KiB 输出上限；PreToolUse 的 block/fail-closed，PostToolUse 只告警，Stop 结果作为 meta 消息可阻断继续；排在 Shell v0 之后。（已由 `0.2.5` 落地，见 [26 · Hooks v0](26-hooks-v0.md)；后续 `0.2.11` 追加 stdin 事件 JSON 与单 hook `timeout_ms`，见 [32](32-hooks-stdin-timeout.md)）
- D4.3：不引入自动 resume/rollback 编排；`--resume` 与 `restore` 保持人发起的显式动作。

## 第 5 轮 · 子代理、MCP 与技能发现：小边界，多隔离

**来源**：`claurst 03:778-825,1237-1252,1869-1881,2165-2171`；`opencode_tools.ts:92-204`；yak `continuity-agent.ts:67-99,226-247`、`mini-coding-agent-runtime.ts:88-166`；rcc `skills.rs`、`mcp/mod.rs`、README 的 MCP 段。

**事实**

- AgentTool：输入 description/prompt/subagent_type/model/run_in_background/mode/isolation(worktree|remote)/cwd；同步返回 `{status:"completed", result}`，异步返回 `{status:"async_launched", agentId,...}`；120s 自动转后台（claurst 03:778-825）。
- MCPTool：工具名统一 `mcp__<server>__<tool>`，`permission: passthrough`（每次都问），`maxResultSizeChars: 100_000`；另有 OAuth authenticate 与资源列举/读取工具（claurst 03:1237-1252）。
- 工具延迟加载：`shouldDefer: true` 的 schema 不进初始 prompt，由 `ToolSearch` 按关键词或 `select:<name>` 注入；`alwaysLoad: true` 强制加载（claurst 03:2165-2171）。`Skill` 是模型可调用的工具（claurst 03:1869-1881）。
- OpenCode：`resolve()` 按 agent/model/session/permission 组装工具；执行前 `plugin.trigger("tool.execute.before")`，`ctx.ask` 走 `permission.ask(...)`，输出经 `truncate.output`（MCP 资源列表截断时返回 `outputPath`）（`opencode_tools.ts:92-120,136-204`）。
- yak：`ContinuityRunResult` 把 `approval_required`、`recovery_required` 作为一等返回，调用方拿 pending 再 `resumeApproval` / `resumeRecovery`（continuity-agent.ts:67-99,226-247）；mini runtime 只组装 3 个工具 + permission runtime + continuity agent（mini-coding-agent-runtime.ts:88-166）。
- rcc：技能仅 `/skill` 显式展开（`skills.rs` 的 `discover` / `expand`）；MCP 仅内存 mock（MCP-01）；无子代理。

**偏差/机会**

1. rcc 技能显式触发更安全；若让模型可发现，先只做“名字+描述索引”，正文按调用展开，并保留 `--trust-skills`。
2. MCP 真实传输先做 stdio：动态工具要纳入第 1 轮的 `ToolSpec` 与第 2 轮的判定；每次调用 passthrough 询问；结果上限与取消交付沿用 1:1 outcome 约束。
3. 子代理 v0：同步、只读、独立上下文、回传 ≤8 KiB 摘要；不接后台、写工具、worktree。

**本轮决策**

- D5.1：子代理先做“只读同步”的可选工具（默认关闭），复用 `try_run` 的预算/校验/取消。（已由 `0.2.6` 落地，见 [27 · 只读同步子代理](27-subagent-v0.md)）
- D5.2：MCP 先 stdio，动态工具需 `ToolSpec` + `Ask` 权限 + 结果预算；HTTP/SSE 后续。（stdio 部分已由 `0.2.7` 落地，见 [28 · MCP stdio](28-mcp-stdio.md)）
- D5.3：技能保持显式 `/skill`；不自动注入项目技能正文。若做模型发现，另立设计。

## 收官 · 学习文档：把五轮收敛成一条路线

### 一、五条结论

1. rcc 的核心优势是“确定性边界”做得早：整批校验、取消优先、写单调用、Edit 不截断、done 才记 Pair。不要为模仿大 harness 而破坏。
2. 下一步最值钱的是 **Shell v0**（M4 真正开始）+ **权限判定内核**；两者先做，Hooks、子代理、MCP 才有地基。
3. 上下文先做可见/可读（`/context` 百分比、`/compact` 结构化模板），不急着引入第二次模型调用；prune/自动摘要留到有真实长会话数据时。
4. Hooks、子代理、MCP 都复用同一套 `ToolSpec` + `Allow/Ask/Deny` + outcome 1:1 契约，避免各自长特判。
5. 会话/恢复保持“人发起”：`--resume`、`restore`、`/compact` 都是显式动作；不做隐式自动恢复。

### 二、建议批次顺序（进入实现前先写设计/改前 review）

| 批次 | 内容 | 交付物 | 验收 |
|---|---|---|---|
| L1 | Shell v0（M4） | 设计 + 实现 + 测试 | 超时杀进程树；输出上限；写命令单调用；审批接入 |
| L2 | 权限判定内核 | `Decision` + rules + 拒绝计数 | 现有 189 测试全绿；CLI 行为不变 |
| L3 | 上下文可见性 + 结构化 `/compact` | 模板 + `/context` 百分比 | 不新增模型调用；Edit 不截断保留 |
| L4 | `Pair` 可选字段（可选，归入 STORE-01） | JSONL 兼容扩展 | 旧日志可读；清理策略入文档 |
| L5 | Hooks v0 | Pre/Post/Stop + JSON + 超时 | 依赖 Shell；fail-closed 有测试 |
| L6 | 只读子代理 | 同步 + 摘要回填 | 不开放写、后台、隔离工作区 |
| L7 | MCP stdio | 动态注册 + 审批 + 结果/取消预算 | 逐项关闭 MCP-01 |

### 三、明确不吸收

- Claude Code 的 auto 分类器、七级规则来源、policy settings、自动续跑 token budget、feature flags、prompt suggestion / memory extraction、swarm/team、bridge/remote、worktree 自动隔离、自动后台、OS 沙箱（Windows 本机暂不现实）。
- OpenCode 的模型摘要自动压缩（除非未来有明确的 opt-in 设计）与插件系统。
- yak harness 的全量事件流与自动 rollback 编排——只取“done 才提交 / 失败可 restore / 待确认可暂停”的思路。

### 四、引用边界

- `study/claurst-spec` 与 `study/claude-code-deep-dive.txt` 是第三方分析文本，不是原源码；`study/opencode` 是片段；`yak-agent-harness-learn` 是学习用最小实现。只学设计与取舍，不复制代码；实现时独立编写并核对许可。
- 上一轮速览见 [20-harness-study.md](20-harness-study.md)。
