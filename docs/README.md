# 文档分层导航

> **先看这一条**：当前“还有什么没解决 / 边界在哪”只以 [OPEN-ITEMS.md](OPEN-ITEMS.md) 为准；其它阶段文档与审查记录是当时快照，正文保留不删。使用说明以 [../README.md](../README.md) 为准。

## 1. 当前权威层（先看这一层）

| 文档 | 用途 |
|---|---|
| [../README.md](../README.md) | 用户入口：功能、三步上手、命令、环境变量、已知限制 |
| [OPEN-ITEMS.md](OPEN-ITEMS.md) | 当前未结事项唯一清单（CR-008 / REL-01/02 / FS-01 / STORE-02 / RUN-01 / MCP-02 / TERM-01 / SH-01 / PERM-03 / CTX-01 / HOOK-02 / SUBAGENT-01） |
| [19b-module-map.md](19b-module-map.md) | 源码模块地图：模块 → 一句话职责 → 关键符号，**不写行号**；带行号的历史导读见 [19-source-guide.md](19-source-guide.md) |
| [QUALITY.md](QUALITY.md) | 质量检查与发布约定（verify / 覆盖率 / 并发 / 打包 / 变异） |
| [03-acceptance.md](03-acceptance.md) | 验收案例 A01–A12 与各阶段验收结论 |
| [02-plan.md](02-plan.md) | 分阶段实施计划 M0–M4 与执行状态 |

## 2. 学习与设计（按时间读）

- [01-learning.md](01-learning.md) — 从一次工具调用学习 Rust
- [19-source-guide.md](19-source-guide.md) — 历史快照（已从权威层降级）：`0.2.0-dev.9`（`c49f2ca`）基线的带行号源码导读，行号与模块计数已过期，只作学习材料；当前模块地图见 [19b](19b-module-map.md)
- [04-research.md](04-research.md) — Java、Codex、Goose 源码比较
- [05-srs.md](05-srs.md) — M1 需求规格
- [06-adr.md](06-adr.md) — M1 架构决策记录
- [07-m2.md](07-m2.md) — M2 研究和验收合同
- [08-rounds.md](08-rounds.md) — M2 20 轮记录
- [20-harness-study.md](20-harness-study.md) — Harness 源码研读：Claude Code / OpenCode / yak harness 对照与可吸收点
- [21-harness-5-rounds.md](21-harness-5-rounds.md) — Harness 五轮学习：查询循环 / 权限 / 压缩 / 会话与 Hooks / 子代理与 MCP 的决策收敛

## 3. 阶段记录（R21–R220）

- [09-search.md](09-search.md) — R21–40 只读仓库理解
- [10-edit.md](10-edit.md) — R41–60 经确认的单文件修改
- [11-session.md](11-session.md) — R61–80 交互会话与上下文预算
- [12-quality.md](12-quality.md) — R81–100 候选版质量
- [13-terminal.md](13-terminal.md) — R101–120 内联终端与流式输出
- [14-context.md](14-context.md) — R121–140 请求上下文与项目指令
- [15-providers.md](15-providers.md) — R141–160 双协议与模型切换
- [16-skills.md](16-skills.md) — R161–180 显式技能与本地知识
- [17-reliability.md](17-reliability.md) — R181–200 可靠性复核
- [18-mcp.md](18-mcp.md) — R201–220 MCP 进程内协议验证
- [22-shell-v0.md](22-shell-v0.md) — M4 第一步/L1：Shell v0 授权、审批、超时与进程树清理
- [23-permission-kernel.md](23-permission-kernel.md) — L2：Allow/Ask/Deny 权限判定内核与连续拒绝计数
- [24-context-hints-template.md](24-context-hints-template.md) — L3：`/context` 百分比预警与结构化本地压缩模板
- [25-session-metadata.md](25-session-metadata.md) — L4/STORE-01：Pair 可选元数据（tools / result_summary / compressed）与清理保留策略
- [26-hooks-v0.md](26-hooks-v0.md) — L5：Hooks v0（PreToolUse / PostToolUse / Stop、显式信任、5 s / 32 KiB、fail-closed 与 meta 重试）
- [27-subagent-v0.md](27-subagent-v0.md) — L6：只读同步子代理（`Subagent`、`--allow-subagent`、独立上下文、8 KiB 摘要与边界）
- [28-mcp-stdio.md](28-mcp-stdio.md) — L7：MCP stdio、Agent 动态工具（`--mcp-config`）、审批、16 KiB 结果预算与远端取消
- [29-permission-rules.md](29-permission-rules.md) — PERM-01/02：`--rules FILE` 参数级规则、allow/ask/deny、硬下限与审批跳过边界
- [30-permission-path-filter.md](30-permission-path-filter.md) — PERM-02 收口：`Glob`/`Grep` 按实际候选文件路径过滤（Deny 隐藏 / Allow 白名单）
- [31-project-rules.md](31-project-rules.md) — PERM-03：`--trust-rules DIR` 项目 `.rcc/rules.json` 安全加载、与 `--rules` 合并与聊天撤销
- [32-hooks-stdin-timeout.md](32-hooks-stdin-timeout.md) — HOOK-02：Hooks v0.2 stdin 事件 JSON（≤16 KiB）与单 hook `timeout_ms`
- [33-user-rules.md](33-user-rules.md) — PERM-03：用户级 `~/.rcc/rules.json` 自动加载与三来源合并
- [34-session-save-fallback.md](34-session-save-fallback.md) — STORE-02：会话存储写失败降级为内存继续交互（完整性错误保持失败闭合）
- [35-rules-audit.md](35-rules-audit.md) — PERM-03：权限审计日志 `--rules-audit FILE`、JSONL 决策记录与写失败闭合
- [36-hook-input-rewrite.md](36-hook-input-rewrite.md) — HOOK-02：Hooks v0.3 `PreToolUse` `updated_input` 输入改写与重新授权
- [37-subagent-usage.md](37-subagent-usage.md) — SUBAGENT-01：子代理 token/缺失计数计入父 `/usage` 与持久化 Pair
- [38-hook-total-timeout.md](38-hook-total-timeout.md) — HOOK-02：Hooks 总时长预算 `total_timeout_ms`（`0.3.51` 起同一问题内跨事件与同批调用共享，仅计 hook 运行时长）
- [39-session-save-retry.md](39-session-save-retry.md) — STORE-02：`/save` 人发起重试落盘，首次创建失败新建、续写失败追加，成功恢复常规落盘
- [40-rust-advantage.md](40-rust-advantage.md) — 同机对照：启动 / 峰值内存 / 体积 / 搜索吞吐（rcc vs jcc native vs jcc jar），缺测项与优势兑现记录（搜索并行化已由 `0.3.5` 落地，模型摘要 opt-in 已由 `0.3.6` 落地）
- [41-roadmap.md](41-roadmap.md) — 路线图：L8–L12 批次表、0.4.0 / 1.0.0 触发条件与明确不做
- [42-compact-user-words.md](42-compact-user-words.md) — CTX-01：`/compact` 的 Details 段用户原话优先逐字（≤256 token），极小预算回退旧 cap，答案仍截断
- [43-tool-descriptions.md](43-tool-descriptions.md) — L8：七条工具描述改为能力导向（能力 / 何时用 / 怎么组合 / 注意事项）+ 参数说明，每条文案的代码出处核对表
- [44-rcc-md-default.md](44-rcc-md-default.md) — L9：`--root DIR` 下根目录 `RCC.md` 默认注入、`RCC_NO_RCC=1` 关闭、`/doctor` 来源与大小、解除 `--allow-edit` 互斥与安全边界
- [45-skills-discoverable.md](45-skills-discoverable.md) — L10：模型可发现技能的名字 + 描述系统索引、`Skill` 只读工具按调用展开正文（≤32 KiB）、索引 4 KiB 上限、未信任目录不进索引、编辑/Shell 关闭与子代理不开放
- [46-search-parallel.md](46-search-parallel.md) — L11：`WalkBuilder::build_parallel()` 并行扫描、分层 `.gitignore` 规则缓存、确定性排序、取消映射 `WalkState::Quit`、原子计数/预算与搜索/文件常量描述守卫
- [47-cascade-compaction.md](47-cascade-compaction.md) — L12：三级级联压缩（旧工具输出截短 → 本地模板摘录 → 显式 `/compact model` opt-in 模型摘要）、`Objective` 完整 Q 时省略、摘要输入/输出边界、失败回退与用量待记
- [48-model-summary-merge.md](48-model-summary-merge.md) — CTX-01 续：`/compact model` 增量合并已有摘要（`Previous summary` + 新增旧 pair）、无新 pair 不调用、合并失败保留旧摘要、prompt 预算与 `accept_real.py` R10（未实跑）
- [49-model-summary-refresh.md](49-model-summary-refresh.md) — CTX-01 续：`/compact model refresh` 显式刷新（失败保留旧摘要/无旧 pair 不调用）、`/context` 的 `summary_pairs/summary_tokens/summary_used` 可观测字段与 `accept_real.py` R11（未实跑）
- [50-state-checkpoint-durability.md](50-state-checkpoint-durability.md) — FS-01 第一批：检查点 staging + `persist_noclobber` 原子发布、提交锁内清理遗留 `.rcc-stage-*`、强杀锁释放/只读目标/遗留 staging 回归
- [51-session-export.md](51-session-export.md) — STORE-02 第一批：`/export PATH` 固定 Markdown 导出到新文件（`create_new` 拒绝覆盖/链接）、空路径/缺失父目录错误、`--no-save` 与降级会话可导出
- [52-session-prune.md](52-session-prune.md) — STORE-02 第二批：`/sessions prune KEEP` 手动清理当前目录旧会话，最近优先保留 KEEP、当前会话保护、删除前 `try_lock` 跳过忙碌、不删 `.lock`/检查点/其它目录
- [53-mcp-stderr.md](53-mcp-stderr.md) — MCP-02 第一批：stdio 子进程 stderr 后台采集 2 KiB 尾部、仅协议/调用失败时输出净化后的 ≤512 字符 `MCP stderr:` 诊断、成功路径不转发
- [54-sessions-prune-cli.md](54-sessions-prune-cli.md) — STORE-02 第三批：非交互 `rcc sessions prune KEEP`（0..=100000，复用 `session::prune`、忙碌跳过、不删 `.lock`/检查点/其它目录、非法参数退出码 2）
- [55-user-rules-disable.md](55-user-rules-disable.md) — PERM-03 第一批：`RCC_NO_USER_RULES` 禁用开关（`1` 跳过用户规则且不读取校验、`0`/缺省保持、其它值联网前退出码 2）
- [56-permission-result-audit.md](56-permission-result-audit.md) — PERM-03 第二批：`--rules-audit` 预检记录加 `phase=precheck`，`finish` 追加 `phase=result`（`status` 来自 Outcome），结果写失败仅告警
- [57-export-streaming.md](57-export-streaming.md) — STORE-02 第四批：`/export` 改用 `BufWriter` 分段流式写出 Markdown，输出字节/`create_new` 防覆盖/错误清理不变
- [58-rule-source-audit.md](58-rule-source-audit.md) — PERM-03 第三批：`RuleSource` 来源标签、`explain_call` 命中规则、预检审计 `rule_source`/`rule_match` 与优先级边界
- [59-sessions-prune-dry-run.md](59-sessions-prune-dry-run.md) — STORE-02 第五批：`rcc sessions prune KEEP --dry-run` 计数预览、同口径忙碌跳过、不删文件与边界
- [60-interactive-prune-dry-run.md](60-interactive-prune-dry-run.md) — STORE-02 第六批：交互 `/sessions prune KEEP --dry-run` 计数预览、复用 `prune_dry_run` 与当前会话保护、Usage 兼容前缀
- [61-audit-rotation.md](61-audit-rotation.md) — PERM-03 第四批：审计文件 `<FILE>.lock` 跨进程锁、`RCC_AUDIT_ROTATE_BYTES` 单备份轮转 `.1`、默认关闭与失败闭合边界
- [62-approval-audit.md](62-approval-audit.md) — PERM-03 第五批：结果记录 `approval`（`auto`/`confirm`/`none`）、`pending_approval` FIFO 队列与边界
- [63-mcp-stderr-head-tail.md](63-mcp-stderr-head-tail.md) — MCP-02 第二批：stderr 前 1 KiB + 后 1 KiB 捕获、输出前 256 + `...` + 后 253（≤512）、触发条件不变
- [64-mcp-stderr-timeout.md](64-mcp-stderr-timeout.md) — MCP-02 第三批：`MCP stderr:` 输出条件扩展 `Timeout`/`Cancelled`、`Declined`/成功仍不打印、错误语义不变
- [65-hooks-truncation-marker.md](65-hooks-truncation-marker.md) — HOOK-02 第三批：`clamp` 超限追加 `…[truncated]`、env 1024 / stdin 3800 共用、未超限不变与边界
- [66-read-deny-filter-search.md](66-read-deny-filter-search.md) — PERM-03 第六批：`Read` Deny 自动过滤 `Glob`/`Grep` 候选路径、Read Allow 不充当白名单与边界
- [67-github-actions-matrix.md](67-github-actions-matrix.md) — REL-01 跨平台验证基座：GitHub Actions Ubuntu/macOS 矩阵、`verify.py` + Ubuntu coverage、跨平台测试 `close_stdin` 修复与 CI 实测
- [68-real-acceptance-rerun.md](68-real-acceptance-rerun.md) — REL-01 真实模型验收重跑：第三方中转（One-API 兼容）端点 OpenAI 兼容协议 R1–R11 全量 11/11（含 R9/R10/R11 首次通过）、边界与密钥脱敏
- [69-shell-sandbox.md](69-shell-sandbox.md) — SH-01 Shell 沙箱第一批：`--sandbox`、Windows Job Object（512 MiB/32 进程/无竞态启动）、Linux Landlock 写隔离、平台边界与测试
- [70-low-integrity-sandbox.md](70-low-integrity-sandbox.md) — SH-01 Shell 沙箱第二批：Windows Low 完整性写隔离（受限令牌 + `CreateProcessAsUserW`、root 标签降 / 还原、`TEMP` 重定向）、实测事实与已知边界
- [71-linux-sandbox-tmpdir.md](71-linux-sandbox-tmpdir.md) — SH-01 Shell 沙箱第三批：Linux 沙箱临时目录（平台无关 `Guard`、`TMPDIR` / `TMP` / `TEMP` 指进 root）、本机容器实测与未实测项、已知边界
- [72-windows-output-codepage.md](72-windows-output-codepage.md) — SH-01 Shell 沙箱第四批：Windows Shell 输出的代码页解码（UTF-8 快路径、控制台输出代码页 → OEM → ANSI 严格回退）、实测事实与已知边界
- [73-prune-lock-reclaim.md](73-prune-lock-reclaim.md) — STORE-02 第七批：会话清理回收 `.lock` 侧车（删除会话连带侧车、真实清理回收无主侧车、`try_lock` 跳过忙碌、`--dry-run` 不动文件）
- [74-audit-failure-message.md](74-audit-failure-message.md) — PERM-03 第七批：结果审计记录失败原因（仅 `status=failed` 附 `message`、`audit_clamp` 截 256 字符、不记参数与正文）
- [75-windows-console-window.md](75-windows-console-window.md) — TERM-01 第一批：Windows 控制台窗口归因（后台子进程缺 `CREATE_NO_WINDOW`）、五个进程创建点、`DETACHED_PROCESS` 宿主复现与修前修后窗口计数、两条契约测试
- [76-release-signing.md](76-release-signing.md) — REL-02 发布签名：minisign（Ed25519）密钥位置与 ACL、`scripts/sign_release.py`、用户侧校验命令、轮换与吊销约定、gh / Gitee 上传的自动化边界
- [77-code-page-fallback-policy.md](77-code-page-fallback-policy.md) — SH-01 第五批：代码页回退策略定稿（截断的 UTF-8 仍按 UTF-8、回退候选只留 `cmd.exe` 写出的代码页与双字节 OEM / ANSI、单字节代码页附说明行、末尾半个字符不丢整段）、实测事实与已知边界
- [78-test-suite-console-window.md](78-test-suite-console-window.md) — TERM-01 第二批：测试套件不再开控制台窗口（5 个取消用例改用无窗口的私有控制台、会启动进程的 9 个脚本经共用模块 `scripts/windowless.py` 在无控制台宿主下重启、标准流显式传递）
- [79-mcp-stdout-bound.md](79-mcp-stdout-bound.md) — MCP-02 第四批：stdio 响应读取上限（每个服务器进程 4 MiB、越界即协议错误、上限加在启动处覆盖三处调用点）
- [80-windows-checkpoint-dir-sync.md](80-windows-checkpoint-dir-sync.md) — FS-01 第二批：Windows 检查点目录同步（`FILE_FLAG_BACKUP_SEMANTICS` 打开目录句柄 + `sync_all`、`sync_dir` 返回是否成功并由单测覆盖、不加 FFI 与依赖）
- [81-checkpoint-publish-fail-closed.md](81-checkpoint-publish-fail-closed.md) — FS-01 第三批：检查点发布失败闭合（`publish` 抽取、`persist_noclobber` 失败与 `sync_dir` 失败统一 `STORAGE`、失败时删除刚发布的检查点、句柄/ACL 双守卫测试）
- [82-cancel-race-tests.md](82-cancel-race-tests.md) — CR-008 收口：取消竞态专测（tokio 信号锁存探针定论、Edit 提交段 / 非 TTY 审批 / 只读批次执行中三窗口、产品源码零改动）
- [83-third-party-license-texts.md](83-third-party-license-texts.md) — REL-02 第一批：第三方许可全文收录（`licenses/` 旁车 + `manifest.json` SHA-256 锚定、`third_party.py` 失败闭合校验与 `--check`、`THIRD-PARTY.md` 196 crate 正文全覆盖）
- [84-project-rules-auto-discovery.md](84-project-rules-auto-discovery.md) — PERM-03：项目规则 deny-only 自动发现（`--root` 自动读取 `DIR/.rcc/rules.json`、仅接受 deny 规则、allow/ask 须显式 `--trust-rules`、`RCC_NO_PROJECT_RULES` 开关失败闭合）
- [85-rule-hit-enumeration.md](85-rule-hit-enumeration.md) — PERM-03：权限规则全量命中枚举（预检审计附加字段 `rule_matches`、按 user → cli → project 加载顺序列出全部命中、胜出规则字段不变、Glob/Grep 调用级为空数组）
- [86-audit-multi-generation-rotation.md](86-audit-multi-generation-rotation.md) — PERM-03：审计日志多代轮转（`RCC_AUDIT_ROTATE_GENERATIONS=1..=16`、缺省 1 保持单备份、预校验全部备份槽、逆序改名保留 N 代、非法值联网前退出 2；不压缩）
- [87-session-prune-older-than.md](87-session-prune-older-than.md) — STORE-02：会话按龄手动清理（CLI 与交互 `prune KEEP [--dry-run] [--older-than DAYS]`、`DAYS` 1..=36500、只删最后一条记录早于 cutoff 的候选、保留最新 KEEP 与当前会话、忙碌跳过；不自动过期）
- [88-subagent-ask-rules.md](88-subagent-ask-rules.md) — PERM-03：`Subagent` 规则的 `ask` 审批（Ask 命中先打印有界转义 prompt 预览并复用六位确认；默认 `--allow-subagent` 仍为不询问的 `Allow`；`Read`/`Glob`/`Grep`/`Skill` 仍拒绝 `ask`）
- [89-f2-paste-overflow.md](89-f2-paste-overflow.md) — TERM-01：F2 粘贴模式超限整笔回滚（进入 F2 时快照草稿、超限恢复并忽略后续插入直到 Enter 清提示；非 F2 括号粘贴不变）
- [90-mcp-handshake-esc.md](90-mcp-handshake-esc.md) — MCP-02：MCP 握手与列表阶段 ESC 取消（`request` 增加 `interactive` 开关并抽出 `request_cancelable`；增强终端 `call_stdio` 的初始化握手与 `tools/list` 响应 ESC，CLI/启动发现/非 TTY 保持 false，`call_tool` 与 close 不变）
- [91-session-save-as.md](91-session-save-as.md) — STORE-02：会话另存快照与按路径恢复（`/save PATH` 原子新建快照、拒绝覆盖/空会话/`--no-save`；`--resume PATH`/`/resume PATH` 恢复并追加写回快照；侧车锁 `<PATH>.lock`、cwd 校验、不进 `/sessions` 不被 prune）
- [92-shared-hook-budget.md](92-shared-hook-budget.md) — HOOK-02：同一问题内共享 hook 总预算（`Hooks` 持有 `ChainBudget`，Pre/Post/Stop 与同批多调用共享，只按 hook 实际运行时长扣减；`total_timeout_ms` 缺省仍不限）
- [93-subagent-description.md](93-subagent-description.md) — SUBAGENT-01：子代理可选 `description` 标签（1 到 120 个 Unicode 字符、无控制字符；仅在 Ask 审批预览显示，不参与规则匹配、审批标签或子代理上下文）
- [94-shell-output-cap.md](94-shell-output-cap.md) — SH-01：Shell/hook 合并输出总量上限（每次命令 stdout+stderr 共享 4 MiB 硬上限，超过即终止进程树并返回失败；4 MiB 以内仍按每流 32 KiB 保留并截断）
- [95-result-denial-reason.md](95-result-denial-reason.md) — PERM-03：拒绝结果的原因入审计（结果记录仅对 `status=denied` 写入封闭 `reason`：`base_deny`/`rule_deny`/`repeated_denial`/`audit_failed`/`read_unavailable`/`execution_deny`；预检与其他状态不变，denied 仍不写 `message`）
- [96-allow-always-approval.md](96-allow-always-approval.md) — PERM-03：同一问题内的 allow-always 审批记忆（确认码后加 `!` 只在当前问题的 `Registry` 内记住该精确调用，跳过后续确认但保留预览；`approval:"remembered"`，首问 Always 仍记 `confirm`，不跨问题、不写规则、不越过 Deny/CLI 下限/重复拒绝）
- [97-chained-hook-input.md](97-chained-hook-input.md) — HOOK-02：PreToolUse 改写链的输入衔接（每个调用从原始 `hook_input` 起步，每步改写经原工具 `tools::parse` 与 `hook_input` 规范化后传给后续匹配 hook；中间非法立即失败闭合，后续 hook 不运行；批量阻断文案、预算与权限边界不变）
- [98-subagent-project-preferences.md](98-subagent-project-preferences.md) — SUBAGENT-01：子代理继承 RCC.md 项目偏好（`Registry::readonly_child` 把父已加载的 `instructions` 复制进子注册表，子请求开头带与父相同的 `Project preferences from RCC.md` 用户消息；父未加载或 `RCC_NO_RCC=1` 时子请求仍只有 `prompt`；不重新读盘、不注入技能索引、不扩权限、不改审批/审计/预算）
 - [99-mcp-argument-rules.md](99-mcp-argument-rules.md) — PERM-03：Mcp 规则按参数约束（`Mcp` 规则可带可选 `arguments`：参数名 → glob，仅 `Mcp`、1..8 个、值必须是字符串；字符串原样、数字/布尔按 JSON 文本匹配，`null`/数组/对象永不匹配；全部列出参数命中且工具名命中才算规则命中，未列出参数忽略；优先级 Deny > Ask > Allow、审批预览、连续拒绝计数与审计口径不变，隐式项目 deny 规则同样可用）
  - [100-shell-stdin.md](100-shell-stdin.md) — SH-01：Shell 可选 `stdin`（≤16384 字节、无 NUL，经管道一次性写入子进程；预览 `stdin <shown>` 行；`--sandbox` 下所有平台在预览前拒绝；审批记忆键含 `stdin`，hook_input/规则/审计仍只看 `command`）
  - [101-read-ask-rules.md](101-read-ask-rules.md) — PERM-03：`Read` 规则的 `ask` 审批（命中时读取前打印 `READ <path>` 并六位确认，`!` 记忆同样适用，拒绝返回 `Declined` 且不读；`Ask` 调用的 precheck 延后到确认循环内，审计 `approval` 反映 `remembered`；`Glob`/`Grep`/`Skill` 仍拒绝 `ask`）
  - [102-user-prompt-submit-hook.md](102-user-prompt-submit-hook.md) — HOOK-02：第四个 hooks 事件 `UserPromptSubmit`（模型请求前 fail-closed 闸门；只放行/拒绝，不改写/不附加上下文）

## 4. 审查与复核（review/）

总索引：[review/00-index.md](review/00-index.md)

| 批次 | 范围 | 入口 |
|---|---|---|
| 第一批 `0.2.0-dev.6` | 01 循环 · 02 文件/会话 · 03 协议/终端 · 04 内存 · 05 并发 · 06 预算 · 07 测试 · 08 架构/发布 | [review/01-agent-loop.md](review/01-agent-loop.md) … [08-architecture.md](review/08-architecture.md) |
| 第二批 `0.2.0-dev.7` | 09 文件提交 · 10 恢复 · 11 取消 · 12 会话压力 · 13 协议 · 14 架构 · 15 变异 · 16 发布 | [09-file-commit.md](review/09-file-commit.md) … [16-release.md](review/16-release.md) |
| 第三批 `0.2.0-dev.8` | 17 上下文 · 18 会话 · 19 流 · 20 编辑 · 21 工具 · 22 审批 · 23 驻留 · 24 发布 | [17-context.md](review/17-context.md) … [24-release.md](review/24-release.md) |
| 文档轮 `0.2.0-dev.9` | README 重构与源码导读的改前 / 改后复核 | [25-doc-round.md](review/25-doc-round.md) |
| Shell v0 `0.2.1` | L1 Shell：授权 / 审批 / 超时 / 进程树清理的改前 / 改后复核 | [26-shell-v0.md](review/26-shell-v0.md) |
| 权限内核 `0.2.2` | L2 权限：Allow/Ask/Deny 规则、flag 翻译、连续拒绝计数的改前 / 改后复核 | [27-permission-kernel.md](review/27-permission-kernel.md) |
| 上下文模板 `0.2.3` | L3 上下文：百分比提示、七字段本地模板与自适应预算的改前 / 改后复核 | [28-context-hints-template.md](review/28-context-hints-template.md) |
| 会话元数据 `0.2.4` | L4 Pair 可选字段、空字段省略、旧日志兼容与清理策略的改前 / 改后复核 | [29-session-metadata.md](review/29-session-metadata.md) |
| Hooks v0 `0.2.5` | L5 显式信任、配置校验、Pre 失败关闭、Post 告警与 Stop meta 重试的改前 / 改后复核 | [30-hooks-v0.md](review/30-hooks-v0.md) |
| 只读子代理 `0.2.6` | L6 默认关闭、只读子注册表、独立上下文、8 KiB 摘要与不可递归/预算边界的改前 / 改后复核 | [31-subagent-v0.md](review/31-subagent-v0.md) |
| MCP stdio `0.2.7` | L7 stdio 传输、外部 schema 校验、动态注册/审批、16 KiB 结果预算与远端取消通知的改前 / 改后复核 | [32-mcp-stdio.md](review/32-mcp-stdio.md) |
| 权限规则文件 `0.2.8` | 参数级 glob、CLI 硬下限、Deny 优先、Edit/Write/Shell/Mcp 跳过审批与子代理继承的改前 / 改后复核 | [33-permission-rules.md](review/33-permission-rules.md) |
| 搜索路径过滤 `0.2.9` | `Glob`/`Grep` 逐实际候选路径过滤、Allow 白名单、取消检查与只读继承的改前 / 改后复核 | [34-permission-path-filter.md](review/34-permission-path-filter.md) |
| 项目规则信任 `0.2.10` | `.rcc/rules.json` 安全加载、显式 `--trust-rules`、合并最严格优先与聊天撤销的改前 / 改后复核 | [35-project-rules.md](review/35-project-rules.md) |
| Hooks stdin 与超时 `0.2.11` | stdin 事件 JSON 有界传递、环境变量兼容、写线程/进程树清理与单 hook `timeout_ms` 校验的改前 / 改后复核 | [36-hooks-stdin-timeout.md](review/36-hooks-stdin-timeout.md) |
| 用户级规则 `0.2.12` | `~/.rcc/rules.json` 自动加载、缺失即空、链接/大小/JSON 校验与三来源合并的改前 / 改后复核 | [37-user-rules.md](review/37-user-rules.md) |
| 会话保存降级 `0.2.13` | 仅存储类错误转内存继续、完整性错误保持退出码 2、降级后不新建会话的改前 / 改后复核 | [38-session-save-fallback.md](review/38-session-save-fallback.md) |
| 权限审计日志 `0.2.14` | 每次 precheck 追加 JSONL、目标截断、启动路径校验与写失败闭合的改前 / 改后复核 | [39-rules-audit.md](review/39-rules-audit.md) |
| PreToolUse 输入改写 `0.2.15` | 同工具 `updated_input` 解析、权限/审计后置、last-wins 与非法参数整批阻断的改前 / 改后复核 | [40-hook-input-rewrite.md](review/40-hook-input-rewrite.md) |
| 子代理用量 `0.2.16` | 子代理 token/缺失计数汇入父 `/usage`、`Usage::merge` 饱和累加且不覆盖父 `last` 的改前 / 改后复核 | [41-subagent-usage.md](review/41-subagent-usage.md) |
| Hooks 链总预算 `0.2.17` | `total_timeout_ms` 范围校验、单链剩余预算截短、Pre/Stop fail-closed 与 Post 单条告警停止链的改前 / 改后复核 | [42-hook-total-timeout.md](review/42-hook-total-timeout.md) |
| 会话保存重试 `0.2.18` | 续写失败保留 `Log`、`persisted` 游标防重复、A/B 两路径、部分成功推进与外改失败闭合的改前 / 改后复核 | [43-session-save-retry.md](review/43-session-save-retry.md) |
| 压缩摘录保真 `0.3.1` | `Q` 脱离选择器 `cap`、超长粘贴仍界于 256、极小预算回退旧 `cap`、覆盖数不变与 `Objective` 冗余观察的改前 / 改后复核 | [44-compact-user-words.md](review/44-compact-user-words.md) |
| 工具描述能力化 `0.3.2` | 七条文案逐条对照代码的事实核对（含一条核实后否决）、按授权模式实测的 token 增量、上限 / 短语 / 数字跟随常量守卫、“应用后必须重新 `Read`”新测试与提交前真实模型 8/8 的改前 / 改后复核 | [45-tool-descriptions.md](review/45-tool-descriptions.md) |
| `RCC.md` 默认注入 `0.3.3` | 自动加载与关闭开关、`/doctor` 来源与大小、解除与 `--allow-edit` 互斥、链接/重解析点/大小/UTF-8 拒绝、系统提示权限边界、日志不外泄与 `--root` 单独使用的语义变更复核 | [46-rcc-md-default.md](review/46-rcc-md-default.md) |
| Skills 模型可发现 `0.3.4` | 系统提示索引与未信任目录隔离、`Skill` 按调用展开/歧义/错误、索引 4 KiB/正文 32 KiB/上下文预算、双协议、`/skills` 不变、编辑/Shell 关闭与子代理不开放的改前 / 改后复核 | [47-skills-discoverable.md](review/47-skills-discoverable.md) |
| 搜索并行化 `0.3.5` | `WalkBuilder::build_parallel()`、自定义过滤与 `.gitignore` 规则缓存、深度/预算/原子计数、排序一致性、取消 `WalkState::Quit`、常量描述守卫、三组 corpus 扫描 4.13–4.55× 与五命令逐字节一致的改前 / 改后复核 | [48-search-parallel.md](review/48-search-parallel.md) |
| 级联压缩 `0.3.6` | 三级级联边界、`/compact model` 无工具摘要与失败回退、`Objective` 完整 Q 时省略/长 Q 保留、OpenAI/Anthropic 回环、摘要用量待记与 `accept_real.py` R9（未实跑）的改前 / 改后复核 | [49-cascade-compaction.md](review/49-cascade-compaction.md) |
| 摘要增量合并 `0.3.7` | 已有摘要的增量合并 prompt、无新 pair 不调用、合并失败保留旧摘要、`Provider::summarize(prompt)` 收窄、OpenAI 回环与 `accept_real.py` R10（未实跑）的改前 / 改后复核 | [50-model-summary-merge.md](review/50-model-summary-merge.md) |
| 摘要刷新与可见性 `0.3.8` | `/compact model refresh` 显式刷新、失败保留旧摘要/首次失败回退本地模板、`/context` 摘要覆盖字段与默认输出兼容、`Selection.model`/`Stats.summary`、OpenAI 回环与 `accept_real.py` R11（未实跑）的改前 / 改后复核 | [51-model-summary-refresh.md](review/51-model-summary-refresh.md) |
| 检查点原子发布 `0.3.9` | staging 名 + `persist_noclobber` 发布、提交锁内清理 `.rcc-stage-*`、强杀后锁释放、只读目标拒绝与既有检查点兼容的改前 / 改后复核 | [52-state-checkpoint-durability.md](review/52-state-checkpoint-durability.md) |
| 会话导出 `0.3.10` | `/export PATH` 固定 Markdown、`create_new` 防覆盖/链接、空路径/缺失父目录错误、`--no-save` 导出与既有存储测试回归的改前 / 改后复核 | [53-session-export.md](review/53-session-export.md) |
| 会话清理 `0.3.11` | `/sessions prune KEEP` 最近优先保留与当前会话保护、忙碌会话 `try_lock` 跳过与释放重试、参数范围校验、不删 `.lock`/检查点/其它目录的改前 / 改后复核 | [54-session-prune.md](review/54-session-prune.md) |
| MCP stderr 采集 `0.3.12` | 子进程 stderr 后台 drain 保留 2 KiB 尾部、仅协议/调用失败输出净化后的 ≤512 字符 `MCP stderr:`、成功路径不转发、超长截断与 `noisy` 正常输出验证的改前 / 改后复核 | [55-mcp-stderr-capture.md](review/55-mcp-stderr-capture.md) |
| 会话清理 CLI `0.3.13` | 非交互 `rcc sessions prune KEEP` 参数校验、3 会话保留最新、非法参数退出码 2 且不删除、复用 `session::prune` 的改前 / 改后复核 | [56-sessions-prune-cli.md](review/56-sessions-prune-cli.md) |
| 用户规则禁用开关 `0.3.14` | `RCC_NO_USER_RULES=1` 跳过用户规则且不校验、非法 JSON 被跳过、非法值退出码 2 且零请求、既有规则测试回归的改前 / 改后复核 | [57-user-rules-disable.md](review/57-user-rules-disable.md) |
| 结果审计 `0.3.15` | 预检记录加 `phase`、结果记录按 Outcome 写 status、结果写失败仅告警、4 条记录字段断言与既有审计闭合回归的改前 / 改后复核 | [58-permission-result-audit.md](review/58-permission-result-audit.md) |
| 导出流式写出 `0.3.16` | `BufWriter` 分段写 Markdown、输出字节/错误清理/拒绝覆盖不变、既有导出测试回归的改前 / 改后复核 | [59-export-streaming.md](review/59-export-streaming.md) |
| 规则命中来源审计 `0.3.17` | `RuleSource` 来源标签、`explain_call` 返回命中规则、预检审计新增 `rule_source`/`rule_match`、决策行为与结果审计不变的改前 / 改后复核 | [60-rule-source-audit.md](review/60-rule-source-audit.md) |
| 清理 dry-run `0.3.18` | `prune_dry_run` 与真实清理共用 `prune_mode`、忙碌跳过同口径、只报告计数不删文件、CLI 参数校验与既有 prune 行为回归的改前 / 改后复核 | [61-sessions-prune-dry-run.md](review/61-sessions-prune-dry-run.md) |
| 交互清理 dry-run `0.3.19` | 复用 `prune_dry_run` 与当前会话保护、Usage 保留旧前缀、dry-run 不删文件与默认真实删除回归的改前 / 改后复核 | [62-interactive-prune-dry-run.md](review/62-interactive-prune-dry-run.md) |
| 审计轮转/锁 `0.3.20` | `<FILE>.lock` 独占追加与轮转、`RCC_AUDIT_ROTATE_BYTES` 校验、单备份 `.1`、非法值联网前退出 2 与既有审计闭合回归的改前 / 改后复核 | [63-audit-rotation.md](review/63-audit-rotation.md) |
| 审批方式细分 `0.3.21` | precheck 结果区分 `auto`/`confirm`/`none`、队列 FIFO 消费、结果记录新增 `approval`、既有 status/写失败语义不变与 Shell ask 拒绝确认路径测试的改前 / 改后复核 | [64-approval-audit.md](review/64-approval-audit.md) |
| MCP stderr 前尾保留 `0.3.22` | 捕获改为前 1 KiB + 后 1 KiB、输出 256 + `...` + 253（≤512）、触发条件不变与超长 stderr 前后 marker 断言回归的改前 / 改后复核 | [65-mcp-stderr-head-tail.md](review/65-mcp-stderr-head-tail.md) |
| MCP stderr 超时/取消 `0.3.23` | list/perform 扩展 `Timeout`/`Cancelled`、call 扩展 `Timeout`/`Cancelled`、有界摘要与错误语义不变、超时 noisy 测试的改前 / 改后复核 | [66-mcp-stderr-timeout.md](review/66-mcp-stderr-timeout.md) |
| Hook 截断标记 `0.3.24` | `clamp` 超限追加 `…[truncated]`、env 1024 与 stdin 3800 共用、未超限不加标记与既有 hooks 测试回归的改前 / 改后复核 | [67-hooks-truncation-marker.md](review/67-hooks-truncation-marker.md) |
| Read deny 过滤搜索 `0.3.25` | `Read` Deny 自动隐藏 Glob/Grep 候选、`Read` Allow 不充当搜索白名单、路径过滤测试与既有规则回归的改前 / 改后复核 | [68-read-deny-filter-search.md](review/68-read-deny-filter-search.md) |
| GitHub Actions 跨平台验证基座 `0.3.26` | Ubuntu/macOS 矩阵、`verify.py` + Ubuntu coverage、首次 11 个 `flush of closed file` 错误与 `close_stdin` 修复、第二次 run 两平台通过 | [69-github-actions-matrix.md](review/69-github-actions-matrix.md) |
| REL-01 真实模型验收重跑 `0.3.27` | OpenAI 兼容协议 R1–R11 11/11（含 R9/R10/R11 首次通过）、密钥脱敏、本地回归与覆盖率不变 | [70-real-acceptance-rerun.md](review/70-real-acceptance-rerun.md) |
| Shell 沙箱第一批 `0.3.28` | `--sandbox` Windows Job Object 内存/进程/清理、Linux Landlock 写隔离、macOS 拒绝、345 测试与 92.44% 覆盖 | [71-shell-sandbox.md](review/71-shell-sandbox.md) |
| Shell 沙箱第二批 `0.3.29` | Windows Low 完整性写隔离（root 外写入拒绝、`TEMP` 重定向、标签降 / 还原）、实现期修正的 verbatim 工作目录 / 规范 SID / 属性列表、353 测试与 92.48% 覆盖 | [72-low-integrity-sandbox.md](review/72-low-integrity-sandbox.md) |
| Shell 沙箱第三批 `0.3.30` | Linux 沙箱临时目录（`TMPDIR` 重定向、平台无关 `Guard`、Windows 行为不变）、本机容器实测与未实测项、354 测试与 92.50% 覆盖 | [73-linux-sandbox-tmpdir.md](review/73-linux-sandbox-tmpdir.md) |
| Shell 沙箱第四批 `0.3.31` | Windows Shell 输出代码页解码（UTF-8 快路径、控制台输出代码页 → OEM → ANSI 严格回退、`U+FFFD` 只在全失败时出现） | [75-windows-output-codepage.md](review/75-windows-output-codepage.md) |
| 会话清理回收侧车 `0.3.32` | 删会话连带删 `<id>.lock`、真实清理回收无主侧车（`try_lock` 跳过忙碌）、`--dry-run` 与查询路径不动文件 | [76-prune-lock-reclaim.md](review/76-prune-lock-reclaim.md) |
| 审计失败原因 `0.3.33` | 结果记录在 `status=failed` 时附 `message`（`audit_clamp` 截 256 字符 + `…`），其余状态不带该字段 | [77-audit-failure-message.md](review/77-audit-failure-message.md) |
| 三轮集中审查 `0.3.31`–`0.3.33` | 完整验证（360 测试 / 92.58% 行覆盖）、按文件行号的 16 条问题与严重程度、后续四轮的具体做法 | [78-batch-review.md](review/78-batch-review.md) |
| 文档质量评估 `0.3.30` 快照 | 只读评估中英文 README 与 `docs/`：加权评分（中文 B+ / 英文 C+）、C1–C14 与 E1–E18 问题清单、`docs/19-source-guide.md` 过期证据；P0/P1 结论已由 `0.3.34` 文档轮落地 | [79-doc-quality-review.md](review/79-doc-quality-review.md) |
| 文档轮 2 `0.3.30` | README 中英文提升的改前发现（15 项）与改后复核：数字与陈述对齐 `0.3.30` 源码、导航 / 锚点 / 架构图修正、英文入口补环境变量与已知边界、macOS runner 取消的判读 | [74-readme-round.md](review/74-readme-round.md) |
| 代码页回退策略定稿 `0.3.37` | UTF-8 只在末尾一个字符不完整时仍按 UTF-8；回退候选只保留 `cmd.exe` 写出的控制台代码页与双字节的 OEM / ANSI；单字节代码页解出的文本附说明行；末尾半个字符不丢整段 | [80-code-page-fallback-policy.md](review/80-code-page-fallback-policy.md) |
| 测试套件不再开控制台窗口 `0.3.37` | 5 个取消用例改用无窗口的私有控制台并断言窗口数为 0；会启动进程的 9 个脚本经共用模块 `scripts/windowless.py` 在无控制台宿主下以无窗口方式重启；标准流显式传递 | [81-test-suite-console-window.md](review/81-test-suite-console-window.md) |
| 测试可维护性 `0.3.37` | 侧车回收断言拆成独立用例（D3）；两个隔离单测改为带子进程输出的断言（D4）；审查记录 78 第四节的四轮至此全部落地 | [82-test-maintainability.md](review/82-test-maintainability.md) |
| MCP stdio 响应读取上限 `0.3.38` | stdio 服务器一次运行最多读入 4 MiB 标准输出，超出即按协议错误拒绝；上限加在 `spawn_stdio` 上覆盖三处调用点；修前 6 MiB 回复被整包接受 | [83-mcp-stdout-bound.md](review/83-mcp-stdout-bound.md) |
| Windows 检查点目录同步 `0.3.39` | Windows 以 `FILE_FLAG_BACKUP_SEMANTICS` 打开检查点目录句柄并 `sync_all`（`FlushFileBuffers`）；`sync_dir` 返回是否成功并由单测覆盖；修前 Windows 分支为空实现 | [84-windows-checkpoint-dir-sync.md](review/84-windows-checkpoint-dir-sync.md) |
| 检查点发布失败闭合 `0.3.40` | `persist_noclobber` 失败与 `sync_dir` 失败（删除刚发布的检查点）统一 `Checkpoint unavailable`；句柄守卫挡目录内改名（err 32）、`icacls` deny 挡重开（err 5）；修前 `sync_dir` 失败仍返回成功 id | [85-checkpoint-publish-fail-closed.md](review/85-checkpoint-publish-fail-closed.md) |
| 取消竞态专测 `0.3.41` | 探针证实 tokio 信号锁存（同步段期间的 Ctrl+C 在下一 await 交付）；三专测钉死 exit 130 与副作用边界（提交完整+检查点留存 / 文件不变+无检查点 / 只读批请求数 1）；产品源码零改动 | [86-cancel-race-tests.md](review/86-cancel-race-tests.md) |
| 第三方许可全文收录 `0.3.42` | registry 缺失许可文件的 3 个 crate（r-efi、两个生成型 winapi）以 `licenses/` 旁车补齐并 SHA-256 锚定；脚本失败闭合校验旁车并新增 `--check`；修前汇总「缺失 3」，修后 196/196 全覆盖 | [87-third-party-license-texts.md](review/87-third-party-license-texts.md) |
| 项目规则自动发现 `0.3.43` | `--root` 自动发现 `DIR/.rcc/rules.json`（缺失视为无规则）；发现路径 deny-only——allow/ask 启动即拒、须显式 `--trust-rules`；`RCC_NO_PROJECT_RULES` 开关与非法值联网前失败闭合；code review 修正 `chat` 入口 `--trust-rules` 守卫并补 e2e；修前 `--root` 运行完全不读项目规则文件 | [88-project-rules-auto-discovery.md](review/88-project-rules-auto-discovery.md) |
| 文档轮 3 `0.3.43` | 中英文 README 与索引同步最终数字（Rust 138 单测 + 11 集成、Python 239、覆盖率 92.97%）；修正 14 项过时陈述（取消边界、隐式项目发现、Skill 子代理、文档导航 01–89 等）；英文 Known boundaries 补权限规则 v1 与取消边界两条 | [89-readme-round-3.md](review/89-readme-round-3.md) |
| 全量命中规则枚举 `0.3.44` | 预检审计新增附加字段 `rule_matches`（始终存在，无命中为 `[]`），按 user → cli → project 加载顺序列出全部匹配目标规则（source/decision/match）；`rule_source`/`rule_match` 仍只记最高优先级胜出者，base Deny 与 repeated_denial 仍列语法命中；Glob/Grep 调用级空数组；新 Rust 单测与 tests/rules.py e2e | [90-rule-hit-enumeration.md](review/90-rule-hit-enumeration.md) |
| 审计日志多代轮转 `0.3.45` | `RCC_AUDIT_ROTATE_GENERATIONS=1..=16`（缺省 1）；轮转前预校验全部备份槽，删除 `.N` 后逆序改名 `FILE.index→FILE.(index+1)`；三代 e2e、目录备份槽拒绝单测；非法值 `0/17/x` 零请求退出 2；Rust 140 单测 + 11 集成、Python 241、覆盖率 93.03% | [91-audit-multi-generation-rotation.md](review/91-audit-multi-generation-rotation.md) |
| 会话按龄清理 `0.3.46` | CLI 与交互 `prune KEEP [--dry-run] [--older-than DAYS]`（DAYS 1..=36500）；只删最后一条记录 `at < now - DAYS×86_400_000` 的候选，仍保留最新 KEEP 个与当前会话，忙碌跳过；`--dry-run` 只计数；非法参数清理前拒绝（CLI 退出码 2）；不引入自动过期 | [92-session-prune-older-than.md](review/92-session-prune-older-than.md) |
| Subagent 规则 `ask` 审批 `0.3.47` | `ask` 扩到 `Subagent`：Ask 命中在子代理启动前打印有界转义 prompt 预览（512 字符 + 原字节数）并复用六位确认；批准后走完整子代理，拒绝返回 `Declined` 且零子请求；默认 `--allow-subagent` 仍是静默 `Allow`；Rust 142 单测 + 11 集成、Python 243、覆盖率 93.08% | [93-subagent-ask-rules.md](review/93-subagent-ask-rules.md) |
| F2 粘贴超限整笔回滚 `0.3.48` | 进入 F2 时快照草稿，超限恢复进入前草稿并忽略后续插入直到 Enter 清掉提示；第一次 Enter 不提交不换行；非 F2 括号粘贴不变；Rust 144 单测 + 11 集成、Python 243、覆盖率 93.11% | [94-f2-paste-overflow.md](review/94-f2-paste-overflow.md) |
| MCP 握手与列表阶段 ESC 取消 `0.3.49` | 增强终端 `Bridge::call` 中初始化握手与分页 `tools/list` 响应 ESC（`request_cancelable` 的取消优先于 Ctrl+C 与超时），`Cancelled` 经 `Bridge` 置 stop 并以 130 退出；CLI、启动发现、`-p` 与非 TTY 保持非交互，`call_tool` 与 close 不变；握手/列表取消不发送 `notifications/cancelled`；Rust 145 单测 + 11 集成、Python 243、覆盖率 93.12% | [95-mcp-handshake-esc.md](review/95-mcp-handshake-esc.md) |
| 会话另存快照与按路径恢复 `0.3.50` | `/save PATH` 原子新建快照（拒绝覆盖、空会话与 `--no-save`），`--resume PATH`/`/resume PATH` 恢复并追加写回快照，原日志不变；侧车锁、cwd 校验、不进 `/sessions` 不被 prune；Rust 146 单测 + 11 集成、Python 248、覆盖率 93.21% | [96-session-save-as.md](review/96-session-save-as.md) |
| 同一问题内共享 hook 总预算 `0.3.51` | `total_timeout_ms` 从每链独立改为同一问题内 Pre/Post/Stop 与同批多调用共享，`Arc<Mutex<Duration>>` 只扣 hook 实际运行时长；新增 2 单测 + 2 e2e，Rust 148 单测 + 11 集成、Python 250、覆盖率 93.19% | [97-shared-hook-budget.md](review/97-shared-hook-budget.md) |
| 子代理可选 description 标签 `0.3.52` | `Subagent` 新增可选 `description`（trim 后非空、≤120 Unicode 字符、无控制字符），schema/wire/Ask 预览接线；权限规则、审批 token、拒绝计数、Hook 输入与子代理 prompt 仍只认 `prompt`；Rust 149 单测 + 11 集成、Python 250、覆盖率 93.25% | [98-subagent-description.md](review/98-subagent-description.md) |
| Shell 合并输出总量上限 `0.3.53` | 一次 Shell/hook 命令的 stdout+stderr 合并读取上限 4 MiB（超限终止进程树并失败，恰好 4 MiB 成功）；新增 3 单测 + 3 e2e，Rust 152 单测 + 11 集成、Python 253、覆盖率 93.31% | [99-shell-output-cap.md](review/99-shell-output-cap.md) |
| 拒绝结果原因入审计 `0.3.54` | 结果记录对 `status:denied` 增加封闭 `reason` 六分类（`base_deny` / `rule_deny` / `repeated_denial` / `audit_failed` / `read_unavailable` / `execution_deny`），预检与其他状态不变、denied 仍无 `message`；新增 2 单测并扩展 1 单测 + 1 e2e，Rust 154 单测 + 11 集成、Python 254、覆盖率 93.42% | [100-result-denial-reason.md](review/100-result-denial-reason.md) |
| 同一问题内 allow-always 审批记忆 `0.3.55` | 确认码后加 `!`（终端输入或管道整行）仅在当前问题的 `Registry` 记住精确调用；`precheck` 只在最终 `Ask` 查询，命中记 `approval:"remembered"` 并跳过输入、仍输出预览；首次 Always 仍记 `confirm`、Once 不记住，Deny/CLI 下限/重复拒绝/审计失败不被越过；新问题/进程/只读子代理清空；新增 2 输入单测 + 1 注册表单测 + 1 e2e，Rust 157 单测 + 11 集成、Python 255、覆盖率 93.46% | [101-allow-always-approval.md](review/101-allow-always-approval.md) |
| PreToolUse 改写链输入衔接 `0.3.56` | `PreToolUse` 的多个 `updated_input` 逐步解析并按前一步规范化输入链式传给后续 hook；中间非法立即失败闭合、后续 hook 不再运行，末尾 `effective` 重解析保留；新增 1 单测 + 1 e2e，Rust 158 单测 + 11 集成、Python 256、覆盖率 93.46% | [102-chained-hook-input.md](review/102-chained-hook-input.md) |
| 子代理继承 RCC.md 项目偏好 `0.3.57` | `readonly_child` 的 `instructions` 由 `None` 改为父已加载文本的克隆，子代理内层 `try_run` 经 `context::fit` 生成与父相同的 `Project preferences from RCC.md` 消息；父未加载或 `RCC_NO_RCC=1` 时子请求仍只有 `prompt`；不重新读盘、不注入技能索引、权限/审批/预算不变；新增 1 单测 + 1 e2e，Rust 159 单测 + 11 集成、Python 257、覆盖率 93.47% | [103-subagent-project-preferences.md](review/103-subagent-project-preferences.md) |
| Mcp 规则按参数约束 `0.3.58` | `RawRule` 新增可选 `arguments`（仅 `Mcp`，1..8 个「参数名 → glob」，值必须是字符串），解析为 `TargetRule.arguments`；`TargetRule::matches` 在工具名 glob 命中后再把 `hook_input` 的 canonical JSON 参数按名字做标量文本匹配，全部列出参数命中才算规则命中；`null`/数组/对象永不匹配，未列出参数忽略；优先级、审批、拒绝计数与审计口径不变；新增 1 单测 + 1 e2e + 8 条非法单测用例 + 4 条非法 e2e，Rust 160 单测 + 11 集成、Python 258、覆盖率 93.53% | [104-mcp-argument-rules.md](review/104-mcp-argument-rules.md) |
| Shell 可选 stdin `0.3.59` | `Shell.stdin: Option<String>`（`MAX_STDIN_BYTES = 16 KiB`、无 NUL，联网前校验）；`prepare_shell` 在沙箱下先拒绝再打印 `stdin <shown>` 预览行（转义、512 字符截断并附字节数，与 Subagent 预览共用 `preview_line`）；`execute_shell` 非沙箱走 `shell::run_with_env_input`；hook_input/规则 target/连续拒绝计数/审批标签只看 command，allow-always 键含 stdin；新增 1 单测 + 2 e2e，Rust 161 单测 + 11 集成、Python 260、覆盖率 93.60% | [105-shell-stdin.md](review/105-shell-stdin.md) |
| UserPromptSubmit hook `0.3.61` | `Config.user_prompt_submit`、`Hooks::user_prompt_submit` 与 `prompt_payloads`（`{"event":"UserPromptSubmit","prompt":"..."}`，stdin 3800 / env 1024 截断）；`ask` 在 `try_run` 前调用，block/错误/超时/非法输出 fail-closed 且不发起模型请求，`Status::Blocked`（`-p` 退出 2，chat 提示后继续）；共享 `total_timeout_ms` 预算；只放行/拒绝 | [107-user-prompt-submit-hook.md](review/107-user-prompt-submit-hook.md) |
| Read 规则的 ask 审批 `0.3.60` | `parse_source` 允许 `Kind::Read` 使用 `ask`（错误文案 `Ask is only supported for Read, Edit, Write, Shell, Mcp and Subagent rules`）；`Registry::confirm_read` 打印 `READ <visible>` 并走 `approve_or_remember`；`read_batch` 第一遍只预检非 Ask 调用，Ask 调用在确认循环内先 precheck 再确认，通过后才并行执行；拒绝 `Declined` 不读，Esc 取消本组其余调用 | [106-read-ask-rules.md](review/106-read-ask-rules.md) |

## 5. 维护规则

1. 当前态只改权威层；未结项变化更新 `OPEN-ITEMS.md`；历史阶段文档与审查记录保留当时快照。
2. 每轮同步口径：`README.md` 的版本、测试数与覆盖率以实际输出为准（当前 `0.3.61` / 440 测试 / LLVM 行覆盖 93.60%）。
3. 新文档要挂在 `README.md` 的文档导航和本索引里；阶段记录继续按 `NN-主题.md` 编号。
4. 相对链接必须可解析：本轮用脚本校验 README + docs 的落盘链接与 README 锚点。
