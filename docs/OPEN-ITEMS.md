# 当前未结事项

基于 `0.3.0`，本表为当前未结事项唯一清单。早期学习笔记和审查报告保留当时结论。修复时以问题编号、证据、回归测试和提交更新本表及[审查索引](review/00-index.md)。

|编号|优先级|剩余边界与关闭条件|
|---|---|---|
|CR-008|P2|已验证模型任务启动项目快照时 Ctrl+C 和增强终端审批取消。单个阻塞文件操作、非 TTY 审批、实际只读工具执行中取消竞态仍需专测。提交开始后保持不可抢占。|
|REL-01|发布前|`0.3.0` 已完成真实模型验收的 **OpenAI 协议部分**：`scripts/accept_real.py` 对 HyperAI（Chat Completions 兼容中转，`gpt-6-astra`）8/8 通过——纯文本 / 单双工具 / 会话恢复 / 401 不泄露 key / 不可达端点失败闭合 / usage 帧捕获，见 [03](03-acceptance.md)。剩余：Anthropic 协议（Moonshot `api.moonshot.cn/anthropic/` 因账户余额不足返回 429；官方 Anthropic / OpenAI 无 key）、Linux / macOS 实测、远程 Gitee CI 结果核对。`accept_real.py` 不进 CI、缺 key 自动跳过；工程回归仍全部回环模拟。|
|REL-02|发布前|补齐再分发许可、第三方声明、签名与发行附件。当前仅本地开发包。|
|FS-01|P1|同一状态目录中的 RCC 写入增加提交锁。其他进程仍可在校验和落盘间替换内容；仅支持可信且稳定的目录。需测试强制终止、权限元数据和断电恢复。|
|STORE-02|P2|会话与检查点为明文，无自动清理/过期，清理与保留约定见 [25](25-session-metadata.md)（手动删除 `.jsonl`/`.lock`/检查点）；`Pair` 可选字段 `tools`/`result_summary`/`compressed` 已落地且旧日志兼容；`0.2.13` 已落地存储写失败降级为内存会话继续交互（仅存储类错误，外改/锁冲突等完整性错误仍退出码 2，见 [34](34-session-save-fallback.md)）；`0.2.18` 已落地 `/save` 人发起重试落盘（首次创建失败则新建日志写入全部内存问答；续写失败则保留 `Log` 并对原日志追加未落盘问答；成功恢复常规落盘，失败保持降级；仅写回原路径，见 [39](39-session-save-retry.md)）。剩余：旧版本超过 16 MiB/100,000 对日志的迁移工具、自动过期/清理/压缩归档、保存到替代路径/导出、降级期间原日志被外改后重试持续失败需重开会话、保存部分失败后的磁盘尾行处理与检查点写失败策略。|
|RUN-01|P2|已完成 1000 轮本地短问答采样，仍需小时级驻留、网络断开重连、不同负载下的资源趋势验证。|
|MCP-02|扩展前|MCP stdio v0 已关闭 MCP-01 的 stdio 基础项（真实 stdio 子进程、动态工具注册、外部 schema 校验、六位审批、16 KiB 结果预算、超时/取消发送 `notifications/cancelled`、子进程清理）。仍不支持 HTTP/SSE、跨请求持久连接/连接池（每次 list/call 独立启动子进程）、resources/prompts/sampling/tasks、OAuth/HTTP 头、子进程 stderr 采集；握手/列表阶段仅 Ctrl+C + timeout（ESC 仅调用阶段）；超大响应截断前整包读入内存；`Subagent` 子代理内不开放 MCP；Unix/macOS 未实测（REL-01）。扩展前需设计传输抽象、连接复用与鉴权。|
|TERM-01|P2|增强输入按字节限制；F2 模式逐键粘贴可能保留前缀。需实机复核中文输入法、窄屏和跨终端显示。|
|SH-01|扩展前|Shell v0 仅支持单条前台命令、六位确认、无沙箱；不能与文件授权组合、不流式显示/不后台运行、stdin 为 null；非零退出返回 `Content(exit_code)`；输出排空不设总量上限（仅每流保留 32 KiB）；Unix 分支未实测（归 REL-01）。扩展前需单独设计沙箱、后台与会话命令和输出预算。|
|PERM-03|扩展前|权限规则文件（`--rules FILE`、`--trust-rules DIR`、用户级 `~/.rcc/rules.json`、审计 `--rules-audit FILE`，见 [29](29-permission-rules.md)、[30](30-permission-path-filter.md)、[31](31-project-rules.md)、[33](33-user-rules.md)、[35](35-rules-audit.md)）已支持参数级 glob、`Glob`/`Grep` 实际候选文件路径过滤、项目/用户来源、三来源最严格合并与调用级审计 JSONL（写失败闭合）。仍不支持隐式项目规则自动发现、`allow-always` 交互记忆、规则命中来源/审批结果/执行结果审计、审计轮转/跨进程锁、用户规则禁用开关或跨会话信任持久化；`Read` 路径 deny 不会自动扩大为 Glob/Grep 过滤；Shell 不解析语法、Mcp 只匹配工具名不匹配参数；`ask` 仅支持 Edit/Write/Shell/Mcp；规则文件每条问题重新读取。扩展前需设计统一来源/审计事件、更细粒度匹配与交互记忆。|
|CTX-01|扩展前|本地压缩为固定结构模板 + 截断摘录，不是语义摘要：`Completed` / `Blocked` 标 `not inferred`、`Relevant Files` 标 `not tracked locally`；`/context` 百分比为本地估算且 60%/80% 只提示不自动压缩；未实现旧工具输出 prune、模型摘要或摘要增量合并。扩展前需 opt-in 设计费用与失败回退。|
|HOOK-02|扩展前|Hooks v0.3（见 [26](26-hooks-v0.md)、[32](32-hooks-stdin-timeout.md)、[36](36-hook-input-rewrite.md)、[38](38-hook-total-timeout.md)）已支持 `PreToolUse` / `PostToolUse` / `Stop`、显式 `--trust-hooks DIR`、stdin 事件 JSON（字段上限 3800 字符、整体 ≤16 KiB；环境变量 payload 仍 1024 字符）、单 hook `timeout_ms`（100..30000，默认 5000）、顶层可选链总预算 `total_timeout_ms`（100..300000，单次 Pre/Post/Stop 链有效，Pre/Stop fail-closed、Post 单条告警并停止该 tool 后续 hook）以及 `PreToolUse` `updated_input` 同工具参数改写（改写后重新走 `tools::parse`/权限/审计/审批，非法则整批阻断）。仍不支持异步 hooks、跨同批多调用/跨事件共享的总预算、额外事件或 UI 开关；`PreToolUse` 失败关闭会整批跳过只读调用且同步执行，Ctrl+C 要等当前 hook 批次/单 hook 超时/链预算；stdin 超长字段截断无标记；多改写 last-wins 且后续 hook 事件输入不链式更新；`PostToolUse`/`Stop` 的 `updated_input` 被忽略；Unix 分支归 REL-01。扩展前需先设计异步/跨批总预算、改写冲突策略与更多事件。|
|SUBAGENT-01|扩展前|只读同步子代理 v0 固定内层 4 轮预算；每次调用克隆父只读文件快照（内存复制）；`0.2.16` 起子请求 token 与缺失计数计入父 `/usage` 与持久化 Pair（见 [37](37-subagent-usage.md)），但无流式预览、不注入父 `RCC.md`/不运行项目 Hooks、不拆分输入/输出 token；不支持后台/异步/并发/worktree、模型或工具子集选择、`description` 字段或结构化返回；仅工具级只读约束而非 OS/进程隔离，子工具执行中取消在下一检查点生效；Windows 已实测，Unix 归 REL-01。扩展前需设计异步任务/成本明细与隔离语义。|
