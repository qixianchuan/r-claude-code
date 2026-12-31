# 58 · 工具审批/执行结果审计（PERM-03 第二批）

日期：2026-12-31 · 版本：`0.3.15` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **PERM-03** 剩余项“规则命中来源/审批结果/执行结果审计”。现有 `--rules-audit FILE` 只在 `Registry::precheck` 写一条调用级预检记录（`time_ms/tool/target/base/decision/repeated_denial`），无法知道这次工具调用最终是成功、被拒绝、被用户拒绝审批、取消还是执行失败。本批在 `Registry::finish` 追加一条 `phase=result` 记录，保留既有预检记录格式并增加 `phase=precheck`。

## 改前评审

### 范围

- `src/permissions.rs`：`append_audit` 预检记录增加 `"phase":"precheck"`；新增 `append_result_audit(path, call, status)`，写 `time_ms/phase:"result"/tool/target/status`。
- `src/tools.rs`：`Registry::finish` 在 `self.audit` 存在时调用 `append_result_audit`，按 `Outcome` 映射状态：`ok` / `denied` / `declined` / `cancelled` / `failed` / `invalid_stop` / `budget_exhausted`；结果写入失败只告警 `Permission audit result failed`，不改变已完成的工具结果（执行后无法回滚）。
- `tests/rules.py`：更新既有审计回环断言记录数量与字段，并验证结果记录状态。
- `Cargo.toml` / `Cargo.lock`：版本 `0.3.14` → `0.3.15`。
- 文档：新增设计/复核，同步 README、OPEN-ITEMS、35 审计文档等。

### 决策

1. **保留预检记录并加 `phase`**：兼容既有字段名与顺序不变，只追加字段；结果记录与预检记录用 `phase` 区分。
2. **结果记录不包含模型正文/工具参数/结果内容**：只记录 `tool/target/status`，目标沿用 `audit_clamp`（256 字符）。
3. **状态映射以 `Outcome` 为准**：`Content`→`ok`；`Failed("Declined")`→`declined`；拒绝类 `Failed("Tool denied"/"Read denied"/"Tool denied: ...")`→`denied`；其他 `Failed`→`failed`；`Cancelled`→`cancelled`；`InvalidStop`/`BudgetExhausted` 原样小写。
4. **结果写入失败不 fail-closed**：`precheck` 写失败仍阻断（既有）；结果发生在执行后，写失败无法撤销，只打印固定告警，保持原 `Outcome` 返回；审计路径已在启动前 `check_audit_path` 校验。

### 风险

1. **日志量翻倍**：每次工具调用最多两条记录（预检+结果），大任务日志增大；无轮转仍为 PERM-03 剩余项。
2. **并发顺序**：并行 `read_batch` 的预检按批顺序写、结果按批顺序写；不同工具线程执行结果顺序仍按批次槽位记录，不保证实际完成时间排序（`time_ms` 为写入时时间）。
3. **结果状态粒度**：`failed` 不区分审批失败/编辑失败/工具错误的具体消息；不记录审批方式（allow 规则跳过 vs 用户输入六位码）；后续扩展面。
4. **兼容性**：既有审计消费者若严格断言固定字段集合或行数会看到新 `phase`/结果行；文档与测试需同步，JSON 为追加式。

### 验收口径

- 既有 `test_rules_audit_logs_decisions_and_rejects_invalid_path` 更新为 4 行：precheck secret(deny)、precheck ok(allow)、result secret(denied)、result ok(ok)，字段与顺序按实际断言。
- 审计目录/非法路径校验行为不变；`precheck` 写失败仍 fail-closed。
- 全量 Rust/Python、覆盖率、Release 体积按实际回填；feat + docs 两个英文提交并 push。

## 改后复核

- `src/permissions.rs`：
  - `append_audit`（原预检写入）JSON 增加 `"phase":"precheck"`（410），其余 `time_ms/tool/target/base/decision/repeated_denial` 字段与写入错误语义不变。
  - 新增 `pub(crate) fn append_result_audit(path, call, status)`（428）：写 `time_ms/phase:"result"/tool/target/status`，目标仍经 `audit_clamp`（≤256 字符）；append 打开/写入失败返回静态错误。
- `src/tools.rs`：
  - `Registry::finish`（267）先按 `Outcome` 映射状态：`Content`→`ok`；`Failed("Tool denied"|"Read denied"|"Tool denied: ...")`→`denied`；`Failed("Declined")`→`declined`；其它 `Failed`→`failed`；`Cancelled`→`cancelled`；`InvalidStop`→`invalid_stop`；`BudgetExhausted`→`budget_exhausted`。
  - 若 `self.audit` 存在，调用 `append_result_audit`；失败只向 stderr 打印 `Permission audit result failed`，不改变 `Outcome` 或拒绝计数；随后既有 `denials` 更新逻辑保持不变。
  - 未改动 `precheck`、`check_audit_path`、`append_audit` 调用点；所有 `finish` 入口（Read/Glob/Grep 批、Edit/Write、Shell、MCP、Subagent、`main.rs` 三处特殊调用）自然获得结果记录。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **108 单测 + 11 离线集成 = 119**，Python 各 **215（rules 10）**，合计 **334**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **8252/8911 = 92.60%**（`0.3.14` 为 8216/8870 = 92.63%；`permissions.rs` 1280 行/33 未覆盖=97.42%，`tools.rs` 817 行/45 未覆盖=94.49%）；Release `rcc 0.3.15` **10,758,656 字节（10.26 MB）**，较 `0.3.14` 10,780,672 字节 -22,016 字节（-0.20%）。
- **回归明细**：
  - `test_rules_audit_logs_decisions_and_rejects_invalid_path`（`tests/rules.py`）更新为 4 条记录，按实际顺序断言：`precheck`(Read secret deny, base allow/decision deny/repeated_denial false)、`result`(Read secret status denied)、`precheck`(Read ok allow)、`result`(Read ok status ok 且不含 content)；审计路径为目录时仍 `Invalid rules audit file` 且零请求，重复 `--rules-audit` 仍退出码 2。
  - 既有 Rust `rules_audit_logs_precheck_and_fails_closed_on_write_error`（只调 `precheck`，未调用 `finish`，仍 2 条预检记录并测写失败闭合）、全部 rules 与工具测试通过。
- **验收对照**：预检记录保留原字段并加 `phase`；结果记录按 `finish` 的 `Outcome` 写 `status`，覆盖 ok/denied/declined/cancelled/failed 等映射；结果写失败告警不改变工具结果；无正文/参数/内容进入审计。

## 非阻塞观察

1. **审批方式未细分**：`ok` 无法区分规则 allow 跳过确认与用户输入六位码；`declined` 覆盖用户拒绝/取消审批，但不能区分具体审批通道（Edit/Write/Shell/MCP 各自 confirm）；后续可加审批来源/耗时字段。
2. **`failed` 不保留错误原因**：只记 `failed`，不写消息文本，避免把工具/系统错误或潜在敏感输出落入审计；代价是排障需结合其他日志。
3. **日志量/顺序**：每次调用最多两条记录；并行 `read_batch` 实际按槽位顺序写预检/结果（测试观察到 precheck secret→result secret→precheck ok→result ok），并非全局时间单调；`time_ms` 为写入时刻。
4. **结果写失败仅告警**：执行已经发生后无法回滚；审计路径启动前已 `check_audit_path` 校验，运行中目录/文件权限突变会丢结果记录并打印固定告警。无轮转/跨进程锁仍属 PERM-03 剩余。
5. **无 `phase` 旧消费者兼容**：预检 JSON 增加 `phase` 字段且追加结果行；严格按固定字段集/固定行数解析的外部脚本需适配。

## 结论

**通过，可提交。** `0.3.15` 为 PERM-03 补上工具审批/执行结果审计：预检记录加 `phase=precheck`，`finish` 追加 `phase=result`（`tool/target/status`，状态来自 `Outcome` 映射），结果写失败仅告警不影响已执行结果；不记录参数/结果正文。Rust 119（108 单测 + 11 离线集成）+ Python 215 = 334 测试全绿，LLVM 行覆盖 92.60%，版本 `0.3.15` 纯数字递增；审批方式细分、failed 原因与日志轮转列为非阻塞观察。

