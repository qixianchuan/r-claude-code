# 62 · 审计结果记录审批方式细分（PERM-03 第五批）

日期：2026-12-31 · 版本：`0.3.21` · 平台：Windows x86_64 MSVC

`--rules-audit` 的结果记录原先只有 `status`：一次 `ok` 无法看出是规则/下限直接放行还是用户输入六位码确认，`declined` 也不区分具体审批通道。本批在 `phase:"result"` 记录新增 `approval` 字段，把审批方式细分为 `auto` / `confirm` / `none`。

> 后续变更（`0.3.55`）：结果记录 `approval` 新增 `remembered`，表示最终 `Ask` 的调用已在当前用户问题内用 `!` 记住，跳过确认但预览照常输出（见 [96 · 同一问题内的 allow-always 审批记忆](96-allow-always-approval.md)）；本文保留 `0.3.21` 快照，下表已补注新值。

## 字段

| `approval` | 含义 |
|---|---|
| `auto` | precheck 通过且最终决策为 `Allow`（CLI 下限或规则 allow），跳过六位确认直接执行；规则来源见 precheck 记录的 `rule_source`/`rule_match` |
| `confirm` | precheck 通过且最终决策为 `Ask`，必须经过六位确认；是否真的批准看 `status`（`ok` 批准、`declined` 拒绝、`cancelled` 取消、`failed` 其它失败） |
| `remembered` | precheck 通过且最终决策为 `Ask`，该精确调用已在当前问题内选择过 `!`（`0.3.55` 起）；跳过本次确认、仍输出预览，是否执行看 `status`；首次 `Always` 仍记 `confirm`，`Once` 不记住 |
| `none` | 调用未通过 precheck（规则拒绝/CLI 下限拒绝/重复拒绝/预检审计写失败）或未经过 precheck（批级错误/Hook 拦截等）；没有发生审批 |

`status` 映射、预检记录字段顺序与写失败语义均不变：预检 fail-closed，结果写失败只 stderr 告警 `Permission audit result failed`。

## 实现

`src/tools.rs`：

```rust
pub pending_approval: Mutex<HashMap<(Kind, String), VecDeque<&'static str>>>,
```

- `Registry::precheck`：在所有拒绝/闭合检查通过后、返回 `Ok(())` 前入队：
  `decision == Allow → "auto"`，`decision == Ask` 且当前问题内 `remembered_approvals` 精确命中 → `"remembered"`，否则 `"confirm"`；Deny/重复拒绝/审计写失败直接返回错误，不入队，也不查询记忆（`0.3.55` 起，见 [96](96-allow-always-approval.md)）。
- `0.3.55` 的 `approve_or_remember` 非命中时调用 `approval::confirm`：`Once` 批准但不写入，`Always` 把精确调用键加入 `remembered_approvals`；首次 `Always` 在作答前已按 `confirm` 入队，故结果仍记 `confirm`，同一问题后续相同键调用预检即记 `remembered`。
- `Registry::finish`：先 `take_approval(call)` 按 `DenialTracker::key(call)` 的 `(Kind,target)` 键 FIFO 弹出一项（无记录回退 `"none"`），再调用 `append_result_audit(path, call, status, approval)`；队列空时移除键。
- `readonly_child` 与 `permissions::registry` 初始化空队列；只读子代理无审计，但 precheck/finish 成对消费。
- `DenialTracker::key` 改为 `pub(crate)`，复用同一调用键口径（含 Mcp `name:arguments`）。

`src/permissions.rs`：`append_result_audit` 增加 `approval: &str` 参数，JSON 增加 `"approval": approval`。

## 边界

- **`auto` 不细分 base 与规则 allow**：结果记录只写审批方式；如需知道具体规则来源，见同一调用 precheck 记录的 `rule_source`/`rule_match`。
- **`confirm` 不等于通过**：只表示该调用需要六位确认；结果以 `status` 为准。
- **`none` 覆盖未审批调用**：包括 precheck 拒绝、重复拒绝、预检审计失败、以及批量级错误/Hook 拦截（这些路径可能没有结果记录，属既有行为）。
- **同批重复调用按 FIFO 对应**：同 `(Kind,target)` 的多个调用按 precheck 顺序入队、按 finish 顺序弹出；若异常路径 precheck 通过却未 finish，队列项会保留到会话结束（仅内存）。
- **`remembered` 只限当前问题内的精确调用（`0.3.55`）**：新用户问题/新进程/只读子代理清空；不写规则、不越过 Deny/CLI 下限/重复拒绝；键不含调用 ID 但包含全部序列化参数（如 Shell `timeout_ms`、Subagent `description`）。完整边界见 [96](96-allow-always-approval.md)。
- 预检/结果记录仍不写审批耗时、错误消息、工具参数/正文。

## 测试与实测

- `tests/rules.py::test_rules_audit_logs_decisions_and_rejects_invalid_path` 扩展断言：`Read secret.txt` 拒绝记录 `approval="none"`；`Read ok.txt` 放行记录 `approval="auto"`。
- 新增 `tests/rules.py::test_rules_audit_records_confirm_approval`：Shell `ask` 规则在非 TTY EOF 下确认被拒，断言 precheck `decision="ask"` / `rule_source="cli"` / `rule_match="echo ask*"`，result `status="declined"` 且 `approval="confirm"`，模型收到 `Declined`。
- `0.3.55` 新增 `tests/rules.py::test_remembered_approval_is_exact_and_scoped_to_one_question`：5 次 `Ask` 调用（首次 `!` 记住、相同调用跳过、另一命令 `Once` 后再次确认、首次调用再命中）断言 3 次提示与结果审计 `confirm/remembered` 序列；另有 Rust 单测 `remembered_approvals_are_exact_per_registry_and_never_override_policy` 与两条输入解析单测。
- 全量 `python scripts/verify.py`（Debug/Release）通过：Rust **119（108 单测 + 11 离线集成）+ Python 219 = 338**（Python inventory `rules: 12`，total 219）。
- `python scripts/coverage.py`：LLVM 行覆盖 **8372/9047 = 92.54%**（门槛 85% 通过）。
- Release `rcc.exe` **10,706,944 字节（10.21 MB）**，`rcc --version` = `0.3.21`。
- 真实模型未重跑（验收受外部条件阻塞：HTTP 429/403；凭据与采购信息不入库；最近真实通过仍为 `0.3.2` 8/8）。
