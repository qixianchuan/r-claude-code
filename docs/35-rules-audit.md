# 35 · 权限审计日志 v0（PERM-03 续）

日期：2026-12-30 · 版本：`0.2.14` · 平台：Windows x86_64 MSVC（实测）

对应 [29](29-permission-rules.md)、[30](30-permission-path-filter.md)、[31](31-project-rules.md)、[33](33-user-rules.md) 的权限规则体系：新增显式 `--rules-audit FILE`，对每次工具 `precheck` 追加一行 JSONL 审计记录；**审计写入失败按失败闭合处理**，不继续执行工具。

> 后续变更（`0.3.15`）：预检记录增加 `"phase":"precheck"`；`Registry::finish` 为每次调用追加 `"phase":"result"` 记录（`time_ms/tool/target/status`），status 取自 `Outcome`（ok/denied/declined/failed/cancelled/invalid_stop/budget_exhausted）；结果记录写失败只告警不改变已执行结果。详见 [56 · 工具审批/执行结果审计](56-permission-result-audit.md)。
>
> 后续变更（`0.3.17`）：预检记录增加 `rule_source`（`user`/`cli`/`project`/`base`/`repeated_denial`）与 `rule_match`（命中规则 pattern 或 `null`）。详见 [58 · 规则命中来源审计](58-rule-source-audit.md)。
>
> 后续变更（`0.3.20`）：每次追加对 `<FILE>.lock` 独占加锁；设置 `RCC_AUDIT_ROTATE_BYTES=1024..=1073741824` 时，追加前若将超阈值则把当前文件轮转到 `<FILE>.1`（单备份，`0`/缺省关闭）。详见 [61 · 审计文件跨进程锁与按大小轮转](61-audit-rotation.md)。
>
> 后续变更（`0.3.21`）：结果记录增加 `approval`（`auto` / `confirm` / `none`），区分规则/下限直接放行与六位确认通道。详见 [62 · 审计结果记录审批方式细分](62-approval-audit.md)。
> 后续变更（`0.3.44`）：预检记录新增 `rule_matches` 数组（按 user → cli → project 加载顺序列出全部命中的 target rule，每项 `source`/`decision`/`match`；无命中为空数组；`Glob`/`Grep` 调用级为空数组）。详见 [85 · 权限规则全量命中枚举](85-rule-hit-enumeration.md)。
>
> 后续变更（`0.3.45`）：轮转支持多代备份——`RCC_AUDIT_ROTATE_GENERATIONS=1..=16`（缺省 1 保持单备份）保留 `FILE.1..FILE.N`，轮转前预校验全部备份槽（链接/目录拒绝且不改动文件），非法值联网前退出 2；不做压缩。详见 [86 · 审计日志多代轮转](86-audit-multi-generation-rotation.md)。
>
> 后续变更（`0.3.54`）：结果记录在 `status:"denied"` 时新增封闭 `reason`（`base_deny` / `rule_deny` / `repeated_denial` / `audit_failed` / `read_unavailable` / `execution_deny`），见 [95 · 拒绝结果的原因入审计](95-result-denial-reason.md)。
>
> 后续变更（`0.3.55`）：结果记录 `approval` 新增 `remembered`（最终 `Ask` 且该精确调用已在当前问题内用 `!` 选择记住；首次 `Always` 仍记 `confirm`，`Once` 不记住，新问题不继承），见 [96 · 同一问题内的 allow-always 审批记忆](96-allow-always-approval.md)。

## 用法与记录格式

```powershell
.\target\release\rcc.exe -p "检查项目" --root . --share-project --rules .\rules.json --rules-audit .\audit.jsonl
.\target\release\rcc.exe chat --root . --allow-edit notes.txt --trust-rules . --rules-audit .\audit.jsonl
```

- 每个被检查的工具调用写入一行 JSON（追加到指定文件；文件不存在时创建，父目录必须已存在）。
- 字段：

| 字段 | 含义 |
|---|---|
| `time_ms` | Unix 毫秒时间戳 |
| `phase` | `precheck`（预检决策，`0.3.15` 起）或 `result`（调用结果，`0.3.15` 起） |
| `tool` | 工具名：`Read` / `Glob` / `Grep` / `Edit` / `Write` / `Shell` / `Subagent` / `Mcp` |
| `target` | 被审计的目标字符串，最多 256 字符（超出追加 `…`）；来源与权限规则的目标口径一致：`Read/Edit/Write` 为 `file_path`，`Glob/Grep` 为 `pattern`，`Shell` 为原始 `command`，`Subagent` 为 `prompt`，`Mcp` 为完整工具名（不含参数；`0.3.58` 起规则的 `arguments` 约束也不入审计，见 [99](99-mcp-argument-rules.md)） |
| `base` | 仅 `precheck`：CLI 能力下限决策：`allow` / `ask` / `deny` |
| `decision` | 仅 `precheck`：合并用户/CLI/项目规则后的调用决策；连续拒绝封锁时为 `deny` |
| `repeated_denial` | 仅 `precheck`：是否触发“同工具同目标连续 3 次拒绝后直接拒绝”的封锁 |
| `rule_source` | 仅 `precheck`（`0.3.17` 起）：最终决定来源：`user` / `cli` / `project`（命中 target rule），`base`（无规则命中，来自 CLI 下限）或 `repeated_denial`（拒绝封锁覆盖） |
| `rule_match` | 仅 `precheck`（`0.3.17` 起）：命中规则的 `match` pattern；`base` 或 `repeated_denial` 时为 `null` |
| `rule_matches` | 仅 `precheck`（`0.3.44` 起）：按加载顺序（user → cli → project）列出本次调用匹配的全部 target rule，每项 `{"source","decision","match"}`；无命中为 `[]`；不受 base 下限与 `repeated_denial` 影响；`Glob`/`Grep` 调用级为空数组（逐路径过滤不逐文件入审计） |
| `status` | 仅 `result`：`ok` / `denied` / `declined` / `failed` / `cancelled` / `invalid_stop` / `budget_exhausted`（不记录错误消息/正文） |
| `approval` | 仅 `result`（`0.3.21` 起）：`auto`（precheck 最终 Allow 跳过确认）/ `confirm`（最终 Ask 走六位确认，是否批准看 `status`）/ `remembered`（最终 Ask 且该精确调用已在当前问题内选择 `!` 记住，跳过确认但仍输出预览；`0.3.55` 起）/ `none`（未通过 precheck 或无记录） |

- 示例（实际为单行压缩 JSON）：

```json
{"base":"allow","decision":"deny","repeated_denial":false,"target":"secret.txt","time_ms":1790000000000,"tool":"Read"}
```

## 安全与失败行为

- `--rules-audit FILE` 显式传入、只能出现一次；启动时校验：若路径已存在，必须是普通文件且非符号链接/Windows 重解析点（`Invalid rules audit file`）；否则尝试以追加模式打开（`Cannot open rules audit file`），失败即退出码 2 / `chat` 启动失败，不进入网络请求。
- 运行时 `append_audit` 失败（打开/写入错误）时，`Registry::precheck` 返回 `Tool denied: permission audit failed (<原因>)`，工具不执行；不会静默跳过审计。
- 审计记录只包含 `precheck` 时已知的决策信息，不记录审批码、用户输入、工具输出、`args` 具体内容（`Mcp` 只记工具名）、规则来源文件名或耗时结果。
- `Read`/`Glob`/`Grep` 的路径过滤（`Glob/Grep` 候选文件过滤）在 `invoke/search` 内完成；审计只记录调用级 `base/decision`，不逐文件列出被过滤的隐藏文件。
- `chat` 中 `--rules-audit FILE` 与其他文件授权参数同生命周期：`/clear`、成功 `/model` 切换、`/resume` 清空；`--resume` 不能与它同用；每条问题重建注册表时复验审计路径。
- 只读子代理的 `readonly_child()` 不继承审计路径（`audit: None`），子代理内部调用不写入父审计文件；父级仅记录一次 `Subagent` 调用。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/permissions.rs` | `check_audit_path`、`audit_clamp`、`append_audit`、`--rules-audit` 解析与启动校验 | `decision_name`(356)、`check_audit_path`(365)、`audit_clamp`(379)、`append_audit`(387)、解析(484)、装配(621) |
| `src/tools.rs` | `Registry.audit` 字段与 `precheck` 审计/失败闭合 | 字段(170)、`precheck`(182) |
| `src/repl.rs` | `chat --rules-audit FILE` 启动校验并存入 options | 132 |

## 测试与验收

- Rust 新增 `rules_audit_logs_precheck_and_fails_closed_on_write_error`：注册表带 `--rules` 拒绝 `secret.txt` 与 `--rules-audit`；`precheck` 产生两行 JSONL（`secret.txt` base `allow`/decision `deny`，`ok.txt` `allow`）；随后将审计文件替换为目录，`precheck` 返回含 `permission audit failed` 的失败结果（失败闭合）。
- Python `tests/rules.py` 新增 `test_rules_audit_logs_decisions_and_rejects_invalid_path`：端到端脚本模型产生两条审计记录并断言字段；`--rules-audit` 指向目录时退出码 2 且无网络请求；重复 `--rules-audit` 退出码 2。
- 全量：Rust **86**（75 单测 + 11 离线集成）+ Python **184** = **270** 项测试；`python scripts/verify.py` 通过（Debug/Release 各 184 项 Python）。
- LLVM 行覆盖 **6426/6998 = 91.83%**（门限 85%）。
- Release `rcc 0.2.14`，10,260,992 字节（9.79 MB）。

## 已知边界（PERM-03 剩余）

- `0.3.15` 起记录审批/执行结果状态（`phase=result` + `status`），`0.3.17` 起预检记录命中的规则来源与模式（`rule_source`/`rule_match`，只记最高优先级一条，同优先级取 user→cli→project 先出现者；Glob/Grep 逐文件过滤仍为 `base`），`0.3.20` 起追加持有 `<FILE>.lock` 独占锁并支持按大小轮转 `<FILE>.1..N`（`RCC_AUDIT_ROTATE_BYTES`；`0.3.45` 起 `RCC_AUDIT_ROTATE_GENERATIONS=1..=16` 控制代数，缺省单备份，见 [86](86-audit-multi-generation-rotation.md)），`0.3.21` 起结果记录以 `approval` 区分 `auto`/`confirm`/`none`（`auto` 不细分 base 与规则 allow，规则来源看 precheck 的 `rule_source`），`0.3.55` 起新增 `remembered`（当前问题内精确调用已用 `!` 记住，见 [96](96-allow-always-approval.md)），但仍不记录审批耗时、错误消息或规则文件绝对路径；全部命中规则自 `0.3.44` 起由预检记录的 `rule_matches` 列出（`Glob`/`Grep` 逐路径过滤仍不在其列）；不是完整安全事件日志。
- 不做压缩归档；超过配置代数的最旧备份在轮转时删除；追加由 `<FILE>.lock` 侧车锁在 RCC 进程间串行化，外部非协作进程直接写审计文件不受约束。
- `target` 只保留前 256 字符，长命令/prompt 的命令尾部不会进入审计；`Mcp` 不记录参数（`0.3.58` 起规则可用 `arguments` 按参数约束，见 [99](99-mcp-argument-rules.md)，但 `target`/`rule_match`/`rule_matches` 仍只记工具名与名称 glob）。
- 隐式项目规则自动发现已于 `0.3.43` 支持 deny-only（见 [84](84-project-rules-auto-discovery.md)）；`0.3.44` 起预检记录的 `rule_matches` 列出全部语法命中（见 [85](85-rule-hit-enumeration.md)），问题内精确调用的 `allow-always` 已由 `0.3.55` 支持（见 [96](96-allow-always-approval.md)），但仍无 always-deny、规则命中差异诊断或跨会话信任持久化；`Read` 路径 deny 不自动扩大为 Glob/Grep 过滤。
