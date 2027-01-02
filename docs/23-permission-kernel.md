# 23 · 权限判定内核（L2）

日期：2026-12-30 · 版本：`0.2.2`（后续 `0.2.3` 上下文模板改动后 `repl.rs` 等行号可能后移，以符号名为准） · 平台：Windows x86_64 MSVC（实测）

对应 [21 · Harness 五轮学习](21-harness-5-rounds.md) 第 2 轮的 L2：把原先分散在 `Registry` 字段与 `allowed()` 里的权限判断收敛为 `Allow / Ask / Deny` 规则判定，并加入会话内拒绝计数。现有 CLI 行为与工具 schema 保持不变。

> 后续变更：`0.3.54` 起结果审计为 `status:"denied"` 增加封闭 `reason`（见 [95](95-result-denial-reason.md)）；`0.3.55` 起同一用户问题内支持按精确调用的 `allow-always` 审批记忆（`approval:"remembered"`，见 [96](96-allow-always-approval.md)）；下文保留 `0.2.2` 历史快照。

## 决策模型

- `Decision { Allow, Ask, Deny }`；`Rule { kind: Option<Kind>, decision }`；`Policy::decide(kind)` 按 **Deny > Ask > Allow** 合并匹配规则，没有任何规则命中默认 **Deny**（`src/permissions.rs:7-61`）。
- 规则仅由 CLI flag 翻译产生，未新增 CLI 参数：

| 现有 flag | 翻译后的规则 |
|---|---|
| `--allow-read FILE…` | `Read` → Allow；其余工具无规则（Deny） |
| `--share-project` | `Read` / `Glob` / `Grep` → Allow；其余无规则（Deny） |
| `--allow-edit FILE`（文件已存在） | `Read` → Allow、`Edit` → Ask；`Write` 无规则（Deny） |
| `--allow-edit FILE`（文件不存在） | `Write` → Ask；`Read` / `Edit` 无规则（Deny） |
| `--allow-shell` | `Shell` → Ask；其余无规则（Deny） |
| 默认 / 仅 `--root DIR`（RCC 自动加载或 `--trust-rcc` 兼容） | 无规则 → 全部 Deny；`RCC.md` 是项目偏好，不增加任何工具规则 |
| 普通聊天/只读/MCP/子代理父模式（`0.3.4`，非编辑/Shell） | 额外 `Skill → Allow`（只读指令加载）；项目技能索引仍需 `--trust-skills`；编辑/Shell 下 `Skill` 无规则 → Deny；子代理只保留父 Read/Glob/Grep |

- `--allow-edit` 新建文件成功后，`Registry::modify` 把规则切换为已有的 `Read` Allow + `Edit` Ask（移除 `Write` Ask），与原有“新建后下一次模型请求只能 Read/Edit、再次 Write 被拒”行为一致。
- 工具是否出现在 `schemas()` 中由 `decision(kind) != Deny` 决定；`invoke` / `modify` 内部仍保留 Deny 防御检查，但权限单入口是 `Registry::precheck` + `Registry::finish`（`src/tools.rs:129-156`）。

## 单入口判定与拒绝计数

- `precheck(call)`（`src/tools.rs:132`）：
  1. 先查 `DenialTracker::blocked(call)`：同 `(Kind, target)` 已有 3 次拒绝时直接返回 `Outcome::Failed("Tool denied: repeated attempts for <Tool> on the same target after 3 denials; stop retrying this call")`，不进入审批/执行。
  2. 再查策略：`Decision::Deny` 返回 `Outcome::Failed("Tool denied")`（保持原有文案，Edit/Shell 等路径逐字兼容）。
- `finish(call, outcome)`（`src/tools.rs:145`）按结果登记：
  - `Failed("Tool denied")`、`Failed("Read denied")`、`Failed("Declined")` 记一次拒绝；
  - `Failed("Tool denied: repeated …")` 不重复累加；
  - 其它 `Failed(_)` / `Content(_)` 视为该目标本次未被拒，清除该键计数（例如审批通过、命令执行完成或超时）；
  - `Cancelled` / `InvalidStop` / `BudgetExhausted` 不改变计数。
- `DenialTracker`（`src/permissions.rs:63-95`）只放内存：键为 `(Kind, target)`，其中 target 对 Read/Glob/Grep 是模式或路径字符串、Edit/Write 是 `file_path`、Shell 是 `command`（不含 timeout）；同一键连续 3 次拒绝后 blocked，上限封顶 3。无落盘、无跨进程共享。
- 计数生命周期：`Registry` 每问新建，由 `main::ask` 在入口与出口和调用方持有的 `DenialTracker` 交换（`src/main.rs:165,276`）。`-p` 单次任务用局部 tracker；`rcc chat` 在 `repl::start` 持有跨问题 tracker，并在 `/clear`、成功 `/model` 切换、`/resume` 重置时清空（`src/repl.rs:143,222,272,286,293`）。
- Shell 的主线程审批分支同样先 `precheck`、审批/执行后 `finish`（`src/main.rs:207-234`）；`tools::batch` 的 Shell/Edit/Write/只读路径全部走统一 `precheck`/`finish`（`src/tools.rs:283-383`）。只读批次仍按 4 个一组并行，仅门禁与结果登记在批次顺序中串行。

## 源码位置（当前行号）

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/permissions.rs` | `Decision` / `Rule` / `Policy` / `DenialTracker` 与 flag → 规则翻译 | `Decision`(7)、`Policy::decide`(40)、`DENIAL_LIMIT`(63)、`DenialTracker`(66)、`registry`(97) |
| `src/tools.rs` | 统一门禁、完成登记、schema 过滤、批处理接线 | `decision`(129)、`precheck`(132)、`finish`(145)、`schemas`(157)、`modify`(221)、`prepare_shell`(243)、`batch`(283)、`read_batch`(335) |
| `src/main.rs` | `ask` 持有 tracker 交换，Shell 分支门禁/登记 | `ask`(131)、swap(165,276)、Shell `precheck`(217)、`finish`(233) |
| `src/repl.rs` | chat 会话级 tracker 与重置点 | `DenialTracker::default`(143)、重置(222/272/286/293) |
| `src/lib.rs` | `Kind` 派生 `Hash` 以作拒绝键 | `Kind`(55) |

## 测试与验收

- Rust 新增 4 项单测：`permissions.rs` 中策略优先级/默认 Deny、CLI flag 翻译矩阵、`DenialTracker` 键/重置/Shell timeout 忽略；`tools.rs` 中 `repeated_policy_denials_escalate_without_execution`。Rust 单测 48 + 离线集成 11 = 59。
- Python 新增 2 项：`tests/shell.py::test_repeated_denials_block_same_call_without_another_prompt`（同一 Shell 命令连续拒绝 3 次后第 4 次不再弹确认，结果含重复拒绝提示，且命令未执行）；`tests/edit.py::test_agent_write_then_same_write_denied`（新建文件成功后的下一次 Write 被拒且 schema 切换为 Read/Edit）。Python 合计 149。
- 全量：208 项测试（Rust 59 + Python 149）；LLVM 行覆盖 4141/4556 = **90.89%**（门禁 85%），`permissions.rs` 278 行覆盖 276 行（99.28%）。
- Release 构建 `cargo build --release --offline --locked` 通过；`rcc --version` = `0.2.2`；体积 9.15 MB。

## 已知边界（PERM-01）

- 规则只按工具类型匹配（`Rule.kind` 为 `None` 或单个 `Kind`），尚无路径/命令 glob 规则、项目/用户规则文件、持久化规则或 allow-always；扩展前需设计规则语法与来源优先级。
- 拒绝计数只在内存、按精确的 `(工具, 目标字符串)` 键计数；同一路径的不同写法（如 `./a.txt`）或同一命令的不同空白/引号写法视为不同目标；`/clear`、成功切模型、恢复/切换会话、进程退出都会清空。
- 计数覆盖权限策略拒绝、`Read denied`（未授权快照路径）与审批 `Declined`；用户 `Cancelled`、超时或其它执行失败不算拒绝，且会清除该目标的连续计数；第 3 次拒绝之后的同调用直接 Deny，不再弹确认码。
- 未实现 approval 的 always-deny 选择、拒绝原因分类统计或跨会话审计日志；always-allow 已由 `0.3.55` 在单个用户问题内按精确调用实现（不跨问题、不写规则，结果记 `approval:"remembered"`，见 [96](96-allow-always-approval.md)、[101](review/101-allow-always-approval.md)）；拒绝结果原因已由 `0.3.54` 为 `status:"denied"` 提供封闭 `reason`（见 [95](95-result-denial-reason.md)）。