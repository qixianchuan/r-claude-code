# 64 · 审计结果记录审批方式细分（PERM-03 第五批）

日期：2026-12-31 · 版本：`0.3.21` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **PERM-03** 剩余项“审批方式细分（规则 allow vs 六位确认）”。当前结果记录只有 `status`（`ok`/`declined` 等），无法区分一次 `ok` 是规则/下限直接放行（跳过确认），还是用户输入六位码确认。本批在 `phase:"result"` 记录增加 `approval` 字段。

## 改前评审

### 范围

- `src/permissions.rs`：
  - `DenialTracker::key(call)` 改为 `pub(crate)` 供 `tools.rs` 复用同口径调用键。
  - `append_result_audit(path, call, status, approval: &str)` 增加 `"approval": approval` 字段。
- `src/tools.rs`：
  - `Registry` 新增 `pending_approval: Mutex<HashMap<(Kind, String), VecDeque<&'static str>>>`（`permissions::registry` 与 `readonly_child` 初始化为空）。
  - `precheck` 在所有拒绝/闭合检查通过、返回 `Ok(())` 前，把本次方式入队：最终 `decision == Allow` → `"auto"`；最终 `decision == Ask` → `"confirm"`；未通过 precheck（Deny/重复拒绝/审计写失败等）不入队。
  - `finish` 先按 `(Kind,target)` 键 FIFO 取出一个方式（无记录回退 `"none"`），再写结果记录；同批重复调用按 precheck 入队顺序一一对应。
- `tests/rules.py`：既有审计回环补断言 `denied` 记录 `approval="none"`、`ok` 记录 `approval="auto"`；新增 `test_rules_audit_records_confirm_approval`：Shell `ask` 规则在非 TTY 下 EOF 拒绝，断言 precheck `decision="ask"`、result `status="declined"` 且 `approval="confirm"`。
- `Cargo.toml` / `Cargo.lock`：`0.3.20` → `0.3.21`。
- 文档：新增设计/复核，同步 README、`docs/35-rules-audit.md`、`docs/56-permission-result-audit.md`、OPEN-ITEMS、路线图、验收与源码导读。

### 决策

1. **由 precheck 结果决定审批方式**：`precheck` 已算出最终 `decision`（含 CLI/规则合并）；`Allow` 即无需确认直接放行（`auto`），`Ask` 必须六位确认（`confirm`）；不再从 `status` 反推。
2. **仅填成功的 precheck**：被拒绝/重复拒绝/预检审计写失败/批级 Hook 拦截等未进入审批的调用记 `none`，不假装走过某条路径。
3. **队列而非单值映射**：同批允许重复相同 `(Kind,target)` 调用（如两次 Read 同文件），用每键 FIFO 队列避免后一次覆盖前一次、避免并发执行线程写共享状态；`finish` 按批结果顺序消费。
4. **只加字段不改既有语义**：`precheck` 记录/字段顺序、`status` 映射、写失败闭合（预检 fail-closed、结果仅告警）均不变；旧消费者忽略未知字段即可。

### 风险

1. **`auto` 不细分 base 与规则**：`allow` 可能来自 CLI 下限或规则 allow；规则来源已在 precheck 的 `rule_source` 给出，结果记录不重复。
2. **`confirm` 不等于已确认**：`approval="confirm"` 表示要求六位确认；是否批准看 `status`（`ok` 批准、`declined` 拒绝、`cancelled` 取消、`failed` 其它失败）。
3. **无 precheck 路径记 `none`**：例如整批被 PreToolUse Hook 拦截时当前不写结果审计（既有行为），后续若补写会落 `none`。
4. **队列泄漏**：`precheck` 通过但未调用 `finish` 的异常路径会留下队列项（仅内存，随会话结束释放）；`readonly_child` 也启用队列但无审计，正常 finish 消费。

### 验收口径

- `cargo fmt --check`、`scripts/verify.py`（Debug/Release）通过；Rust 119 + Python 219 = **338**（以实际为准）。
- `coverage.py`、Release 体积与版本 `0.3.21` 实际回填；feat + docs 两个英文提交并 push。

## 改后复核

日期：2026-12-31 · 基线 `f0ac11ab`（`0.3.20`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| `approval` 取值与语义 | `auto`（precheck 通过且最终 Allow）、`confirm`（通过且最终 Ask）、`none`（未通过 precheck/无记录回退）；文档写明 `confirm` 是否批准看 `status` |
| 入队时机 | 仅在 `precheck` 所有拒绝、重复拒绝、审计写失败检查之后且返回 `Ok(())` 前入队；Deny/审计失败/fail-closed 分支不入队，回退 `none` |
| 消费与重复调用 | `finish` 先按 `DenialTracker::key`（与 DenialTracker 同口径，`pub(crate)`）FIFO 弹出并在队列空时删键；`read_batch` 重复调用不会互相覆盖；`readonly_child` 与 `permissions::registry` 初始化空队列 |
| 结果记录字段 | `append_result_audit(path, call, status, approval)` 增加 `"approval": approval`；既有 `time_ms/phase/tool/target/status` 与顺序不变 |
| 写失败与状态语义 | `status` 映射、预检 fail-closed、结果写失败仅告警未改；`append_audit_line` 锁/轮转复用 |
| 测试覆盖 | 既有审计回环补 `approval="none"`（secret 拒绝）与 `approval="auto"`（ok 放行）；新增 `test_rules_audit_records_confirm_approval` 以 Shell ask 非 TTY EOF 拒绝验证 `decision=ask`、`status=declined`、`approval=confirm`、`rule_source=cli`、`rule_match=echo ask*` 与模型收到 `Declined`。Rust 119 + Python 218→219 = **338**（Debug/Release 各 `Ran 219 tests ... OK`，inventory `rules: 12`） |
| 格式与编译 | `cargo fmt` 已执行；`verify.py` 含 `cargo fmt --check`、clippy `-D warnings`、Debug/Release 全量通过；无新依赖 |
| 覆盖率 | LLVM 行覆盖 **8372/9047 = 92.54%**（`0.3.20` 8348/9021 = 92.54%；+24 行覆盖、+2 行未覆盖；`tools.rs` 1145 行/57 未覆盖 = 95.02%；门槛 85% 通过） |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` 均为 `0.3.21`；`rcc.exe` **10,706,944 字节（10.21 MB）**（`0.3.20` 10,765,312，-58,368 / -0.54%） |
| 文档同步 | 新增 `docs/62-approval-audit.md`；同步 `docs/35-rules-audit.md`、`docs/56-permission-result-audit.md`、`docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md` |

### 结论

无阻塞问题，可提交推送。非阻塞观察：`auto` 不细分 base 与规则 allow（precheck 的 `rule_source` 已覆盖）；`confirm` 不代表通过；无 precheck 路径为 `none`；异常路径未 finish 的队列项仅内存保留。

### 实测输出

- `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 219 tests ... OK`（Debug 与 Release 两轮）；Python inventory `rules: 12`、total 219。
- `coverage.py`：`Coverage gate passed: 8372/9047 lines; required 85.0%`；`TOTAL ... 9047 675 92.54%`。
- `rcc.exe --version`：`rcc 0.3.21`；`Length 10706944`。
