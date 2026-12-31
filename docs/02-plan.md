# 02 · Rust 版实施计划（草案）

> 执行状态（2026-12-31，`0.3.9`）：M0–M3 已完成（M3 在 R41–60 落地）；M4 进行中：Shell v0（L1）、权限判定内核（L2）、上下文预警与结构化压缩模板（L3）、Pair 可选元数据与清理策略（L4）、Hooks v0（L5）、只读同步子代理（L6）、MCP stdio（L7）、权限规则文件（`0.2.8`）、Glob/Grep 路径过滤（`0.2.9`）、项目规则来源（`0.2.10`）、Hooks stdin/超时（`0.2.11`）、用户级规则（`0.2.12`）、会话保存降级（`0.2.13`）、权限审计日志（`0.2.14`）、PreToolUse 输入改写（`0.2.15`）、子代理 token 计入父用量（`0.2.16`）、Hooks 链总时长预算（`0.2.17`）与会话保存重试 `/save`（`0.2.18`）均已落地；`0.3.0` 完成 REL-01 真实模型验收的 OpenAI 协议部分（8/8）；L8.5 压缩摘录保真由 `0.3.1` 落地（[42](42-compact-user-words.md)），L8 工具描述能力化由 `0.3.2` 落地、真实模型重跑 8/8（[43](43-tool-descriptions.md)），L9 `RCC.md` 默认注入由 `0.3.3` 落地（[44](44-rcc-md-default.md)），L10 Skills 模型可发现由 `0.3.4` 落地（[45](45-skills-discoverable.md)），L11 搜索并行化由 `0.3.5` 落地（[46](46-search-parallel.md)，同 corpus 直调扫描 4.13–4.55×，离线回环验收，真实模型未重跑），L12 级联压缩由 `0.3.6` 落地（[47](47-cascade-compaction.md)，旧工具输出截短 → 本地模板摘录 → 显式 `/compact model` opt-in 模型摘要，失败回退本地模板，`accept_real.py` 新增 R9 未实跑），CTX-01 续批由 `0.3.7` 落地（[48](48-model-summary-merge.md)，已有摘要增量合并、无新 pair 不调用、合并失败保留旧摘要，`accept_real.py` 新增 R10 未实跑），`0.3.8` 落地显式 `/compact model refresh` 与 `/context` 摘要覆盖字段（[49](49-model-summary-refresh.md)，`accept_real.py` 新增 R11 未实跑），`0.3.9` 落地 FS-01 第一批检查点 staging 原子发布与遗留清理（[50](50-state-checkpoint-durability.md)，强杀锁释放/只读目标/遗留 staging 回归），`0.3.10` 落地 STORE-02 第一批 `/export PATH` 会话 Markdown 导出（[51](51-session-export.md)，命令数 17），`0.3.11` 落地 STORE-02 第二批 `/sessions prune KEEP` 手动清理当前目录旧会话（[52](52-session-prune.md)，子命令扩展、保护当前与忙碌跳过），`0.3.12` 落地 MCP-02 第一批 stdio 子进程 stderr 有界采集（[53](53-mcp-stderr.md)，后台 2 KiB 尾部缓冲、仅失败时输出净化后的 ≤512 字符诊断），`0.3.13` 落地非交互 `rcc sessions prune KEEP`（[54](54-sessions-prune-cli.md)，复用 `session::prune`），`0.3.14` 落地用户规则禁用开关 `RCC_NO_USER_RULES`（[55](55-user-rules-disable.md)，`1` 跳过用户规则且不校验、非法值联网前退出码 2），`0.3.15` 落地工具审批/执行结果审计（[56](56-permission-result-audit.md)，预检加 `phase`、`finish` 追加 `phase=result` 与 `status`），`0.3.16` 落地 `/export` 流式写出（[57](57-export-streaming.md)，`BufWriter` 分段写 Markdown），`0.3.17` 落地规则命中来源审计（[58](58-rule-source-audit.md)，`rule_source`/`rule_match`），`0.3.18` 落地 `sessions prune --dry-run`（[59](59-sessions-prune-dry-run.md)，只报告计数不删文件）；L8–L12 已全部完成，下一阶段按 [41 · 路线图](41-roadmap.md) 等待 `0.4.0` 触发条件（REL-01 全关或 Shell 沙箱落地）；HTTP 服务等尚未开始，“后续”中搜索（09）、内联终端（13）、Anthropic（15）、Skills（16）、内存 MCP（18）已落地；MCP 扩展面见 MCP-02，权限规则剩余面见 PERM-03，Hooks 剩余面见 HOOK-02，存储剩余面见 STORE-02。逐项现状以 [OPEN-ITEMS](OPEN-ITEMS.md) 与 [19 · 源码导读](19-source-guide.md) 为准。

目标：在 Windows 上先跑通一次可重复的只读编程助手任务，再扩展编辑和交互。Java 版独立保留；不读写现有 Java 会话、配置或凭据文件。性能目标等同机对照后再定。

## 工作顺序

每个里程碑重复四步：学习相关源码和官方文档 → 规划输入、输出、失败行为和验收案例 → 实现最小功能 → 执行测试并记录结果。测试场景在规划时写好，未通过的场景留在当前阶段。真实模型演示单列，不作为可重复回归的依据。

| 阶段 | 学习与决策 | 实现范围 | 通过条件 |
|---|---|---|---|
| M0 调研 | Java 对话、取消、孤立调用；Rust 所有权与异步取消 | 仅文档 | [学习笔记](01-learning.md)、计划及[验收表](03-acceptance.md)可互相核对 |
| M1 离线运行 | 手推两轮对话，确认 Rust stable、Cargo、Windows 链接器 | 单包、库与薄 CLI、脚本模型、内存假工具、轮数上限、协作取消 | A01–A05、A12；无密钥、断网可运行已构建的演示 |
| M2 只读 v0.1 | 先定 SSE 样本与工作区规则 | OpenAI Chat Completions 适配器、显式授权的目录、受限 Read、Ctrl+C | A06–A09；本地模拟服务器端到端通过，拒绝时不读文件 |
| M3 编辑 v0.2 | 文件编码、换行、外部修改、恢复语义 | 编辑预览、逐次确认、写入、检查点与会话恢复 | A10；临时仓库中拒绝无变化、异常可恢复 |
| M4 进程 | 单独审查 Windows 与 Linux 生命周期 | 命令审批、超时、子进程管理（v0 单条前台命令已落地） | A11；按平台分别验收，未通过的平台不开放执行 |
| 后续 | 按 [41 · 路线图](41-roadmap.md) 的 L8–L12 已全部落地（CTX-01 续批 `0.3.8` 完成摘要刷新与覆盖可见性；FS-01 第一批 `0.3.9` 完成检查点原子发布与中断清理；STORE-02 第一批 `0.3.10` 完成 `/export PATH`；STORE-02 第二批 `0.3.11` 完成 `/sessions prune KEEP`；MCP-02 第一批 `0.3.12` 完成 stdio stderr 有界采集；STORE-02 第三批 `0.3.13` 完成非交互 `rcc sessions prune`；PERM-03 第一批 `0.3.14` 完成 `RCC_NO_USER_RULES` 禁用开关；PERM-03 第二批 `0.3.15` 完成结果审计；STORE-02 第四批 `0.3.16` 完成 `/export` 流式写出，STORE-02 第五批 `0.3.18` 完成 `sessions prune --dry-run`；PERM-03 第三批 `0.3.17` 完成规则命中来源审计）；下一批按 `0.4.0` 触发条件（REL-01 全关或 Shell 沙箱落地）排期 | L12 级联压缩由 `0.3.6` 落地（[47](47-cascade-compaction.md)），摘要增量合并由 `0.3.7` 落地（[48](48-model-summary-merge.md)），摘要刷新与 `/context` 可见性由 `0.3.8` 落地（[49](49-model-summary-refresh.md)），检查点原子发布由 `0.3.9` 落地（[50](50-state-checkpoint-durability.md)），会话导出由 `0.3.10` 落地（[51](51-session-export.md)），会话清理由 `0.3.11` 落地（[52](52-session-prune.md)），MCP stderr 采集由 `0.3.12` 落地（[53](53-mcp-stderr.md)），会话清理 CLI 由 `0.3.13` 落地（[54](54-sessions-prune-cli.md)），用户规则禁用开关由 `0.3.14` 落地（[55](55-user-rules-disable.md)），结果审计由 `0.3.15` 落地（[56](56-permission-result-audit.md)），导出流式写出由 `0.3.16` 落地（[57](57-export-streaming.md)），规则命中来源审计由 `0.3.17` 落地（[58](58-rule-source-audit.md)），清理 dry-run 由 `0.3.18` 落地（[59](59-sessions-prune-dry-run.md)）；剩余为 FS-01 外部竞态/断电边界、STORE-02 迁移/自动清理/替代路径恢复、PERM-03 匹配/交互记忆/审计轮转、MCP-02 连接复用/HTTP/认证等扩展面、REL-01 真实模型/跨平台、REL-02 许可与扩展面 | 见 41 的批次表；TUI、HTTP 服务、Shell 沙箱排在 0.4.0 之后 |

## M1 的具体工作单

1. 记录 `rustc -Vv`、`cargo -V`、目标平台；用最小程序验证链接。暂定 Rust 2024，提交 Cargo.lock。先采用单包，等出现第二个实际调用方再评估拆分。
2. 定义消息块、工具调用 ID、停止原因、结果和运行终态。输入历史只读，只有运行循环提交历史。限制模型轮数，拒绝空 ID 和重复 ID。
3. 用脚本模型依次提供两轮响应，记录每次收到的请求；假工具只查内存表。工具串行，执行前检查取消；不读取真实项目、不连外网。
4. 提供离线演示入口，正文走 stdout，诊断走 stderr；终态区分成功、取消、达到轮数上限和协议错误。退出码在实现前固定并纳入测试。
5. 跑验收表，记录提交、环境、命令、结果和未通过项。M1 通过后再选择 HTTP 客户端、异步运行时与超时策略。

## 以后如何判断 Rust 版值得继续投入

同机、同一组固定响应、相同目录与构建配置，分别记录 Java JAR、当前版 Native（可构建时）和 Rust release 的启动时间、峰值内存、取消延迟、产物大小与构建耗时。区分首次与后续运行，记录样本数、中位数和 P95。缺测项标注原因，不引用旧版数据代替。首次对照记录见 [40 · Rust 版同机对照](40-rust-advantage.md)（启动 / 内存 / 体积 / 搜索已测；取消延迟、构建耗时、冷启动与 Linux/macOS 缺测并注明原因）。

**结论（2026-12-30；2026-12-31 更新）**：值得继续投入。启动开销低于 1 ms、峰值工作集 7.2 MB、单文件 10.20 MB（`0.3.9` 为 10.19 MB）对 Java 版是运行时有无的差距；搜索并行化已由 `0.3.5` 兑现（同 corpus 直调扫描 4.13–4.55×，见 [46](46-search-parallel.md)），模型摘要 opt-in 已由 `0.3.6` 落地（[47](47-cascade-compaction.md)），摘要增量合并由 `0.3.7` 落地（[48](48-model-summary-merge.md)），摘要刷新与可见性由 `0.3.8` 落地（[49](49-model-summary-refresh.md)），检查点原子发布由 `0.3.9` 落地（[50](50-state-checkpoint-durability.md)），会话导出由 `0.3.10` 落地（[51](51-session-export.md)），会话清理由 `0.3.11` 落地（[52](52-session-prune.md)），MCP stderr 采集由 `0.3.12` 落地（[53](53-mcp-stderr.md)），会话清理 CLI 由 `0.3.13` 落地（[54](54-sessions-prune-cli.md)），用户规则禁用开关由 `0.3.14` 落地（[55](55-user-rules-disable.md)），结果审计由 `0.3.15` 落地（[56](56-permission-result-audit.md)），导出流式写出由 `0.3.16` 落地（[57](57-export-streaming.md)），规则命中来源审计由 `0.3.17` 落地（[58](58-rule-source-audit.md)），清理 dry-run 由 `0.3.18` 落地（[59](59-sessions-prune-dry-run.md)）；真实模型 8/8 通过证明协议栈可用。Agent Loop 已符合“把复杂度交给模型和上下文”的核心下注，保守的只是循环外围的上下文准备，因此投入顺序为上下文准备 > 性能兑现 > 扩展面。取消延迟、构建耗时、冷启动与非 Windows 平台仍缺测，到 REL-01 剩余项关闭时补。
