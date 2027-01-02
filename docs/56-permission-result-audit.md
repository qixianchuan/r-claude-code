# 56 · 工具审批/执行结果审计（PERM-03 第二批）

日期：2026-12-31 · 版本：`0.3.15` · 平台：Windows x86_64 MSVC（实测）

对应 [OPEN-ITEMS](OPEN-ITEMS.md) 的 **PERM-03** 剩余项“审批结果/执行结果审计”。此前 `--rules-audit FILE` 只在 `Registry::precheck` 写调用级预检记录；本批在 `Registry::finish` 追加结果记录。

> 后续变更：`0.3.33` 为 `status:"failed"` 增加截断后的 `message`（[74](74-audit-failure-message.md)）；`0.3.54` 为 `status:"denied"` 增加封闭 `reason`（[95](95-result-denial-reason.md)）；`0.3.55` 结果记录 `approval` 新增 `remembered`，表示最终 `Ask` 的精确调用已在当前用户问题内用 `!` 记住（见 [96](96-allow-always-approval.md)），预检与其他状态保持本稿口径。下文保留 `0.3.15` 历史快照。

## 行为

- 预检记录（既有，`Registry::precheck`）：字段 `time_ms/tool/target/base/decision/repeated_denial`，本批增加 `"phase":"precheck"`；写失败仍 fail-closed（工具调用被阻断）。
- 结果记录（新增，`Registry::finish`）：`time_ms/phase:"result"/tool/target/status`，目标沿用 `audit_clamp`（≤256 字符），不写工具参数/结果正文。
- `status` 映射：
  | Outcome | status |
  |---|---|
  | `Content(_)` | `ok` |
  | `Failed("Tool denied")` / `Failed("Read denied")` / `Failed("Tool denied: ...")` | `denied` |
  | `Failed("Declined")` | `declined` |
  | 其它 `Failed(_)` | `failed` |
  | `Cancelled` | `cancelled` |
  | `InvalidStop` | `invalid_stop` |
  | `BudgetExhausted` | `budget_exhausted` |
- 结果记录写入失败只在 stderr 打印 `Permission audit result failed`，不改变已返回的 `Outcome`（执行后无法回滚）；`--rules-audit` 路径仍在启动前校验。
- 未指定 `--rules-audit` 时不产生任何审计写入或额外 I/O。

## 为什么不是别的做法

- **保留预检记录并加 `phase`**：不破坏既有字段名/语义；结果记录用 `phase` 区分，旧消费者只需忽略未知字段或按 `phase` 过滤。
- **状态来自 `Outcome`**：`finish` 已覆盖 Read/Glob/Grep 批、Edit/Write、Shell、MCP、Subagent 所有路径，统一在此记录结果，避免在每个执行分支重复写审计。
- **不写消息正文/参数**：避免审计日志携带文件内容、命令或错误消息里的敏感数据；排障可结合 `RCC_LOG`/工具结果。
- **结果失败不 fail-closed**：写失败无法撤销已完成的工具副作用；仅告警并保持结果返回，预检仍保持 fail-closed。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/permissions.rs` | `append_audit` 增加 `"phase":"precheck"`；新增 `append_result_audit(path, call, status)` 写 `phase:"result"` 记录 | `append_audit`(约 389)、`append_result_audit`(428) |
| `src/tools.rs` | `Registry::finish` 将 `Outcome` 映射为 status，存在 `self.audit` 时追加结果记录，写失败只告警 | `Registry::finish`(267) |
| `tests/rules.py` | 审计回环断言更新为 4 条（precheck/result 各两条）并校验 status 与不含 content | `test_rules_audit_logs_decisions_and_rejects_invalid_path` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.14` → `0.3.15`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- `tests/rules.py::test_rules_audit_logs_decisions_and_rejects_invalid_path`：读取 `Read secret.txt`（规则 deny）与 `Read ok.txt`（allow）的 4 条审计记录，顺序为 `precheck(secret, deny) → result(secret, denied) → precheck(ok, allow) → result(ok, ok)`；`result` 记录无 `content` 字段；审计路径为目录/重复 flag 仍在联网前失败闭合。
- Rust `permissions::tests::rules_audit_logs_precheck_and_fails_closed_on_write_error` 仍验证纯 `precheck` 写失败闭合（该单测不调 `finish`，保持 2 条预检记录）。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **108 单测 + 11 离线集成 = 119**，Python 各 **215**，合计 **334**；Python inventory：`edit32 hooks12 mcp9 mcp_stdio10 network40 providers16 rules10 search6 session46 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**8252/8911 = 92.60%**（`0.3.14` 为 8216/8870 = 92.63%；`permissions.rs` 1280 行/33 未覆盖 = 97.42%，`tools.rs` 817 行/45 未覆盖 = 94.49%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.15`，`rcc.exe` **10,758,656 字节（10.26 MB）**（`0.3.14` 10,780,672 字节，-22,016 / -0.20%）。
- 真实模型：验收受外部条件阻塞（HTTP 429/403），凭据与采购信息不入库；最近真实通过记录仍为 OpenAI `0.3.2` 的 8/8。

## 已知边界（PERM-03 残留）

- `status=ok` 不区分规则 allow 跳过确认与用户输入六位码（`0.3.21` 起由结果记录 `approval` 字段区分 `auto`/`confirm`/`none`；`0.3.55` 新增 `remembered` 表示当前问题内精确调用已用 `!` 记住，见 [62](62-approval-audit.md) 与 [96](96-allow-always-approval.md)）；`declined` 不区分具体审批通道；`failed` 不记录错误原因/消息。
- 每次调用最多两条审计记录；并行 `read_batch` 按槽位顺序写（测试观察到 precheck/result 交错），不保证全局时间序；`time_ms` 为写入时刻。
- 结果记录写失败只告警、可能丢失（不轮转/无跨进程锁仍为剩余项）；预检写失败仍 fail-closed。
- 预检 JSON 增加 `phase` 字段并追加结果行，严格固定字段集/行数的外部消费者需适配（`0.3.17` 预检又新增 `rule_source`/`rule_match`，见 [58](58-rule-source-audit.md)）。
- PERM-03 其余项（隐式项目规则自动发现、跨会话信任持久化、Read deny 扩展 Glob/Grep、Shell 语法解析、Mcp 参数匹配、规则文件每条问题重读）仍未实现（规则命中来源标签已由 `0.3.17` 落地，审计侧车锁与单备份轮转已由 `0.3.20` 落地，见 [61](61-audit-rotation.md)，审批方式细分已由 `0.3.21` 落地，见 [62](62-approval-audit.md)，问题内精确调用的 `allow-always` 已由 `0.3.55` 落地，见 [96](96-allow-always-approval.md)）。
