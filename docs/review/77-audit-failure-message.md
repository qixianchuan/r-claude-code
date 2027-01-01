# 77 · 结果审计记录失败原因复核

日期：2027-01-01 · 版本：`0.3.33` · 基线：`71ce845`（`0.3.30`，本轮工作树基于 `0.3.32`） · 平台：Windows x86_64 MSVC（本地实测）

对应需求：[74 · 结果审计记录失败原因](../74-audit-failure-message.md)、[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：`src/permissions.rs` 的 `append_result_audit` 多一个 `message: Option<&str>`；`src/tools.rs` 的 `finish` 同时算 `(status, message)` 并新增 `denied(msg)` 判定函数；`src/main.rs` USAGE 一句；`tests/rules.py` 新增一条端到端用例。审计文件格式、写入方式、轮转、锁、写失败告警、`status` 取值都不动；无新增依赖。版本 `0.3.33`。
- **背景**：[56](../56-permission-result-audit.md) 落地结果记录时只放 `status` / `approval`，PERM-03 的剩余项一直写着"错误消息入审计"。
- **风险 1：字段语义被稀释**。决策：只在 `status == "failed"` 时写 `message`——`denied` / `declined` 的原因就是状态本身，`ok` / `cancelled` / `invalid_stop` / `budget_exhausted` 没有原因可写。
- **风险 2：把工具输出搬进审计**。决策：只写 `Outcome::Failed` 携带的错误串，并按 `audit_clamp` 截到 256 字符 + `…`；不记参数、不记结果正文。
- **风险 3：截断切碎 UTF-8**。决策：复用 `target` 用的 `audit_clamp`（按 `char` 计数），单测用 300 个汉字验证 257 字符与结尾 `…`。
- **风险 4：既有字段断言被打断**。决策：有值时才有字段，`message` 在成功/拒绝/取消记录里不出现；既有 `tests/rules.py` 断言未改即通过。
- **风险 5：`denied` 判定被改坏**。决策：把原来内联在 `status` 匹配里的三条错误串（`Tool denied` / `Read denied` / 前缀 `Tool denied:`）提成 `denied(msg)`，语义一字不改，`denials` 计数那段逻辑不动。

## 改后复核

- **风险 1 复核**：`finish` 的 `match` 现在一次算出 `(status, message)`；`denied` / `Declined` / `Cancelled` / `InvalidStop` / `BudgetExhausted` / `Content` 全部 `None`。Python 用例里 `denied` 记录被断言"没有 `message` 字段"（既有用例第二条记录的断言未变）。
- **风险 2 复核**：`append_result_audit` 只 `audit_clamp(message)`，不追加其它字段；端到端用未知技能触发，记录里 `message` 是 `Unknown skill; run /skills to list trusted sources`，不含 `content`。
- **风险 3 复核**：单测 `result_audit_records_failure_reason` 断言 300 个汉字 → 257 字符且以 `…` 结尾；`audit_clamp` 本身未被修改。
- **风险 4 复核**：`rules.py` 既有 13 项全部通过（`test_rules_audit_logs_decisions_and_rejects_invalid_path` 里 `assertNotIn('content', ...)` 等断言未动），新增第 14 项通过。
- **风险 5 复核**：`denied` 判定提到模块函数，`finish` 的 `denials` 分支保持原样；既有 `status` 断言（`denied` / `declined` / `ok`）全部通过。
- **门禁（本轮）**：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过——Rust **122** 单测（+1）+ **11** 离线集成；`python -m unittest discover -s tests -p rules.py` 14 项通过。全量 `verify.py` / `coverage.py` 与覆盖率数字放在批次末尾的集中审查报告里。

## 实现期修出的问题

1. **单测里的 `Shell` 路径写错**：`src/permissions.rs` 编在 bin 里，`crate::Shell` 不存在（结构体在 `librcc`），改用 `rcc::Shell`；同文件的既有测试用的是 `ToolInput::Read`，没有暴露这个差异。

## 非阻塞观察

1. **`message` 只有失败才写**：若要回答"为什么拒绝"，正确的位置是预检记录（`rule_source` / `rule_match` 已经在回答），不要再往结果记录加。
2. **错误串里可能含路径**：例如读取失败的路径已经在 `target` 里，`message` 可能再出现一次；两者截断口径一致，未做去重。
3. **`denied(msg)` 仍是字符串比较**：把 `Outcome::Failed` 的文案当类型用是既有设计（`Declined` 也一样），本轮只把它提成函数，没有改成枚举——那会波及工具执行的所有分支，超出本批范围。

## 结论

通过。失败的工具调用在结果审计里多一条截断到 256 字符的原因，拒绝/取消/成功记录保持原样；`status`、`approval`、写入失败告警、轮转与锁都不变。Rust 133 项（122 + 11）与 Python `rules.py` 14 项通过。剩余边界（拒绝原因、外部工具 stderr、脱敏口径）记在 [74](../74-audit-failure-message.md)，PERM-03 的其余项不变。
