# 41 · 路线图：L8–L12 与版本策略

日期：2026-12-30 · 更新：2026-12-31（L8–L12 全部落地；CTX-01 续批 `0.3.8`；FS-01 第一批 `0.3.9`；STORE-02 第一批 `0.3.10`、第二批 `0.3.11`、第三批 `0.3.13`、第四批 `0.3.16`、第五批 `0.3.18` 与第六批 `0.3.19`；MCP-02 第一批 `0.3.12`、第二批 `0.3.22` 与第三批 `0.3.23`；PERM-03 第一批 `0.3.14`、第二批 `0.3.15`、第三批 `0.3.17`、第四批 `0.3.20`、第五批 `0.3.21` 与第六批 `0.3.25`；HOOK-02 第三批 `0.3.24`；REL-01 跨平台验证基座 `0.3.26`；REL-01 真实模型验收重跑 `0.3.27`；SH-01 Shell 沙箱第一批 `0.3.28`、第二批 `0.3.29`、第三批 `0.3.30`）· 版本：`0.3.30` · 平台：Windows x86_64 MSVC（本地实测）+ GitHub Actions Linux/macOS（CI 实测）

[21](21-harness-5-rounds.md) 的 L1–L7 在 `0.2.7` 全部落地后，项目进入缺口驱动：`0.2.8`–`0.2.18` 十一个版本全部来自 [OPEN-ITEMS](OPEN-ITEMS.md) 的边界，没有一条新的批次路线。本文补上这一层，并回答 [02 · 实施计划](02-plan.md) 最后一节留下的三个问题。执行纪律不变：进入实现前先写设计 / 改前 review，每批一个版本，未结边界转 OPEN-ITEMS。

## 一、三个问题

**0.2.x 何时结束、0.3.0 是什么。** `0.3.0` = 真实模型验收通过（任一供应商）。已于 `0.3.0` 达成：[REL-01](OPEN-ITEMS.md) 的 OpenAI 协议部分 8/8 通过，见 [03](03-acceptance.md)。这是项目第一次因"真实可用"而非功能累积跳 minor。

**下一批做什么。** L8–L12，见下表。排序依据是 [40](40-rust-advantage.md) 的判断：rcc 的 Agent Loop 已符合"把复杂度交给模型和上下文"的核心下注（错误是普通观察、模型决定停止），保守的只是循环外围的上下文准备；Rust 的性能优势留作第二优先。

**Rust 版值得继续投入吗。** 值得。依据：启动开销低于 1 ms、峰值工作集 7.2 MB、单文件 10.19 MB，对 Java 版（native 57.4 MB / 热启 ≈ 10 ms；jar 需 JDK）是运行时有无的差距；搜索并行化已由 `0.3.5` 兑现（同 corpus 直调扫描 4.13–4.55×，见 [46](46-search-parallel.md)），L12 的 opt-in 模型摘要由 `0.3.6` 落地（见 [47](47-cascade-compaction.md)），`0.3.7` 补齐已有摘要的增量合并（见 [48](48-model-summary-merge.md)），`0.3.8` 补上显式刷新与 `/context` 摘要覆盖可见性（见 [49](49-model-summary-refresh.md)），`0.3.9` 落地 FS-01 第一批检查点原子发布（见 [50](50-state-checkpoint-durability.md)），`0.3.10` 落地 STORE-02 第一批 `/export PATH`（见 [51](51-session-export.md)），`0.3.11` 落地 STORE-02 第二批 `/sessions prune KEEP`（见 [52](52-session-prune.md)），`0.3.12` 落地 MCP-02 第一批 stdio stderr 有界采集（见 [53](53-mcp-stderr.md)），`0.3.13` 落地非交互 `rcc sessions prune KEEP`（见 [54](54-sessions-prune-cli.md)），`0.3.14` 落地用户规则禁用开关 `RCC_NO_USER_RULES`（见 [55](55-user-rules-disable.md)），`0.3.15` 落地工具审批/执行结果审计（见 [56](56-permission-result-audit.md)），`0.3.16` 落地 `/export` 流式写出（见 [57](57-export-streaming.md)），`0.3.17` 落地规则命中来源审计（见 [58](58-rule-source-audit.md)），`0.3.18` 落地 `sessions prune --dry-run`（见 [59](59-sessions-prune-dry-run.md)），`0.3.19` 落地交互 `/sessions prune --dry-run`（见 [60](60-interactive-prune-dry-run.md)），`0.3.20` 落地审计侧车锁与单备份轮转（见 [61](61-audit-rotation.md)），`0.3.21` 落地审批方式细分（见 [62](62-approval-audit.md)），`0.3.22` 落地 MCP stderr 前尾保留（见 [63](63-mcp-stderr-head-tail.md)），`0.3.23` 落地 MCP stderr 超时/取消诊断（见 [64](64-mcp-stderr-timeout.md)），`0.3.24` 落地 Hook payload 截断标记（见 [65](65-hooks-truncation-marker.md)），`0.3.25` 落地 Read deny 过滤搜索（见 [66](66-read-deny-filter-search.md)），`0.3.26` 落地 GitHub Actions Linux/macOS 验证基座（见 [67](67-github-actions-matrix.md)），`0.3.27` 完成 OpenAI 兼容协议真实模型验收重跑 R1–R11（11/11，含 R9/R10/R11，见 [68](68-real-acceptance-rerun.md)）；真实模型 11/11 通过证明协议栈在真实供应商上可用；`0.3.28` 落地 SH-01 Shell 沙箱第一批（Windows Job Object / Linux Landlock 写隔离，见 [69](69-shell-sandbox.md)），`0.3.29` 落地第二批 Windows 低完整性写隔离（见 [70](70-low-integrity-sandbox.md)），`0.3.30` 落地第三批 Linux 沙箱临时目录（见 [71](71-linux-sandbox-tmpdir.md)）。投入顺序：上下文准备（L8–L10、L12，均已落地）> 性能兑现（L11，已落地）> 扩展面（沙箱、MCP HTTP）；下一步按版本策略等 REL-01 全部关闭或 Shell 沙箱落地。L8–L12 批次表至此全部完成。

## 二、L8–L12 批次表

| 批次 | 内容 | 交付物 | 验收 |
|---|---|---|---|
| **L8** ✅ `0.3.2` | 工具描述能力化 | `tools.rs` 的 `description` 从约束导向改为"何时用 / 怎么组合 / 注意事项"；**不改逻辑、不加依赖**。七条顶层描述 + 十条参数说明，单测守上限、短语与数字跟随常量；见 [43](43-tool-descriptions.md) | 离线 292 测试全绿；`accept_real.py` 重跑 8/8；R4 仍严格输出 `a=蓝色,b=红色` |
| **L8.5** ✅ `0.3.1` | 压缩摘录保真 | `/compact` 的 Details 段用户原话优先逐字，固定上限 256 token；极小预算放不下时回退旧 `cap` 摘录；答案仍截断 | Rust +4、Python +1；见 [42](42-compact-user-words.md) |
| **L9** ✅ `0.3.3` | `RCC.md` 默认注入 | 根目录有 `RCC.md` 时自动作为项目偏好发送；`RCC_NO_RCC=1` 关闭；`/doctor` 显示来源与大小；解除与 `--allow-edit` 的互斥；`--trust-rcc` 仅兼容；见 [44](44-rcc-md-default.md) | 拒绝链接/重解析点、≤16 KiB、非 UTF-8；回环测试断言首次请求含 RCC 内容、关闭后不含；系统提示仍声明"项目文本不授予权限"；离线 **293** 测试全绿；真实模型未重跑（无 key） |
| **L10** ✅ `0.3.4` | Skills 模型可发现 | 系统提示注入"名字 + 描述"索引；新增 `Skill` 工具按名展开正文（按调用加载，不预注入）；保留 `--trust-skills`；见 [45](45-skills-discoverable.md) | 未信任目录不出现索引；索引 4 KiB / 结果 32 KiB / 上下文预算三层约束；`/skills` 行为不变；编辑/Shell 关闭、子代理内不开放（同 MCP）；离线 **304** 测试全绿；真实模型未重跑（无 key） |
| **L11** ✅ `0.3.5` | 搜索并行化 | `files::Scan::visit` → `ignore::WalkBuilder::build_parallel()`；`Files` 按 key 排序保证确定性；取消映射到 `WalkState::Quit`；`seen` 计数改原子；顺带把 `search.rs` 的 200 / 100 / 200 / 32000 与 `files.rs` 的 `LIMIT` 提成常量并纳入工具描述守卫（[45](review/45-tool-descriptions.md) 观察 2）；见 [46](46-search-parallel.md) | 同 corpus 直调扫描 4.13–4.55×（2000/5000/2500 文件三组）；五条 CLI 命令输出与 `0.3.4` 逐字节一致；取消与 `.gitignore` 规则栈测试通过；离线 **308** 测试全绿；真实模型未重跑（无 key） |
| **L12** ✅ `0.3.6` | 级联压缩（CTX-01 第二批） | `/compact` 按压力选最轻够用级别：旧工具输出截短（保持）→ 本地模板摘录（现有，含 `0.3.1` 逐字 `Q`；完整 `Q` 时省略重复 `Objective`，长 `Q` 截断时保留短 `Objective`）→ 显式 `/compact model` opt-in 模型摘要（无工具一次调用，输入/输出有界，缓存于 REPL `Scope`，失败/无 key/超时/空响应/Ctrl+C 回退上一级，摘要用量并入下一 Pair）；见 [47](47-cascade-compaction.md) | 三级均有独立单测；关闭模型摘要时默认路径行为不变（仅观察 1 的 `Objective` 去重）；失败回退有单测与 OpenAI 回环测试；`accept_real.py` 新增 `R9_compact_model_summary`（本机无 key 未实跑）；离线 **318** 测试全绿 |

CTX-01 续批 `0.3.7`：`/compact model` 已有摘要时对 `pairs[upto..old_count]` 做增量合并（`Previous summary` + 新增旧 pair），无新 pair 不调用模型，合并失败保留旧摘要；见 [48 · 模型摘要增量合并](48-model-summary-merge.md) 与 [50 · 复核](review/50-model-summary-merge.md)。

CTX-01 续批 `0.3.8`：`/compact model refresh` 显式重新生成摘要（不带 `Previous summary`，失败保留旧摘要/首次失败回退本地模板，无旧 pair 不调用）；`/context` 在摘要存在时追加 `summary_pairs/summary_tokens/summary_used`；见 [49 · 模型摘要刷新与可见性](49-model-summary-refresh.md) 与 [51 · 复核](review/51-model-summary-refresh.md)。

FS-01 第一批 `0.3.9`：检查点先写 `.rcc-stage-*` staging 并 `sync_all`，再 `persist_noclobber` 到 `rcc-<16位>`；`commit.lock` 内清理上次强杀遗留 staging，Unix 同步目录项；补强杀锁释放、只读目标、遗留 staging 回归；见 [50 · 状态目录检查点原子发布与中断恢复](50-state-checkpoint-durability.md) 与 [52 · 复核](review/52-state-checkpoint-durability.md)。FS-01 仍保留外部非协作竞态、真实断电与 Windows 目录项持久性边界。

STORE-02 第一批 `0.3.10`：新增 `/export PATH` 把当前内存问答以固定 Markdown 导出到新文件（`create_new` 拒绝覆盖/链接，空路径/缺失父目录明确报错，不修改原 JSONL/降级状态，`--no-save` 可导出）；见 [51 · 会话导出](51-session-export.md) 与 [53 · 复核](review/53-session-export.md)。STORE-02 仍保留旧超限日志迁移、自动清理/压缩归档与替代路径恢复。

STORE-02 第二批 `0.3.11`：新增 `/sessions prune KEEP` 手动清理当前目录旧会话，最近优先保留 `KEEP` 个（0..=100000）、当前会话始终保护、待删会话先 `try_lock` 跳过忙碌、不删 `.lock`/检查点/其它目录；见 [52 · 会话清理](52-session-prune.md) 与 [54 · 复核](review/54-session-prune.md)。STORE-02 仍保留旧超限日志迁移、自动清理/压缩归档、替代路径恢复与 `.lock` 残留回收。

MCP-02 第一批 `0.3.12`：stdio 子进程 stderr 改为 `piped` 后台 drain，保留最多 2 KiB 尾部；仅 `Error::Protocol`/`CallFailure::Failed` 时输出净化后的 ≤512 字符 `MCP stderr:` 诊断；成功/超时/取消/拒绝路径不转发，退出码与工具语义不变；见 [53 · MCP stderr](53-mcp-stderr.md) 与 [55 · 复核](review/55-mcp-stderr-capture.md)。MCP-02 仍保留 HTTP/SSE、连接复用、resources/prompts/tasks、OAuth、握手 ESC 等扩展面。

STORE-02 第三批 `0.3.13`：新增非交互 `rcc sessions prune KEEP`（0..=100000），复用 `session::prune(keep, None)`，非法参数 `USAGE` 退出码 2，CLI 无当前会话保护（活跃会话仍由 `try_lock` 跳过）；见 [54 · 会话清理 CLI](54-sessions-prune-cli.md) 与 [56 · 复核](review/56-sessions-prune-cli.md)。STORE-02 仍保留旧超限日志迁移、自动清理/压缩归档、替代路径恢复与 `.lock` 残留回收。

PERM-03 第一批 `0.3.14`：新增 `RCC_NO_USER_RULES` 用户规则禁用开关，`1` 跳过 `~/.rcc/rules.json` 且不访问/校验，`0`/缺省保持原行为，其它值联网前退出码 2；见 [55 · 用户规则禁用开关](55-user-rules-disable.md) 与 [57 · 复核](review/57-user-rules-disable.md)。PERM-03 仍保留审计事件/来源/审批执行结果、匹配粒度与交互记忆等扩展面。

PERM-03 第二批 `0.3.15`：工具审批/执行结果审计，预检记录加 `phase:"precheck"`，`Registry::finish` 追加 `phase:"result"`（`tool/截断 target/status`，status 按 Outcome 映射 `ok/denied/declined/failed/cancelled/invalid_stop/budget_exhausted`），结果写失败仅告警；见 [56 · 结果审计](56-permission-result-audit.md) 与 [58 · 复核](review/58-permission-result-audit.md)。

STORE-02 第四批 `0.3.16`：`/export` 改用 `BufWriter` 分段流式写出 Markdown（头部 + 逐对 Question/Answer），输出字节、`create_new` 防覆盖/链接、错误清理与 `--no-save` 行为不变；见 [57 · 导出流式写出](57-export-streaming.md) 与 [59 · 复核](review/59-export-streaming.md)。

PERM-03 第三批 `0.3.17`：`TargetRule` 增加 `RuleSource`（`cli`/`project`/`user`），`Policy::explain_call` 同时返回决策与最高优先级命中规则；预检审计新增 `rule_source`（规则来源 / `base` / `repeated_denial`）与 `rule_match`（命中 pattern 或 `null`）；见 [58 · 规则命中来源审计](58-rule-source-audit.md) 与 [60 · 复核](review/60-rule-source-audit.md)。

STORE-02 第五批 `0.3.18`：`rcc sessions prune KEEP --dry-run` 预览旧会话清理，与真实 `prune` 共用 `prune_mode` 并同样 `try_lock` 跳过忙碌会话，只输出 `Would remove N sessions (kept K, skipped S busy)` 不删 `.jsonl`；交互 `/sessions prune` 与默认真实删除不变；见 [59 · `sessions prune --dry-run`](59-sessions-prune-dry-run.md) 与 [61 · 复核](review/61-sessions-prune-dry-run.md)。

STORE-02 第六批 `0.3.19`：交互 `/sessions prune KEEP --dry-run` 预览，复用 `session::prune_dry_run` 与当前会话保护，只输出 `Would remove N sessions (kept K, skipped S busy)` 不删 `.jsonl`；Usage 为 `Usage: /sessions prune KEEP (0..=100000) [--dry-run]`（保留旧前缀）；默认真实删除不变；见 [60 · 交互 `/sessions prune --dry-run`](60-interactive-prune-dry-run.md) 与 [62 · 复核](review/62-interactive-prune-dry-run.md)。

PERM-03 第四批 `0.3.20`：每次审计追加对 `<FILE>.lock` 独占加锁；`RCC_AUDIT_ROTATE_BYTES=1024..=1073741824` 时追加前若现有文件非空且将超阈值则轮转到 `<FILE>.1`（单备份，`0`/缺省关闭，非法值联网前退出 2）；预检写失败仍 fail-closed，结果写失败仅告警；见 [61 · 审计文件跨进程锁与按大小轮转](61-audit-rotation.md) 与 [63 · 复核](review/63-audit-rotation.md)。

PERM-03 第五批 `0.3.21`：结果审计新增 `approval`（`auto`/`confirm`/`none`）；`Registry.pending_approval` 按 `(Kind,target)` FIFO 记录 precheck 通过后的方式并在 `finish` 消费；见 [62 · 审计结果记录审批方式细分](62-approval-audit.md) 与 [64 · 复核](review/64-approval-audit.md)。

MCP-02 第二批 `0.3.22`：stdio stderr 捕获改为前 1 KiB + 后 1 KiB（总限 2 KiB）；输出截断时保留前 256 + ` ... ` + 后 253（总长 ≤512）；触发条件仍仅 `Error::Protocol`/`CallFailure::Failed`；见 [63 · MCP stderr 前尾保留](63-mcp-stderr-head-tail.md) 与 [65 · 复核](review/65-mcp-stderr-head-tail.md)。

MCP-02 第三批 `0.3.23`：`MCP stderr:` 诊断输出条件扩展 `Timeout`/`Cancelled`（list/perform 的 `Error::{Timeout,Cancelled}` 与 call 的 `CallFailure::{Timeout,Cancelled}`）；`Declined`/成功/用法错误仍不打印；捕获/净化上限与错误语义不变；见 [64 · MCP stderr 覆盖超时与取消](64-mcp-stderr-timeout.md) 与 [66 · 复核](review/66-mcp-stderr-timeout.md)。

HOOK-02 第三批 `0.3.24`：hook payload 超限截断追加 `…[truncated]` 标记（12 字符），总字符数仍为 env 1024 / stdin 3800；未超限或恰好等于上限不加标记；见 [65 · Hook payload 截断标记](65-hooks-truncation-marker.md) 与 [67 · 复核](review/67-hooks-truncation-marker.md)。

PERM-03 第六批 `0.3.25`：`Read` 的 `Deny` 规则也会过滤 `Glob`/`Grep` 候选路径（命中即隐藏）；仅传播 Deny，Read Allow 不充当搜索白名单；`Glob`/`Grep` 自身规则与 `Read` 决策不变；见 [66 · Read deny 自动过滤 Glob/Grep](66-read-deny-filter-search.md) 与 [68 · 复核](review/68-read-deny-filter-search.md)。

REL-01 跨平台验证基座 `0.3.26`：新增 `.github/workflows/ci.yml` 在 `ubuntu-latest` / `macos-latest` 跑 `scripts/verify.py`（Ubuntu 额外 `coverage.py`）；修复测试 `stdin.close()` 后 `communicate()` 的 POSIX `flush of closed file`（`tests/network.py::close_stdin`）；CI run `52941123764` 两平台通过（220 tests，1 个 Windows 专属跳过；Ubuntu 覆盖率 8417/9095 = 92.55%）；见 [67 · GitHub Actions 跨平台验证基座](67-github-actions-matrix.md) 与 [69 · 复核](review/69-github-actions-matrix.md)。

REL-01 真实模型验收重跑 `0.3.27`：用 HyperAI OpenAI 兼容 key 运行 `scripts/accept_real.py` 全量 **R1–R11**，**11/11 passed**；其中 R9/R10/R11 首次真实通过（`summary_ready=true`、`summary_merged=true`、`summary_refreshed=true summary_used=true`）；产品源码零改动，见 [68 · REL-01 真实模型验收重跑](68-real-acceptance-rerun.md) 与 [70 · 复核](review/70-real-acceptance-rerun.md)。

SH-01 第一批 `0.3.28`：Shell 新增 opt-in `--sandbox`（必须搭配 `--allow-shell`）；Windows Job Object（512 MiB 作业内存 / 32 进程 / kill-on-close，CREATE_SUSPENDED + AssignProcessToJobObject + NtResumeProcess），Linux Landlock 写隔离（root 外写入 EACCES），macOS 及其他平台在 Registry 阶段拒绝；测试 345（Rust 110 + 11 集成 + Python 224）、覆盖率 92.44%、Release 10,706,944 字节；见 [69 · Shell 沙箱](69-shell-sandbox.md) 与 [71 · 复核](review/71-shell-sandbox.md)。

SH-01 第二批 `0.3.29`：Windows 的 `--sandbox` 命令改以 Low 完整性运行（`CreateRestrictedToken` + `SetTokenInformation(TokenIntegrityLevel)` + `CreateProcessAsUserW`，非提权可用、零新依赖），授权 root 之外的写入被内核 no-write-up 拒绝，读与网络不受限；root 的强制标签每个问题懒降一次、`Registry` 析构时原样还原（无标签 / Medium 降，Low 复用，其他拒绝）；`TEMP`/`TMP` 指到 `<root>\.rcc-sandbox-tmp`（不重定向则 `link.exe` 失败）；名字 `job-object+low-integrity`；msys/Cygwin 程序不能运行；测试 353（Rust 117 + 11 集成 + Python 225）、覆盖率 92.48%、Release 10,829,824 字节；见 [70 · 低完整性写隔离](70-low-integrity-sandbox.md) 与 [72 · 复核](review/72-low-integrity-sandbox.md)。

SH-01 第三批 `0.3.30`：Linux 的 Landlock 沙箱里 `/tmp` 不可写，本批把沙箱命令的 `TMPDIR`（连同 `TEMP` / `TMP`）指到 `<root>/.rcc-sandbox-tmp`——每问题懒创建一次、结束移除、被强杀留下的残留复用后移除、名字被普通文件占住则拒绝；守卫升为平台无关的 `sandbox::Guard`（Windows = 临时目录 + 标签降 / 还原，Linux = 临时目录），Windows 行为不变；Landlock 规则、名字 `landlock` 与 macOS 拒绝不变。测试 354（Rust 118 + 11 集成 + Python 225）、覆盖率 92.50%、Release 10,752,000 字节；Linux 的运行时验证来自本机 Docker 容器实测（`mktemp` 被拒、`$TMPDIR` 可写、`Guard` 生命周期）与 GitHub Actions；见 [71 · Linux 沙箱临时目录](71-linux-sandbox-tmpdir.md) 与 [73 · 复核](review/73-linux-sandbox-tmpdir.md)。

REL-01 进展（2026-12-31）：Moonshot 模型列表可用（`kimi-k2.6` 等），但账户余额为 0，`accept_real.py` 的 `R1` 通过、`R2` 返回 `HTTP 429: rate limit or quota reached`；外部 HyperAI 新 key 探测 OpenAI `/v1/models`、`/v1/chat/completions`、`/v1/responses` 可用，但 `/v1/messages` 返回 403；`0.3.27` 用该 key 全量 R1–R11 **11/11 passed**（含 R9/R10/R11 首次通过）。`0.3.26` 已通过 GitHub Actions Linux/macOS `verify.py`（含 Ubuntu coverage 92.55%），Gitee CI 结果仍未核对；Anthropic 真实验收仍被外部余额阻塞。0.4.0 触发条件未变。

REL-01 进展（2027-01-01）：Anthropic 协议真实验收打通，`scripts/accept_real.py` 全量 **R1–R11 11/11 passed**（模型 `claude-sonnet-5-5`，经第三方中转端点接入；R1–R8 为基础协议用例，R9–R11 为模型摘要用例），结论为「Anthropic 协议实现已验证（第三方中转端点）」，见 [03](03-acceptance.md)。凭据与端点地址不入库、不入包。REL-01 整体仍不关闭：仅剩 Gitee 流水线结果核对。

穿插（不占批次号）：

- **REL-01 剩余**：仅剩 Gitee CI 结果核对。（OpenAI 真实 R1–R11 已由 `0.3.27` 通过；Anthropic 协议 R1–R11 已于 2027-01-01 用 `claude-sonnet-5-5` 经第三方中转端点 **11/11 通过**，协议实现已验证，见 [03](03-acceptance.md)；Linux / macOS 已由 `0.3.26` GitHub Actions `verify.py` 覆盖。整体仍不关闭。）
- **REL-02**：许可证已由项目所有者确定为 MIT OR Apache-2.0（`LICENSE-MIT` / `LICENSE-APACHE`）；剩余第三方声明、签名与发行附件。
- **SH-01（部分落地）**：`0.3.28` 完成 Shell 沙箱第一批（`--sandbox`：Windows Job Object / Linux Landlock 写隔离，见 [69](69-shell-sandbox.md)），`0.3.29` 完成第二批 Windows 低完整性写隔离（见 [70](70-low-integrity-sandbox.md)），`0.3.30` 完成第三批 Linux 沙箱临时目录（见 [71](71-linux-sandbox-tmpdir.md)）；仍缺 Linux seccomp/网络限制、读隔离、macOS 沙箱、后台/流式/会话命令、输出总量预算与文件授权组合。
- **FS-01（P1）**：同一状态目录的 RCC 写入增加提交锁，需断电/强杀恢复测试。`0.3.9` 已落地检查点 staging 原子发布、提交锁内遗留 staging 清理、强杀锁释放/只读目标回归（见 [50](50-state-checkpoint-durability.md)）；剩余外部非协作竞态、真实断电与 Windows 目录项持久性。

## 三、版本策略

| 版本 | 触发条件 |
|---|---|
| `0.3.x` | L8–L12 与后续补丁，每批一个 patch（`0.3.26` 起含 GitHub Actions 跨平台验证；`0.3.28` 起含 SH-01 Shell 沙箱，`0.3.29` 起 Windows 含写隔离，`0.3.30` 起 Linux 含 `TMPDIR` 重定向） |
| `0.4.0` | REL-01 全部关闭（第二协议 + Linux/macOS + CI），**或** Shell 沙箱落地使 M4 完成——哪个先到用哪个 |
| `1.0.0` | REL-02 关闭（许可 + 签名）且 P1/P2 全部清零 |

minor 只跟真实里程碑挂钩，不因为 patch 数字大了就升（`0.2.17` 时的讨论见 [40](40-rust-advantage.md)）。

## 四、明确不做

- 追 jcc 的 29 个斜杠命令、TUI、`--serve`——Java 已做，Rust 做了没有代差。
- 精确 tokenizer——估算再准替代不了模型摘要；L12 已由 `0.3.6` 落地 opt-in 模型摘要，不靠估算精化替代语义压缩。
- 自动恢复 / 自动压缩 / 自动重试——会话与上下文保持"人发起"（[21](21-harness-5-rounds.md) D4.3、结论 5）；`/compact model` 也必须显式输入，不自动触发。
- 在未显式 opt-in 时引入任何第二次模型调用（`0.3.6` 的摘要只由 `/compact model` 触发）。

## 五、与现有文档的关系

- 本文只定批次与版本；每批的实现细节仍走 `NN-主题.md` 设计 + `review/NN` 复核。
- OPEN-ITEMS 继续是"还有什么没解决"的唯一来源；本文不复制它的内容，只引用编号。
- `02-plan.md` 的"后续"行与 README 路线图改为指向本文；历史条目保留。
