# 20 · Harness 研读：从 Claude Code / OpenCode / yak harness 汲取什么

日期：2026-12-30 · 基线 `d847497`（文档轮后）· 只读研读，不改 `src/` 与 `tests/`

本地读的材料（均在 `C:\Users\ASUS\Desktop\code` 下）：

- `study/claurst-spec/01_core_entry_query.md`、`03_tools.md`、`06_services_context_state.md`：Claude Code 源码静态分析笔记。下文 `claurst 01:884` 指**笔记内行号**，不是 Claude Code 原源码行号。
- `study/claude-code-deep-dive.txt`：Claude Code 源码深度解析的 PDF 提取文本；`deep-dive:1012` 是提取文本行号，原页号见文内。
- `study/opencode/v1_session_compaction.ts`、`v2_core_compaction.ts`、`study/opencode_tools.ts`：OpenCode 压缩与工具解析的源码片段。
- `weifuwan/yak-agent-harness-learn`：`mvp/01-llm … 08-recovery` 最小实现 + `integration/01…06` 最小 Coding Agent Runtime（TypeScript）。
- 对照：本仓库 `README.md`、`docs/19-source-guide.md`、`src/`、`docs/OPEN-ITEMS.md`。

> 这里的“harness”覆盖两层：`yak-agent-harness-learn` 的 Agent Harness 学习实现，以及 Claude Code 这门“查询循环 + 工具 + 权限 + 上下文 + 扩展”的完整 harness。结论：**rcc 的循环不变量和副作用边界已经比多数教学型 harness 更严格；下一步的营养主要在运行期控制面**——权限分级与拒绝追踪、Hook 协议、上下文压缩分层、子代理边界，以及支撑它们的事件记录。

## 0. 对照总表

| 机制 | 成熟 harness 的做法 | rcc 现状 | 我们学什么（不学什么） |
|---|---|---|---|
| 查询循环 | `while` 内 compact → 模型 → 工具 → stopHooks → continue；有 maxTurns、tokenBudget、恢复上限（claurst 01:884-921、1170-1230） | `try_run` 固定 `budget`、整批校验、取消优先（`src/lib.rs:173`；`main.rs:165`） | 保留确定性预算；Stop hook 作为“阻断反馈”而不是自动续跑 |
| 工具框架 | `isConcurrencySafe` / `isReadOnly` / `isDestructive` / `checkPermissions` / `validateInput` 元数据，`buildTool` 默认 fail-safe（claurst 03:77-148）；工具池按名排序保 prompt cache（03:274-283） | `Registry::allowed` + `batch` 硬编码“写工具必须单调用、读批 `chunks(4)`”（`tools.rs:106-118,190-242`） | 扩展到 Shell/MCP/子代理前，先把并发/只读/破坏性/权限下沉成工具元数据 |
| Shell | BashTool 输入输出字段、超时、输出持久化、按权限模式分类、按 OS 沙箱（claurst 03:549-679） | M4 未开始，无 Shell 工具（README / 02-plan） | 先做前台单命令 + 硬超时 + 进程树清理 + 输出上限；沙箱/后台/流式暂缓 |
| 权限/审批 | 模式层级 + 规则来源优先级 + Denial Tracking（deep-dive 1012-1115）；yak 的 `deny > ask > allow`、无规则默认拒绝（`policy-precedence.ts:176-186,206`） | CLI flag 直接映射 `Registry`（`permissions.rs:4-66`）；六位码确认（`approval.rs:6-34`）；无模式、无持久规则、无拒绝计数 | 抽 `Allow/Ask/Deny` 判定与规则优先级；六位码仍是 Ask 的 UX；增加重复拒绝熔断 |
| 上下文/压缩 | Claude：60%/80% 预警、auto-compact、边界不切断工具、摘要预留输出（deep-dive 1595-1700）；micro-compact 与带类型 transcript（3741-3810）；OpenCode：buffer/keep-tokens、2000 字符截断、结构化摘要模板、增量合并（opencode v2:12-55,137-243），旧工具输出 prune（v1:28-33,271-315） | `context::fit` 从最旧 tool 消息截短；带 Edit 时宁可 `ContextFull`（`context.rs:151-204`）；`/compact` 用本地摘录 | 借结构化摘要模板与热/冷边界；不引入自动模型压缩调用；保留“编辑模式不截断”红线 |
| 会话/状态 | user 消息在 API 调用前就落 transcript（claurst 01:1029-1035）；transcript 是带类型的 JSONL 事件（deep-dive 3730-3750）；yak：只有完整 `done` 的 run 才写 session，pending 不回写，rollback 仅恢复工作区（`continuity-agent.ts:215-247,328-338`） | `Pair{question,answer,usage,at}` 成功后 `remember`（`session.rs:34-45`、`repl.rs:333`）；外部修改检查、尾部修复、独立锁（`session.rs:117-163`） | 已等价于 yak 的“done 才提交”；审计/恢复需要时再扩字段，不一上来重做事件流 |
| Hooks / Skills | PreToolUse/PostToolUse/Stop/PreCompact… 事件、matcher、命令 JSON 输出、环境变量注入（deep-dive 1291-1416）；Skill 是模型可调用的工具，且有 `shouldDefer` / `ToolSearch` 渐进披露（claurst 03:1869-1881、2165-2171） | 无 Hooks；技能只显式 `/skill`，需 `--trust-skills`（`skills.rs`） | Hooks 先做 3 个事件 + 超时 + JSON；技能保持显式触发，不默认把正文塞进初始 prompt |
| 子代理 / MCP | AgentTool：prompt、subagent_type、model、background、worktree 隔离，返回 `completed.result` 或 `async_launched`（claurst 03:778-825）；MCPTool 统一 `mcp__<server>__<tool>`、每次 passthrough 询问、结果上限 100k（03:1237-1252）；OpenCode 按 model/permission 解析工具集（`opencode_tools.ts:92-120`） | 无子代理；MCP 仅内存 mock 协议演示（`mcp/mod.rs`；MCP-01） | 子代理只做同步、只读、汇总回填；MCP 先 stdio 再 HTTP，动态注册 + 审批 + 结果/取消预算 |

## 1. 查询循环与停止条件

Claude Code 的循环步骤是显式的：每轮先做 tool result budget、microcompact、autocompact，再调模型、执行工具、处理 Stop hooks，最后按四个条件决定继续或退出（claurst 01:884-909）；旁边还有 max_output_tokens 重试 3 次、fallback model、reactive compact 等恢复路径（01:911-921）。Stop hook 可以把 `blockingError` 追加成一条 meta user 消息让模型继续，也可以用 `preventContinuation` 强制停（01:1110-1167）。它的 token 预算用 90% 阈值 + 连续两次增量 <500 tokens 判断“收益递减”（01:1170-1230）。

rcc 的 `try_run` 走的是另一条路：8 轮固定预算、整批校验后才派发、取消优先于预算、每个 call 必有同 ID 结果（`lib.rs:173-247`）。这是**有意做小**，也更容易做确定性测试。可借的只有“停止原因可以带阻断反馈”这一点：未来做 Stop hook 时，把 hook 的阻断文本作为普通结果进入下一轮，仍然受 8 轮总闸约束；不要借 90% + 收益递减那套自动续跑启发式。

## 2. 工具框架：把工具特性变成数据

Claude 的 `Tool` 把“是否并发安全、是否只读、是否破坏性、输入校验、权限检查、最大结果字符数、是否延迟加载”都放在工具定义上（claurst 03:77-128）；`buildTool` 的缺省值是**不知道就不并发、不知道就不只读**（03:135-148）。工具池还按名字排序再拼 MCP 工具，保证 prompt cache 稳定，并让内置工具胜过同名 MCP 工具（03:274-283）。

rcc 现在只有 5 个工具，`Registry::allowed()`、`batch()`、`read_batch()` 用 `Kind::Edit | Kind::Write` 与 `chunks(4)` 表达了同样的意图（`tools.rs:106-118,190-242`）；这在小规模下更短也更好读。但一旦接入 Shell、MCP 动态工具或子代理，“哪些能并行、哪些要审批、哪些算破坏性”不该继续长在中心 `match` 里。建议在动这些扩展前，把 `ToolSpec`（只读 / 可并发 / 破坏性 / 需要审批）提出来，未知工具采用 fail-safe 缺省；`schemas()` 保持稳定顺序。

## 3. Shell（M4）：从 BashTool 借一张清单，而不是整套产品

BashTool 的输入是 `command / timeout / description / run_in_background / dangerouslyDisableSandbox`，输出除了 stdout/stderr 还有 `interrupted`、`persistedOutputPath`、`backgroundTaskId` 等（claurst 03:549-621）；权限按模式决定要不要询问（03:596-600），POSIX 有 bwrap / sandbox-exec，Windows 没有（03:603-607）；PowerShellTool 提供同样的接口与 PS 专用分类词表（03:625-679）。

rcc 的 M4 设计可以只吸收最小一半：

- **v0 只做前台单命令**：一次调用一条命令；与 Edit/Write 同级，必须单独一轮（不跟只读工具混批）。
- **超时即硬停**：显式 `timeout_ms`，超时杀进程树并回 `Outcome::Failed` 的明确文案；取消路径同样杀进程树。
- **输出有界**：stdout/stderr 分开捕获，超限截断并标 `[truncated: shown/total]`；不把大输出写持久文件（那是后台/任务系统的需求）。
- **权限先分类**：只读命令与写命令的判别可以作为审批输入，但先做显式 `--allow-shell`（或等价 flag），不要凭正则就默认放行。
- **暂不做**：后台任务、自动转后台、交互式 shell、流式输出、POSIX 沙箱、命令语义分类器。

## 4. 权限与审批：从“能不能做”升级为“谁来判、判过几次”

Claude 的权限模式从严到宽是 `plan / default / acceptEdits / dontAsk / bypassPermissions / auto`（deep-dive 1012-1030 一带），规则来源按 `policySettings > cliArg > projectSettings > userSettings > session` 排优先级（1080 附近），并维护会话内的 Denial Tracking，用于防止反复重试被拒操作和生成拒绝原因摘要（1078 附近）。yak harness 把最小判定压成 `allow / ask / deny`，规定 `deny > ask > allow`，无规则命中时默认 `deny`（`policy-precedence.ts:176-186,206`）；`permission-runtime.ts:112-140` 在真正执行前只做“找工具 → 解析规则 → 分类”，把审批做成一等公民。

rcc 的权限是 CLI flag 到 `Registry` 的直接映射（`permissions.rs:4-66`），审批是编辑预览后输入六位数字（`approval.rs:6-34`），`Plan::apply` 依次预览、确认、拿提交锁、复查、临时文件替换、写检查点（`edit.rs:222-288`）。这套在“单文件编辑”下已经足够严；缺的只是规则层：建议先抽 `Decision::{Allow, Ask, Deny}` + `Rule`（工具、路径、是否只读），沿用 `deny > ask > allow` 和“无规则不自动放行”，把现有 flag 等价翻译成规则；六位码保留为 `Ask` 的确认 UX，不改体验；再加一个会话内的“重复拒绝”计数，模型连续三次调同一个被拒操作就直接拒绝并提示。不要照搬 auto 分类器、七级规则来源与策略中心。

## 5. 上下文与压缩：分层，并且保留“编辑不截断”

Claude Code 在上下文窗口 60% / 80% 给不同级别的预警，自动压缩触发后由模型生成摘要替换旧消息，压缩边界不切断 tool 调用、保留最近 N 轮，并为摘要输出预留最多 20k tokens（deep-dive 1595-1700）。它还区分 micro-compact 边界消息与完整压缩，transcript 里保留 `content_replacement`、`context_collapse_snapshot`、`file_history_snapshot` 等记录（deep-dive 3730-3810）。

OpenCode 的数值更直接可借：v2 默认 `buffer=20_000`、`keep=8_000` tokens，工具输出超过 2,000 字符就截断，摘要模板固定 `Objective / Important Details / Work State(Completed/Active/Blocked) / Next Move / Relevant Files`，再次压缩时把旧摘要合进新摘要（`v2_core_compaction.ts:12-55,137-158,176-243`）；v1 还会在压缩时 prune 旧工具输出：从尾部往前保留最近 40k tokens 的工具输出，更早的部分累计超过 20k 才清空，跳过最近两轮与 `skill` 输出；压缩保留最近上下文的预算按可用窗口 25% 取 `2_000..15_000`（`v1_session_compaction.ts:28-33,118,271-315`）。

rcc 现在是：`context::fit` 在超出窗口时从最旧一条 `role: tool` 消息开始截短；**只要本轮工具表里有 Edit，就宁可 `ContextFull` 也不截**（`context.rs:151-204`）；历史选择用 `History::select` 取最近完整问答并做小段本地摘录（`context.rs:77-138`）；`/compact` 也是本地摘录。建议保留“不额外调模型”的离线可测性，只把 `/compact` 的输出改成上述结构化模板（本地生成），并在 `/context` 里加预算百分比；不要把自动模型摘要、micro-compact 边界写进 v0。

## 6. 会话与恢复：rcc 已站在 yak 这一侧

Claude Code 在调 API 前就把 user 消息写进 transcript，保证中途被杀也能 `--resume`（claurst 01:1029-1035），transcript 是带类型的 JSONL 事件（deep-dive 3730-3750）。yak harness 的取舍相反但更接近我们：session 只在一个 run 完整 `done` 时追加消息；`approval_required` / `recovery_required` 的 pending 不回写；rollback 只恢复工作区，session 仍停在上一个完整事实边界（`continuity-agent.ts:215-247,328-338`）。

rcc 的 `Pair{question,answer,usage,at}` + 成功后 `Session::remember`（`session.rs:34-45`；`repl.rs:333`）正是“done 才提交”；`Log::record` 已有外部修改检查、不完整尾行修复、单会话锁（`session.rs:117-163`）。所以**不要为了像 Claude Code 就重做 transcript**。若后续需要审计或更细的恢复，优先考虑在 `Pair` 上向后兼容地加可选字段（如本轮工具名/结果摘要、压缩标记），并同时回答 STORE-01 的明文清理策略。

## 7. 扩展面：Hooks、Skills、MCP、子代理

**Hooks。** Claude Code 的事件覆盖 `PreToolUse / PostToolUse / Stop / PreCompact / PostCompact / SessionStart / Notification / SubagentStop` 等；配置用 `matcher` 匹配工具名，命令通过环境变量拿到会话/工具输入，stdout 返回 JSON，`decision: "block"` 可阻断，按顺序串行执行（deep-dive 1291-1416）。rcc 若做 v0：`.rcc/hooks.json`（需信任）、只支持 `PreToolUse / PostToolUse / Stop`，每条命令 5s 超时 + 输出上限；PreToolUse 失败按 fail-closed 拒绝，PostToolUse 失败只告警；依赖 M4 的进程管理，所以排在 Shell 之后。

**Skills 与延迟加载。** Claude 把 Skill 作为模型可调用的工具（claurst 03:1869-1881），并用 `shouldDefer` + `ToolSearch` 把不常用工具的 schema 留在初始上下文之外（03:2165-2171）。rcc 的 `/skill` 是显式触发，适合“人确认后再注入”的威胁模型；如果以后让模型自己发现技能，只注入名字+描述，正文在调用时展开，并继续要求项目技能 `--trust-skills`。

**MCP。** Claude 每个服务器工具名统一成 `mcp__<server>__<tool>`，默认 `passthrough`（每次都问），结果上限 100k（claurst 03:1237-1252）；OpenCode 按 `model / provider / permission` 解析可用工具，并在执行前后触发插件与 `permission.ask`（`opencode_tools.ts:92-120`）。rcc 的 MCP-01 已经列清边界：真实传输、动态注册、schema 校验、审批、结果预算、远端取消交付。建议先做 stdio，动态工具加进 `Registry` 时统一走 `Allowed/Ask` 判定和 64 KiB 级的上限，再谈 HTTP。

**子代理。** Claude 的 AgentTool 支持 `subagent_type`、模型别名、后台、worktree 隔离，返回 `completed.result` 或 `async_launched`（claurst 03:778-825）。rcc 的 v0 只做同步、只读子代理：独立上下文窗口（自己的 `try_run`），继承只读快照与权限，最后只回一段有上限的摘要；写工具、后台、worktree、team/swarm 全部不碰。

## 8. 建议的下一批（按投入产出排序）

| 顺序 | 批次草案 | 范围 | 验收 / 红线 |
|---|---|---|---|
| 1 | Shell v0（M4 第一步） | 前台单命令、硬超时、进程树、输出上限、显式开关 + 审批 | 写命令不得与只读批并行；超时/取消必杀进程树；不半截回填 |
| 2 | 权限判定内核 | `Allow / Ask / Deny` + `deny > ask > allow` + 会话拒绝计数 | 现有 189 项测试全绿且 CLI 行为不变 |
| 3 | 压缩与上下文可见性 | 结构化 `/compact` 模板、`/context` 百分比预警 | 不新增模型调用；Edit 可用时绝不截断 tool 消息 |
| 4 | `Pair` 扩展（可选） | 工具摘要、压缩标记等可选字段 | 兼容旧日志；同步回答 STORE-01 明文策略 |
| 5 | Hooks v0 | PreToolUse / PostToolUse / Stop + 超时 + JSON 输出 | 依赖 Shell；PreToolUse fail-closed |
| 6 | 只读子代理 | 独立上下文 + 摘要回填 | 不开放写工具、后台、worktree |
| 7 | MCP 真实 stdio | 动态注册、审批、结果与取消预算 | 逐条关闭 MCP-01 |

> 研读材料的性质说明：`claurst-spec` 与 `claude-code-deep-dive.txt` 是第三方对 Claude Code 的分析文本，`yak-agent-harness-learn` 是学习用最小实现，`study/opencode` 是源码片段。本文只记设计观察与取舍，不复制上游代码；真要做同类能力时仍按 [04-research](04-research.md) 的规则独立实现并核对许可。更细的五轮学习记录见 [21-harness-5-rounds](21-harness-5-rounds.md)。
