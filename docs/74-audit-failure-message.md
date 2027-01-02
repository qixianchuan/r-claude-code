# 74 · 结果审计记录失败原因（PERM-03）

日期：2027-01-01 · 版本：`0.3.33` · 平台：Windows x86_64 MSVC（本地实测）

[56](56-permission-result-audit.md) 起 `--rules-audit` 每次工具调用写两条记录：预检（决策、来源、命中规则）与结果（`status`、`approval`）。结果记录只回答了"成没成"，没回答"为什么没成"——`Registry::finish` 手里握着 `Outcome::Failed(msg)` 却把它丢掉。OPEN-ITEMS 的 PERM-03 从第二批起把"错误消息入审计"列在剩余项里，本批收掉：失败的结果记录多一个 `message` 字段。不加字段到成功/拒绝/取消，不改错误语义、不加依赖。

> 后续变更：`0.3.54` 为 `status:"denied"` 的结果记录增加封闭 `reason`（[95](95-result-denial-reason.md)，六分类），`message` 仍只写给 `failed`；下文保留 `0.3.33` 历史快照。

## 行为

- **只在 `status` 为 `failed` 时写 `message`**：即"工具真的跑了但失败"（例如未知技能、非法的读、编辑失败、Shell 启动失败等）。`denied` / `declined` / `cancelled` / `invalid_stop` / `budget_exhausted` / `ok` 都不带这个字段——前两者已由 `status` 与预检记录表达，拒绝原因在审计里重复一遍只是噪声。
- **截断规则与 `target` 相同**：复用 `audit_clamp`，最多 256 字符，超出后追加 `…`（`char` 计数，不切碎 UTF-8）。
- **只记原因文本**：不记参数、不记结果正文；`message` 来自 rcc 自己的错误串，不整段搬运工具输出。
- **字段形态**：`message` 只在有值时出现（与 `rule_match` 的 `null` 不同，这里用"缺字段"表示"没有原因"），既有读法（`r.get('message')`）不受影响。
- 其余不变：记录仍是每次调用两行、`phase` / `tool` / `target` / `status` / `approval` 语义不变、写失败仍只告警、轮转与 `.lock` 不变。

## 实测事实

| 问题 | 结果 |
|---|---|
| 300 个汉字作为失败原因 | 记录里 `message` 是 257 个字符（256 + `…`），单测断言字符数与结尾 |
| `denied` 结果 | 记录里没有 `message` 字段（单测 + Python 端到端同时断言） |
| 端到端：模型请求未知技能（`Skill` + `missing-skill`） | 结果记录 `tool=Skill`、`status=failed`、`message` 含 `Unknown skill`，且不含 `content` |
| 既有审计用例 | 预检 / 结果的字段、写失败告警、轮转与 `.lock` 断言全部不变 |

## 为什么不是别的做法

- **所有状态都写 `message`**：`ok` 没有原因可写，`denied` / `declined` 的原因就是状态本身；混在一起会让"为什么失败"这个字段失去区分度。
- **把错误正文（工具输出）也写进去**：审计文件会变成第二份会话日志，体积与隐私面都不可控；`target` 截断到 256 字符的既有做法已经是"够定位、不搬内容"。
- **截断到固定字节数**：会切碎 UTF-8，产生无效行；`audit_clamp` 按 `char` 截断，与 `target` 一致。
- **在 `message` 里放完整命令 / 完整路径**：`target` 已经有工具与目标，`message` 只补"为什么"，两者不重复。
- **`message: null` 而不是省略**：会让每行都多一个空字段，既有的"结果记录字段"断言与 README 里的字段说明都要跟着改，收益为零。

## 实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/permissions.rs` | `append_result_audit` 增加 `message: Option<&str>` 参数，`Some` 时按 `audit_clamp` 写入 `message` 字段 |
| `src/tools.rs` | `finish` 改成同时算 `(status, message)`：新增 `denied(msg)` 判定"权限层拒绝"的三条错误串，其余 `Outcome::Failed` 的消息作为原因传出 |
| `src/main.rs` | USAGE 的 `--rules-audit` 一句补"失败调用附带截断后的原因" |
| `tests/rules.py` | 新增 `test_rules_audit_records_failure_reason`（未知技能 → `status=failed` + `message`） |

## 测试与验收

- Rust 单测 **122**（+1：`result_audit_records_failure_reason`），离线集成 **11**（不变）。
- Python **227**（+1：`rules.py` 13 → 14 项）。
- 每轮门禁：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、`python -m unittest discover -s tests -p rules.py` 全绿。覆盖率与全量端到端见批次复核 [77](review/77-audit-failure-message.md)。

## 已知边界（仍属 PERM-03 后续）

- **只有"工具执行失败"有原因**：拒绝、取消、预算耗尽不写 `message`；如果以后要区分"为什么拒绝"（规则 / 硬下限 / 连续拒绝），应扩展预检记录而不是结果记录。
- **原因是 rcc 自己的错误串**：外部工具（MCP / Shell）的 stderr 不进 `message`，仍只在工具结果里。
- **`message` 不参与脱敏**：与 `target` 同一口径，审计文件本身就是本地敏感文件，权限由 `--rules-audit` 路径决定。
- **审计仍只有两行/调用**：不做统一事件流，也不做多代轮转。
